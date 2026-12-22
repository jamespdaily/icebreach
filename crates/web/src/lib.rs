//! The engine, wrapped for a web page: one turn to play, a scripted Corp to
//! play it against, and everything the page draws as JSON.
//!
//! This is the run prototype. It exists to find out how a run should feel.

mod corp;
mod plan;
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
    /// Sets the turn up.
    #[wasm_bindgen(constructor)]
    #[must_use]
    #[allow(clippy::new_without_default, reason = "JavaScript has no Default")]
    pub fn new() -> Self {
        Self(Session::new())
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
