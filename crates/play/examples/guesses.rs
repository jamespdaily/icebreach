//! Plays games and writes down what the Corp's facedown cards were, for
//! `tools/train_guess.py` to learn to guess them.
//!
//! `cargo run --release -p icebreach-play --example guesses -- thinking 2000 games/guess decks.json`
//!
//! The first word is who plays: `simple` for the scripted players, or
//! `thinking` for ones that think ahead a little. `unseen` plays with the decks
//! kept apart to test with.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::{env, thread};

use icebreach_engine::{CardDef, Counter, Game, InstalledView, Side, View, cards};
use icebreach_play::guess::{Facedown, Memory};
use icebreach_play::net::Net;
use icebreach_play::scoreboard::{Player, play_and_tell};
use icebreach_play::{DeckPool, Effort, Runner, Scripted, Thinker};

/// No other games have these numbers.
const FIRST_SEED: u64 = 1 << 52;

/// A facedown card: each card it could be, with how many are unseen, what there
/// is to go by, and which it was.
struct Riddle {
    game: u32,
    was: u32,
    could_be: Vec<(f32, Vec<f32>)>,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [kind, count, to, decks, rest @ ..] = &args[..] else {
        panic!("say who plays, how many games, where to write them, and with what decks");
    };
    let count: u64 = count.parse().expect("a number of games");
    let thinking = kind == "thinking";
    let unseen = rest.iter().any(|arg| arg == "unseen");
    let decks = fs::read_to_string(decks).expect("the decks can be read");
    let decks = DeckPool::read(&decks, unseen).expect("they are decks");
    let first = FIRST_SEED + (u64::from(thinking) * 2 + u64::from(unseen)) * (1 << 40);
    fs::create_dir_all(to).expect("the folder can be made");
    let file = |name: &str| {
        let file = File::create(format!("{to}/{name}")).expect("the files can be made");
        BufWriter::new(file)
    };
    let (mut riddles, mut answers) = (file("riddles.bin"), file("answers.bin"));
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
                    let riddles = play(decks, thinking, number, first + number);
                    send.send(riddles).expect("they are being written down");
                }
            });
        }
        drop(send);
        for (done, game) in (1..).zip(played) {
            for riddle in game {
                let size = riddle.could_be.len() as u32;
                for number in [riddle.game, riddle.was, size] {
                    answers
                        .write_all(&number.to_le_bytes())
                        .expect("there is room");
                }
                for (copies, numbers) in &riddle.could_be {
                    for number in [copies].into_iter().chain(numbers) {
                        riddles
                            .write_all(&number.to_le_bytes())
                            .expect("there is room");
                    }
                }
            }
            if done % (count / 10).max(1) == 0 {
                println!("{done} of {count} games");
            }
        }
    });
    riddles.flush().expect("there is room");
    answers.flush().expect("there is room");
}

fn play(decks: &DeckPool, thinking: bool, number: u64, seed: u64) -> Vec<Riddle> {
    let effort = Effort {
        games: 1,
        rounds: 1,
        turns: Effort::at_the_table().turns,
        ..Effort::default()
    };
    let kinds = Runner::kinds();
    let (mut corp, mut runner): (Box<dyn Player>, Box<dyn Player>) = if thinking {
        (
            Box::new(Thinker::corp(effort).trained(Arc::clone(&Net::ours()))),
            Box::new(Thinker::runner(effort).trained(Net::ours())),
        )
    } else {
        let kind = number as usize % kinds.len();
        (Box::new(Scripted), Box::new(kinds[kind].clone()))
    };
    let mut memory = Memory::default();
    let mut riddles = Vec::new();
    let mut turn = 0;
    play_and_tell(
        decks.deal(number, seed),
        &mut *corp,
        &mut *runner,
        |game, events| {
            for event in events {
                memory.saw(&event.seen_by(Side::Runner));
            }
            if game
                .decision()
                .is_none_or(|decision| decision.side != Side::Runner)
            {
                return;
            }
            let view = game.view(Side::Runner);
            memory.looked(&view);
            // Every other of the Runner's turns, because little changes in one.
            if view.active == Side::Runner && view.turn >= turn {
                turn = view.turn + 4;
                let facedown = memory.facedown(&view);
                let unknown = facedown.iter().filter(|card| card.known.is_none());
                riddles.extend(
                    unknown.filter_map(|card| riddle(game, &view, &facedown, card, number)),
                );
            }
        },
    );
    riddles
}

fn riddle(
    game: &Game,
    view: &View,
    facedown: &[Facedown],
    card: &Facedown,
    number: u64,
) -> Option<Riddle> {
    let corp = game.view(Side::Corp);
    let installed = |view: &View| view.in_servers().find(|c| c.card.id == card.id).copied();
    let was = installed(&corp)?.card.known?.def;
    let could_be: Vec<_> = unseen(game, view, facedown)
        .into_iter()
        .filter(|(def, _)| fits(view, &installed(view).expect("both see it"), def))
        .collect();
    let was = could_be.iter().position(|(def, _)| def.id == was.id)?;
    (could_be.len() > 1).then(|| Riddle {
        game: number as u32,
        was: was as u32,
        could_be: could_be
            .iter()
            .map(|(def, copies)| (*copies as f32, card.as_card(def)))
            .collect(),
    })
}

/// The Corp's cards that the Runner has not seen where they are now.
fn unseen(game: &Game, view: &View, facedown: &[Facedown]) -> Vec<(&'static CardDef, u32)> {
    let mut left: HashMap<&str, u32> = HashMap::new();
    for (id, copies) in &game.setup().corp.cards {
        left.insert(id, *copies as u32);
    }
    let faceup = view
        .in_servers()
        .filter_map(|c| c.card.known.map(|card| card.def));
    let gone = [
        &view.opponent.discard,
        &view.opponent.removed,
        &view.opponent.score_area,
    ];
    let gone = gone
        .into_iter()
        .chain([&view.own.score_area])
        .flatten()
        .map(|card| card.def);
    for def in faceup
        .chain(gone)
        .chain(facedown.iter().filter_map(|card| card.known))
    {
        if let Some(copies) = left.get_mut(def.id) {
            *copies = copies.saturating_sub(1);
        }
    }
    let all = cards::all()
        .iter()
        .filter_map(|def| Some((def, *left.get(def.id)?)));
    all.filter(|(_, copies)| *copies > 0).collect()
}

/// Whether the rules let this card be there.
fn fits(view: &View, installed: &InstalledView, def: &CardDef) -> bool {
    let server = view
        .servers
        .iter()
        .find(|server| server.holds(installed.card.id));
    let server = server.expect("it is installed");
    let ice = server
        .ice
        .iter()
        .any(|ice| ice.card.id == installed.card.id);
    let advanced = installed.counters[Counter::Advancement] > 0;
    def.is_ice() == ice
        && !def.is_playable()
        && (ice || server.id.is_remote() || !def.fills_a_remote())
        && (!advanced || def.is_advanceable())
}
