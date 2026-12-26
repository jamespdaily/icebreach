//! Plays games and writes down what the Corp's facedown cards were, for
//! `tools/train_guess.py` to learn to guess them.
//!
//! `cargo run --release -p icebreach-play --example guesses -- thinking 2000 games/guess decks.json`
//!
//! The first word is who plays: `simple` for the scripted players, or
//! `thinking` for ones that think ahead a little. `unseen` plays with the decks
//! kept apart to test with.

use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Write};

use icebreach_engine::{CardDef, Counter, Game, InstalledView, Side, View, cards};
use icebreach_play::advice::Adviser;
use icebreach_play::deck_guess::in_sight;
use icebreach_play::guess::{Facedown, Memory};
use icebreach_play::net::Net;
use icebreach_play::scoreboard::{Player, play_and_tell, share};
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
    // Some games at a time, so that their riddles are not all held at once.
    let some = 200;
    for from in (0..count).step_by(some) {
        let to = count.min(from + some as u64);
        let played = share(from..to, |number| {
            play(&decks, thinking, number, first + number)
        });
        for riddle in played.into_iter().flatten() {
            let size = riddle.could_be.len() as u32;
            for number in [riddle.game, riddle.was, size] {
                let written = answers.write_all(&number.to_le_bytes());
                written.expect("there is room");
            }
            for (copies, numbers) in &riddle.could_be {
                for number in [copies].into_iter().chain(numbers) {
                    let written = riddles.write_all(&number.to_le_bytes());
                    written.expect("there is room");
                }
            }
        }
        println!("{to} of {count} games");
    }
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
            Box::new(
                Thinker::corp(effort)
                    .trained(Net::ours())
                    .advised(Adviser::ours()),
            ),
            Box::new(
                Thinker::runner(effort)
                    .trained(Net::ours())
                    .advised(Adviser::ours()),
            ),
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
fn unseen(game: &Game, view: &View, facedown: &[Facedown]) -> Vec<(&'static CardDef, usize)> {
    let mut seen = in_sight(view);
    seen.extend(facedown.iter().filter_map(|card| card.known));
    let list = game.setup().corp.cards.iter();
    let left = list.filter_map(|(id, copies)| {
        let seen = seen.iter().filter(|def| def.id == id).count();
        Some((cards::find(id)?, copies.saturating_sub(seen)))
    });
    left.filter(|(_, copies)| *copies > 0).collect()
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
    def.can_be_in_server(ice, server.id) && (!advanced || def.is_advanceable())
}
