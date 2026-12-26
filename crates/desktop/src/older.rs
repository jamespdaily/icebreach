//! The older API of NetrunnerDB. It knows the likes, and decks that the newer one
//! lacks, but nothing can be looked for there. It calls cards by the codes
//! that are printed on them.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::netrunnerdb::{identity_called, written};

pub const SITE: &str = "https://netrunnerdb.com/api/2.0/public";

/// The cards by their codes. Made by `tools/card_data.py`.
static CODES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let lines = include_str!("../assets/codes.txt").lines();
    lines.filter_map(|line| line.split_once(' ')).collect()
});

/// Where one deck is.
pub fn address_of(number: u128) -> String {
    format!("{SITE}/decklist/{}", written(number))
}

/// Where all decks are that were published on a day.
pub fn address_of_day(day: &str) -> String {
    format!("{SITE}/decklists/by_date/{day}")
}

/// Who a deck is for, if that is somebody in the game.
pub fn identity_in(deck: &Value) -> Option<&'static str> {
    let codes = deck["cards"].as_object()?.keys();
    let mut cards = codes.filter_map(|code| CODES.get(&**code).copied());
    cards.find(|card| identity_called(card).is_some())
}

/// A deck the way the newer API describes it.
pub fn renewed(deck: &Value) -> Value {
    let mut slots = Map::new();
    for (code, copies) in deck["cards"].as_object().into_iter().flatten() {
        let card = CODES.get(&**code);
        let card = card.map_or_else(|| format!("card_{code}"), |card| (*card).to_owned());
        // A card that was printed twice may be there under both codes.
        let number = |copies: &Value| copies.as_u64().unwrap_or_default();
        let before = slots.get(&card).map_or(0, number);
        let all = before.saturating_add(number(copies));
        slots.insert(card, all.into());
    }
    json!({
        "id": deck["uuid"],
        "attributes": {
            "name": deck["name"],
            "user_id": deck["user_name"],
            "created_at": deck["date_creation"],
            "identity_card_id": identity_in(deck),
            "card_slots": slots,
        },
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use icebreach_engine::cards;

    use super::*;

    #[test]
    fn copies_of_two_printings_are_added_up() {
        let codes: Vec<_> = CODES
            .iter()
            .filter(|(_, card)| **card == "sure_gamble")
            .map(|(code, _)| *code)
            .collect();
        let deck = json!({ "cards": { codes[0]: 2, codes[1]: 1 } });
        let slots = &renewed(&deck)["attributes"]["card_slots"];
        assert_eq!(*slots, json!({ "sure_gamble": 3 }));
    }

    #[test]
    fn every_card_has_a_code() {
        let coded: HashSet<_> = CODES.values().copied().collect();
        let mut ours = cards::all().iter().filter(|def| !def.back);
        assert_eq!(
            ours.find(|def| !coded.contains(def.id)).map(|def| def.id),
            None
        );
    }
}
