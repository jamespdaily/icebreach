//! Plays many simple games and lists whatever was odd about them, to look into
//! before learning anything from such games.
//!
//! `cargo run --release -p icebreach-play --example watch -- 60`
//!
//! The number is how many games each matchup gets. Every game has a seed of
//! its own, which is its number here.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use icebreach_engine::{Side, cards};
use icebreach_play::scoreboard::play_and_tell;
use icebreach_play::watch::{Influence, Watch};
use icebreach_play::{Matchup, Runner, Scripted};

/// How many standard errors a card has to be off by to be listed. There are
/// thousands to look at, so a few reach 3 by luck.
const CLEARLY: f64 = 4.0;
/// How much more often its player has to win with a card for it to be listed.
/// Good icebreakers and ways to score fast come to 0.4.
const MUCH: f64 = 0.45;

/// What is kept of a game.
struct Seen {
    number: usize,
    corp_won: bool,
    used: BTreeSet<&'static str>,
    odd: Vec<String>,
}

fn main() {
    let games = env::args().nth(1).and_then(|games| games.parse().ok());
    let count = games.unwrap_or(60) * Matchup::ALL.len();
    let next = AtomicUsize::new(0);
    let some = || {
        let numbers = std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed));
        let numbers = numbers.take_while(|number| *number < count);
        numbers.map(watched).collect::<Vec<_>>()
    };
    let mut seen: Vec<Seen> = thread::scope(|scope| {
        let cores = thread::available_parallelism().map_or(1, |cores| cores.get());
        let workers: Vec<_> = (0..cores).map(|_| scope.spawn(some)).collect();
        let done = workers.into_iter().map(|worker| worker.join());
        done.flat_map(|done| done.expect("every game ends"))
            .collect()
    });
    seen.sort_by_key(|game| game.number);

    let odd = seen.iter().filter(|game| !game.odd.is_empty());
    println!("== {} of {count} games were odd", odd.clone().count());
    for game in odd.take(40) {
        println!("{}, game {}:", matchup(game.number), game.number + 1);
        for odd in game.odd.iter().take(3) {
            println!("  {odd}");
        }
    }

    println!("== Cards that seem to decide games");
    for (at, matchup) in Matchup::ALL.into_iter().enumerate() {
        let games = || seen.iter().skip(at).step_by(Matchup::ALL.len());
        let used: BTreeSet<_> = games().flat_map(|game| game.used.iter().copied()).collect();
        let mut influences = BTreeMap::new();
        for game in games() {
            for card in &used {
                let influence: &mut Influence = influences.entry(*card).or_default();
                let part = match game.used.contains(card) {
                    true => &mut influence.with,
                    false => &mut influence.without,
                };
                part.0 += u32::from(game.corp_won == (side_of(card) == Side::Corp));
                part.1 += 1;
            }
        }
        for (card, influence) in influences {
            if let Some((swing, errors)) = influence.swing()
                && errors.abs() > CLEARLY
                && swing.abs() > MUCH
            {
                println!(
                    "{:+4.0} points with {card} (in {} of {}), {matchup}",
                    100.0 * swing,
                    influence.with.1,
                    influence.with.1 + influence.without.1
                );
            }
        }
    }
}

fn matchup(number: usize) -> Matchup {
    Matchup::ALL[number % Matchup::ALL.len()]
}

fn side_of(card: &str) -> Side {
    let def = cards::all().iter().find(|def| def.id == card);
    def.expect("it was in a game").side
}

/// Plays the game of this number, against each kind of Runner in turn.
fn watched(number: usize) -> Seen {
    let runners = Runner::kinds();
    let mut runner = runners[number / Matchup::ALL.len() % runners.len()].clone();
    let mut watch = Watch::default();
    let played = play_and_tell(
        matchup(number),
        1 + number as u64,
        &mut Scripted,
        &mut runner,
        |game, events| watch.saw(game, events),
    );
    Seen {
        number,
        corp_won: played.outcome.winner == Side::Corp,
        used: watch.used().collect(),
        odd: watch.oddities().iter().map(ToString::to_string).collect(),
    }
}
