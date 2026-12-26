use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{CardDef, CardType, Side, cards};

/// Everything needed to start a game. The same setup always starts the same game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    /// Seeds every shuffle and random choice.
    pub seed: u64,
    /// Agenda points needed to win: 7 [1.17.2], or 6 with the starter decks.
    pub points_to_win: u32,
    /// The Corp's deck.
    pub corp: Deck,
    /// The Runner's deck.
    pub runner: Deck,
}

/// An identity and the cards played with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deck {
    /// The identity's card id.
    pub identity: String,
    /// Card ids and how many copies of each.
    pub cards: Vec<(String, usize)>,
    /// Those of its cards that are on top once it has been shuffled at the start,
    /// the topmost first. Only games that are not left to chance have any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_top: Vec<String>,
}

impl Deck {
    /// An empty deck for this identity.
    pub fn new(identity: impl Into<String>) -> Self {
        Self {
            identity: identity.into(),
            cards: Vec::new(),
            on_top: Vec::new(),
        }
    }

    /// Adds copies of a card.
    #[must_use]
    pub fn with(mut self, card: impl Into<String>, copies: usize) -> Self {
        self.cards.push((card.into(), copies));
        self
    }

    /// Has these of its cards on top at the start, the topmost first.
    #[must_use]
    pub fn topped(mut self, cards: &[&str]) -> Self {
        self.on_top = cards.iter().map(|&card| card.to_owned()).collect();
        self
    }

    /// Looks up every card and checks side and deck size. Copy and influence
    /// limits belong to deck building and are not checked here.
    pub(crate) fn resolve(&self, side: Side) -> Result<ResolvedDeck, SetupError> {
        let identity = find(&self.identity, side)?;
        let CardType::Identity { minimum_deck_size } = identity.card_type else {
            return Err(SetupError::NotAnIdentity(self.identity.clone()));
        };
        if identity.back {
            return Err(SetupError::BackOfIdentity(self.identity.clone()));
        }
        let mut deck = Vec::new();
        for (id, copies) in &self.cards {
            let card = find(id, side)?;
            if matches!(card.card_type, CardType::Identity { .. }) {
                return Err(SetupError::IdentityInDeck(id.clone()));
            }
            deck.extend(std::iter::repeat_n(card, *copies));
        }
        if deck.len() < minimum_deck_size {
            return Err(SetupError::DeckTooSmall {
                side,
                size: deck.len(),
                minimum: minimum_deck_size,
            });
        }
        let mut left = deck.clone();
        let mut on_top = Vec::new();
        for id in &self.on_top {
            let at = left.iter().position(|card| card.id == id);
            let at = at.ok_or_else(|| SetupError::NotInDeck(id.clone()))?;
            on_top.push(left.swap_remove(at));
        }
        Ok(ResolvedDeck {
            identity,
            cards: deck,
            on_top,
        })
    }
}

pub(crate) struct ResolvedDeck {
    pub identity: &'static CardDef,
    pub cards: Vec<&'static CardDef>,
    pub on_top: Vec<&'static CardDef>,
}

fn find(id: &str, side: Side) -> Result<&'static CardDef, SetupError> {
    let card = cards::find(id).ok_or_else(|| SetupError::UnknownCard(id.to_owned()))?;
    if card.side == side {
        Ok(card)
    } else {
        Err(SetupError::WrongSide {
            card: id.to_owned(),
            side,
        })
    }
}

/// Why a game could not start.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SetupError {
    /// The engine has no card with this id.
    #[error("unknown card `{0}`")]
    UnknownCard(String),
    /// The card belongs to the other player.
    #[error("`{card}` cannot go in the {side:?}'s deck")]
    WrongSide {
        /// The card's id.
        card: String,
        /// The deck it was put in.
        side: Side,
    },
    /// The deck's identity is some other kind of card.
    #[error("`{0}` is not an identity")]
    NotAnIdentity(String),
    /// The deck's identity is the side that no game starts on.
    #[error("`{0}` is the back of an identity")]
    BackOfIdentity(String),
    /// An identity is listed among the deck's cards.
    #[error("identity `{0}` cannot be a card in a deck")]
    IdentityInDeck(String),
    /// A card that should be on top of the deck is not in it that often.
    #[error("there are not enough copies of `{0}` in the deck to put on top")]
    NotInDeck(String),
    /// The deck has fewer cards than its identity allows.
    #[error("the {side:?}'s deck has {size} cards and needs {minimum}")]
    DeckTooSmall {
        /// Whose deck.
        side: Side,
        /// Cards in the deck.
        size: usize,
        /// Cards required.
        minimum: usize,
    },
}
