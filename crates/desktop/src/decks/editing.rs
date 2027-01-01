//! Changing a deck, and the cards there are to change it with.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::prelude::*;
use icebreach_engine::{CardDef, Faction, cards};
use icebreach_play::helper::Suggestion;
use icebreach_play::show::Name;
use icebreach_play::text::subtype;
use icebreach_play::{Decklist, KINDS, kind_of, simplified};

use crate::grid::{Cell, Item, POOL, Shape, Under};
use crate::helper::{SUGGESTED, Suggested, Topic};
use crate::library::DeckId;
use crate::netrunnerdb::begins_word;
use crate::theme::colour_of;
use crate::words::plain_text_of;

/// The deck that is being changed, and which cards are shown beside it.
pub struct Editing {
    pub(super) id: DeckId,
    pub(super) list: Decklist,
    /// What it was like before each change.
    pub(super) before: Vec<Decklist>,
    pub(super) kind: Option<&'static str>,
    pub(super) hidden: Vec<Faction>,
    pub(super) search: String,
    /// Its new name, while that is being typed.
    pub(super) naming: Option<String>,
    /// Only these cards are shown.
    pub(super) suggested: Option<Suggested>,
}

impl Editing {
    pub(super) fn identity(&self) -> &'static CardDef {
        cards::find(&self.list.deck.identity).expect("only decks that could be read are changed")
    }

    /// Whether one more copy of a card is allowed.
    pub(super) fn has_room_for(&self, card: Name) -> bool {
        let most = cards::find(card).map_or(0, |def| def.copies_with(self.identity()));
        self.list.copies_of(card) < most
    }

    /// Makes it a copy more or less, if there can be.
    pub(super) fn change(&mut self, card: Name, more: bool) -> bool {
        let copies = self.list.copies_of(card);
        if more && !self.has_room_for(card) || !more && copies == 0 {
            return false;
        }
        self.before.push(self.list.clone());
        let copies = if more { copies + 1 } else { copies - 1 };
        self.list.set_copies(card, copies);
        true
    }

    /// Whether a card is of a faction that is shown, and fits what was typed.
    fn is_looked_for(&self, def: &CardDef, search: &str) -> bool {
        let said = || {
            let text = SEARCHED.get(def.id);
            let text = text.expect("every card is there");
            // Part of a word is only enough in a name, or "ice" would find
            // everything that says "twice".
            let title = simplified(def.title);
            let found = |word: &str| begins_word(text, word) || title.contains(word);
            search.split_whitespace().all(found)
        };
        !self.hidden.contains(&def.faction) && said()
    }

    /// Leaves the suggestions, with whatever was looked for among them.
    pub(super) fn show_all(&mut self) {
        self.suggested = None;
        self.search.clear();
    }

    /// The suggested cards that are being looked for.
    pub(super) fn suggestions<'a>(
        &'a self,
        from: &'a Suggested,
    ) -> impl Iterator<Item = &'a Suggestion> {
        let search = simplified(&self.search);
        let cards = from.cards.iter();
        cards.filter(move |found| self.is_looked_for(found.card, &search))
    }

    /// What the grid shows, and how.
    pub(super) fn cells(&self) -> (Vec<Cell>, Shape) {
        let Some(suggested) = &self.suggested else {
            let pool = self.pool().into_iter();
            return (pool.map(|def| in_pool(self, def, None)).collect(), POOL);
        };
        let about = match suggested.topic {
            Topic::With { card, .. } => cards::find(card),
            Topic::More(_) => None,
        };
        let about = about.map(|def| Cell {
            chosen: true,
            // It is what this is about, even if there can't be more of it.
            full: false,
            ..in_pool(self, def, None)
        });
        let cells = self.suggestions(suggested).map(|found| {
            let said = suggested.said_of(found);
            in_pool(self, found.card, Some(said))
        });
        (about.into_iter().chain(cells).collect(), SUGGESTED)
    }

    /// The cards that could be in it and are being looked for. Those of its own
    /// faction come first and neutral ones next, by kind and then by name.
    pub(super) fn pool(&self) -> Vec<&'static CardDef> {
        let identity = self.identity();
        let search = simplified(&self.search);
        let wanted = |def: &&CardDef| {
            let kind = self.kind.is_none_or(|kind| kind_of(def) == kind);
            def.copies_with(identity) > 0 && kind && self.is_looked_for(def, &search)
        };
        let mut pool: Vec<_> = cards::all().iter().filter(wanted).collect();
        pool.sort_by_cached_key(|def| {
            let faction = if def.faction == identity.faction {
                0
            } else if def.faction.is_neutral() {
                1
            } else {
                2 + def.faction as usize
            };
            let kind = KINDS.iter().position(|kind| *kind == kind_of(def));
            // Being found by its name counts for more than by what it says.
            let title = simplified(def.title);
            let found = match title.find(search.trim()) {
                Some(0) if title.len() == search.trim().len() => 0,
                Some(0) => 1,
                Some(_) if begins_word(&title, search.trim()) => 2,
                Some(_) => 4,
                None => 3,
            };
            (found, faction, kind, title)
        });
        pool
    }

    /// Begins typing its name, or takes the one that was typed.
    pub(super) fn name(&mut self, now: String) -> bool {
        let Some(new) = self.naming.take() else {
            self.naming = Some(now);
            return false;
        };
        let new = new.trim();
        if new.is_empty() || new == now {
            return false;
        }
        self.before.push(self.list.clone());
        self.list.name = new.to_owned();
        true
    }
}

/// Everything a card can be found by.
static SEARCHED: LazyLock<HashMap<Name, String>> = LazyLock::new(|| {
    let all = cards::all().iter().map(|def| {
        let subtypes: Vec<_> = def.subtypes.iter().copied().map(subtype).collect();
        let subtypes = subtypes.join(" ");
        let text = plain_text_of(def.id);
        let all = format!("{} {} {subtypes} {text}", def.title, kind_of(def));
        (def.id, simplified(&all))
    });
    all.collect()
});

fn in_pool(
    editing: &Editing,
    def: &'static CardDef,
    suggested: Option<(Option<String>, String)>,
) -> Cell {
    let held = editing.list.copies_of(def.id);
    let most = def.copies_with(editing.identity());
    Cell {
        item: Item::Card(def.id),
        front: Some(def.id),
        chosen: false,
        full: held >= most,
        under: Under::Copies {
            held,
            most,
            influence: editing.list.influence_of(def),
            colour: colour_of(def.faction),
            suggested,
        },
    }
}
