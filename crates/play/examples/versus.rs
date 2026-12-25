//! Has a trained network play against the rules of thumb, both thinking ahead
//! equally hard, with decks it never learned from.
//!
//! `cargo run --release -p icebreach-play --example versus -- games/net.bin 400`
//!
//! The number is how many deals. Each is played three times: once with the rules
//! of thumb on both sides, and once with the network in place of each. Two more
//! numbers say how hard they think, as in `Effort`: how many games in the first
//! round, and how many rounds. A fifth is how many turns ahead the network
//! looks, if not as many as the other, and a sixth which deal to start from.
//! Every deal is told as soon as it is played, so a long match that was stopped
//! can go on from there. The word `corp` leaves out the network as the Runner. With `none` for a network the rules of
//! thumb take its place, which shows what looking less far does by itself. A
//! `.json` file from `tools/pick_decks.py`, anywhere among these, has the decks
//! to use instead of the game's own. A second `.bin` file takes the place of the
//! rules of thumb everywhere, which shows whether a new network beats an old one.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, fs, thread};

use icebreach_engine::{Setup, Side};
use icebreach_play::net::Net;
use icebreach_play::scoreboard::{Played, Series, play_and_tell};
use icebreach_play::{DeckPool, Effort, Thinker};

/// No other games have these numbers.
const FIRST_SEED: u64 = 1 << 50;

fn main() {
    let is_decks = |arg: &String| arg.ends_with(".json");
    let (decks, args): (Vec<String>, Vec<String>) = env::args().skip(1).partition(is_decks);
    let (only_corp, args): (Vec<String>, Vec<String>) =
        args.into_iter().partition(|arg| arg == "corp");
    let only_corp = !only_corp.is_empty();
    let (nets, args): (Vec<String>, Vec<String>) = args
        .into_iter()
        .partition(|arg| arg.ends_with(".bin") || arg == "none");
    let read = |file: &String| {
        (file != "none").then(|| {
            let file = fs::read(file).expect("it can be read");
            Arc::new(Net::read(&file).expect("it is a network"))
        })
    };
    let net = read(nets.first().expect("a network"));
    let old = nets.get(1).and_then(read);
    let decks = match decks.first() {
        Some(file) => {
            let file = fs::read_to_string(file).expect("the decks can be read");
            DeckPool::read(&file, true).expect("they are decks")
        }
        None => DeckPool::built_in(true),
    };
    let number = |at: usize, usual: u32| {
        let given = args.get(at).map(|n| n.parse().expect("a number"));
        given.unwrap_or(usual)
    };
    let deals = u64::from(number(0, 400));
    let effort = Effort {
        games: number(1, 1).into(),
        rounds: number(2, 1),
        ..Effort::default()
    };
    let usual = effort.turns;
    let effort_of_net = Effort {
        turns: number(3, usual),
        ..effort
    };
    let first = number(4, 0).into();
    let next = AtomicU64::new(first);
    let some = || {
        let numbers = std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed));
        let numbers = numbers.take_while(|number| *number < first + deals);
        let plays = |number| {
            let trained = |thinker: Thinker, net: &Option<Arc<Net>>| match net {
                Some(net) => thinker.trained(Arc::clone(net)),
                None => thinker,
            };
            let effort_of_old = if old.is_some() { effort_of_net } else { effort };
            let corp = trained(Thinker::corp(effort_of_old), &old);
            let runner = trained(Thinker::runner(effort_of_old), &old);
            let net_corp = trained(Thinker::corp(effort_of_net), &net);
            let net_runner = trained(Thinker::runner(effort_of_net), &net);
            let play = |mut corp: Thinker, mut runner: Thinker| {
                play_and_tell(deal(&decks, number), &mut corp, &mut runner, |_, _| {})
            };
            let neither = play(corp.clone(), runner.clone());
            let games = [
                neither,
                play(net_corp, runner),
                // Played as if by the other, so it gains nothing.
                if only_corp {
                    neither
                } else {
                    play(corp, net_runner)
                },
            ];
            let won = games.map(|game| match game.outcome.winner {
                Side::Corp => "Corp",
                Side::Runner => "Runner",
            });
            println!("deal {number}: {}", won.join(" "));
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
    let other = if old.is_some() {
        "The old network"
    } else {
        "Rules of thumb"
    };
    println!("{other} on both sides\n{neither}");
    println!("The network as the Corp\n{corp}");
    let gain = corp.better_than(&neither);
    println!("As the Corp it wins {gain} more games");
    if !only_corp {
        println!("The network as the Runner\n{runner}");
        let gain = neither.better_than(&runner);
        println!("As the Runner it wins {gain} more games");
    }
}

/// Every deck comes up as often as any other, against another each time.
fn deal(decks: &DeckPool, number: u64) -> Setup {
    let (corps, runners) = (decks.of(Side::Corp), decks.of(Side::Runner));
    let number_of_runner = number as usize + number as usize / corps.len();
    Setup {
        seed: FIRST_SEED + number,
        points_to_win: 7,
        corp: corps[number as usize % corps.len()].clone(),
        runner: runners[number_of_runner % runners.len()].clone(),
    }
}
