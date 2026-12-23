//! Null Signal asks for the artist of every card to be named.

use icebreach_engine::cards;

#[test]
fn every_artist_is_credited() {
    let credits = include_str!("../../../CREDITS.md");
    for card in cards::all() {
        let line = format!("| {} | {} |", card.title.replace('ʼ', "’"), card.artist);
        // Bumi 1.0 is only in the rules so far: no picture of it is shown.
        if card.id != "bumi_1_0" {
            assert!(credits.contains(&line), "CREDITS.md needs {line}");
        }
    }
}
