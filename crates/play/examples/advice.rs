//! Plays games and writes down what the players chose out of what, for
//! `tools/train_advice.py` to learn from.
//!
//! `cargo run --release -p icebreach-play --example advice -- simple 20000 games/advice decks.json`
//!
//! The first word is who plays: `simple` for the scripted players, or
//! `thinking` for ones that think ahead, which also tells how well each choice
//! went. `unseen` plays with the decks kept apart to test with. A last number
//! says how many decisions to keep of each game, if not all.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::{env, thread};

use icebreach_engine::{Choice, Event, Game, Side};
use icebreach_play::advice::{self, Question, is_for_advice};
use icebreach_play::net::{Net, words};
use icebreach_play::scoreboard::{Player, play_and_tell};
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
}

impl Player for Pupil {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        let (choice, thoughts) = match &mut self.player {
            Kind::Simple(player) => (player.answer(game)?, None),
            Kind::Thinking(thinker) => {
                let choice = thinker.answer(game)?;
                (choice, Some(thinker.thoughts().to_vec()))
            }
        };
        let decision = game.decision()?;
        let teaches = match &thoughts {
            None => is_for_advice(decision),
            Some(thoughts) => !thoughts.is_empty(),
        };
        if teaches {
            let deck = match decision.side {
                Side::Corp => &game.setup().corp,
                Side::Runner => &game.setup().runner,
            };
            let thoughts: HashMap<Choice, (f32, usize)> = thoughts
                .iter()
                .flatten()
                .map(|it| (it.choice, (it.went, it.games)))
                .collect();
            let options = decision.options.iter();
            self.asked.push(Asked {
                question: Question::new(&game.view(decision.side), deck, decision),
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
    let unseen = rest.iter().any(|arg| arg == "unseen");
    let kept = rest.iter().find_map(|arg| arg.parse().ok());
    let decks = fs::read_to_string(decks).expect("the decks can be read");
    let decks = DeckPool::read(&decks, unseen).expect("they are decks");
    let first = FIRST_SEED + (u64::from(thinking) * 2 + u64::from(unseen)) * (1 << 40);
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
            scope.spawn(move || {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    if number >= count {
                        break;
                    }
                    let asked = play(decks, thinking, number, first + number);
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
