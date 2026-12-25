//! Has weaker and stronger opponents play the usual one, to tell how far apart
//! they are.
//!
//! `cargo run --release -p icebreach-play --example levels -- 60 0:4x4 0.4:4x4 0.75:4x4`
//!
//! The first number is how many deals. Each of the others is an opponent: how far
//! it misjudges, then how many games in the first round, and how many rounds. The
//! first of them is the usual one, which everyone plays from the other side, so
//! that each plays every deal as the Corp and as the Runner. With `rules` it is
//! the player that goes by simple rules. Every deal is told as soon as it is
//! played: + for won and - for lost, as the Corp and then as the Runner. The decks are the game's own.

use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, thread};

use icebreach_engine::{Choice, Event, Game, Setup, Side};
use icebreach_play::net::Net;
use icebreach_play::scoreboard::{Played, Player, Series, play_and_tell};
use icebreach_play::{DeckPool, Effort, Runner, Scripted, Thinker};

/// No other games have these numbers.
const FIRST_SEED: u64 = 1 << 51;

/// Someone to play against.
#[derive(Clone, Copy)]
enum Who {
    Rules,
    Thinks(Effort),
}

impl Who {
    fn read(text: &str) -> Self {
        if text == "rules" {
            return Self::Rules;
        }
        let parts = text.split_once(':').and_then(|(misjudges, thinks)| {
            let (games, rounds) = thinks.split_once('x')?;
            Some(Effort {
                misjudges: misjudges.parse().ok()?,
                games: games.parse().ok()?,
                rounds: rounds.parse().ok()?,
                threads: 1,
                ..Effort::at_the_table()
            })
        });
        Self::Thinks(parts.expect("something like 0.4:4x4"))
    }

    fn sits(self, side: Side) -> Box<dyn Player> {
        match (self, side) {
            (Self::Rules, Side::Corp) => Box::new(Scripted),
            (Self::Rules, Side::Runner) => Box::new(Runner::default()),
            (Self::Thinks(effort), Side::Corp) => {
                Box::new(Thinker::corp(effort).trained(Net::ours()))
            }
            (Self::Thinks(effort), Side::Runner) => {
                Box::new(Thinker::runner(effort).trained(Net::ours()))
            }
        }
    }
}

/// Boxed, so that anyone can sit on either side.
struct Seat(Box<dyn Player>);

impl Player for Seat {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        self.0.answer(game)
    }

    fn saw(&mut self, event: &Event) {
        self.0.saw(event);
    }
}

fn main() {
    let mut args = env::args().skip(1);
    let deals: u64 = args.next().and_then(|n| n.parse().ok()).expect("a number");
    let names: Vec<String> = args.collect();
    let all: Vec<Who> = names.iter().map(|name| Who::read(name)).collect();
    let usual = *all.first().expect("who to play");
    let decks = DeckPool::built_in(true);
    let next = AtomicU64::new(0);
    let some = || {
        let numbers = std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed));
        let plays = |number| {
            let play = |corp: Who, runner: Who| {
                let (mut corp, mut runner) =
                    (Seat(corp.sits(Side::Corp)), Seat(runner.sits(Side::Runner)));
                play_and_tell(deal(&decks, number), &mut corp, &mut runner, |_, _| {})
            };
            // The usual one against itself is the same game from both sides.
            let itself = play(usual, usual);
            let both = |who: &Who| [play(*who, usual), play(usual, *who)];
            let others = all[1..].iter().map(both);
            let games: Vec<_> = [[itself; 2]].into_iter().chain(others).collect();
            let corp_won = |played: &Played| played.outcome.winner == Side::Corp;
            let won = games.iter().map(|[corp, runner]| {
                let won = [corp_won(corp), !corp_won(runner)];
                won.map(|won| if won { '+' } else { '-' })
            });
            let won: Vec<String> = won.map(String::from_iter).collect();
            println!("deal {number}: {}", won.join(" "));
            (number, games)
        };
        let numbers = numbers.take_while(|number| *number < deals);
        numbers.map(plays).collect::<Vec<_>>()
    };
    let mut played: Vec<(u64, Vec<[Played; 2]>)> = thread::scope(|scope| {
        let cores = thread::available_parallelism().map_or(1, |cores| cores.get());
        let workers: Vec<_> = (0..cores).map(|_| scope.spawn(some)).collect();
        let done = workers.into_iter().map(|worker| worker.join());
        done.flat_map(|done| done.expect("every game ends"))
            .collect()
    });
    played.sort_by_key(|(number, _)| *number);
    for (number, name) in names.iter().enumerate() {
        let series = |side: usize| Series {
            games: played.iter().map(|(_, all)| all[number][side]).collect(),
        };
        println!("{name} as the Corp\n{}", series(0));
        println!("{name} as the Runner\n{}", series(1));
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
