//! Has every Runner deck that comes with the game play every Corp deck, to find
//! those that win too much or too little.
//!
//! `cargo run --release -p icebreach-play --example balance -- games/balance.tsv 3`
//!
//! The number is how often each pair meets. The games are as quick as those of
//! the deck test. Each is written to the file as soon as it is over, and only
//! those that are not in there are played, so it can be stopped at any time.
//! With 0 it just says what the file shows.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use icebreach_engine::{Side, cards};
use icebreach_play::Decklist;
use icebreach_play::trial::{against, likely, play};

/// The decks of one side with the names of their files. The two for learning
/// are left out.
fn decks(side: Side) -> Vec<(String, Arc<Decklist>)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("decks");
    let files = fs::read_dir(folder).expect("the decks are there");
    let mut decks: Vec<_> = files
        .filter_map(|file| {
            let file = file.expect("a file").path();
            let list = fs::read_to_string(&file).expect("a deck");
            let list = Decklist::read(&list).expect("a deck");
            let identity = cards::find(&list.deck.identity).expect("an identity");
            let name = file.file_stem()?.to_str()?.to_owned();
            let ours = identity.side == side && !list.is_starter();
            ours.then(|| (name, Arc::new(list)))
        })
        .collect();
    decks.sort_by(|(one, _), (other, _)| one.cmp(other));
    decks
}

fn main() {
    let mut args = env::args().skip(1);
    let file = args.next().expect("a file");
    let times: u64 = args.next().map_or(0, |n| n.parse().expect("a number"));
    let (runners, corps) = (decks(Side::Runner), decks(Side::Corp));
    let lists: Vec<_> = corps.iter().map(|(_, list)| list.clone()).collect();
    let all = corps.len() as u64;
    let known = fs::read_to_string(&file).unwrap_or_default();
    let known: HashSet<(&str, &str, u64)> = known
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let (runner, corp) = (parts.next()?, parts.next()?);
            Some((runner, corp, parts.next()?.parse().ok()?))
        })
        .collect();
    let out = OpenOptions::new().create(true).append(true).open(&file);
    let out = Mutex::new(out.expect("it can be written"));
    // Every pair once before any plays again, so that it is even at any time.
    for time in 0..times {
        for (runner, list) in &runners {
            let corp = |number| &*corps[against(number, lists.len())].0;
            let missing: Vec<_> = (time * all..(time + 1) * all)
                .filter(|number| !known.contains(&(&**runner, corp(*number), time)))
                .collect();
            let going = AtomicBool::new(true);
            play(list, Side::Runner, &lists, &missing, &going, |bout| {
                let outcome = &bout.played.outcome;
                let line = format!(
                    "{runner}\t{}\t{time}\t{:?}\t{:?}\t{}\n",
                    corp(bout.number),
                    outcome.winner,
                    outcome.reason,
                    bout.played.turns
                );
                let mut out = out.lock().expect("nobody fell over");
                out.write_all(line.as_bytes()).expect("it can be written");
            });
        }
    }
    say(&fs::read_to_string(&file).expect("it was written"));
}

/// How often each deck won, from the best.
fn say(games: &str) {
    let mut won = BTreeMap::<(&str, &str), (usize, usize)>::new();
    for line in games.lines() {
        let parts: Vec<_> = line.split('\t').collect();
        let &[runner, corp, _, winner, ..] = &*parts else {
            continue;
        };
        for (side, deck) in [("Runner", runner), ("Corp", corp)] {
            for deck in [deck, "all of them"] {
                let (won, of) = won.entry((side, deck)).or_default();
                *won += usize::from(winner == side);
                *of += 1;
            }
        }
    }
    let mut won: Vec<_> = won.into_iter().collect();
    let share = |(won, of): (usize, usize)| won as f32 / of as f32;
    won.sort_by(|(one, first), (other, second)| {
        let better = share(*second).total_cmp(&share(*first));
        one.0.cmp(other.0).then(better)
    });
    for ((side, deck), (won, of)) in won {
        let (least, most) = likely(won, of);
        println!(
            "{side:6} {deck:22} {:3.0}%  {:3.0} to {:3.0}  {won} of {of}",
            100.0 * share((won, of)),
            100.0 * least,
            100.0 * most
        );
    }
}
