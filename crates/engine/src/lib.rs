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
mod position;
mod rng;
mod server;
mod setup;
mod side;
mod state;
mod view;

pub use card::{Ability, Card, CardDef, CardType, Constant, Effect, ObjectId, SeenCard, Trigger};
pub use event::{Cards, Event};
pub use game::{Choice, Decision, DecisionKind, Game, IllegalChoice, Replay, ReplayError};
pub use server::{Destination, ServerId};
pub use setup::{Deck, Setup, SetupError};
pub use side::Side;
pub use state::{Outcome, WinReason};
pub use view::{InstalledView, InstallingView, OpponentView, OwnView, ServerView, View};

/// The Comprehensive Rules version this engine follows.
pub const RULES_VERSION: &str = "26.03";
