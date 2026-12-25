//! Every card the engine can play, grouped by set.

mod downfall;
mod elevation;
mod midnight_sun;
mod parhelion;
mod rebellion_without_rehearsal;
mod system_gateway;
mod the_automata_initiative;
mod uprising;
mod vantage_point;
mod words;

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::CardDef;

static ALL: LazyLock<Vec<CardDef>> = LazyLock::new(|| {
    let mut cards = system_gateway::cards();
    cards.extend(elevation::cards());
    cards.extend(vantage_point::cards());
    cards.extend(rebellion_without_rehearsal::cards());
    cards.extend(the_automata_initiative::cards());
    cards.extend(parhelion::cards());
    cards.extend(midnight_sun::cards());
    cards.extend(uprising::cards());
    cards.extend(downfall::cards());
    cards
});

static BY_ID: LazyLock<HashMap<&str, &CardDef>> =
    LazyLock::new(|| ALL.iter().map(|card| (card.id, card)).collect());

/// Every card.
#[must_use]
pub fn all() -> &'static [CardDef] {
    &ALL
}

/// Finds a card by its id, such as `"hedge_fund"`.
#[must_use]
pub fn find(id: &str) -> Option<&'static CardDef> {
    BY_ID.get(id).copied()
}

/// A card with its printed facts, ready to be told what it does.
fn card(id: &str) -> CardDef {
    CardDef::new(id)
}
