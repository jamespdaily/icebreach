//! Counts how often cards are played in published decks, and how often
//! together, for the deck helper.
//!
//! `cargo run --release -p icebreach-play --example published -- decks.json crates/play/nets/published.bin`
//!
//! The decks are all of those `tools/pick_decks.py` writes. The ones it leaves
//! out for being much like others count too, or what is popular would seem
//! rare. Whoever adds cards has to
//! count again once there are decks with them. The file must be there to begin
//! with, but may be empty.

use std::{env, fs};

use icebreach_engine::Deck;
use icebreach_play::helper::Published;
use serde::Deserialize;

#[derive(Deserialize)]
struct Picked {
    practice: Vec<Deck>,
    unseen: Vec<Deck>,
    left: Vec<Deck>,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [decks, to] = &args[..] else {
        panic!("say where the decks are, and where to write what is counted");
    };
    let text = fs::read_to_string(decks).expect("the decks can be read");
    let picked: Picked = serde_json::from_str(&text).expect("they are decks");
    let mut all = [picked.practice, picked.unseen, picked.left].concat();
    all.retain(|deck| deck.problems().is_empty());
    let file = Published::count(&all).write();
    fs::write(to, file).expect("there is room");
    println!("counted {} decks", all.len());
}
