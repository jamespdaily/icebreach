//! A whole game as the Runner against a scripted Corp, as plain data for a
//! screen to draw: what there is to see, what may be picked, what happened.

mod corp;
mod decks;
mod plan;
#[cfg(test)]
mod scenario;
mod session;
pub mod show;
pub mod text;

pub use decks::Matchup;
pub use session::Session;
