//! Looks for games that went oddly, which is how a mistake in the rules or in a
//! card shows once players get to exploit it.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

use icebreach_engine::{Card, CardDef, CardType, Event, Game, ObjectId, Side};

/// More credits than anyone has honestly been seen to gain in one turn. How many
/// they have says less, since a player left alone saves up hundreds.
const A_FORTUNE: i64 = 80;
/// So many choices in one turn look like a loop.
const LONG_TURN: usize = 600;
/// So many uses of one card in one turn do too.
const MANY_USES: usize = 60;

/// Something in a game that should be looked into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Oddity {
    /// What a player has is not what they had and everything that happened to
    /// it since.
    Unaccounted {
        /// Whose it is.
        side: Side,
        /// What it is of.
        what: &'static str,
        /// What it should be by the events.
        expected: i64,
        /// What it is.
        found: i64,
        /// The turn it was first wrong.
        turn: u32,
    },
    /// A player gained very many credits in one turn.
    Fortune {
        /// Who.
        side: Side,
        /// The first such turn.
        turn: u32,
    },
    /// A turn took very many choices.
    LongTurn {
        /// Which one.
        turn: u32,
    },
    /// A card was used again and again in a turn.
    Overused {
        /// Which card.
        card: &'static str,
        /// The first such turn.
        turn: u32,
    },
}

impl fmt::Display for Oddity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unaccounted {
                side,
                what,
                expected,
                found,
                turn,
            } => write!(
                f,
                "turn {turn}: the {side:?} has {found} {what}, not {expected}"
            ),
            Self::Fortune { side, turn } => {
                write!(
                    f,
                    "turn {turn}: the {side:?} gained over {A_FORTUNE} credits"
                )
            }
            Self::LongTurn { turn } => write!(f, "turn {turn}: over {LONG_TURN} choices"),
            Self::Overused { card, turn } => {
                write!(f, "turn {turn}: {card} was used over {MANY_USES} times")
            }
        }
    }
}

/// What the events say a player should have.
#[derive(Clone, Copy, Debug, Default)]
struct Books {
    credits: i64,
    clicks: i64,
}

/// Follows one game from its start.
#[derive(Clone, Debug, Default)]
pub struct Watch {
    books: Option<[Books; 2]>,
    turn: u32,
    choices: usize,
    uses: HashMap<ObjectId, usize>,
    gained: [i64; 2],
    rich: [bool; 2],
    used: BTreeSet<&'static str>,
    oddities: Vec<Oddity>,
}

impl Watch {
    /// Takes in a choice: how the game is after it, and what came of it. The
    /// first call has the game as it began.
    pub fn saw(&mut self, game: &Game, events: &[Event]) {
        let view = game.view(Side::Corp);
        if view.turn != self.turn {
            self.turn = view.turn;
            self.choices = 0;
            self.uses.clear();
            self.gained = [0; 2];
        }
        self.choices += 1;
        if self.choices == LONG_TURN {
            self.oddities.push(Oddity::LongTurn { turn: self.turn });
        }
        for event in events {
            self.follow(event);
        }
        let sides = [
            (Side::Corp, view.own.credits, view.own.clicks),
            (Side::Runner, view.opponent.credits, view.opponent.clicks),
        ];
        let found = sides.map(|(_, credits, clicks)| Books {
            credits: credits.into(),
            clicks: clicks.into(),
        });
        let expected = self.books.unwrap_or(found);
        for ((side, ..), (expected, found)) in
            sides.into_iter().zip(expected.into_iter().zip(found))
        {
            let amounts = [
                ("credits", expected.credits, found.credits),
                ("clicks", expected.clicks, found.clicks),
            ];
            for (what, expected, found) in amounts {
                if expected != found {
                    self.oddities.push(Oddity::Unaccounted {
                        side,
                        what,
                        expected,
                        found,
                        turn: self.turn,
                    });
                }
            }
        }
        // Reported once, and then taken as it is.
        self.books = Some(found);
    }

    /// Everything odd so far.
    pub fn oddities(&self) -> &[Oddity] {
        &self.oddities
    }

    /// The cards that did something in this game, apart from agendas, which are
    /// what winning is made of.
    pub fn used(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.used.iter().copied()
    }

