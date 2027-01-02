//! Looks for a way to win before the turn is over, whatever the other player does.
//!
//! What cannot be seen is made up, another way in every imagined game. A plan
//! has to work in all of them at once: two games that look the same to the
//! player get the same answer. So it never counts on something it does not know,
//! and cards it is going to draw or access are only what they might be.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Debug, Write};
use std::hash::{Hash, Hasher};

use icebreach_engine::{Card, Choice, Game, Side};

use crate::reading;
use crate::thinker::different;

/// One of the imagined games, by its number, somewhere in the turn.
type Imagined = (usize, Game);

/// Looks for a way to win this turn.
#[derive(Debug)]
pub struct Search {
    side: Side,
    turn: u32,
    /// How many more choices it may try before it gives up.
    left: u32,
    /// Whether the player wins from games it has been in.
    seen: HashMap<u64, bool>,
}

impl Search {
    /// For the player who has to decide in this game, trying this many choices
    /// at most.
    #[must_use]
    pub fn new(side: Side, turn: u32, most: u32) -> Self {
        Self {
            side,
            turn,
            left: most,
            seen: HashMap::new(),
        }
    }

    /// Whether it gave up before it was done.
    const fn gave_up(&self) -> bool {
        self.left == 0
    }

    /// A choice that leads to a win this turn in all of these games, which look
    /// the same to the player who has to decide.
    pub fn choice(&mut self, games: &[Game]) -> Option<Choice> {
        if !games.iter().all(|game| in_reach(game, self.side)) {
            return None;
        }
        // It is quicker to find that one of them cannot be won.
        for game in games {
            self.winning(&[(0, game.clone())])?;
        }
        let games: Vec<Imagined> = games.iter().cloned().enumerate().collect();
        self.winning(&games)
    }

    fn wins(&mut self, games: &[Imagined]) -> bool {
        let key = key(games);
        if let Some(wins) = self.seen.get(&key) {
            return *wins;
        }
        // Whatever comes back to where it was has not won yet.
        self.seen.insert(key, false);
        let wins = self.winning(games).is_some();
        if self.gave_up() && !wins {
            self.seen.remove(&key);
        } else {
            self.seen.insert(key, wins);
        }
        wins
    }

    fn winning(&mut self, games: &[Imagined]) -> Option<Choice> {
        let (_, first) = games.first()?;
        let decision = first.decision()?;
        let mut choices = different(first, decision);
        choices.retain(|choice| *choice != Choice::EndTurn);
        choices.sort_by_key(order);
        choices
            .into_iter()
            .find(|choice| self.works(games, *choice))
    }

    /// Whether the player still wins all of these games after this choice.
    fn works(&mut self, games: &[Imagined], choice: Choice) -> bool {
        let mut next = BTreeMap::new();
        games
            .iter()
            .all(|(number, game)| self.goes_on(*number, game, choice, &mut next))
            && next.into_values().all(|alike| self.wins(&alike))
    }

    /// Makes a choice and every answer the other player has to it, and sorts the
    /// games that come of it by what the player sees. Whether none of them is
    /// lost.
    fn goes_on(
        &mut self,
        number: usize,
        game: &Game,
        choice: Choice,
        next: &mut BTreeMap<u64, Vec<Imagined>>,
    ) -> bool {
        if self.left == 0 {
            return false;
        }
        self.left -= 1;
        let mut game = game.clone();
        if game.choose(choice).is_err() {
            return false;
        }
        if let Some(outcome) = game.outcome() {
            return outcome.winner == self.side;
        }
        if game.turn() != self.turn {
            return false;
        }
        let decision = game.decision().expect("the game is not over");
        if decision.side == self.side {
            let looks = hash(&(game.view(self.side), &decision.options));
            next.entry(looks).or_default().push((number, game));
            return true;
        }
        let answers = different(&game, decision);
        answers
            .into_iter()
            .all(|answer| self.goes_on(number, &game, answer, next))
    }
}

/// Whether there is enough on the table to win with, for one who sees it all.
/// What is still to be drawn is left out, and so is whatever wins in some other
/// way than by agenda points or damage.
fn in_reach(game: &Game, side: Side) -> bool {
    let corp = game.view(Side::Corp);
    let points = |cards: &mut dyn Iterator<Item = &Card>| -> u32 {
        cards.map(|card| card.def.points()).sum()
    };
    let installed: Vec<Card> = corp
        .in_servers()
        .filter_map(|card| card.card.known)
        .collect();
    let about = points(&mut installed.iter()) + points(&mut corp.own.hand.iter());
    match side {
        Side::Corp => {
            let mut weapons = installed.iter().chain(&corp.own.hand);
            corp.own.points + about >= corp.own.points_to_win
                || weapons.any(|card| reading::does_damage(card.def))
        }
        Side::Runner => {
            let thrown_away = points(&mut corp.own.discard.iter());
            corp.opponent.points + about + thrown_away >= corp.opponent.points_to_win
        }
    }
}

