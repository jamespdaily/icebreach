//! A whole game from either side against the computer, as plain data for a
//! screen to draw: what there is to see, what may be picked, what happened.

pub mod advice;
mod corp;
pub mod deck_guess;
mod decks;
pub mod guess;
pub mod helper;
mod lesson;
mod level;
mod log;
pub mod money;
pub mod net;
mod plan;
mod reading;
mod runner;
#[cfg(test)]
mod scenario;
pub mod scoreboard;
mod script;
mod session;
pub mod show;
mod story;
mod tactics;
pub mod text;
mod thinker;
pub mod trial;
pub mod watch;
mod winning;
mod worth;

pub use corp::Scripted;
pub use decks::{
    DeckPool, Decklist, HELD_OUT, KINDS, Matchup, Pasted, Players, PoolError, Source, all_decks,
    kind_of, simplified,
};
pub use lesson::{Beside, Hint, Lesson, Outcome, Step};
pub use level::Level;
pub use log::{Line, Log, LogTurn, Word};
pub use runner::Runner;
pub use session::{Landing, RestoreError, Saved, Session};
pub use story::{Story, Turn};
pub use thinker::{Effort, Thinker};
