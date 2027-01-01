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

/// Lists the sets, newest first after the two that everything starts from. Each is a module here with
/// what its cards do, and a file in `data` with what is printed on them.
macro_rules! sets {
    ($($set:ident),* $(,)?) => {
        static ALL: LazyLock<Vec<CardDef>> =
            LazyLock::new(|| [$($set::cards()),*].into_iter().flatten().collect());

        /// The printed facts of every set.
        pub(crate) const PRINTED: &[&str] =
            &[$(include_str!(concat!("../../data/", stringify!($set), ".json"))),*];
    };
}

sets![
    system_gateway,
    elevation,
    vantage_point,
    rebellion_without_rehearsal,
    the_automata_initiative,
    parhelion,
    midnight_sun,
    uprising,
    downfall,
];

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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::printed;

    #[test]
    fn every_printed_card_does_something_and_none_is_there_twice() {
        let printed: HashSet<&str> = printed::ALL.iter().map(|card| &*card.id).collect();
        let defined: HashSet<&str> = BY_ID.keys().copied().collect();
        let odd: Vec<_> = printed.symmetric_difference(&defined).collect();
        assert!(odd.is_empty(), "only printed or only defined: {odd:?}");
        assert_eq!(defined.len(), ALL.len());
        assert_eq!(printed.len(), printed::ALL.len());
    }
}
