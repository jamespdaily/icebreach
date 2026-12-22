use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Side;

/// What a card is and does. Definitions are plain data: the engine carries
/// them out, and an AI or interface can read them.
#[derive(Debug)]
pub struct CardDef {
    /// Stable name used in decks, matching NetrunnerDB's card id.
    pub id: &'static str,
    /// Printed title.
    pub title: &'static str,
    /// Whose deck the card belongs to.
    pub side: Side,
    /// The kind of card.
    pub card_type: CardType,
    /// Printed cost in credits.
    pub cost: u32,
    /// Instructions carried out, in order, when the card is played.
    pub on_play: Vec<Effect>,
}

/// The kinds of card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardType {
    /// Represents the player.
    Identity {
        /// Fewest cards its deck may hold.
        minimum_deck_size: usize,
    },
    /// Played by the Runner, then trashed.
    Event,
    /// Played by the Corp, then trashed.
    Operation,
}

/// One instruction [9.3.4]. It affects the player who controls the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Gain this many credits.
    GainCredits(u32),
    /// Draw this many cards.
    Draw(usize),
    /// Lose this many clicks, or as many as remain.
    LoseClicks(u32),
}

impl CardDef {
    const fn new(id: &'static str, title: &'static str, side: Side, card_type: CardType) -> Self {
        Self {
            id,
            title,
            side,
            card_type,
            cost: 0,
            on_play: Vec::new(),
        }
    }

    pub(crate) const fn identity(
        id: &'static str,
        title: &'static str,
        side: Side,
        minimum_deck_size: usize,
    ) -> Self {
        Self::new(id, title, side, CardType::Identity { minimum_deck_size })
    }

    pub(crate) const fn event(id: &'static str, title: &'static str) -> Self {
        Self::new(id, title, Side::Runner, CardType::Event)
    }

    pub(crate) const fn operation(id: &'static str, title: &'static str) -> Self {
        Self::new(id, title, Side::Corp, CardType::Operation)
    }

    pub(crate) const fn cost(mut self, credits: u32) -> Self {
        self.cost = credits;
        self
    }

    pub(crate) fn on_play(mut self, effects: impl Into<Vec<Effect>>) -> Self {
        self.on_play = effects.into();
        self
    }

    /// Whether the card is played, not installed.
    #[must_use]
    pub const fn is_playable(&self) -> bool {
        matches!(self.card_type, CardType::Event | CardType::Operation)
    }
}

/// Identifies a card for as long as it stays in one zone. A card that changes
/// zone becomes a new object with a new id [1.12.1].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectId(pub(crate) u32);

/// A card in a zone.
#[derive(Clone, Copy)]
pub struct Card {
    /// This object's id.
    pub id: ObjectId,
    /// What the card is.
    pub def: &'static CardDef,
}

impl PartialEq for Card {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.def.id == other.def.id
    }
}

impl Eq for Card {}

impl fmt::Debug for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.def.id, self.id.0)
    }
}
