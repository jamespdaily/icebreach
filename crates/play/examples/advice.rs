//! Plays games and writes down what the players chose out of what, for
//! `tools/train_advice.py` to learn from.
//!
//! `cargo run --release -p icebreach-play --example advice -- simple 20000 games/advice decks.json`
//!
//! The first word is who plays: `simple` for the scripted players, or
//! `thinking` for ones that think ahead, which also tells how well each choice
//! went. `unseen` plays with the decks kept apart to test with. A last number
//! says how many decisions to keep of each game, if not all.
//!
//! `learning` is for `tools/self_play.py`. A network plays, trying out what it
//! is not sure of, and what is written down is how much better the game got than
//! it looked before each choice. The networks come after the rest, first the one
//! that learns and then older ones. It plays half its games against itself, and
//! the others against the older ones and the scripted players. `from=` and a
//! number deals other games, and `judge=` and a file is the network that tells how
//! good a game looks.

use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::{env, thread};

use icebreach_engine::{Choice, Deck, Event, Game, Side};
use icebreach_play::advice::{self, Adviser, Question, draw, is_for_advice, shares};
use icebreach_play::net::{self, Net, Position, words};
use icebreach_play::scoreboard::{Player, play_and_tell, play_for};
use icebreach_play::{DeckPool, Effort, Runner, Scripted, Thinker};

/// No other games have these numbers.
const FIRST_SEED: u64 = 1 << 53;

/// A question, how well each option went and in how many games, and which was
/// chosen.
struct Asked {
    question: Question,
    went: Vec<(f32, usize)>,
    chosen: usize,
}

/// A player whose answers are written down.
struct Pupil {
    player: Kind,
    asked: Vec<Asked>,
}

enum Kind {
    Simple(Box<dyn Player>),
    Thinking(Box<Thinker>),
    Learning(Box<Learner>),
}

/// A player who does what a network says, but not always what it likes best.
struct Learner {
    adviser: Arc<Adviser>,
    otherwise: Box<dyn Player>,
    /// Tells how good the whole game looks, hidden cards and all. Only for
    /// learning from: the choices do not go by it.
    judge: Arc<Net>,
    /// How likely this side was to win before each choice.
    chances: Vec<f32>,
}

/// Both sides have lost a game that takes longer than this, or two that are
/// happy to wait would never learn to end it. Most take about 30.
const MOST_TURNS: u32 = 120;

/// How much what happens later counts, by how many choices later it is.
const LATER: f32 = 0.95;

impl Learner {
    /// What to choose, and the question it answers if there was one.
    fn choose(&mut self, game: &Game) -> Option<(Choice, Option<Asked>)> {
        let usual = self.otherwise.answer(game)?;
        let decision = game.decision()?;
        let view = game.view(decision.side);
        if !is_for_advice(decision, &view) {
            return Some((usual, None));
        }
        let question = Question::new(&view, deck(game), decision);
        let shares = shares(&self.adviser.scores(&question));
        let mut dice = DefaultHasher::new();
        (game.setup().seed, game.choices_made()).hash(&mut dice);
        let chosen = draw(&shares, (dice.finish() >> 40) as f32 / (1 << 24) as f32);
        let corp = self
            .judge
            .chance(&Position::new(game), &net::decks(game.setup()));
        self.chances.push(match decision.side {
            Side::Corp => corp,
            Side::Runner => 1.0 - corp,
        });
        let went = vec![(0.0, 0); shares.len()];
        let asked = Asked {
            question,
            went,
            chosen,
        };
        Some((decision.options[chosen], Some(asked)))
    }

    /// How much better things got after each choice than they looked before it.
    fn learn(&self, asked: &mut [Asked], won: bool) {
        let (mut next, mut gained) = (f32::from(u8::from(won)), 0.0);
        for (asked, chance) in asked.iter_mut().zip(&self.chances).rev() {
            gained = next - chance + LATER * gained;
            asked.went[asked.chosen] = (gained, 1);
            next = *chance;
        }
    }
}

/// The deck of whoever has to decide.
fn deck(game: &Game) -> &Deck {
    match game.decision().map(|decision| decision.side) {
        Some(Side::Runner) => &game.setup().runner,
        _ => &game.setup().corp,
    }
}

