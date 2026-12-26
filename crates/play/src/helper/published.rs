//! How often cards are in published decks, and how often together. Only the
//! counts come with the game, and none of the decks.

use std::collections::HashMap;
use std::sync::LazyLock;

use icebreach_engine::{CardDef, Deck, Faction, Side, cards};
use serde::{Deserialize, Serialize};

use super::Need;
use crate::net::{NetError, expect_size, heading_of};

/// What is known of the published decks.
#[derive(Clone, Debug)]
pub struct Published {
    groups: Vec<Group>,
}

/// The decks of a faction or an identity.
#[derive(Clone, Debug)]
pub(super) struct Group {
    about: About,
    /// The number of each card of its side.
    numbers: HashMap<&'static str, usize>,
    /// How many of the decks have each card, by its number.
    playing: Vec<u16>,
    /// How many have both of two cards, for a faction: each with those before it.
    both: Vec<u16>,
}

/// What the first line of the file says of a group, whose counts follow.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct About {
    side: Side,
    /// The identity, unless it is a whole faction.
    identity: Option<String>,
    faction: Faction,
    decks: usize,
    /// What half of the decks have of each of [`Need::measures`].
    usual: Vec<(usize, usize)>,
}

#[derive(Serialize, Deserialize)]
struct Heading {
    /// The cards of the Corp's decks and those of the Runner's.
    cards: [Vec<String>; 2],
    /// How many of those there were for each of [`Need::measures`], to notice
    /// when something else counts than did for the decks.
    fitting: [Vec<usize>; 2],
    groups: Vec<About>,
}

const FILE: &[u8] = include_bytes!("../../nets/published.bin");

static OURS: LazyLock<Published> = LazyLock::new(|| {
    let read = Published::read(FILE);
    read.expect("it was counted for this version of the game")
});

/// How many pairs there are with these many cards before the second.
const fn pairs(cards: usize) -> usize {
    cards * cards.saturating_sub(1) / 2
}

const fn number_of(side: Side) -> usize {
    match side {
        Side::Corp => 0,
        Side::Runner => 1,
    }
}

