//! The rules engine.
//!
//! A [`Game`] runs by itself until a player has to choose, then waits with a
//! [`Decision`] listing every legal [`Choice`]. Answering it returns the
//! [`Event`]s that followed. Interfaces and AI players both work this way, so
//! neither can make an illegal move.
//!
//! Numbers in square brackets are rules in the Comprehensive Rules, version
//! [`RULES_VERSION`].

mod card;
pub mod cards;
mod event;
mod game;
mod rng;
mod setup;
mod side;
mod state;
mod view;

pub use card::{Card, CardDef, CardType, Effect, ObjectId};
pub use event::{Cards, Event};
pub use game::{Choice, Decision, DecisionKind, Game, IllegalChoice, Replay, ReplayError};
pub use setup::{Deck, Setup, SetupError};
pub use side::Side;
pub use state::{Outcome, WinReason};
pub use view::{OpponentView, OwnView, View};

/// The Comprehensive Rules version this engine follows.
pub const RULES_VERSION: &str = "26.03";
