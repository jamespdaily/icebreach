//! The engine, wrapped for a web page: a whole game as the Runner against a
//! scripted Corp, with everything the page draws as JSON.

mod corp;
mod decks;
mod plan;
#[cfg(test)]
mod scenario;
mod session;
mod show;
mod text;

pub use session::Session;

use wasm_bindgen::prelude::wasm_bindgen;

/// A [`Session`] for JavaScript.
#[wasm_bindgen]
#[derive(Debug)]
pub struct WebSession(Session);

#[wasm_bindgen]
impl WebSession {
    /// Deals a new game. The same seed always deals the same cards.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Self(Session::new(seed.into()))
    }

    /// Picks a saved game up where it stopped, if this version still can.
    #[must_use]
    pub fn resume(saved: &str) -> Option<Self> {
        let replay = serde_json::from_str(saved).ok()?;
        Session::resume(replay).map(Self)
    }

    /// The game so far, for [`WebSession::resume`].
    #[must_use]
    pub fn save(&self) -> String {
        json(&self.0.replay())
    }

    /// What breaking every piece of ice on a server would cost now, as JSON.
    #[must_use]
    pub fn forecast(&self, server: &str) -> String {
        json(&self.0.forecast(server))
    }

    /// What to draw now, as JSON.
    #[must_use]
    pub fn scene(&self) -> String {
        json(&self.0.scene())
    }

    /// Picks an option by its number, and returns what happened as JSON.
    pub fn choose(&mut self, option: usize) -> String {
        json(&self.0.choose(option))
    }

    /// Takes back the last choice, if it can be. Returns whether it did.
    pub fn undo(&mut self) -> bool {
        self.0.undo()
    }
}

fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("plain data is always valid JSON")
}
