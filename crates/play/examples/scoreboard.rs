//! Plays both Corps against each practice Runner and prints who won.
//!
//! `cargo run --release -p icebreach-play --example scoreboard -- 100`
//!
//! Three more numbers set how hard the second Corp thinks: games, rounds and
//! turns, as in [`Effort`].

use std::env;
use std::time::Instant;

use icebreach_play::scoreboard::series;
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
    let names = ["balanced", "bold", "careful"];
    for matchup in [Matchup::Starter, Matchup::AnarchAgainstWeyland] {
        for (name, runner) in names.into_iter().zip(Runner::kinds()) {
            let runner = || runner.clone();
            let scripted = series(matchup, games, || Scripted, runner);
            println!("{matchup:?}, {name} Runner, scripted Corp: {scripted}");
            let start = Instant::now();
            let thinker = series(matchup, games, || Thinker::new(effort), runner);
            println!("{matchup:?}, {name} Runner, thinking Corp: {thinker}");
            println!("  {:.1} s", start.elapsed().as_secs_f32());
            println!("  better by {}", thinker.better_than(&scripted));
        }
    }
}
