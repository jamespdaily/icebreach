//! Plays many whole games between computer players and adds up who won, to tell
//! whether a change to one of them made it better.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{fmt, iter, thread};

use icebreach_engine::{Choice, Event, Game, Outcome, Setup, Side, WinReason};

use crate::decks::Matchup;

/// Something that plays one side. It is handed the whole game so that it can
/// try things out on a copy, but may only decide from [`Game::view`].
pub trait Player {
    /// The answer to the game's decision, or nothing if it is the other side's
    /// to make.
    fn answer(&mut self, game: &Game) -> Option<Choice>;

    /// Something happened, as this player is allowed to see it.
    fn saw(&mut self, _event: &Event) {}
}

/// The most choices a game may take. Real ones take a few hundred.
const MOST_CHOICES: usize = 20_000;

/// How one game went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Played {
    /// Who won, and why.
    pub outcome: Outcome,
    /// How many turns it took, counted across both players.
    pub turns: u32,
    /// The Corp's agenda points, then the Runner's.
    pub points: (u32, u32),
}

/// Plays one game to its end.
///
/// # Panics
///
/// If a player leaves its own decision unanswered or the game never ends, which
/// are both mistakes in the player.
pub fn play(matchup: Matchup, seed: u64, corp: &mut dyn Player, runner: &mut dyn Player) -> Played {
    play_and_tell(matchup.setup(seed), corp, runner, |_, _| {})
}

/// As [`play`], telling someone else about the game after every choice: how it
/// is now, and all that just happened.
///
/// # Panics
///
/// As [`play`] does.
pub fn play_and_tell(
    setup: Setup,
    corp: &mut dyn Player,
    runner: &mut dyn Player,
    tell: impl FnMut(&Game, &[Event]),
) -> Played {
    let seed = setup.seed;
    let played = play_for(u32::MAX, setup, corp, runner, tell);
    played.unwrap_or_else(|| panic!("game {seed} never ended"))
}

/// As [`play_and_tell`], or nothing if it is not over after this many turns.
/// Players who are still learning can go on for ever.
///
/// # Panics
///
/// If a player leaves its own decision unanswered.
pub fn play_for(
    turns: u32,
    setup: Setup,
    corp: &mut dyn Player,
    runner: &mut dyn Player,
    mut tell: impl FnMut(&Game, &[Event]),
) -> Option<Played> {
    let (mut game, _) = Game::new(setup).expect("the decks can be played");
    tell(&game, &[]);
    for _ in 0..MOST_CHOICES {
        let Some(decision) = game.decision().filter(|_| game.turn() <= turns) else {
            break;
        };
        let choice = match decision.side {
            Side::Corp => corp.answer(&game),
            Side::Runner => runner.answer(&game),
        };
        let choice = choice.expect("a player answers its own decisions");
        let events = game.choose(choice).expect("players make legal choices");
        for event in &events {
            corp.saw(&event.seen_by(Side::Corp));
            runner.saw(&event.seen_by(Side::Runner));
        }
        tell(&game, &events);
    }
    let view = game.view(Side::Corp);
    Some(Played {
        outcome: game.outcome()?,
        turns: view.turn,
        points: (view.own.points, view.opponent.points),
    })
}

/// Plays a game for each seed from 1 to `games`, on every core there is. The
/// same seeds deal the same decks every time.
pub fn series<C: Player, R: Player>(
    matchup: Matchup,
    games: u64,
    corp: impl Fn() -> C + Sync,
    runner: impl Fn() -> R + Sync,
) -> Series {
    let play = |number| play(matchup, 1 + number, &mut corp(), &mut runner());
    Series {
        games: share(0..games, play),
    }
}

/// Does a piece of work for each of these numbers on every core there is, each
/// core taking the next as soon as it is free. The results are in order.
///
/// # Panics
///
/// If any of the work does.
pub fn share<T: Send>(numbers: Range<u64>, work: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get());
    let next = AtomicU64::new(numbers.start);
    let some = || {
        let mine = iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed));
        let mine = mine.take_while(|number| *number < numbers.end);
        mine.map(|number| (number, work(number)))
            .collect::<Vec<_>>()
    };
    let mut done = thread::scope(|scope| {
        let workers: Vec<_> = (0..cores).map(|_| scope.spawn(some)).collect();
        let done = workers.into_iter().map(|worker| worker.join());
        done.flat_map(|done| done.expect("no game went wrong"))
            .collect::<Vec<_>>()
    });
    done.sort_by_key(|(number, _)| *number);
    done.into_iter().map(|(_, result)| result).collect()
}

/// The games of a series, by seed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    /// How each went.
    pub games: Vec<Played>,
}

/// A share of games in percent, and how far off it may be by luck alone 19
/// times out of 20.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate {
    /// The share itself, or a difference between two.
    pub percent: f64,
    /// How far off it may be, either way.
    pub margin: f64,
}

impl Rate {
    /// The average of these, each worth between -1 and 1.
    pub(crate) fn of(values: &[f64]) -> Self {
        // Fewer than 2 games say nothing about luck.
        let count = values.len().max(2) as f64;
        let mean = values.iter().sum::<f64>() / count;
        let spread: f64 = values.iter().map(|value| (value - mean).powi(2)).sum();
        let error = (spread / (count - 1.0) / count).sqrt();
        Self {
            percent: 100.0 * mean,
            margin: 196.0 * error,
        }
    }

