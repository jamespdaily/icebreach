//! Plays games for `tools/train.py` to learn from, and writes down some moments
//! of each with who went on to win.
//!
//! `cargo run --release -p icebreach-play --example games -- simple 100000 games/simple`
//!
//! The first word is who plays: `simple` for the scripted players, or
//! `thinking` for ones that think ahead a little, which takes about 200 times
//! as long, or `advised` for ones that do what a network from
//! `tools/self_play.py` suggests. After that, in any order: `unseen` to play with the decks kept apart
//! to test with, and to have nobody stray from what they would do; a `.json` file
//! from `tools/pick_decks.py` with decks to use instead of the game's own; `from=`
//! and the number of the first game, if not 0; and a
//! `.bin` file with a trained network for the thinking or advised ones to go by.
//!
//! With `REPLAY` set to a game's number only that one is played and told of.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::{env, mem, panic, thread};

use icebreach_engine::{CardDef, CardType, Choice, DecisionKind, Deck, Event, Game};
use icebreach_engine::{Setup, Side, cards};
use icebreach_play::advice::Adviser;
use icebreach_play::net::{self, Net, Placed, Position};
use icebreach_play::scoreboard::{Player, play_and_tell};
use icebreach_play::watch::Watch;
use icebreach_play::{DeckPool, Effort, Runner, Scripted, Thinker};

/// Moments kept of each game. More would mostly say the same again.
const MOMENTS: usize = 6;
/// Games are told apart by number, and no others use numbers this high.
const FIRST_SEED: u64 = 1 << 40;

/// Good enough to choose decks with, and always the same for a seed.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.roll() % count.max(1) as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

/// Now and then takes any action at all, so that there is more to learn from
/// than what the player would do.
struct Straying {
    player: Box<dyn Player>,
    percent: usize,
    dice: Dice,
}

impl Player for Straying {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        let usual = self.player.answer(game)?;
        let decision = game.decision()?;
        if decision.kind == DecisionKind::Action && self.dice.chance(self.percent) {
            let any = self.dice.below(decision.options.len());
            return Some(decision.options[any]);
        }
        Some(usual)
    }

    fn saw(&mut self, event: &Event) {
        self.player.saw(event);
    }
}

/// How the games are to be played.
struct Plan {
    who: Who,
    unseen: bool,
    decks: DeckPool,
}

/// Who plays both sides.
enum Who {
    Simple,
    /// They think ahead, and may go by a network.
    Thinking(Option<Arc<Net>>),
    /// They do what a network suggests.
    Advised(Arc<Adviser>),
}

/// Does what a network suggests, the likelier the better it looks.
struct ByLot {
    adviser: Arc<Adviser>,
    otherwise: Box<dyn Player>,
    dice: Dice,
}

impl Player for ByLot {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        let usual = self.otherwise.answer(game)?;
        let dice = (self.dice.roll() >> 40) as f32 / (1 << 24) as f32;
        Some(self.adviser.by_lot(game, dice).unwrap_or(usual))
    }

    fn saw(&mut self, event: &Event) {
        self.otherwise.saw(event);
    }
}

