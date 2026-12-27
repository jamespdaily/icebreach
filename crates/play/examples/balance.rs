//! Has every Runner deck that comes with the game play every Corp deck, to find
//! those that win too much or too little.
//!
//! `cargo run --release -p icebreach-play --example balance -- games/balance.tsv 3`
//!
//! The number is how often each pair meets. The games are as quick as those of
//! the deck test. Each is written to the file as soon as it is over, and only
//! those that are not in there are played, so it can be stopped at any time.
//! Games with a deck as it was before it was changed, or under other rules, do not
//! count. After a change to how the players think, take a new file.
//! With 0 it just says what the file shows.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs::{self, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use icebreach_engine::{RULES_VERSION, Side};
use icebreach_play::trial::{against, likely, play};
use icebreach_play::{Decklist, all_decks};

/// The decks of one side with the names of their files. The two for learning
/// are left out.
fn decks(side: Side) -> Vec<(&'static str, Arc<Decklist>)> {
    all_decks(side)
        .filter(|(_, list)| !list.is_starter())
        .map(|(name, list)| (name, Arc::new(list.clone())))
        .collect()
}

/// Changes with either of these lists, and with the rules.
fn mark(runner: &Decklist, corp: &Decklist) -> String {
    let mut hasher = DefaultHasher::new();
    (RULES_VERSION, runner.written(), corp.written()).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The lines about games between the decks as they are now.
fn current<'a>(games: &'a str, marks: &HashSet<String>) -> Vec<Vec<&'a str>> {
    games
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|parts| parts.len() == 7 && marks.contains(parts[6]))
        .collect()
}

fn main() {
    let mut args = env::args().skip(1);
    let file = args.next().expect("a file");
    let times: u64 = args.next().map_or(0, |n| n.parse().expect("a number"));
    let (runners, corps) = (decks(Side::Runner), decks(Side::Corp));
    let lists: Vec<_> = corps.iter().map(|(_, list)| list.clone()).collect();
    let all = corps.len() as u64;
    let marks: HashSet<String> = runners
        .iter()
        .flat_map(|(_, runner)| lists.iter().map(|corp| mark(runner, corp)))
        .collect();
    let known = fs::read_to_string(&file).unwrap_or_default();
    let known: HashSet<(&str, u64)> = current(&known, &marks)
        .iter()
        .filter_map(|parts| Some((parts[6], parts[2].parse().ok()?)))
        .collect();
    if let Some(folder) = Path::new(&file).parent() {
        fs::create_dir_all(folder).expect("the folder can be made");
    }
    let out = OpenOptions::new().create(true).append(true).open(&file);
    let out = Mutex::new(out.expect("it can be written"));
    // Every pair once before any plays again, so that it is even at any time.
    for time in 0..times {
        for (runner, list) in &runners {
            let corp = |number| &corps[against(number, lists.len())];
            let mark = |number| mark(list, &corp(number).1);
            let missing: Vec<_> = (time * all..(time + 1) * all)
                .filter(|number| !known.contains(&(&*mark(*number), time)))
                .collect();
            let going = AtomicBool::new(true);
            play(list, Side::Runner, &lists, &missing, &going, |bout| {
                let outcome = &bout.played.outcome;
                let line = format!(
                    "{runner}\t{}\t{time}\t{:?}\t{:?}\t{}\t{}\n",
                    corp(bout.number).0,
                    outcome.winner,
                    outcome.reason,
                    bout.played.turns,
                    mark(bout.number)
                );
                let mut out = out.lock().expect("nobody fell over");
                out.write_all(line.as_bytes()).expect("it can be written");
            });
        }
    }
    let games = fs::read_to_string(&file).expect("it was written");
    say(&current(&games, &marks));
}

/// How often each deck won, from the best.
fn say(games: &[Vec<&str>]) {
    let mut won = BTreeMap::<(&str, &str), (usize, usize)>::new();
    for parts in games {
        let &[runner, corp, _, winner, ..] = &**parts else {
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
