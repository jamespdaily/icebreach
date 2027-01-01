//! The rules engine.
//!
//! A [`Game`] runs by itself until a player has to choose, then waits with a
//! [`Decision`] listing every legal [`Choice`]. Answering it returns the
//! [`Event`]s that followed. Interfaces and AI players both work this way, so
//! neither can make an illegal move.
//!
//! Numbers in square brackets are rules in the Comprehensive Rules, version
//! [`RULES_VERSION`].

pub mod ability;
mod card;
pub mod cards;
mod deck_building;
mod event;
mod game;
mod happening;
mod imagine;
mod ongoing;
mod past;
mod place;
mod position;
mod printed;
mod refusal;
mod rng;
mod run;
mod server;
mod setup;
mod side;
mod state;
mod view;

pub use ability::{Ability, Condition, Cost, Counter, Effect};
pub use card::{Card, CardDef, CardName, CardType, Faction, IceKind, ObjectId, SeenCard, Subtype};
pub use deck_building::{DeckProblem, agenda_points_for};
pub use event::{Cards, DamageKind, Event, Origin, Pile, SpentOn};
pub use game::{
    Choice, Decision, DecisionKind, Game, IllegalChoice, Instruction, Payment, Replay, ReplayError,
    Waiting,
};
pub use imagine::Hunch;
pub use past::{Deed, Span};
pub use refusal::{Often, Refusal};
pub use run::{Candidate, Detour, RunCost, RunPlan, Servers};
pub use server::{Counters, Destination, Kinds, ServerId};
pub use setup::{Deck, Setup, SetupError};
pub use side::Side;
pub use state::{Outcome, PlayedCard, WinReason};
pub use view::{
    EncounterView, HostedView, InstalledView, InstallingView, OpponentView, OwnView, RunView,
    ServerView, View,
};

/// The Comprehensive Rules version this engine follows.
pub const RULES_VERSION: &str = "26.03";
