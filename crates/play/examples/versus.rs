//! Has a trained network play against the rules of thumb, both thinking ahead
//! equally hard, with decks it never learned from.
//!
//! `cargo run --release -p icebreach-play --example versus -- games/net.bin 400`
//!
//! The number is how many deals. Each is played three times: once with the rules
//! of thumb on both sides, and once with the network in place of each. Two more
//! numbers say how hard they think, as in `Effort`: how many games in the first
//! round, and how many rounds. A fifth is how many turns ahead the network
//! looks, if not as many as the other.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, fs, thread};

use icebreach_engine::{Deck, Setup, Side};
use icebreach_play::net::Net;
use icebreach_play::scoreboard::{Played, Series, play_and_tell};
use icebreach_play::{Effort, HELD_OUT, Thinker, all_decks};

/// No other games have these numbers.
const FIRST_SEED: u64 = 1 << 50;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let number = |at: usize, usual: u32| {
        let given = args.get(at).map(|n| n.parse().expect("a number"));
        given.unwrap_or(usual)
    };
    let file = fs::read(args.first().expect("a network")).expect("it can be read");
    let net = Arc::new(Net::read(&file).expect("it is a network"));
    let deals = u64::from(number(1, 400));
    let effort = Effort {
        games: number(2, 1).into(),
        rounds: number(3, 1),
        ..Effort::default()
    };
    let trained = Effort {
        turns: number(4, effort.turns),
        ..effort
    };
    let next = AtomicU64::new(0);
    let some = || {
        let numbers = std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed));
        let numbers = numbers.take_while(|number| *number < deals);
        let plays = |number| {
            let corp = Thinker::corp(effort);
            let runner = Thinker::runner(effort);
            let net_corp = Thinker::corp(trained).trained(Arc::clone(&net));
            let net_runner = Thinker::runner(trained).trained(Arc::clone(&net));
            let play = |mut corp: Thinker, mut runner: Thinker| {
                play_and_tell(deal(number), &mut corp, &mut runner, |_, _| {})
            };
            let games = [
                play(corp.clone(), runner.clone()),
                play(net_corp, runner),
                play(corp, net_runner),
            ];
            (number, games)
        };
        numbers.map(plays).collect::<Vec<_>>()
    };
    let mut played: Vec<(u64, [Played; 3])> = thread::scope(|scope| {
        let cores = thread::available_parallelism().map_or(1, |cores| cores.get());
        let workers: Vec<_> = (0..cores).map(|_| scope.spawn(some)).collect();
        let done = workers.into_iter().map(|worker| worker.join());
        done.flat_map(|done| done.expect("every game ends"))
            .collect()
    });
    played.sort_by_key(|(number, _)| *number);
    let [neither, corp, runner] = [0, 1, 2].map(|at| Series {
        games: played.iter().map(|(_, games)| games[at]).collect(),
    });
    println!("Rules of thumb on both sides\n{neither}");
    println!("The network as the Corp\n{corp}");
    println!("The network as the Runner\n{runner}");
    let gain = corp.better_than(&neither);
    println!("As the Corp it wins {gain} more games");
    let gain = neither.better_than(&runner);
    println!("As the Runner it wins {gain} more games");
}

/// Every pair of decks comes up before any does again.
fn deal(number: u64) -> Setup {
    let decks = |side| -> Vec<&Deck> {
        all_decks(side)
            .filter(|(file, _)| HELD_OUT.contains(file))
            .map(|(_, list)| &list.deck)
            .collect()
    };
    let (corps, runners) = (decks(Side::Corp), decks(Side::Runner));
    let pair = number as usize % (corps.len() * runners.len());
    Setup {
        seed: FIRST_SEED + number,
        points_to_win: 7,
        corp: corps[pair % corps.len()].clone(),
        runner: runners[pair / corps.len()].clone(),
    }
}