impl Player for Pupil {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        let (choice, thoughts) = match &mut self.player {
            Kind::Simple(player) => (player.answer(game)?, None),
            Kind::Thinking(thinker) => {
                let choice = thinker.answer(game)?;
                (choice, Some(thinker.thoughts().to_vec()))
            }
            Kind::Learning(learner) => {
                let (choice, asked) = learner.choose(game)?;
                self.asked.extend(asked);
                return Some(choice);
            }
        };
        let decision = game.decision()?;
        let teaches = match &thoughts {
            None => is_for_advice(decision, &game.view(decision.side)),
            Some(thoughts) => !thoughts.is_empty(),
        };
        if teaches {
            let thoughts: HashMap<Choice, (f32, usize)> = thoughts
                .iter()
                .flatten()
                .map(|it| (it.choice, (it.went, it.games)))
                .collect();
            let options = decision.options.iter();
            self.asked.push(Asked {
                question: Question::new(&game.view(decision.side), deck(game), decision),
                went: options
                    .map(|it| thoughts.get(it).copied().unwrap_or_default())
                    .collect(),
                chosen: decision.options.iter().position(|it| *it == choice)?,
            });
        }
        Some(choice)
    }

    fn saw(&mut self, event: &Event) {
        match &mut self.player {
            Kind::Simple(player) => player.saw(event),
            Kind::Thinking(thinker) => thinker.saw(event),
            Kind::Learning(learner) => learner.otherwise.saw(event),
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [kind, count, to, decks, rest @ ..] = &args[..] else {
        panic!("say who plays, how many games, where to write them, and with what decks");
    };
    let count: u64 = count.parse().expect("a number of games");
    let thinking = kind == "thinking";
    let advisers: Vec<Arc<Adviser>> = rest
        .iter()
        .filter(|arg| arg.ends_with(".bin") && !arg.starts_with("judge="))
        .map(|file| {
            let file = fs::read(file).expect("the networks can be read");
            Arc::new(Adviser::read(&file).expect("they are for this version"))
        })
        .collect();
    assert_eq!(kind == "learning", !advisers.is_empty(), "only it has them");
    let from = rest.iter().find_map(|arg| arg.strip_prefix("from="));
    let from: u64 = from.map_or(0, |from| from.parse().expect("a number to deal from"));
    let unseen = rest.iter().any(|arg| arg == "unseen");
    let kept = rest.iter().find_map(|arg| arg.parse().ok());
    let decks = fs::read_to_string(decks).expect("the decks can be read");
    let decks = DeckPool::read(&decks, unseen).expect("they are decks");
    let kinds = u64::from(thinking) * 2 + u64::from(unseen) + u64::from(!advisers.is_empty()) * 4;
    let judge = rest.iter().find_map(|arg| arg.strip_prefix("judge="));
    let judge = judge.map_or_else(Net::ours, |file| {
        let file = fs::read(file).expect("the judge can be read");
        Arc::new(Net::read(&file).expect("it is for this version"))
    });
    let first = FIRST_SEED + kinds * (1 << 40) + from;
    let to = Path::new(to);
    fs::create_dir_all(to).expect("the folder can be made");
    let described: Vec<_> = icebreach_engine::cards::all()
        .iter()
        .map(|def| (def.id, words(def)))
        .collect();
    let about = serde_json::json!({ "layout": advice::layout(), "cards": described });
    fs::write(to.join("cards.json"), about.to_string()).expect("there is room");
    let [mut questions, mut numbers, mut cards, mut options] =
        ["questions", "numbers", "cards", "options"].map(|name| {
            let file = File::create(to.join(name).with_extension("bin"));
            BufWriter::new(file.expect("the files can be made"))
        });
    let next = AtomicU64::new(0);
    let (send, played) = mpsc::sync_channel(64);
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(1, |cores| cores.get()) {
            let (send, next, decks) = (send.clone(), &next, &decks);
            let (advisers, judge) = (&advisers, &judge);
            scope.spawn(move || {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    if number >= count {
                        break;
                    }
                    let asked = match &advisers[..] {
                        [] => play(decks, thinking, number, first + number),
                        [new, old @ ..] => learn(decks, judge, new, old, number, first + number),
                    };
                    send.send((number, asked))
                        .expect("they are being written down");
                }
            });
        }
        drop(send);
        for (done, (game, asked)) in (1..).zip(played) {
            let step = kept.map_or(1, |kept: usize| asked.len().div_ceil(kept.max(1)).max(1));
            // Not always the first of them.
            for asked in asked.iter().skip(game as usize % step).step_by(step) {
                let Question {
                    numbers: about,
                    cards: seen,
                    asked_by,
                    options: offers,
                } = &asked.question;
                let sizes = [
                    seen.len(),
                    offers.len(),
                    asked.chosen,
                    usize::from(*asked_by),
                ];
                write(&mut questions, &[game as u32]);
                write(&mut questions, &sizes.map(|size| size as u32));
                write(
                    &mut numbers,
                    &about.iter().map(|n| n.to_bits()).collect::<Vec<_>>(),
                );
                for placed in seen {
                    let card = u32::from(placed.card) | u32::from(placed.place) << 16;
                    write(&mut cards, &[card, placed.count.to_bits()]);
                }
                for (offer, (went, games)) in offers.iter().zip(&asked.went) {
                    let about = [offer.kind, offer.card, offer.on, offer.server];
                    write(&mut options, &about.map(u32::from));
                    write(&mut options, &offer.numbers.map(f32::to_bits));
                    write(&mut options, &[went.to_bits(), *games as u32]);
                }
            }
            if done % (count / 10).max(1) == 0 {
                println!("{done} of {count} games");
            }
        }
    });
    for mut file in [questions, numbers, cards, options] {
        file.flush().expect("there is room");
    }
}

