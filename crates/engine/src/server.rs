use serde::{Deserialize, Serialize};

use crate::{Card, ObjectId};

/// Names a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    /// On this piece of ice, for a trojan.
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

/// A card in the play area and what is on it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Installed {
    pub card: Card,
    /// The turn it was installed.
    pub installed_on: u32,
    /// When it became active, counted across the game. `None` while face down.
    pub active_since: Option<u32>,
    pub advancement: u32,
    pub credits: u32,
    pub virus: u32,
    /// The ice it is on, for a trojan.
    pub host: Option<ObjectId>,
    /// The last turn its action or access ability was used, or 0.
    pub used_on: u32,
    /// Strength gained or lost until the current encounter ends.
    pub boost: i32,
}

impl Installed {
    pub const fn is_faceup(&self) -> bool {
        self.active_since.is_some()
    }
}
