use std::ops::{Index, IndexMut};

use serde::{Deserialize, Serialize};

use crate::{Card, Counter, IceKind, ObjectId};

/// Names a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ServerId {
    /// The Corp's hand.
    Hq,
    /// The Corp's deck.
    Rd,
    /// The Corp's discard pile.
    Archives,
    /// A remote server. Numbers count up from 1 and are not used again.
    Remote(u32),
}

impl ServerId {
    /// Whether this is a remote server.
    #[must_use]
    pub const fn is_remote(self) -> bool {
        matches!(self, Self::Remote(_))
    }
}

/// Where a card can be installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Destination {
    /// In the root of this server, or protecting it if the card is ice.
    Server(ServerId),
    /// As the first card of a new remote server.
    NewRemote,
    /// With the Runner's other cards.
    Rig,
    /// On this card: ice for a trojan, or another card that takes some.
    On(ObjectId),
}

/// A server and the Corp's cards there.
#[derive(Clone, Debug)]
pub(crate) struct Server {
    pub id: ServerId,
    /// Innermost first.
    pub ice: Vec<Installed>,
    /// In the order they were installed.
    pub root: Vec<Installed>,
}

impl Server {
    pub const fn new(id: ServerId) -> Self {
        Self {
            id,
            ice: Vec::new(),
            root: Vec::new(),
        }
    }

    pub const fn is_remote(&self) -> bool {
        self.id.is_remote()
    }

    pub const fn is_empty(&self) -> bool {
        self.ice.is_empty() && self.root.is_empty()
    }

    pub fn cards(&self) -> impl Iterator<Item = &Installed> {
        self.ice.iter().chain(&self.root)
    }
}

/// How many counters of each kind are on a card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters([u32; Counter::KINDS]);

impl Index<Counter> for Counters {
    type Output = u32;

    fn index(&self, counter: Counter) -> &u32 {
        &self.0[counter as usize]
    }
}

impl IndexMut<Counter> for Counters {
    fn index_mut(&mut self, counter: Counter) -> &mut u32 {
        &mut self.0[counter as usize]
    }
}

/// A card in the play area and what is on it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Installed {
    pub card: Card,
    /// The turn it was installed.
    pub installed_on: u32,
    /// When it became active, counted across the game. `None` while face down.
    pub active_since: Option<u32>,
    pub counters: Counters,
    /// The installed card it is on: ice for a trojan, or an icebreaker.
    pub host: Option<ObjectId>,
    /// Kinds of ice it is for as long as it is rezzed, beyond what is printed.
    pub became: Kinds,
}

/// Some of the kinds of ice.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kinds([bool; IceKind::KINDS]);

impl Kinds {
    /// Whether this is one of them.
    #[must_use]
    pub const fn has(self, kind: IceKind) -> bool {
        self.0[kind as usize]
    }

    /// These and those.
    pub(crate) fn with(self, those: Self) -> Self {
        Self(std::array::from_fn(|kind| self.0[kind] || those.0[kind]))
    }

    pub(crate) const fn add(&mut self, kind: IceKind) {
        self.0[kind as usize] = true;
    }
}

impl Installed {
    pub const fn is_faceup(&self) -> bool {
        self.active_since.is_some()
    }
}
