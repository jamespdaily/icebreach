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
    /// Printed play, install or rez cost in credits.
    pub cost: u32,
    /// Whether only one copy may be active at a time.
    pub unique: bool,
    /// Everything the card does.
    pub abilities: Vec<Ability>,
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
    /// The Runner's equipment.
    Hardware {
        /// Whether it is a console, of which the Runner may have one.
        console: bool,
    },
    /// The Runner's software, including icebreakers.
    Program {
        /// Memory it takes up while installed.
        memory: u32,
    },
    /// The Runner's contacts and jobs.
    Resource,
    /// Played by the Corp, then trashed.
    Operation,
    /// What the Corp scores and the Runner steals.
    Agenda {
        /// Advancement counters needed to score it.
        requirement: u32,
        /// Points it is worth.
        points: u32,
    },
    /// Installed in a remote server.
    Asset,
    /// Installed in any server, alongside anything else.
    Upgrade,
    /// Protects a server.
    Ice,
}

/// One ability on a card [9.3.7].
#[derive(Debug)]
pub enum Ability {
    /// Carried out when an event or operation is played.
    Play(Vec<Effect>),
    /// An action its controller may spend a click on. No card has two.
    Action {
        /// Whether it can be used only once each turn.
        once_per_turn: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// Happens when something else does.
    When {
        /// What sets it off.
        trigger: Trigger,
        /// Whether its controller may decline it.
        optional: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// True for as long as the card is active.
    Always(Constant),
}

/// What sets off a conditional ability. Each is about the card it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// The card was installed face up.
    Installed,
    /// The card was rezzed.
    Rezzed,
    /// The last credit was taken from the card [10.9].
    Emptied,
    /// The Corp scored this agenda.
    Scored,
    /// Its controller's turn began.
    TurnBegan,
}

/// Something that is true while a card is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constant {
    /// The Corp can advance the card, rezzed or not [1.18.3].
    Advanceable,
    /// Its controller's maximum hand size is this much larger.
    HandSize(usize),
    /// The Runner has this much more memory.
    Memory(u32),
    /// Its controller's first basic draw each turn is this many cards.
    FirstBasicDraw(usize),
}

/// One instruction [9.3.4]. "You" is the player who controls the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Gain this many credits.
    GainCredits(u32),
    /// Draw this many cards.
    Draw(usize),
    /// Lose this many clicks, or as many as remain.
    LoseClicks(u32),
    /// Place this many credits on this card.
    PlaceCredits(u32),
    /// Take this many credits from this card, or as many as it has.
    TakeCredits(u32),
    /// Trash this card.
    TrashSelf,
    /// Choose an installed card you did not install this turn, and place this
    /// many advancement counters on it.
    PlaceAdvancement(u32),
    /// Choose an installed piece of ice and rez it, ignoring all costs.
    RezIceForFree,
}

impl CardDef {
    pub(crate) const fn new(
        id: &'static str,
        title: &'static str,
        side: Side,
        card_type: CardType,
        cost: u32,
    ) -> Self {
        Self {
            id,
            title,
            side,
            card_type,
            cost,
            unique: false,
            abilities: Vec::new(),
        }
    }

    pub(crate) const fn unique(mut self) -> Self {
        self.unique = true;
        self
    }

    fn with(mut self, ability: Ability) -> Self {
        self.abilities.push(ability);
        self
    }

    pub(crate) fn on_play(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Play(effects.into()))
    }

    pub(crate) fn action(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Action {
            once_per_turn: false,
            effects: effects.into(),
        })
    }

    pub(crate) fn action_once_per_turn(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Action {
            once_per_turn: true,
            effects: effects.into(),
        })
    }

    pub(crate) fn when(self, trigger: Trigger, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::When {
            trigger,
            optional: false,
            effects: effects.into(),
        })
    }

    pub(crate) fn may_when(self, trigger: Trigger, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::When {
            trigger,
            optional: true,
            effects: effects.into(),
        })
    }

    pub(crate) fn always(self, constant: Constant) -> Self {
        self.with(Ability::Always(constant))
    }

    /// Whether the card is played, not installed.
    #[must_use]
    pub const fn is_playable(&self) -> bool {
        matches!(self.card_type, CardType::Event | CardType::Operation)
    }

    /// Whether the Corp can pay to advance the card.
    #[must_use]
    pub fn is_advanceable(&self) -> bool {
        matches!(self.card_type, CardType::Agenda { .. })
            || self.constants().any(|c| c == Constant::Advanceable)
    }

    /// Whether the Corp may rez the card in a paid ability window. Ice waits
    /// until the Runner approaches it [3.4.3a].
    pub(crate) const fn rezzes_in_a_window(&self) -> bool {
        matches!(self.card_type, CardType::Asset | CardType::Upgrade)
    }

    /// Whether the card shares a remote's one agenda or asset slot [3.3.1].
    pub(crate) const fn fills_a_remote(&self) -> bool {
        matches!(self.card_type, CardType::Agenda { .. } | CardType::Asset)
    }

    pub(crate) const fn memory(&self) -> u32 {
        match self.card_type {
            CardType::Program { memory } => memory,
            _ => 0,
        }
    }

    pub(crate) fn constants(&self) -> impl Iterator<Item = Constant> {
        self.abilities.iter().filter_map(|ability| match ability {
            Ability::Always(constant) => Some(*constant),
            _ => None,
        })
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

/// A card as someone sees it. A facedown card is only a card.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SeenCard {
    /// This object's id.
    pub id: ObjectId,
    /// What the card is, if the viewer may know.
    pub known: Option<Card>,
}

impl SeenCard {
    pub(crate) const fn hidden(self) -> Self {
        Self {
            known: None,
            ..self
        }
    }
}

impl From<Card> for SeenCard {
    fn from(card: Card) -> Self {
        Self {
            id: card.id,
            known: Some(card),
        }
    }
}

impl fmt::Debug for SeenCard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.known {
            Some(card) => card.fmt(f),
            None => write!(f, "?#{}", self.id.0),
        }
    }
}