fn write(file: &mut impl Write, numbers: &[u32]) {
    for number in numbers {
        file.write_all(&number.to_le_bytes())
            .expect("there is room");
    }
}

fn play(decks: &DeckPool, thinking: bool, number: u64, seed: u64) -> Vec<Asked> {
    let effort = Effort {
        games: 2,
        rounds: 3,
        turns: Effort::at_the_table().turns,
        ..Effort::default()
    };
    let kinds = Runner::kinds();
    let (corp, runner) = if thinking {
        (
            Kind::Thinking(Box::new(Thinker::corp(effort).trained(Net::ours()))),
            Kind::Thinking(Box::new(Thinker::runner(effort).trained(Net::ours()))),
        )
    } else {
        let kind = number as usize % kinds.len();
        (
            Kind::Simple(Box::new(Scripted)),
            Kind::Simple(Box::new(kinds[kind].clone())),
        )
    };
    let [mut corp, mut runner] = [corp, runner].map(|player| Pupil {
        player,
        asked: Vec::new(),
    });
    play_and_tell(decks.deal(number, seed), &mut corp, &mut runner, |_, _| {});
    corp.asked.into_iter().chain(runner.asked).collect()
}

/// A game for the first of these networks to learn from.
fn learn(
    decks: &DeckPool,
    judge: &Arc<Net>,
    new: &Arc<Adviser>,
    old: &[Arc<Adviser>],
    number: u64,
    seed: u64,
) -> Vec<Asked> {
    let (against, number) = (number % 4, number as usize / 4);
    let (learns, number) = ([Side::Corp, Side::Runner][number % 2], number / 2);
    let kinds = Runner::kinds();
    let [mut corp, mut runner] = [Side::Corp, Side::Runner].map(|side| {
        let simple: Box<dyn Player> = match side {
            Side::Corp => Box::new(Scripted),
            Side::Runner => Box::new(kinds[number % kinds.len()].clone()),
        };
        let adviser = match against {
            2 if side != learns && !old.is_empty() => Some(&old[number % old.len()]),
            3 if side != learns => None,
            _ => Some(new),
        };
        let player = match adviser {
            None => Kind::Simple(simple),
            Some(adviser) => Kind::Learning(Box::new(Learner {
                adviser: Arc::clone(adviser),
                otherwise: simple,
                judge: Arc::clone(judge),
                chances: Vec::new(),
            })),
        };
        Pupil {
            player,
            asked: Vec::new(),
        }
    });
    // Any deck can turn up against anyone.
    let mut dice = DefaultHasher::new();
    seed.hash(&mut dice);
    let setup = decks.deal(dice.finish() >> 32, seed);
    let played = play_for(MOST_TURNS, setup, &mut corp, &mut runner, |_, _| {});
    let mut all = Vec::new();
    for (side, mut pupil) in [(Side::Corp, corp), (Side::Runner, runner)] {
        if against >= 2 && side != learns {
            continue;
        }
        if let Kind::Learning(learner) = &pupil.player {
            learner.learn(
                &mut pupil.asked,
                played.is_some_and(|played| played.outcome.winner == side),
            );
        }
        all.append(&mut pupil.asked);
    }
    all
}