/// What is kept of a game.
struct Kept {
    seed: u64,
    corp_won: bool,
    decks: Vec<Placed>,
    moments: Vec<Position>,
    odd: Vec<String>,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [kind, count, to, rest @ ..] = &args[..] else {
        panic!("say who plays, how many games, and where to write them");
    };
    let count: u64 = count.parse().expect("a number of games");
    let ending = |ending: &str| rest.iter().find(|arg| arg.ends_with(ending));
    let unseen = rest.iter().any(|arg| arg == "unseen");
    let network = ending(".bin").map(|file| fs::read(file).expect("the network can be read"));
    let who = match (kind.as_str(), network) {
        ("simple", None) => Who::Simple,
        ("thinking", net) => Who::Thinking(
            net.map(|file| Arc::new(Net::read(&file).expect("it is a network that tells odds"))),
        ),
        ("advised", Some(file)) => Who::Advised(Arc::new(
            Adviser::read(&file).expect("it is a network that suggests moves"),
        )),
        (kind, _) => panic!("nobody is called {kind}, or it needs a network, or none"),
    };
    let plan = Plan {
        who,
        unseen,
        decks: match ending(".json") {
            Some(file) => {
                let file = fs::read_to_string(file).expect("the decks can be read");
                DeckPool::read(&file, unseen).expect("they are decks")
            }
            None => DeckPool::built_in(unseen),
        },
    };
    if let Ok(number) = env::var("REPLAY") {
        played(&plan, number.parse().expect("a number of a game"));
        return;
    }
    let from = rest.iter().find_map(|arg| arg.strip_prefix("from="));
    let from: u64 = from.map_or(0, |from| from.parse().expect("a number to deal from"));
    let next = AtomicU64::new(from);
    let to = Path::new(to);
    fs::create_dir_all(to).expect("the folder can be made");
    describe_cards(&to.join("cards.json"));
    let mut files = Files::new(to);
    let (send, games) = mpsc::sync_channel(64);
    let mut odd = 0;
    thread::scope(|scope| {
        let cores = thread::available_parallelism().map_or(1, |cores| cores.get());
        for _ in 0..cores {
            let (send, next, plan) = (send.clone(), &next, &plan);
            scope.spawn(move || {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    if number >= from + count {
                        break;
                    }
                    let game = panic::catch_unwind(|| played(plan, number));
                    if send.send(game.map_err(|_| number)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        for (done, game) in (1..).zip(games) {
            let game: Kept = match game {
                Ok(game) => game,
                Err(number) => {
                    println!("game {number} broke");
                    odd += 1;
                    continue;
                }
            };
            files.write(&game).expect("there is room for the games");
            odd += usize::from(!game.odd.is_empty());
            for oddity in &game.odd {
                println!("game {}: {oddity}", game.seed);
            }
            if done % (count / 10).max(1) == 0 {
                println!("{done} of {count} games");
            }
        }
    });
    files.finish().expect("there is room for the games");
    println!("{odd} of {count} games were odd");
}

/// Plays the game of this number.
fn played(plan: &Plan, number: u64) -> Kept {
    let kind = match plan.who {
        Who::Simple => 0,
        Who::Thinking(_) => 2,
        Who::Advised(_) => 4,
    } + u64::from(plan.unseen);
    // Games of another kind get numbers of their own as well.
    let seed = FIRST_SEED * (1 + kind) + number;
    let mut dice = Dice(seed);
    let setup = Setup {
        seed,
        points_to_win: 7,
        corp: any_deck(plan, Side::Corp, &mut dice),
        runner: any_deck(plan, Side::Runner, &mut dice),
    };
    let decks = net::decks(&setup);
    let percent = match plan.unseen {
        true => 0,
        false => [0, 5, 15][dice.below(3)],
    };
    let mut straying = |player: Box<dyn Player>| Straying {
        player: match &plan.who {
            Who::Advised(adviser) => Box::new(ByLot {
                adviser: Arc::clone(adviser),
                otherwise: player,
                dice: Dice(dice.roll()),
            }),
            _ => player,
        },
        percent,
        dice: Dice(dice.roll()),
    };
    let effort = Effort {
        games: 1,
        rounds: 1,
        turns: match plan.who {
            // Which is as far as a network does best with.
            Who::Thinking(Some(_)) => Effort::at_the_table().turns,
            _ => Effort::default().turns,
        },
        ..Effort::default()
    };
    let kinds = Runner::kinds();
    let (corp, runner): (Box<dyn Player>, Box<dyn Player>) = match &plan.who {
        Who::Thinking(net) => {
            let players = [Thinker::corp(effort), Thinker::runner(effort)];
            let [corp, runner] = players.map(|thinker| match net {
                Some(net) => thinker.trained(Arc::clone(net)),
                None => thinker,
            });
            (Box::new(corp), Box::new(runner))
        }
        _ => (
            Box::new(Scripted),
            Box::new(kinds[number as usize % kinds.len()].clone()),
        ),
    };
    let (mut corp, mut runner) = (straying(corp), straying(runner));
    let mut watch = Watch::default();
    let mut turn = 0;
    // Players that think ahead stop to look when a turn of the Corp's begins.
    let mut starts = Vec::new();
    let tell = env::var_os("REPLAY").is_some();
    let played = play_and_tell(setup, &mut corp, &mut runner, |game, events| {
        watch.saw(game, events);
        if tell {
            println!("{events:?}\n  {:?}", game.decision());
        }
        if mem::replace(&mut turn, game.turn()) != turn && turn % 2 == 1 && game.outcome().is_none()
        {
            starts.push(Position::new(game));
        }
    });
    let mut moments = Vec::new();
    while moments.len() < MOMENTS && !starts.is_empty() {
        moments.push(starts.swap_remove(dice.below(starts.len())));
    }
    Kept {
        seed,
        corp_won: played.outcome.winner == Side::Corp,
        decks,
        moments,
        odd: watch.oddities().iter().map(ToString::to_string).collect(),
    }
}

/// One of the decks there are. Half the time some of its cards are swapped for
/// others, since any card may turn up in a new one.
fn any_deck(plan: &Plan, side: Side, dice: &mut Dice) -> Deck {
    let decks = plan.decks.of(side);
    let mut deck = decks[dice.below(decks.len())].clone();
    if plan.unseen || dice.chance(50) {
        return deck;
    }
    let percent = dice.below(41);
    for at in 0..deck.cards.len() {
        if !dice.chance(percent) {
            continue;
        }
        let old = cards::find(&deck.cards[at].0).expect("decks have real cards");
        let like: Vec<&CardDef> = cards::all()
            .iter()
            .filter(|new| is_like(old, new))
            .collect();
        // Most cards are of other factions, and there may be no room for them.
        for _ in 0..12 {
            let mut changed = deck.clone();
            changed.cards[at].0 = like[dice.below(like.len())].id.to_owned();
            let ids: BTreeSet<_> = changed.cards.iter().map(|(id, _)| id).collect();
            if ids.len() == changed.cards.len() && changed.problems().is_empty() {
                deck = changed;
                break;
            }
        }
    }
    deck
}

/// Whether a card could take the place of another.
fn is_like(old: &CardDef, new: &CardDef) -> bool {
    let points = |def: &CardDef| match def.card_type {
        CardType::Agenda { points, .. } => Some(points),
        _ => None,
    };
    old.side == new.side
        && mem::discriminant(&old.card_type) == mem::discriminant(&new.card_type)
        && points(old) == points(new)
}

/// The games as plain numbers, which the training script reads in one go.
struct Files {
    /// For each moment, its numbers, its game and how many cards it has.
    numbers: BufWriter<File>,
    moments: BufWriter<File>,
    cards: BufWriter<File>,
    /// For each game, who won and how many cards its decks have.
    games: BufWriter<File>,
    decks: BufWriter<File>,
    written: u32,
}

impl Files {
    fn new(folder: &Path) -> Self {
        let file = |name: &str| {
            let file = File::create(folder.join(name));
            BufWriter::new(file.expect("the files can be made"))
        };
        Self {
            numbers: file("numbers.bin"),
            moments: file("moments.bin"),
            cards: file("cards.bin"),
            games: file("games.bin"),
            decks: file("decks.bin"),
            written: 0,
        }
    }

    fn write(&mut self, game: &Kept) -> std::io::Result<()> {
        for moment in &game.moments {
            for number in &moment.numbers {
                self.numbers.write_all(&number.to_le_bytes())?;
            }
            self.moments.write_all(&self.written.to_le_bytes())?;
            let cards = moment.cards.len() as u32;
            self.moments.write_all(&cards.to_le_bytes())?;
            place(&mut self.cards, &moment.cards)?;
        }
        let won = u32::from(game.corp_won);
        self.games.write_all(&won.to_le_bytes())?;
        let cards = game.decks.len() as u32;
        self.games.write_all(&cards.to_le_bytes())?;
        place(&mut self.decks, &game.decks)?;
        self.written += 1;
        Ok(())
    }

    fn finish(self) -> std::io::Result<()> {
        for mut file in [
            self.numbers,
            self.moments,
            self.cards,
            self.games,
            self.decks,
        ] {
            file.flush()?;
        }
        Ok(())
    }
}

fn place(file: &mut impl Write, cards: &[Placed]) -> std::io::Result<()> {
    for placed in cards {
        file.write_all(&placed.card.to_le_bytes())?;
        file.write_all(&[placed.place, 0])?;
        file.write_all(&placed.count.to_le_bytes())?;
    }
    Ok(())
}

/// Writes down what is printed on every card and the words of what it does, so
/// that cards alike in those are alike to the network.
fn describe_cards(file: &Path) {
    let all = serde_json::json!({ "layout": net::layout(), "cards": net::described() });
    fs::write(file, all.to_string()).expect("the cards can be written");
}
