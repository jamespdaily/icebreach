use serde::{Deserialize, Serialize};

/// One of the two players.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    /// Defends servers and scores agendas.
    Corp,
    /// Runs on servers and steals agendas.
    Runner,
}

impl Side {
    /// The other player.
    #[must_use]
    pub const fn opponent(self) -> Self {
        match self {
            Self::Corp => Self::Runner,
            Self::Runner => Self::Corp,
        }
    }

    /// Clicks gained at the start of each turn [1.11.2].
    pub(crate) const fn clicks_per_turn(self) -> u32 {
        match self {
            Self::Corp => 3,
            Self::Runner => 4,
        }
    }
}
