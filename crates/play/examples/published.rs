//! Counts how often cards are played in published decks, and how often
//! together, for the deck helper.
//!
//! `cargo run --release -p icebreach-play --example published -- decks.json crates/play/nets/published.bin`
//!
//! The decks are those `tools/pick_decks.py` writes. Whoever adds cards has to
//! count again once there are decks with them. The file must be there to begin
//! with, but may be empty.

use std::{env, fs};

use icebreach_engine::Side;
use icebreach_play::DeckPool;
use icebreach_play::helper::Published;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [decks, to] = &args[..] else {
        panic!("say where the decks are, and where to write what is counted");
    };
    let text = fs::read_to_string(decks).expect("the decks can be read");
    let mut all = Vec::new();
    for unseen in [false, true] {
        let pool = DeckPool::read(&text, unseen).expect("they are decks");
        for side in [Side::Corp, Side::Runner] {
            all.extend_from_slice(pool.of(side));
        }
    }
    let file = Published::count(&all).write();
    fs::write(to, file).expect("there is room");
    println!("counted {} decks", all.len());
}
