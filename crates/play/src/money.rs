//! What became of a player's credits over a game: where they came from, and
//! where they went.

use icebreach_engine::{Card, CardType, Event, Side, SpentOn};

/// Where credits came from or went, and how many.
pub type Share = (String, u32);

/// A player's credits over a whole game. Credits that were spent straight from a
/// card count as coming from it, even though they were never in the pool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Money {
    /// What the player began with.
    pub start: u32,
    /// Where the rest came from, the most first.
    pub from: Vec<Share>,
    /// Where they went, the most first.
    pub to: Vec<Share>,
}

impl Money {
    /// How many credits they got, besides those they began with.
    #[must_use]
    pub fn gained(&self) -> u32 {
        total(&self.from)
    }

    /// How many they spent or lost.
    #[must_use]
    pub fn spent(&self) -> u32 {
        total(&self.to)
    }

    /// How many they have.
    #[must_use]
    pub fn left(&self) -> u32 {
        self.start + self.gained() - self.spent()
    }
}

fn total(shares: &[Share]) -> u32 {
    shares.iter().map(|(_, credits)| credits).sum()
}

fn add(shares: &mut Vec<Share>, name: &str, credits: u32) {
    match shares.iter_mut().find(|(other, _)| other == name) {
        Some((_, more)) => *more += credits,
        None => shares.push((name.to_owned(), credits)),
    }
}

/// The largest of these, and the rest as one, called whatever `rest` makes of
/// how many it stands for.
#[must_use]
pub fn largest(shares: &[Share], most: usize, rest: impl Fn(usize) -> String) -> Vec<Share> {
    if shares.len() <= most {
        return shares.to_vec();
    }
    let (first, others) = shares.split_at(most - 1);
    let mut shares = first.to_vec();
    shares.push((rest(others.len()), total(others)));
    shares
}

/// Keeps count of both players' credits as a game goes on.
pub(crate) struct Ledger {
    runner: Money,
    corp: Money,
    /// Whether the Runner is encountering ice.
    encounter: bool,
}

impl Ledger {
    pub fn new(runner: u32, corp: u32) -> Self {
        let begin = |start| Money {
            start,
            ..Money::default()
        };
        Self {
            runner: begin(runner),
            corp: begin(corp),
            encounter: false,
        }
    }

    pub fn take(&mut self, event: &Event) {
        match event {
            Event::IceEncountered { .. } => self.encounter = true,
            Event::IcePassed { .. } | Event::JackedOut | Event::RunEnded { .. } => {
                self.encounter = false;
            }
            Event::CreditsGained { side, amount, from } => {
                let from = from.map_or("Clicking for credits", |card| card.def.title);
                add(&mut self.of(*side).from, from, *amount);
            }
            Event::CreditsTaken { side, card, amount } => {
                add(&mut self.of(*side).from, card.def.title, *amount);
            }
            Event::CreditsSpent { side, amount, on } => self.spend(*side, *amount, *on),
            Event::HostedCreditsSpent { card, amount, on } => {
                let (side, from) = owner(card);
                add(&mut self.of(side).from, from, *amount);
                self.spend(side, *amount, *on);
            }
            Event::CreditsLost { side, amount } => {
                add(&mut self.of(*side).to, "Lost to cards", *amount);
            }
            _ => {}
        }
    }

    /// The Runner's credits now, and the Corp's.
    pub fn left(&self) -> (u32, u32) {
        (self.runner.left(), self.corp.left())
    }

    /// The Runner's money, and the Corp's.
    pub fn end(mut self) -> (Money, Money) {
        for money in [&mut self.runner, &mut self.corp] {
            for shares in [&mut money.from, &mut money.to] {
                shares.sort_by_key(|(_, credits)| std::cmp::Reverse(*credits));
            }
        }
        (self.runner, self.corp)
    }

    fn spend(&mut self, side: Side, amount: u32, on: SpentOn) {
        let on = match (on, side) {
            (SpentOn::Playing, Side::Runner) => "Playing events",
            (SpentOn::Playing, Side::Corp) => "Playing operations",
            (SpentOn::Installing, _) => "Installing cards",
            (SpentOn::Rezzing, _) => "Rezzing cards",
            (SpentOn::Using, Side::Runner) if self.encounter => "Breaking ice",
            (SpentOn::Using, _) => "Using cards",
            (SpentOn::Trashing, _) => "Trashing cards",
            (SpentOn::Advancing, _) => "Advancing cards",
            (SpentOn::RemovingTags, _) => "Removing tags",
            (SpentOn::Taxes, Side::Runner) => "Taxed by the Corp",
            (SpentOn::Taxes, Side::Corp) => "Taxed by the Runner",
            (SpentOn::Other, _) => "Other costs",
        };
        add(&mut self.of(side).to, on, amount);
    }

    fn of(&mut self, side: Side) -> &mut Money {
        match side {
            Side::Runner => &mut self.runner,
            Side::Corp => &mut self.corp,
        }
    }
}

/// Who spends the credits on a card, and what to call where they come from. The
/// Runner's for bad publicity count as being on the Corp's identity.
fn owner(card: &Card) -> (Side, &'static str) {
    let identity = matches!(card.def.card_type, CardType::Identity { .. });
    if card.def.side == Side::Corp && identity {
        (Side::Runner, "Bad publicity")
    } else {
        (card.def.side, card.def.title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_out_is_still_counted() {
        let shares: Vec<Share> = [("Installing", 9), ("Playing", 5), ("Using", 3), ("Lost", 1)]
            .map(|(name, credits)| (name.to_owned(), credits))
            .to_vec();
        let rest = |others| format!("{others} others");
        assert_eq!(largest(&shares, 4, rest), shares);
        let short = largest(&shares, 3, rest);
        assert_eq!(short[1..], [("Playing".into(), 5), ("2 others".into(), 4)]);
        assert_eq!(total(&short), total(&shares));
    }
}
