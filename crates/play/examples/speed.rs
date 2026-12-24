//! Measures how fast games can be played, where the time goes, and how often
//! each Corp wins, to tell how much there would be to learn from.
//!
//! `cargo run --release -p icebreach-play --example speed -- 60`
//!
//! The number is how many games each matchup gets from the simple players.
//!
//! A seed shuffles every deck of one size the same way, so no two games here
//! share one: the luck of a single deal would otherwise count 49 times.

use std::env;
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use icebreach_engine::{Game, Side};
use icebreach_play::scoreboard::{Played, Player, play};
use icebreach_play::{Effort, Matchup, Runner, Scripted, Thinker};

/// Time spent on one kind of work.
#[derive(Clone, Copy, Default)]
struct Spent {
    time: Duration,
    times: u32,
}

impl Spent {
    fn on<T>(&mut self, work: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let result = black_box(work());
        self.time += start.elapsed();
        self.times += 1;
        result
    }
}

/// Where the time goes in simple games.
#[derive(Default)]
struct Costs {
    corp: Spent,
    runner: Spent,
    choose: Spent,
    fork: Spent,
    imagine: Spent,
    view: Spent,
    options: usize,
    lengths: Vec<usize>,
}

fn main() {
    let games = env::args().nth(1);
    let games = games.and_then(|games| games.parse().ok()).unwrap_or(60);
    let matchups = Matchup::ALL.len();

    println!("== Simple players, {games} games a matchup, every core");
    let start = Instant::now();
    let played = share(games * matchups, |game| simple(game, matchups));
    let seconds = start.elapsed().as_secs_f64();
    let mut rates: Vec<(f64, Matchup)> = Matchup::ALL
        .into_iter()
        .enumerate()
        .map(|(at, matchup)| {
            let games = played.iter().skip(at).step_by(matchups);
            let won = games.filter(|game| game.outcome.winner == Side::Corp);
            (
                100.0 * won.count() as f64 / games_of(played.len(), matchups),
                matchup,
            )
        })
        .collect();
    rates.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (rate, matchup) in rates {
        println!("{rate:5.0}% Corp  {matchup}");
    }
    println!(
        "{} games in {seconds:.1} s: {:.0} a second",
        played.len(),
        played.len() as f64 / seconds
    );

    println!("== One core, by kind of work");
    let mut costs = measure(6);
    let count = costs.lengths.len();
    costs.lengths.sort_unstable();
    println!(
        "{:.0} decisions a game, {} in the middle one, {} in the longest; {:.1} options each",
        f64::from(costs.choose.times) / count as f64,
        costs.lengths[count / 2],
        costs.lengths[count - 1],
        costs.options as f64 / f64::from(costs.choose.times)
    );
    for (name, spent) in [
        ("Corp deciding", costs.corp),
        ("Runner deciding", costs.runner),
        ("engine, a choice", costs.choose),
        ("engine, a fork", costs.fork),
        ("engine, imagining", costs.imagine),
        ("engine, a view", costs.view),
    ] {
        let micros = spent.time.as_secs_f64() * 1e6;
        println!(
            "{name:>18}: {:6.1} µs each, {:6.0} µs a game",
            micros / f64::from(spent.times.max(1)),
            micros / count as f64
        );
    }

    println!("== Both sides thinking, every core");
    for (games, rounds) in [(1, 1), (2, 3)] {
        think(Effort {
            games,
            rounds,
            ..Effort::default()
        });
    }
}

fn games_of(played: usize, matchups: usize) -> f64 {
    (played / matchups).max(1) as f64
}

/// Does `count` pieces of work on every core there is, each core taking the
/// next as soon as it is free. The results are in order.
fn share<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get());
    let next = AtomicUsize::new(0);
    let some = || {
        let mine = std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed));
        let mine = mine.take_while(|piece| *piece < count);
        mine.map(|piece| (piece, work(piece))).collect::<Vec<_>>()
    };
    let mut done = thread::scope(|scope| {
        let workers: Vec<_> = (0..cores).map(|_| scope.spawn(some)).collect();
        let done = workers.into_iter().map(|worker| worker.join());
        done.flat_map(|done| done.expect("no game went wrong"))
            .collect::<Vec<_>>()
    });
    done.sort_by_key(|(piece, _)| *piece);
    done.into_iter().map(|(_, result)| result).collect()
}

/// The game of this number, against each kind of Runner in turn.
fn simple(game: usize, matchups: usize) -> Played {
    let runners = Runner::kinds();
    let mut runner = runners[game / matchups % runners.len()].clone();
    let matchup = Matchup::ALL[game % matchups];
    play(matchup, 1 + game as u64, &mut Scripted, &mut runner)
}

/// Plays some games of every matchup and times each part of them.
fn measure(games: usize) -> Costs {
    let mut costs = Costs::default();
    for number in 0..games * Matchup::ALL.len() {
        let mut game = deal(number);
        let mut runner = Runner::default();
        while let Some(decision) = game.decision() {
            costs.options += decision.options.len();
            let side = decision.side;
            let choice = match side {
                Side::Corp => costs.corp.on(|| Scripted.answer(&game)),
                Side::Runner => costs.runner.on(|| runner.answer(&game)),
            };
            let choice = choice.expect("a player answers its own decisions");
            costs.fork.on(|| game.fork());
            costs.imagine.on(|| game.imagine(1));
            costs.view.on(|| game.view(side));
            let events = costs.choose.on(|| game.choose(choice));
            for event in &events.expect("players make legal choices") {
                runner.saw(&event.seen_by(Side::Runner));
            }
        }
        costs.lengths.push(game.choices_made());
    }
    costs
}

/// The game of this number, without the undo that only a person needs.
fn deal(number: usize) -> Game {
    let matchup = Matchup::ALL[number % Matchup::ALL.len()];
    let (game, _) = Game::new(matchup.setup(1 + number as u64)).expect("the decks are legal");
    game.fork()
}

/// Plays with both sides thinking until the time is up, and counts decisions.
/// Whole games would favour the short ones.
fn think(effort: Effort) {
    const LONG: Duration = Duration::from_secs(20);
    let start = Instant::now();
    let decided = share(Matchup::ALL.len() * 100, |number| {
        let mut corp = Thinker::corp(effort);
        let mut runner = Thinker::runner(effort);
        let mut game = deal(number);
        while let Some(decision) = game.decision().filter(|_| start.elapsed() < LONG) {
            let choice = match decision.side {
                Side::Corp => corp.answer(&game),
                Side::Runner => runner.answer(&game),
            };
            let choice = choice.expect("a player answers its own decisions");
            for event in &game.choose(choice).expect("players make legal choices") {
                corp.saw(&event.seen_by(Side::Corp));
                runner.saw(&event.seen_by(Side::Runner));
            }
        }
        (game.outcome().is_some(), game.choices_made())
    });
    let seconds = start.elapsed().as_secs_f64();
    let finished = decided.iter().filter(|(over, _)| *over).count();
    let decisions: usize = decided.iter().map(|(_, decisions)| decisions).sum();
    println!(
        "{} games over {} rounds: {finished} played out, {:.0} decisions a second",
        effort.games,
        effort.rounds,
        decisions as f64 / seconds
    );
}
