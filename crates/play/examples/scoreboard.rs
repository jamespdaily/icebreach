//! Plays both Corps against every Runner and prints who won.
//!
//! `cargo run --release -p icebreach-play --example scoreboard -- 100`
//!
//! Three more numbers set how hard the players that think do so: games, rounds and
//! turns, as in [`Effort`].

use std::env;
use std::time::Instant;

use icebreach_play::scoreboard::{Player, series};
use icebreach_play::{Effort, Matchup, Runner, Scripted, Thinker};

fn main() {
    let numbers: Vec<u32> = env::args().skip(1).flat_map(|a| a.parse()).collect();
    let games = numbers.first().map_or(100, |games| u64::from(*games));
    let effort = match numbers[..] {
        [_, games, rounds, turns] => Effort {
            games: u64::from(games),
            rounds,
            turns,
            threads: 1,
        },
        _ => Effort::default(),
    };
    let [balanced, bold, careful] = Runner::kinds();
    for matchup in [Matchup::Starter, Matchup::AnarchAgainstWeyland] {
        println!("== {matchup:?}");
        compare("balanced Runner", matchup, games, effort, || {
            balanced.clone()
        });
        compare("bold Runner", matchup, games, effort, || bold.clone());
        compare("careful Runner", matchup, games, effort, || careful.clone());
        compare("thinking Runner", matchup, games, effort, || {
            Thinker::runner(effort)
        });
    }
}

fn compare<R: Player>(
    name: &str,
    matchup: Matchup,
    games: u64,
    effort: Effort,
    runner: impl Fn() -> R + Sync,
) {
    let scripted = series(matchup, games, || Scripted, &runner);
    println!("{name}, scripted Corp: {scripted}");
    let start = Instant::now();
    let thinker = series(matchup, games, || Thinker::corp(effort), &runner);
    println!("{name}, thinking Corp: {thinker}");
    println!("  {:.1} s", start.elapsed().as_secs_f32());
    println!("  better by {}", thinker.better_than(&scripted));
}