    /// Whether this is more than luck can explain.
    #[must_use]
    pub fn is_clear(self) -> bool {
        self.percent.abs() > self.margin
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1}% ± {:.1}", self.percent, self.margin)
    }
}

impl Series {
    fn corp_wins(&self) -> impl Iterator<Item = f64> {
        let won = |played: &Played| played.outcome.winner == Side::Corp;
        self.games.iter().map(move |g| f64::from(u8::from(won(g))))
    }

    /// How often the Corp won.
    #[must_use]
    pub fn corp_rate(&self) -> Rate {
        Rate::of(&self.corp_wins().collect::<Vec<_>>())
    }

    /// How much more often this Corp won than another that was dealt the same
    /// games. Comparing game by game takes the luck of the deal out of it.
    #[must_use]
    pub fn better_than(&self, other: &Self) -> Rate {
        let pairs = self.corp_wins().zip(other.corp_wins());
        Rate::of(&pairs.map(|(a, b)| a - b).collect::<Vec<_>>())
    }
}

impl fmt::Display for Series {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut ways: BTreeMap<&str, usize> = BTreeMap::new();
        for played in &self.games {
            let way = match (played.outcome.winner, played.outcome.reason) {
                (Side::Corp, WinReason::Flatlined) => "Corp flatlined the Runner",
                (Side::Corp, _) => "Corp scored out",
                (Side::Runner, WinReason::CorpDeckedOut) => "Corp ran out of cards",
                (Side::Runner, _) => "Runner stole enough",
            };
            *ways.entry(way).or_default() += 1;
        }
        let count = self.games.len().max(1) as f64;
        let mean = |amount: fn(&Played) -> u32| {
            self.games.iter().map(amount).map(f64::from).sum::<f64>() / count
        };
        writeln!(
            f,
            "Corp wins {} of {} games",
            self.corp_rate(),
            self.games.len()
        )?;
        for (way, times) in ways {
            writeln!(f, "  {times:>5}  {way}")?;
        }
        write!(
            f,
            "  {:.1} turns; points {:.1} to {:.1}",
            mean(|g| g.turns),
            mean(|g| g.points.0),
            mean(|g| g.points.1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Runner, Scripted};

    /// Never does more than it has to.
    struct Idle;

    impl Player for Idle {
        fn answer(&mut self, game: &Game) -> Option<Choice> {
            let options = &game.decision()?.options;
            let calm = [Choice::Keep, Choice::GainCredit, Choice::Pass];
            let calm = calm.into_iter().find(|choice| options.contains(choice));
            calm.or_else(|| options.first().copied())
        }
    }

    #[test]
    fn the_same_seeds_play_the_same_games() {
        for matchup in Matchup::ALL {
            let play = || series(matchup, 4, || Scripted, Runner::default);
            let first = play();
            assert_eq!(first.games.len(), 4);
            assert_eq!(first, play());
        }
    }

    #[test]
    fn it_tells_a_good_player_from_an_idle_one() {
        let matchup = Matchup::STARTER;
        let practised = series(matchup, 12, || Scripted, Runner::default);
        let idle = series(matchup, 12, || Scripted, || Idle);
        assert!(
            idle.better_than(&practised).is_clear(),
            "{practised}\n{idle}"
        );
        assert!(idle.corp_rate().percent > practised.corp_rate().percent);
    }

    /// Everything a player can see stays put when the rest is dealt again, and
    /// neither player decides any differently.
    #[test]
    fn nobody_looks_at_hidden_cards() {
        for (seed, matchup) in [(1, Matchup::STARTER), (2, Matchup::ANARCH_AGAINST_WEYLAND)] {
            let (mut game, _) = Game::new(matchup.setup(seed)).expect("the decks can be played");
            let mut runner = Runner::default();
            let mut changed = 0;
            while let Some(decision) = game.decision().cloned() {
                let side = decision.side;
                let imagined = game.imagine(u64::from(game.view(side).turn));
                assert_eq!(imagined.decision(), Some(&decision));
                let seen = |game: &Game| format!("{:?}", game.view(side));
                assert_eq!(seen(&imagined), seen(&game));
                let all = |game: &Game| format!("{:?}", game.view(side.opponent()).own.hand);
                changed += usize::from(all(&imagined) != all(&game));
                // A copy, because the Runner remembers how far it has got.
                let mut same = runner.clone();
                let (choice, other) = match side {
                    Side::Corp => (Scripted.answer(&game), Scripted.answer(&imagined)),
                    Side::Runner => (runner.answer(&game), same.answer(&imagined)),
                };
                assert_eq!(choice, other, "{decision:?}");
                let choice = choice.expect("a player answers its own decisions");
                for event in game.choose(choice).expect("players make legal choices") {
                    runner.saw(&event.seen_by(Side::Runner));
                }
            }
            assert!(
                changed > 50,
                "the other hand was dealt again {changed} times"
            );
        }
    }

    #[test]
    fn the_margin_shrinks_with_more_games() {
        let even = |games: usize| {
            let values: Vec<f64> = (0..games)
                .map(|i| f64::from(u8::from(i % 2 == 0)))
                .collect();
            Rate::of(&values)
        };
        let (few, many) = (even(100), even(400));
        assert!((few.percent - 50.0).abs() < 1e-9 && (few.margin - 9.85).abs() < 0.01);
        assert!((few.margin / many.margin - 2.0).abs() < 0.01);
    }
}