impl Published {
    /// What comes with the game.
    pub(super) fn ours() -> &'static Self {
        &OURS
    }

    /// Counts what is in these decks.
    #[must_use]
    pub fn count(decks: &[Deck]) -> Self {
        let mut groups: Vec<(Option<&'static CardDef>, Faction, Side, Vec<&Deck>)> = Vec::new();
        for deck in decks {
            let Some(identity) = cards::find(&deck.identity) else {
                continue;
            };
            for who in [None, Some(identity)] {
                let same = |group: &&mut (Option<&CardDef>, Faction, Side, _)| {
                    group.0.map(|def| def.id) == who.map(|def| def.id)
                        && (group.1, group.2) == (identity.faction, identity.side)
                };
                match groups.iter_mut().find(same) {
                    Some(group) => group.3.push(deck),
                    None => groups.push((who, identity.faction, identity.side, vec![deck])),
                }
            }
        }
        let groups = groups
            .into_iter()
            .map(|(identity, faction, side, decks)| Group::count(identity, faction, side, &decks));
        Self {
            groups: groups.collect(),
        }
    }

    /// Writes it the way [`Published::read`] reads it.
    ///
    /// # Panics
    ///
    /// Never: all of it can be written as JSON.
    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let fitting = |side| {
            let all = |need: Need| cards_of(side).filter(|def| need.is_met_by(def)).count();
            Need::measures(side).map(all).to_vec()
        };
        let heading = Heading {
            fitting: [Side::Corp, Side::Runner].map(fitting),
            cards: [Side::Corp, Side::Runner]
                .map(|side| cards_of(side).map(|def| def.id.to_owned()).collect()),
            groups: self
                .groups
                .iter()
                .map(|group| group.about.clone())
                .collect(),
        };
        let mut file = serde_json::to_vec(&heading).expect("it is only names and numbers");
        file.push(b'\n');
        for group in &self.groups {
            for count in group.playing.iter().chain(&group.both) {
                file.extend(count.to_le_bytes());
            }
        }
        file
    }

    /// Reads what was counted.
    ///
    /// # Errors
    ///
    /// If it is something else, or has cards that are not in the game.
    pub(super) fn read(file: &[u8]) -> Result<Self, NetError> {
        let (Heading { cards, groups, .. }, rest) = heading_of(file)?;
        let counts = rest.as_chunks().0;
        let mut numbers = Vec::new();
        for side in cards {
            let known = side
                .into_iter()
                .zip(0..)
                .map(|(id, number)| match cards::find(&id) {
                    Some(def) => Ok((def.id, number)),
                    None => Err(NetError::NoSuchCard(id)),
                });
            numbers.push(known.collect::<Result<HashMap<_, _>, _>>()?);
        }
        let size = |about: &About| {
            let cards = numbers[number_of(about.side)].len();
            let both = if about.identity.is_none() {
                pairs(cards)
            } else {
                0
            };
            (cards, both)
        };
        let expected = groups
            .iter()
            .map(size)
            .map(|(cards, both)| cards + both)
            .sum();
        expect_size(counts.len(), expected)?;
        let mut counts = counts.iter().map(|bytes| u16::from_le_bytes(*bytes));
        let groups = groups.into_iter().map(|about| {
            let (cards, both) = size(&about);
            Group {
                playing: counts.by_ref().take(cards).collect(),
                both: counts.by_ref().take(both).collect(),
                numbers: numbers[number_of(about.side)].clone(),
                about,
            }
        });
        Ok(Self {
            groups: groups.collect(),
        })
    }

    /// The decks with an identity of this faction.
    pub(super) fn of_faction(&self, faction: Faction) -> Option<&Group> {
        self.groups
            .iter()
            .find(|group| group.about.identity.is_none() && group.about.faction == faction)
    }

    /// The decks with this identity.
    pub(super) fn of_identity(&self, identity: &str) -> Option<&Group> {
        self.groups
            .iter()
            .find(|group| group.about.identity.as_deref() == Some(identity))
    }

    /// The factions of one side, one by one.
    pub(super) fn of_side(&self, side: Side) -> impl Iterator<Item = &Group> {
        self.groups
            .iter()
            .filter(move |group| group.about.identity.is_none() && group.about.side == side)
    }
}

/// Every card that can be in a deck of this side.
fn cards_of(side: Side) -> impl Iterator<Item = &'static CardDef> {
    cards::all().iter().filter(move |def| {
        def.side == side && !matches!(def.card_type, icebreach_engine::CardType::Identity { .. })
    })
}

impl Group {
    fn count(
        identity: Option<&'static CardDef>,
        faction: Faction,
        side: Side,
        decks: &[&Deck],
    ) -> Self {
        let numbers: HashMap<_, _> = cards_of(side).map(|def| def.id).zip(0..).collect();
        let mut playing = vec![0; numbers.len()];
        let mut both = vec![
            0;
            if identity.is_none() {
                pairs(numbers.len())
            } else {
                0
            }
        ];
        for deck in decks {
            let there = deck
                .cards
                .iter()
                .filter_map(|(id, _)| numbers.get(id.as_str()));
            let mut there: Vec<usize> = there.copied().collect();
            there.sort_unstable();
            there.dedup();
            for (before, card) in there.iter().enumerate() {
                playing[*card] += 1;
                if identity.is_none() {
                    for other in &there[..before] {
                        both[pairs(*card) + other] += 1;
                    }
                }
            }
        }
        let usual = Need::measures(side).map(|need| {
            let mut counts: Vec<_> = decks.iter().map(|deck| need.count(deck)).collect();
            counts.sort_unstable();
            (counts[counts.len() / 4], counts[counts.len() * 3 / 4])
        });
        Self {
            about: About {
                side,
                identity: identity.map(|def| def.id.to_owned()),
                faction,
                decks: decks.len(),
                usual: usual.to_vec(),
            },
            numbers,
            playing,
            both,
        }
    }

