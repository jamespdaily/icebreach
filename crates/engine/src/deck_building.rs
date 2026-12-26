//! The rules for putting a deck together [1.4]. The game itself plays any deck
//! that is big enough, so that starter decks and tests can break these.

use thiserror::Error;

use crate::ability::Constant;
use crate::setup::Deck;
use crate::{CardDef, CardType, Faction, cards};

/// Something a deck is not allowed to do.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DeckProblem {
    /// There is no card with this id.
    #[error("there is no card `{0}`")]
    UnknownCard(String),
    /// The card belongs to the other player.
    #[error("{0} is for the other side")]
    WrongSide(&'static str),
    /// An identity is not part of a deck [1.4.4].
    #[error("{0} is an identity, which cannot be in a deck")]
    Identity(&'static str),
    /// The deck has fewer cards than its identity asks for [1.4.3].
    #[error("it has {size} cards and needs {minimum}")]
    TooSmall {
        /// Cards in the deck.
        size: usize,
        /// Cards required.
        minimum: usize,
    },
    /// There are more copies of a card than allowed [1.4.7].
    #[error("it has {copies} copies of {card}, which allows {limit}")]
    TooManyCopies {
        /// The card's title.
        card: &'static str,
        /// Copies in the deck.
        copies: usize,
        /// Copies allowed.
        limit: usize,
    },
    /// Cards from outside the faction cost more influence than there is [1.4.5].
    #[error("it spends {spent} influence and has {limit}")]
    TooMuchInfluence {
        /// What its cards cost.
        spent: u32,
        /// What its identity has.
        limit: u32,
    },
    /// An agenda belongs to another faction [1.4.4].
    #[error("{0} is another faction's agenda")]
    ForeignAgenda(&'static str),
    /// The Corp needs an amount of agenda points that goes with the size of the
    /// deck [1.4.6a].
    #[error("it has {points} agenda points and needs {least} or {}", least + 1)]
    AgendaPoints {
        /// Points in the deck.
        points: u32,
        /// The fewer of the two totals allowed.
        least: u32,
    },
}

impl CardDef {
    /// What one copy costs in influence in a deck of this faction. Neutral
    /// cards are out of faction in every deck, so theirs counts too [1.4.5].
    #[must_use]
    pub fn influence_in(&self, faction: Faction) -> u32 {
        let neutral = self.faction.is_neutral();
        if self.faction == faction && !neutral {
            0
        } else {
            self.influence.unwrap_or(0)
        }
    }

    /// How many different agendas a deck with this identity may have from each
    /// other faction, if that is not none.
    #[must_use]
    pub fn agendas_from_each(&self) -> Option<usize> {
        self.constants().find_map(|constant| match constant {
            Constant::AgendasFromEachFaction(agendas) => Some(*agendas),
            _ => None,
        })
    }

    /// How many copies of this card a deck with this identity may have, which is
    /// none if it can't be in one.
    #[must_use]
    pub fn copies_with(&self, identity: &Self) -> usize {
        let has = |wanted: fn(&Constant) -> bool| identity.constants().any(wanted);
        let foreign = self.faction != identity.faction && !self.faction.is_neutral();
        let agenda = matches!(self.card_type, CardType::Agenda { .. });
        let from_each = identity.agendas_from_each().is_some();
        match self.card_type {
            CardType::Identity { .. } => 0,
            _ if self.side != identity.side => 0,
            _ if agenda && foreign && !from_each => 0,
            _ if has(|constant| *constant == Constant::Singletons) => 1,
            _ => self.deck_limit,
        }
    }
}

/// The fewer of the two totals of agenda points that a Corp's deck of this size
/// may have [1.4.6a]: 2 for every 5 cards, and 2 more.
#[must_use]
pub fn agenda_points_for(size: usize) -> u32 {
    u32::try_from(size / 5 * 2 + 2).unwrap_or(u32::MAX)
}

impl Deck {
    /// Everything about the deck that breaks the rules for building one.
    #[must_use]
    pub fn problems(&self) -> Vec<DeckProblem> {
        let Some(identity) = cards::find(&self.identity) else {
            return vec![DeckProblem::UnknownCard(self.identity.clone())];
        };
        let mut problems = Vec::new();
        let mut deck: Vec<(&CardDef, usize)> = Vec::new();
        for (id, copies) in &self.cards {
            let Some(card) = cards::find(id) else {
                problems.push(DeckProblem::UnknownCard(id.clone()));
                continue;
            };
            match deck.iter_mut().find(|(other, _)| other.id == card.id) {
                Some((_, more)) => *more += copies,
                None => deck.push((card, *copies)),
            }
        }
        let mut spent = 0;
        let mut points = 0;
        let agendas_from_each = identity.agendas_from_each();
        let mut agendas: Vec<Faction> = Vec::new();
        for (card, copies) in &deck {
            let copies = *copies;
            if card.side != identity.side {
                problems.push(DeckProblem::WrongSide(card.title));
            }
            if matches!(card.card_type, CardType::Identity { .. }) {
                problems.push(DeckProblem::Identity(card.title));
                continue;
            }
            // Those that can't be in it at all are told apart above and below.
            let most = card.copies_with(identity);
            if most > 0 && copies > most {
                problems.push(DeckProblem::TooManyCopies {
                    card: card.title,
                    copies,
                    limit: most,
                });
            }
            let count = u32::try_from(copies).unwrap_or(u32::MAX);
            let foreign = card.faction != identity.faction && !card.faction.is_neutral();
            spent += card.influence_in(identity.faction) * count;
            if let CardType::Agenda { points: each, .. } = card.card_type {
                points += each * count;
                let from_there = agendas.iter().filter(|faction| **faction == card.faction);
                let allowed = agendas_from_each.is_some_and(|most| from_there.count() < most);
                agendas.push(card.faction);
                if foreign && !allowed {
                    problems.push(DeckProblem::ForeignAgenda(card.title));
                }
            }
        }
        let size = deck.iter().map(|(_, copies)| copies).sum();
        if let CardType::Identity { minimum_deck_size } = identity.card_type
            && size < minimum_deck_size
        {
            problems.push(DeckProblem::TooSmall {
                size,
                minimum: minimum_deck_size,
            });
        }
        // The starter identities and neutral ones have no limit.
        if let Some(limit) = identity.influence_limit.filter(|limit| spent > *limit) {
            problems.push(DeckProblem::TooMuchInfluence { spent, limit });
        }
        let least = agenda_points_for(size);
        if identity.side == crate::Side::Corp && !(least..=least + 1).contains(&points) {
            problems.push(DeckProblem::AgendaPoints { points, least });
        }
        problems
    }
}