/// What is most likely to win comes first.
fn order(choice: &Choice) -> u8 {
    match choice {
        Choice::Score(_) | Choice::Steal => 0,
        Choice::Access(_) => 1,
        Choice::Advance(_) | Choice::Run(_) => 2,
        Choice::Play(_) | Choice::Use { .. } | Choice::UsePaid { .. } => 3,
        Choice::GainCredit | Choice::Draw => 5,
        Choice::JackOut => 6,
        _ => 4,
    }
}

/// Tells games apart that are not the same to either player.
fn key(games: &[Imagined]) -> u64 {
    let mut keys: Vec<u64> = games
        .iter()
        .map(|(number, game)| {
            let views = [Side::Corp, Side::Runner].map(|side| game.view(side));
            hash(&(number, views, game.decision()))
        })
        .collect();
    keys.sort_unstable();
    keys.dedup();
    let mut hasher = DefaultHasher::new();
    keys.hash(&mut hasher);
    hasher.finish()
}

fn hash(what: &impl Debug) -> u64 {
    struct Into(DefaultHasher);
    impl Write for Into {
        fn write_str(&mut self, part: &str) -> fmt::Result {
            self.0.write(part.as_bytes());
            Ok(())
        }
    }
    let mut into = Into(DefaultHasher::new());
    write!(into, "{what:?}").expect("a hash takes anything");
    into.0.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decks::Matchup;
    use crate::scoreboard::Player;
    use crate::{corp, runner::Runner};

    /// Makes a choice, and the usual ones for the other player until it is this
    /// one's turn to decide again or the game moves on.
    fn carry_out(search: &mut Search, mut game: Game) -> Option<Side> {
        let mut runner = Runner::default();
        while game.outcome().is_none() && game.turn() == search.turn {
            let side = game.decision().expect("the game is not over").side;
            let choice = if side == search.side {
                search.choice(std::slice::from_ref(&game))
            } else if side == Side::Corp {
                corp::answer(&game)
            } else {
                runner.answer(&game)
            };
            game.choose(choice.expect("there is a way to go on"))
                .expect("it is an option");
        }
        game.outcome().map(|outcome| outcome.winner)
    }

    /// Plays games and hands over each one as a turn begins.
    fn each_turn(mut check: impl FnMut(Side, &Game)) {
        for seed in 0..12 {
            let setup = Matchup::STARTER.setup(seed);
            let (mut game, _) = Game::new(setup).expect("the decks can be played");
            let (mut runner, mut last) = (Runner::default(), 0);
            while let Some(decision) = game.decision() {
                let side = decision.side;
                if game.turn() > last && game.view(side).active == side {
                    last = game.turn();
                    check(side, &game);
                }
                let choice = match side {
                    Side::Corp => corp::answer(&game),
                    Side::Runner => runner.answer(&game),
                };
                game.choose(choice.expect("it answers its own decisions"))
                    .expect("it is an option");
            }
        }
    }

    #[test]
    fn what_it_finds_wins_this_turn() {
        let mut found = [0, 0];
        each_turn(|side, game| {
            let mut search = Search::new(side, game.turn(), 3_000);
            if search.choice(std::slice::from_ref(game)).is_some() {
                let mut search = Search::new(side, game.turn(), u32::MAX);
                assert_eq!(carry_out(&mut search, game.clone()), Some(side));
                found[usize::from(side == Side::Runner)] += 1;
            }
        });
        assert!(found.iter().all(|found| *found > 0), "{found:?}");
    }

    /// A Runner who could see the cards would win more often than one who
    /// cannot.
    #[test]
    fn it_does_not_count_on_what_it_cannot_see() {
        let (mut seeing, mut certain) = (0, 0);
        each_turn(|side, game| {
            if side == Side::Runner {
                let wins = |games: &[Game]| {
                    let mut search = Search::new(side, game.turn(), 3_000);
                    u32::from(search.choice(games).is_some())
                };
                seeing += wins(std::slice::from_ref(game));
                let imagined: Vec<Game> = (0..8).map(|seed| game.imagine(seed)).collect();
                certain += wins(&imagined);
            }
        });
        assert!(certain < seeing, "{certain} of {seeing}");
    }

    #[test]
    fn it_gives_up_when_it_has_tried_enough() {
        let mut gave_up = 0;
        each_turn(|side, game| {
            let mut search = Search::new(side, game.turn(), 5);
            let found = search.choice(std::slice::from_ref(game));
            gave_up += u32::from(found.is_none() && search.gave_up());
        });
        assert!(gave_up > 0);
    }
}
