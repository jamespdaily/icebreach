//! Null Signal asks for the artist of every card to be named.

use icebreach_engine::cards;

#[test]
fn every_artist_is_credited() {
    let credits = include_str!("../../../CREDITS.md");
    for card in cards::all() {
        let line = format!("| {} | {} |", card.title.replace('ʼ', "’"), card.artist);
        assert!(credits.contains(&line), "CREDITS.md needs {line}");
    }
}