    fn follow(&mut self, event: &Event) {
        let mut change = |side: Side, credits: i64, clicks: i64| {
            if let Some(books) = &mut self.books {
                let books = &mut books[usize::from(side == Side::Runner)];
                books.credits += credits;
                books.clicks += clicks;
            }
        };
        match *event {
            Event::CreditsGained { side, amount, .. }
            | Event::CreditsTaken { side, amount, .. } => {
                change(side, amount.into(), 0);
                self.gain(side, amount.into());
            }
            Event::CreditsSpent { side, amount, .. } | Event::CreditsLost { side, amount } => {
                change(side, -i64::from(amount), 0);
            }
            Event::ClicksGained { side, amount } => change(side, 0, amount.into()),
            Event::ClicksSpent { side, amount } | Event::ClicksLost { side, amount } => {
                change(side, 0, -i64::from(amount));
            }
            Event::Played { card, .. } | Event::Rezzed { card } => self.note(card.def),
            Event::AbilityUsed { card, .. } => self.used_ability(card),
            _ => {}
        }
    }

    fn gain(&mut self, side: Side, credits: i64) {
        let at = usize::from(side == Side::Runner);
        self.gained[at] += credits;
        if self.gained[at] > A_FORTUNE && !self.rich[at] {
            self.rich[at] = true;
            let turn = self.turn;
            self.oddities.push(Oddity::Fortune { side, turn });
        }
    }

    fn used_ability(&mut self, card: Card) {
        self.note(card.def);
        let uses = self.uses.entry(card.id).or_default();
        *uses += 1;
        if *uses == MANY_USES {
            self.oddities.push(Oddity::Overused {
                card: card.def.id,
                turn: self.turn,
            });
        }
    }

    fn note(&mut self, card: &'static CardDef) {
        let counts = !matches!(
            card.card_type,
            CardType::Agenda { .. } | CardType::Identity { .. }
        );
        if counts {
            self.used.insert(card.id);
        }
    }
}

/// How games between the same two decks went with and without a card doing
/// something in them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Influence {
    /// Games its player won, and all games, in which it did something.
    pub with: (u32, u32),
    /// The same for the games in which it did not.
    pub without: (u32, u32),
}

impl Influence {
    /// How much more often its player won with it, from -1 to 1, and how many
    /// standard errors that is from no difference. Nothing if it was in every
    /// game or in none.
    pub fn swing(self) -> Option<(f64, f64)> {
        let rate = |(won, all): (u32, u32)| (all > 0).then(|| f64::from(won) / f64::from(all));
        let difference = rate(self.with)? - rate(self.without)?;
        let all = f64::from(self.with.1 + self.without.1);
        let overall = f64::from(self.with.0 + self.without.0) / all;
        let spread = 1.0 / f64::from(self.with.1) + 1.0 / f64::from(self.without.1);
        let error = (overall * (1.0 - overall) * spread).sqrt();
        Some((
            difference,
            if error > 0.0 { difference / error } else { 0.0 },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoreboard::play_and_tell;
    use crate::{Matchup, Runner, Scripted};

    #[test]
    fn ordinary_games_have_nothing_odd_in_them() {
        for (seed, matchup) in (1..).zip(Matchup::ALL) {
            let mut watch = Watch::default();
            let see = |game: &Game, events: &[Event]| watch.saw(game, events);
            play_and_tell(
                matchup.setup(seed),
                &mut Scripted,
                &mut Runner::default(),
                see,
            );
            let odd: Vec<String> = watch.oddities().iter().map(Oddity::to_string).collect();
            assert!(odd.is_empty(), "{matchup}, game {seed}: {odd:#?}");
            assert!(watch.used().next().is_some());
        }
    }

    #[test]
    fn credits_from_nowhere_are_noticed() {
        let (mut game, _) = Game::new(Matchup::ALL[0].setup(1)).expect("the decks can be played");
        let mut watch = Watch::default();
        watch.saw(&game, &[]);
        while watch.oddities().is_empty() {
            let choice = game.decision().expect("the game goes on").options[0];
            let events = game.choose(choice).expect("it was offered");
            let gained = |event: &Event| matches!(event, Event::CreditsGained { .. });
            let kept: Vec<Event> = events.iter().filter(|e| !gained(e)).cloned().collect();
            watch.saw(&game, &kept);
        }
        let odd = &watch.oddities()[0];
        assert!(matches!(
            odd,
            Oddity::Unaccounted {
                what: "credits",
                ..
            }
        ));
    }

    #[test]
    fn a_card_that_always_wins_stands_out() {
        let influence = Influence {
            with: (40, 40),
            without: (10, 40),
        };
        let (difference, errors) = influence.swing().expect("there are games of both kinds");
        assert!((difference - 0.75).abs() < 1e-9 && errors > 6.0);
        assert_eq!(Influence::default().swing(), None);
    }
}
