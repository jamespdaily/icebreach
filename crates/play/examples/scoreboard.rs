//! Plays the Corp against the practice Runner and prints who won.
//!
//! `cargo run --release -p icebreach-play --example scoreboard -- 1000`

use std::env;
use std::time::Instant;

use icebreach_play::scoreboard::series;
use icebreach_play::{Matchup, Runner, Scripted};

fn main() {
    let games = env::args().nth(1).and_then(|games| games.parse().ok());
    let games = games.unwrap_or(500);
    for matchup in [Matchup::Starter, Matchup::AnarchAgainstWeyland] {
        let start = Instant::now();
        let series = series(matchup, games, || Scripted, Runner::default);
        println!("{matchup:?}: {series}");
        println!("  {:.1} s", start.elapsed().as_secs_f32());
    }
}