    /// How many decks there are.
    pub(super) const fn decks(&self) -> usize {
        self.about.decks
    }

    /// What half of them have of each of [`Need::measures`].
    pub(super) fn usual(&self) -> &[(usize, usize)] {
        &self.about.usual
    }

    /// How many of them have a card.
    pub(super) fn playing(&self, card: &str) -> usize {
        let number = self.numbers.get(card);
        number.map_or(0, |number| self.playing[*number].into())
    }

    /// How many have both of these, if this is a faction.
    pub(super) fn both(&self, one: &str, other: &str) -> usize {
        let numbers = self.numbers.get(one).zip(self.numbers.get(other));
        let Some((one, other)) = numbers.filter(|(one, other)| one != other) else {
            return 0;
        };
        let place = pairs(*one.max(other)) + one.min(other);
        self.both.get(place).copied().unwrap_or(0).into()
    }

    /// How many of the decks with `card` would have the other one if they had it
    /// as often as the decks without `card` do.
    pub(super) fn by_chance(&self, card: &str, other: &str) -> f32 {
        let with = self.playing(card);
        let without = self.decks() - with;
        let rest = self.playing(other) - self.both(card, other);
        with as f32 * rest as f32 / without.max(1) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_decks;

    #[test]
    fn what_is_counted_is_read_again() {
        let decks = [Side::Corp, Side::Runner].into_iter().flat_map(all_decks);
        let decks: Vec<_> = decks.map(|(_, list)| list.deck.clone()).collect();
        let counted = Published::count(&decks);
        let read = Published::read(&counted.write()).expect("it was just written");
        let deck = &decks[0];
        let identity = cards::find(&deck.identity).expect("it has one");
        let group = read.of_faction(identity.faction).expect("it was counted");
        let [(one, _), (other, _), ..] = &deck.cards[..] else {
            panic!("every deck has two cards");
        };
        let has = |deck: &&Deck, card: &str| deck.cards.iter().any(|(id, _)| id == card);
        let ours: Vec<_> = decks
            .iter()
            .filter(|deck| {
                cards::find(&deck.identity).is_some_and(|def| def.faction == identity.faction)
            })
            .collect();
        assert_eq!(group.decks(), ours.len());
        let with = ours.iter().filter(|deck| has(deck, one));
        assert_eq!(group.playing(one), with.clone().count());
        let both = with.filter(|deck| has(deck, other)).count();
        assert!(both > 0);
        assert_eq!(group.both(one, other), both);
        assert_eq!(group.both(other, one), both);
        let own = read.of_identity(identity.id).expect("it was counted");
        assert!(own.decks() > 0 && own.decks() <= group.decks());
    }

    #[test]
    fn half_a_file_is_refused() {
        let decks: Vec<_> = all_decks(Side::Runner)
            .map(|(_, list)| list.deck.clone())
            .collect();
        let file = Published::count(&decks).write();
        assert!(Published::read(&file[..file.len() / 2]).is_err());
        assert!(Published::read(b"").is_err());
    }

    #[test]
    fn the_same_cards_count_as_did_when_the_decks_were_counted() {
        let (heading, _) = heading_of::<Heading>(FILE).expect("it can be read");
        for side in [Side::Corp, Side::Runner] {
            let number = number_of(side);
            let there = heading.cards[number]
                .iter()
                .filter_map(|id| cards::find(id));
            let fitting = Need::measures(side)
                .map(|need| there.clone().filter(|def| need.is_met_by(def)).count());
            assert_eq!(
                heading.fitting[number], fitting,
                "count the decks again, as the README says"
            );
        }
    }

    #[test]
    fn there_are_decks_of_every_faction_to_go_by() {
        for def in cards::all() {
            if !def.faction.is_neutral() {
                let group = Published::ours().of_faction(def.faction);
                assert!(
                    group.is_some_and(|group| group.decks() > 100),
                    "{:?}",
                    def.faction
                );
            }
        }
    }
}
