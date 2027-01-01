//! Decks of one's own: the shelf with every deck there is, and changing one by
//! dragging cards in and out. What a deck breaks is said beside it, and every
//! change is kept at once.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::clipboard::Clipboard;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use icebreach_engine::{
    CardDef, CardType, Deck, DeckProblem, Faction, IceKind, Side, Subtype, agenda_points_for, cards,
};
use icebreach_play::helper::{self, Need, Suggestion};
use icebreach_play::show::{self, Name, title};
use icebreach_play::text::{count, subtype};
use icebreach_play::{Decklist, KINDS, kind_of, simplified};

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::choices::{BESIDE_BACK, Face, Look, Pen, picked_by};
use crate::credits;
use crate::decklist::{Beside, can_be_read, columns};
use crate::game::{Go, Pick, Screen, Table};
use crate::grid::{
    Carried, Cell, Grid, Item, POOL, PUBLISHED, SHELF, Shape, Under, cut, dot, fitted,
};
use crate::helper::{
    COMPARED, SUGGESTED, Suggested, Topic, beside_others, has_breaker, is_breaker, over_suggested,
};
use crate::hud::{INK, LIME, Letters, PANEL, SOFT, Size, WARNING, light, side_by_side};
use crate::library::{DeckId, Library, Shelved, side_of};
use crate::likes::{Sort, Stats, this_year};
use crate::menu::{
    Hexagon, Picked, Portraits, faction_name, identity, page, portrait, short_name, spot,
};
use crate::netrunnerdb::{Paste, Published, Search, Site, State, begins_word, open_page};
use crate::table::TEAL;
use crate::theme::{Theme, accent, colour_of};
use crate::trial::Do;
use crate::words::plain_text_of;

/// Where the deck itself begins, at the right of everything else.
pub const PANEL_LEFT: f32 = 1340.0;
pub const PANEL_WIDE: f32 = 580.0;
/// How wide everything in it is.
pub const INSIDE: f32 = PANEL_WIDE - 52.0;

/// Something to do with decks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Tab(Tab),
    Side(Side),
    Choose(DeckId),
    /// Asks who a new deck is for.
    New,
    /// Begins a deck for them.
    Begin(Name),
    Copy(DeckId),
    /// Makes one that was published the player's own, unless it is already.
    Keep(DeckId, Then),
    /// Takes in what is on the clipboard: a deck, a link to one, or words.
    Paste,
    /// Puts the deck that is listed on the clipboard.
    CopyText,
    /// Shows the page it came from in the browser.
    OpenPage,
    /// Looks for published decks with the identity of the one being changed.
    Alike,
    /// Looks for decks with any identity again.
    Anyone,
    /// Looks only for decks of this faction.
    Of(Option<Faction>),
    /// Leaves out decks with cards that are not in the game, or shows them.
    Whole,
    /// Puts the published decks in another order.
    Sort(Sort),
    /// Leaves out decks that were not in a tournament, or shows them.
    Tournament,
    /// Looks further on NetrunnerDB, or tries once more.
    LookOn,
    /// Deletes the deck the second time it is asked to.
    Delete(DeckId),
    /// Shows only cards of this kind.
    Kind(Option<&'static str>),
    /// Hides a faction's cards, or shows them again.
    Hide(Faction),
    Add(Name),
    Remove(Name),
    Undo,
    Rename,
    /// Shows cards that would go well in the deck.
    Suggest(Topic),
    /// Shows all of them again.
    All,
    /// Something about trying the deck out.
    Trial(Do),
    /// To where the decks were looked at from.
    Back,
}

/// What to do with a deck once it is the player's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Stay,
    Play,
    Edit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Own,
    BuiltIn,
    Published,
}

/// Which of the published decks are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Wanted {
    faction: Option<Faction>,
    /// Only decks with the identity of this one, which was being changed.
    alike: Option<(Name, DeckId)>,
    words: String,
    /// Those with cards that are not in the game too.
    incomplete: bool,
    tournament: bool,
    sort: Sort,
}

/// What is being done with the decks.
#[derive(Resource)]
pub struct Bench {
    side: Side,
    tab: Tab,
    /// The deck that is listed.
    chosen: Option<DeckId>,
    /// Somebody is being picked for a new deck.
    making: bool,
    /// Deleting was asked for once.
    sure: bool,
    /// Where the player came from.
    from: Screen,
    wanted: Wanted,
    /// Something to say about what was just done.
    notice: Option<String>,
    editing: Option<Editing>,
}

impl Default for Bench {
    fn default() -> Self {
        Self {
            side: Side::Runner,
            tab: Tab::default(),
            chosen: None,
            making: false,
            sure: false,
            from: Screen::Home,
            wanted: Wanted::default(),
            notice: None,
            editing: None,
        }
    }
}

/// The deck that is being changed, and which cards are shown beside it.
pub struct Editing {
    id: DeckId,
    list: Decklist,
    /// What it was like before each change.
    before: Vec<Decklist>,
    kind: Option<&'static str>,
    hidden: Vec<Faction>,
    search: String,
    /// Its new name, while that is being typed.
    naming: Option<String>,
    /// Only these cards are shown.
    suggested: Option<Suggested>,
}

impl Bench {
    /// Comes to the shelf from another screen, to the deck that was picked.
    pub fn look_through(&mut self, from: Screen, picked: Picked) {
        *self = Self {
            side: picked.you,
            tab: if picked.of(picked.you).is_own() {
                Tab::Own
            } else {
                Tab::BuiltIn
            },
            chosen: Some(picked.of(picked.you)),
            from,
            ..Self::default()
        };
    }

    /// Begins changing a deck, or a copy of one that comes with the game.
    pub fn edit(&mut self, id: DeckId, library: &mut Library) {
        let Some(list) = library.find(id).map(|list| Decklist::clone(list)) else {
            return;
        };
        let id = if id.is_own() {
            id
        } else {
            library.add(list.clone())
        };
        self.side = side_of(&list);
        self.tab = Tab::Own;
        self.chosen = Some(id);
        self.making = false;
        self.sure = false;
        self.wanted.alike = None;
        self.editing = Some(Editing {
            id,
            list,
            before: Vec::new(),
            kind: None,
            hidden: Vec::new(),
            search: String::new(),
            naming: None,
            suggested: None,
        });
    }

    /// The deck that is being changed.
    pub fn changing(&self) -> Option<(DeckId, &Decklist)> {
        let editing = self.editing.as_ref()?;
        Some((editing.id, &editing.list))
    }

    /// Makes it have the same cards as another.
    pub fn change_to(&mut self, list: &Decklist, library: &mut Library) {
        if let Some(editing) = &mut self.editing {
            editing.before.push(editing.list.clone());
            editing.list.deck = list.deck.clone();
            library.change(editing.id, editing.list.clone());
        }
    }

    /// Whether Escape has something to stop here, which it then does.
    pub fn stop(&mut self) -> bool {
        self.sure = false;
        self.notice = None;
        let making = std::mem::take(&mut self.making);
        let Some(editing) = &mut self.editing else {
            let searching = self.tab == Tab::Published && !self.wanted.words.is_empty();
            if searching {
                self.wanted.words.clear();
            }
            return making || searching;
        };
        let naming = editing.naming.take().is_some();
        let searching = !std::mem::take(&mut editing.search).is_empty();
        naming || searching || editing.suggested.take().is_some()
    }

    fn is_naming(&self) -> bool {
        let editing = self.editing.as_ref();
        editing.is_some_and(|editing| editing.naming.is_some())
    }

    /// What is being typed on this screen, if anything can be.
    fn words(&mut self, on: Screen) -> Option<&mut String> {
        match (on, &mut self.editing) {
            (Screen::Editor, Some(editing)) => {
                Some(editing.naming.as_mut().unwrap_or(&mut editing.search))
            }
            (Screen::Decks, _) if self.tab == Tab::Published => Some(&mut self.wanted.words),
            _ => None,
        }
    }

    /// Stops changing the deck, and takes a name that was still being typed.
    pub fn leave(&mut self, library: &mut Library) {
        if let Some(mut editing) = self.editing.take()
            && editing.naming.is_some()
            && editing.name(editing.list.name.clone())
        {
            library.change(editing.id, editing.list);
        }
    }

    /// The decks on the shelf.
    fn shelved(&self, library: &Library, site: &Site) -> Vec<Shelved> {
        match self.tab {
            Tab::Published => {
                let decks = self.published(site);
                decks.map(|deck| (deck.id(), deck.list.clone())).collect()
            }
            Tab::Own => library.own(self.side).collect(),
            Tab::BuiltIn => library.built_in(self.side).collect(),
        }
    }

    /// The decks from NetrunnerDB that are shown.
    fn published<'a>(&self, site: &'a Site) -> impl Iterator<Item = &'a Published> {
        let incomplete = self.wanted.incomplete;
        site.found()
            .filter(move |deck| incomplete || deck.missing.is_empty())
    }

    /// Lists the deck that was pasted, or says why there is none.
    fn take_in(&mut self, paste: Paste, site: &Site) {
        let said = match paste {
            Paste::Deck(id) => {
                if let Some(deck) = site.find(id) {
                    self.turn_to(side_of(&deck.list));
                }
                self.making = false;
                self.chosen = Some(id);
                self.notice = None;
                return;
            }
            Paste::Coming => "Fetching that deck from NetrunnerDB\u{2026}",
            Paste::Private => {
                "Only its owner can open that link. Copy the deck as text there instead."
            }
            Paste::Lost => "NetrunnerDB did not have that deck, or did not answer.",
            Paste::Stranger => "That deck is for an identity that is not in Icebreach.",
            Paste::Nothing => {
                "There is no deck to paste. Copy a list with its identity, or a link to one."
            }
        };
        self.notice = Some(said.to_owned());
    }

    fn turn_to(&mut self, side: Side) {
        if self.side != side {
            self.wanted.faction = None;
            self.wanted.alike = None;
        }
        self.side = side;
    }

    /// The deck that is listed, with any cards that are not in the game.
    fn listed<'a>(
        &'a self,
        library: &'a Library,
        site: &'a Site,
    ) -> Option<(&'a Decklist, &'a [(String, usize)])> {
        if let Some(editing) = &self.editing {
            return Some((&editing.list, &[]));
        }
        let id = self.chosen?;
        let published = || site.find(id).map(|deck| (&*deck.list, &*deck.missing));
        library
            .find(id)
            .map(|list| (&**list, &[][..]))
            .or_else(published)
    }

    /// Lists the first deck there is if the one that was is no longer there.
    fn choose_one(&mut self, library: &Library, site: &Site) {
        let shelved = self.shelved(library, site);
        if shelved.iter().all(|(id, _)| Some(*id) != self.chosen) {
            self.chosen = shelved.first().map(|(id, _)| *id);
        }
    }
}

impl Editing {
    fn identity(&self) -> &'static CardDef {
        cards::find(&self.list.deck.identity).expect("only decks that could be read are changed")
    }

    /// Whether one more copy of a card is allowed.
    fn has_room_for(&self, card: Name) -> bool {
        let most = cards::find(card).map_or(0, |def| def.copies_with(self.identity()));
        self.list.copies_of(card) < most
    }

    /// Makes it a copy more or less, if there can be.
    fn change(&mut self, card: Name, more: bool) -> bool {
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
    fn show_all(&mut self) {
        self.suggested = None;
        self.search.clear();
    }

    /// The suggested cards that are being looked for.
    fn suggestions<'a>(&'a self, from: &'a Suggested) -> impl Iterator<Item = &'a Suggestion> {
        let search = simplified(&self.search);
        let cards = from.cards.iter();
        cards.filter(move |found| self.is_looked_for(found.card, &search))
    }

    /// What the grid shows, and how.
    fn cells(&self) -> (Vec<Cell>, Shape) {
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
    fn pool(&self) -> Vec<&'static CardDef> {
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

/// Does what was picked.
pub fn act(
    mut picks: MessageReader<Pick>,
    mut bench: ResMut<Bench>,
    mut library: ResMut<Library>,
    mut site: ResMut<Site>,
    mut table: ResMut<Table>,
    mut clipboard: ResMut<Clipboard>,
    mut commands: Commands,
) {
    for pick in picks.read() {
        let Pick::Deck(act) = *pick else { continue };
        let asked = std::mem::take(&mut bench.sure);
        bench.notice = None;
        match act {
            Act::Tab(tab) => {
                bench.tab = tab;
                bench.making = false;
                bench.wanted.alike = None;
                bench.choose_one(&library, &site);
            }
            Act::Side(side) => {
                bench.turn_to(side);
                bench.choose_one(&library, &site);
            }
            Act::Of(faction) => bench.wanted.faction = faction,
            Act::Whole => {
                bench.wanted.incomplete = !bench.wanted.incomplete;
                bench.choose_one(&library, &site);
            }
            Act::Sort(sort) if sort == bench.wanted.sort => {}
            Act::Sort(sort) => {
                bench.wanted.sort = sort;
                // What comes first now is what matters.
                bench.chosen = None;
            }
            Act::Tournament => {
                bench.wanted.tournament = !bench.wanted.tournament;
                bench.chosen = None;
            }
            Act::LookOn => site.go_on(),
            Act::Paste => {
                let text = clipboard.fetch_text().poll_result();
                let text = text.and_then(Result::ok).unwrap_or_default();
                if let Some(words) = bench.words(table.on).filter(|_| table.on == Screen::Editor) {
                    write_down(words, &text);
                    continue;
                }
                let paste = site.paste(&text);
                match bench.words(table.on) {
                    // Then it is something to look for.
                    Some(words) if paste == Paste::Nothing && !text.trim().is_empty() => {
                        write_down(words, &text);
                    }
                    _ => bench.take_in(paste, &site),
                }
            }
            Act::CopyText => {
                let Some((list, missing)) = bench.listed(&library, &site) else {
                    continue;
                };
                let said = match clipboard.set_text(as_text(list, missing)) {
                    Ok(()) => "Copied. Paste the list wherever you like.",
                    Err(error) => {
                        warn!("The deck could not be copied: {error}");
                        "The list could not be copied."
                    }
                };
                bench.notice = Some(said.to_owned());
            }
            Act::OpenPage => {
                let listed = bench.listed(&library, &site);
                if let Some(source) = listed.and_then(|(list, _)| list.source.as_ref()) {
                    open_page(source);
                }
            }
            Act::Alike => {
                let Some(editing) = &bench.editing else {
                    continue;
                };
                let (who, id) = (identity(&editing.list), editing.id);
                bench.leave(&mut library);
                bench.tab = Tab::Published;
                bench.wanted = Wanted {
                    alike: Some((who, id)),
                    incomplete: bench.wanted.incomplete,
                    sort: bench.wanted.sort,
                    ..Wanted::default()
                };
                bench.chosen = None;
                table.on = Screen::Decks;
            }
            Act::Anyone => bench.wanted.alike = None,
            Act::Keep(id, then) => {
                let Some(deck) = site.find(id) else { continue };
                let copy = library.copy_of(&deck.list);
                let own = copy.unwrap_or_else(|| library.add(Decklist::clone(&deck.list)));
                let go = match then {
                    Then::Stay if bench.tab == Tab::Published => continue,
                    Then::Stay => {
                        // It came from the clipboard, and is on this shelf now.
                        bench.tab = Tab::Own;
                        bench.chosen = Some(own);
                        continue;
                    }
                    Then::Play => Go::Play(own),
                    Then::Edit => Go::Edit(own),
                };
                commands.write_message(Pick::Go(go));
            }
            Act::Choose(id) => bench.chosen = Some(id),
            Act::New => bench.making = true,
            Act::Begin(who) => {
                let name = title(who);
                let id = library.add(Decklist {
                    name: show::short(name).to_owned(),
                    deck: Deck::new(who),
                    source: None,
                });
                bench.edit(id, &mut library);
                table.on = Screen::Editor;
            }
            Act::Copy(id) => {
                if let Some(list) = library.find(id) {
                    let mut copy = Decklist::clone(list);
                    copy.name.push_str(", copy");
                    bench.chosen = Some(library.add(copy));
                    bench.tab = Tab::Own;
                }
            }
            Act::Delete(id) => {
                if asked {
                    library.remove(id);
                    bench.choose_one(&library, &site);
                } else {
                    bench.sure = true;
                }
            }
            // Back to the cards as they were left.
            Act::Back if table.on == Screen::Trial => table.on = Screen::Editor,
            // That was read already.
            Act::Trial(_) => {}
            Act::Back
                if let Some(editing) = &mut bench.editing
                    && editing.suggested.is_some() =>
            {
                editing.show_all();
            }
            Act::Back => {
                bench.leave(&mut library);
                if !std::mem::take(&mut bench.making) {
                    let alike = bench.wanted.alike.map(|(_, deck)| deck);
                    let to = match (table.on, alike, bench.from) {
                        (Screen::Editor, ..) => Go::Decks,
                        // Back to the deck that others were looked for from.
                        (_, Some(deck), _) if library.find(deck).is_some() => Go::Edit(deck),
                        (_, _, Screen::Matchup) => Go::Matchup,
                        _ => Go::Home,
                    };
                    commands.write_message(Pick::Go(to));
                }
            }
            act => {
                let Some(editing) = &mut bench.editing else {
                    continue;
                };
                // The deck is only changed next to the cards.
                if table.on == Screen::Trial {
                    table.on = Screen::Editor;
                }
                let changed = match act {
                    Act::Kind(kind) => {
                        editing.kind = kind;
                        false
                    }
                    Act::Hide(faction) => {
                        let hidden = &mut editing.hidden;
                        match hidden.iter().position(|other| *other == faction) {
                            Some(number) => drop(hidden.remove(number)),
                            None => hidden.push(faction),
                        }
                        false
                    }
                    Act::Suggest(topic) => {
                        editing.suggested = Suggested::look(topic, &editing.list);
                        // Left over from another search, it would hide most.
                        editing.search.clear();
                        false
                    }
                    Act::All => {
                        editing.show_all();
                        false
                    }
                    Act::Add(card) => editing.change(card, true),
                    Act::Remove(card) => editing.change(card, false),
                    Act::Undo => match editing.before.pop() {
                        Some(before) => {
                            editing.list = before;
                            true
                        }
                        None => false,
                    },
                    Act::Rename => {
                        let name = editing.list.name.clone();
                        editing.name(name)
                    }
                    _ => false,
                };
                if changed {
                    library.change(editing.id, editing.list.clone());
                }
            }
        }
    }
}

impl Editing {
    /// Begins typing its name, or takes the one that was typed.
    fn name(&mut self, now: String) -> bool {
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

/// A deck to be pasted elsewhere, with all of its cards.
fn as_text(list: &Decklist, missing: &[(String, usize)]) -> String {
    let mut text = list.written();
    if !missing.is_empty() {
        text.push_str("\nNot in Icebreach\n");
        for (card, copies) in missing {
            text.push_str(&format!("{copies}x {card}\n"));
        }
    }
    text
}

/// Adds as much of this as fits where it is shown.
fn write_down(words: &mut String, more: &str) {
    const MOST: usize = 40;
    let room = MOST.saturating_sub(words.chars().count());
    let more = more.trim_start_matches(['\r', '\n']);
    let line = more.chars().take_while(|letter| !letter.is_control());
    words.extend(line.take(room));
}

/// Looks for published decks while they are shown, and for more of them as the
/// player gets to the last.
pub fn browse(
    time: Res<Time>,
    table: Res<Table>,
    library: Res<Library>,
    grid: Res<Grid>,
    mut bench: ResMut<Bench>,
    mut site: ResMut<Site>,
    mut typed: Local<(String, f32)>,
) {
    /// In seconds, so that not every letter is looked for.
    const PAUSE: f32 = 0.5;
    if table.on != Screen::Decks {
        return;
    }
    if let Some(paste) = site.bypass_change_detection().hear_pasted() {
        bench.take_in(paste, &site);
    }
    if bench.tab != Tab::Published || bench.making {
        return;
    }
    let (words, quiet) = &mut *typed;
    if *words != bench.wanted.words {
        words.clone_from(&bench.wanted.words);
        *quiet = if words.is_empty() { 0.0 } else { PAUSE };
    }
    *quiet -= time.delta_secs();
    let search = Search {
        side: bench.side,
        faction: bench.wanted.faction,
        identity: bench.wanted.alike.map(|(who, _)| who),
        words: words.trim().to_owned(),
        tournament: bench.wanted.tournament,
        sort: bench.wanted.sort,
    };
    let quietly = site.bypass_change_detection();
    let changed = if *quiet <= 0.0 && quietly.look_for(&search) {
        true
    } else if quietly.hear() {
        // One that was pasted stays.
        if bench.chosen.and_then(|id| quietly.find(id)).is_none() {
            bench.choose_one(&library, quietly);
        }
        true
    } else {
        // What was heard is in the grid by now.
        grid.shape == PUBLISHED
            && grid.ends_soon()
            && quietly.want_more(bench.published(quietly).count())
    };
    if changed {
        site.set_changed();
    }
}

/// Letters look for a deck or a card, unless the deck is being named.
pub fn type_in(
    mut typed: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    table: Res<Table>,
    mut bench: ResMut<Bench>,
    mut picks: MessageWriter<Pick>,
) {
    if typed.is_empty() {
        return;
    }
    let held = [
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ];
    // AltGr, which many letters need, counts as both Ctrl and Alt on Windows.
    let command = keys.any_pressed(held) && !keys.pressed(KeyCode::AltRight);
    let pressed: Vec<_> = typed
        .read()
        .filter(|key| key.state == ButtonState::Pressed)
        .collect();
    if !matches!(table.on, Screen::Decks | Screen::Editor) || pressed.is_empty() {
        return;
    }
    for key in pressed {
        if let Key::Character(letter) = &key.logical_key
            && command
        {
            let act = match &*letter.to_lowercase() {
                "z" => Act::Undo,
                "v" => Act::Paste,
                "c" => Act::CopyText,
                _ => continue,
            };
            picks.write(Pick::Deck(act));
            continue;
        }
        let naming = bench.is_naming();
        let Some(words) = bench.words(table.on) else {
            return;
        };
        match &key.logical_key {
            Key::Backspace => drop(words.pop()),
            Key::Enter if naming => {
                picks.write(Pick::Deck(Act::Rename));
            }
            _ => {
                if let Some(text) = &key.text {
                    write_down(words, text);
                }
            }
        }
    }
}

/// Fills the grid with whatever is to be shown.
pub fn fill(
    table: Res<Table>,
    bench: Res<Bench>,
    library: Res<Library>,
    site: Res<Site>,
    mut grid: ResMut<Grid>,
    mut about: Local<String>,
) {
    let changed = table.is_changed() || bench.is_changed();
    if !changed && !library.is_changed() && !site.is_changed() {
        return;
    }
    let (cells, shape, now) = match (table.on, &bench.editing) {
        (Screen::Decks, _) => {
            let cells = if bench.making {
                someone(bench.side)
            } else {
                decks(&bench, &library, &site)
            };
            let shown = (bench.side, bench.tab, bench.making, &bench.wanted);
            let shape = if bench.tab == Tab::Published {
                PUBLISHED
            } else {
                SHELF
            };
            (cells, shape, format!("{shown:?}"))
        }
        (Screen::Editor, Some(editing)) => {
            let topic = editing.suggested.as_ref().map(|found| found.topic);
            let shown = (&editing.kind, &editing.hidden, &editing.search, topic);
            let (cells, shape) = editing.cells();
            (cells, shape, format!("{:?} {shown:?}", editing.id))
        }
        (Screen::Credits, _) => (credits::cells(), SHELF, "credits".to_owned()),
        _ => (Vec::new(), Shape::default(), String::new()),
    };
    if grid.cells != cells || grid.shape != shape {
        grid.cells = cells;
        grid.shape = shape;
    }
    if *about != now {
        *about = now;
        grid.back_to_top();
        if table.on == Screen::Decks
            && let Some(id) = bench.chosen
        {
            grid.show(Item::Deck(id));
        }
    }
}

fn decks(bench: &Bench, library: &Library, site: &Site) -> Vec<Cell> {
    let new = [
        (Item::New, "New deck", "Pick an identity first"),
        (Item::Paste, "Paste a deck", "A list, or a link to one"),
    ];
    let new = new.map(|(item, name, about)| Cell {
        item,
        front: None,
        chosen: false,
        full: false,
        under: Under::Words {
            name: name.to_owned(),
            stats: Stats::default(),
            about: about.to_owned(),
            warning: false,
        },
    });
    let this_year = this_year();
    let decks = bench.shelved(library, site).into_iter().map(|(id, list)| {
        let published = site.find(id);
        let missing = published.and_then(missing_from);
        let problem = || list.deck.problems().first().map(said_of);
        let problem = missing.or_else(problem);
        let about = || match published {
            Some(deck) => {
                // There is less room beside the sign for a tournament.
                let most = if deck.stats.tournament { 10 } else { 12 };
                let by = cut(deck.by().unwrap_or_default(), most);
                format!("{by}, {}", deck.about_when(this_year))
            }
            None => count(list.size(), "card"),
        };
        Cell {
            item: Item::Deck(id),
            front: Some(identity(&list)),
            chosen: Some(id) == bench.chosen,
            full: false,
            under: Under::Words {
                // The front of the card says whose it is.
                name: short_name(id, &list),
                stats: match (published, &problem) {
                    (Some(deck), None) => deck.stats,
                    _ => Stats::default(),
                },
                warning: problem.is_some(),
                about: problem.map_or_else(about, |said| cut(&said, 28)),
            },
        }
    });
    let new = (bench.tab == Tab::Own).then_some(new);
    new.into_iter().flatten().chain(decks).collect()
}

/// Everyone a deck can be made for.
fn someone(side: Side) -> Vec<Cell> {
    let all = cards::all().iter().filter(|def| {
        matches!(def.card_type, CardType::Identity { .. }) && !def.back && def.side == side
    });
    let mut all: Vec<_> = all.collect();
    all.sort_by_key(|def| (def.faction.is_neutral(), def.faction as usize, def.title));
    let cells = all.into_iter().map(|def| Cell {
        item: Item::Someone(def.id),
        front: Some(def.id),
        chosen: false,
        full: false,
        under: Under::Words {
            name: show::short(def.title).to_owned(),
            stats: Stats::default(),
            about: faction_name(def.faction).unwrap_or("No faction").to_owned(),
            warning: false,
        },
    });
    cells.collect()
}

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

/// That some of its cards are not in the game, if they are not.
fn missing_from(deck: &Published) -> Option<String> {
    let missing = deck.count_missing();
    (missing > 0).then(|| format!("{} not in Icebreach", count(missing, "card")))
}

/// What is wrong with a deck, in a few words.
fn said_of(problem: &DeckProblem) -> String {
    match problem {
        DeckProblem::TooSmall { size, minimum } => {
            format!("{} short", count(minimum - size, "card"))
        }
        DeckProblem::TooMuchInfluence { spent, limit } => {
            format!("{} influence too much", spent - limit)
        }
        DeckProblem::AgendaPoints { points, least } if points < least => {
            let short = (least - points) as usize;
            format!("{} short", count(short, "agenda point"))
        }
        DeckProblem::AgendaPoints { points, least } => {
            let more = (points - least - 1) as usize;
            format!("{} too many", count(more, "agenda point"))
        }
        DeckProblem::TooManyCopies { card, limit, .. } => {
            format!("More than {limit} of {card}")
        }
        DeckProblem::ForeignAgenda(card) => format!("{card} is another faction\u{2019}s"),
        other => other.to_string(),
    }
}

/// Everything on these screens but the grid.
#[derive(Component)]
pub struct Page;

/// Draws the deck and what can be done with it, and what is above the cards.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    bench: Res<Bench>,
    library: Res<Library>,
    site: Res<Site>,
    carried: Res<Carried>,
    grid: Res<Grid>,
    portraits: Res<Portraits>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    mut faces: ResMut<Assets<Face>>,
    mut hexagons: ResMut<Assets<Hexagon>>,
    old: Query<Entity, With<Page>>,
    mut before: Local<Coming>,
) {
    let coming = carried.0.as_ref().map(|load| {
        let editing = bench.editing.as_ref();
        let room = load.out || editing.is_some_and(|editing| editing.has_room_for(load.card));
        (load.card, load.out, load.arrives() && room)
    });
    let changed = table.is_changed()
        || bench.is_changed()
        || library.is_changed()
        || site.is_changed()
        || theme.is_changed()
        || *before != coming;
    if !changed {
        return;
    }
    *before = coming;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let mut pen = Pen {
        letters: &letters,
        theme: *theme,
        faces: &mut faces,
    };
    let (editing, chosen) = match table.on {
        Screen::Decks => (None, bench.chosen),
        Screen::Editor | Screen::Trial => (bench.editing.as_ref(), None),
        _ => return,
    };
    // The place behind is only a backdrop here.
    commands.spawn((
        Page,
        Node {
            width: percent(100),
            height: percent(100),
            ..spot(0.0, 0.0)
        },
        BackgroundColor(PANEL.with_alpha(0.8)),
        GlobalZIndex(5),
        Pickable::IGNORE,
    ));
    let list = match (editing, chosen) {
        (Some(editing), _) => Some((editing.id, &editing.list)),
        (_, Some(id)) => {
            let published = site.find(id).map(|deck| &deck.list);
            let list = library.find(id).or(published);
            list.map(|list| (id, &**list))
        }
        _ => None,
    };
    let published = chosen.and_then(|id| site.find(id));
    let trying = table.on == Screen::Trial;
    commands
        .spawn((
            Page,
            page(Vec2::new(1920.0, 1080.0), 7),
        ))
        .with_children(|page| {
            match editing {
                Some(_) if trying => over(page, 150.0),
                Some(editing) => over_pool(page, editing, grid.cells.len(), &pen),
                None => over_shelf(page, &bench, &pen),
            }
            let published_tab = editing.is_none() && bench.tab == Tab::Published;
            if published_tab {
                over_published(page, &bench, &pen);
            }
            let suggested = editing.filter(|_| !trying);
            let suggested = suggested.and_then(|editing| Some((editing, editing.suggested.as_ref()?)));
            let nothing = suggested
                .filter(|(editing, suggested)| editing.suggestions(suggested).next().is_none());
            if let Some((_, suggested)) = nothing {
                let words = suggested.why_none();
                say(page, words, Some(("All cards", Act::All)), 520.0, &mut pen);
            } else if let Some(notice) = &bench.notice {
                say(page, notice, None, LOW, &mut pen);
            } else if published_tab {
                // The grid is only filled again after this.
                let empty = bench.published(&site).next().is_none();
                how_it_goes(page, &site, empty, &mut pen);
            }
            pen.way_back(page, Pick::Deck(Act::Back));
            // Out of the deck, onto the cards.
            if let Some((_, true, true)) = coming {
                lit_edge(page, PANEL_LEFT);
            }
            page.spawn((
                Node {
                    width: px(PANEL_WIDE),
                    height: px(1080),
                    ..spot(PANEL_LEFT, 0.0)
                },
                BackgroundColor(PANEL.with_alpha(1.0)),
            ))
            .with_children(|panel| {
                if let Some((_, false, true)) = coming {
                    lit_edge(panel, PANEL_WIDE);
                }
                let adding = coming.filter(|(_, out, arrives)| *arrives && !out);
                let adding = adding.map(|(card, ..)| card);
                match list.filter(|_| !bench.making || editing.is_some()) {
                    Some((id, list)) => {
                        let failed = library.failed;
                        who(
                            panel,
                            (id, list),
                            (editing, published),
                            failed,
                            &portraits,
                            &mut hexagons,
                            &letters,
                        );
                        let top = about(panel, list, adding, editing.is_some(), &letters);
                        let compared = editing.and_then(|_| helper::compared(list));
                        // Where what it breaks begins, above the keys.
                        let said = problems_of(list, published).len() as f32 * 29.0;
                        let mut bottom = over_keys(editing.is_some()) - said;
                        // The cards themselves matter more.
                        let room = bottom - COMPARED - 12.0 - top;
                        let compared = compared.filter(|_| can_be_read(list, room));
                        if let (Some(editing), Some(compared)) = (editing, &compared) {
                            bottom -= COMPARED;
                            let top = bottom - 8.0;
                            let identity = editing.identity();
                            let settled = is_settled(list);
                            beside_others(panel, identity, compared, settled, top, &letters);
                        }
                        panel
                            .spawn((spot(22.0, top), Pickable::IGNORE))
                            .with_children(|under| {
                                let beside = Beside {
                                    adding,
                                    loose: editing.is_some() && !trying,
                                    missing: published.map_or(&[], |deck| &deck.missing),
                                };
                                let room = Vec2::new(INSIDE, bottom - 12.0 - top);
                                columns(under, list, room, beside, &letters);
                            });
                        match published {
                            Some(deck) => {
                                let copy = library.copy_of(list);
                                what_to_do_with(panel, deck, copy, &mut pen);
                            }
                            None => {
                                let sure = bench.sure;
                                what_to_do(panel, id, list, editing, trying, sure, &mut pen);
                            }
                        }
                    }
                    None => {
                        let words = if bench.making {
                            "Everyone brings an ability, a smallest deck and influence to spend."
                        } else if bench.tab == Tab::Published {
                            "Decks that people have published. Pick one to see what is in it."
                        } else {
                            "Nothing here yet. Make a new deck, paste one, or copy one that comes with Icebreach."
                        };
                        panel
                            .spawn((
                                Node {
                                    width: px(INSIDE),
                                    ..spot(22.0, 60.0)
                                },
                                Pickable::IGNORE,
                            ))
                            .with_child(letters.text(words, Size::Words, SOFT));
                    }
                }
            });
        });
}

/// A card being dragged: whether out of the deck, and whether that would work.
type Coming = Option<(Name, bool, bool)>;

/// How far down there is room over the keys.
const fn over_keys(editing: bool) -> f32 {
    if editing { 936.0 } else { 842.0 }
}

/// Shows that a card would land inside.
fn lit_edge(parent: &mut ChildSpawnerCommands, wide: f32) {
    parent.spawn((
        Node {
            width: px(wide),
            height: px(1080),
            border: UiRect::all(px(5)),
            ..spot(0.0, 0.0)
        },
        BorderColor::all(LIME),
        Pickable::IGNORE,
    ));
}

/// Dark behind what is above the cards.
fn over(page: &mut ChildSpawnerCommands, high: f32) {
    page.spawn((
        Node {
            width: px(PANEL_LEFT),
            height: px(high),
            ..spot(0.0, 0.0)
        },
        BackgroundColor(PANEL.with_alpha(0.94)),
    ));
}

fn over_shelf(page: &mut ChildSpawnerCommands, bench: &Bench, pen: &Pen) {
    over(page, SHELF.top);
    let words = if bench.making {
        "Who is it for?"
    } else {
        "Decks"
    };
    pen.name_menu(page, words);
    if bench.making {
        return;
    }
    page.spawn(side_by_side(10.0, spot(392.0, 32.0)))
        .with_children(|tabs| {
            for (name, tab, wide) in [
                ("Yours", Tab::Own, 120.0),
                ("Comes with Icebreach", Tab::BuiltIn, 250.0),
                ("NetrunnerDB", Tab::Published, 180.0),
            ] {
                let chosen = tab == bench.tab;
                pen.choice(tabs, name, chosen, wide, Pick::Deck(Act::Tab(tab)));
            }
        });
    page.spawn(side_by_side(12.0, spot(1052.0, 32.0)))
        .with_children(|sides| {
            for (name, side) in [("Runner", Side::Runner), ("Corp", Side::Corp)] {
                let pick = Pick::Deck(Act::Side(side));
                pen.choice(sides, name, side == bench.side, 120.0, pick);
            }
        });
}

/// What to call a faction where there is little room.
pub const fn short(faction: Faction) -> &'static str {
    match faction {
        Faction::HaasBioroid => "HB",
        Faction::WeylandConsortium => "Weyland",
        Faction::NeutralRunner | Faction::NeutralCorp => "Neutral",
        Faction::Anarch => "Anarch",
        Faction::Criminal => "Criminal",
        Faction::Shaper => "Shaper",
        Faction::Jinteki => "Jinteki",
        Faction::Nbn => "NBN",
    }
}

/// The factions of one side, with the neutral cards last.
fn factions_of(side: Side) -> Vec<Faction> {
    let ours = cards::all().iter().filter(|def| def.side == side);
    let mut factions: Vec<_> = ours.map(|def| def.faction).collect();
    factions.sort_by_key(|faction| (faction.is_neutral(), *faction as usize));
    factions.dedup();
    factions
}

/// What of NetrunnerDB is shown.
fn over_published(page: &mut ChildSpawnerCommands, bench: &Bench, pen: &Pen) {
    let wanted = &bench.wanted;
    page.spawn((
        Node {
            width: px(PANEL_LEFT),
            height: px(PUBLISHED.top - SHELF.top),
            ..spot(0.0, SHELF.top)
        },
        BackgroundColor(PANEL.with_alpha(0.94)),
    ));
    page.spawn(side_by_side(10.0, spot(44.0, 152.0)))
        .with_children(|sorts| {
            for (name, sort, wide) in [
                ("Liked lately", Sort::Lately, 150.0),
                ("Most liked", Sort::MostLiked, 140.0),
                ("Newest", Sort::Newest, 120.0),
            ] {
                let pick = Pick::Deck(Act::Sort(sort));
                pen.choice(sorts, name, sort == wanted.sort, wide, pick);
            }
        });
    over_kinds(page, wanted, pen);
    let field = Node {
        width: px(420),
        ..spot(44.0, 96.0)
    };
    let hint = "Type a name, a player or a card";
    search_field(page, field, &wanted.words, hint, true, pen.letters);
    if let Some((who, _)) = wanted.alike {
        let who = show::short(title(who));
        page.spawn(side_by_side(0.0, spot(478.0, 98.0)))
            .with_children(|toggle| {
                let words = format!("Only {}", cut(who, 32));
                let wide = 60.0 + 10.0 * words.chars().count() as f32;
                let colour = pen.theme.runner.clicks;
                pen.toggle(toggle, &words, true, colour, wide, Pick::Deck(Act::Anyone));
            });
        return;
    }
    let factions = factions_of(bench.side);
    let all = std::iter::once(None).chain(factions.into_iter().map(Some));
    page.spawn(side_by_side(8.0, spot(478.0, 98.0)))
        .with_children(|factions| {
            for faction in all {
                let name = faction.map_or("All", short);
                let wide = 45.0 + 10.0 * name.len() as f32;
                let pick = Pick::Deck(Act::Of(faction));
                pen.choice(factions, name, faction == wanted.faction, wide, pick);
            }
        });
}

/// Leaves out decks that nobody took to a tournament, or that can't be played
/// yet.
fn over_kinds(page: &mut ChildSpawnerCommands, wanted: &Wanted, pen: &Pen) {
    page.spawn(side_by_side(16.0, spot(840.0, 152.0)))
        .with_children(|toggles| {
            let colour = pen.theme.runner.clicks;
            let pick = Pick::Deck(Act::Tournament);
            let only = wanted.tournament;
            pen.toggle(toggles, "Tournament decks", only, colour, 230.0, pick);
            let pick = Pick::Deck(Act::Whole);
            let whole = !wanted.incomplete;
            pen.toggle(toggles, "Only cards we have", whole, colour, 240.0, pick);
        });
}

/// How looking for published decks is going, if there is anything to say.
fn how_it_goes(page: &mut ChildSpawnerCommands, site: &Site, empty: bool, pen: &mut Pen) {
    let seen = site.found().count();
    let (words, key) = match (site.state(), empty) {
        (State::Looking, true) => ("Looking on NetrunnerDB\u{2026}".to_owned(), None),
        (State::Looking, _) => ("Looking for more\u{2026}".to_owned(), None),
        (State::Unreachable, true) => {
            let words = "NetrunnerDB did not answer. Your own decks are still here.";
            (words.to_owned(), Some("Try again"))
        }
        (State::Unreachable, _) => {
            let words = "NetrunnerDB did not answer. These are from before.";
            (words.to_owned(), Some("Try again"))
        }
        (State::Tired, _) => {
            let words = format!("Nothing more in the last {}.", count(seen, "deck"));
            (words, Some("Look further"))
        }
        (State::All, true) => ("Nobody has published a deck like that.".to_owned(), None),
        _ => return,
    };
    let top = if empty { 520.0 } else { LOW };
    say(page, &words, key.map(|key| (key, Act::LookOn)), top, pen);
}

/// Where something is said below the cards.
const LOW: f32 = 990.0;

/// Says something over the cards, with a key for what can be done about it.
fn say(
    page: &mut ChildSpawnerCommands,
    words: &str,
    key: Option<(&str, Act)>,
    top: f32,
    pen: &mut Pen,
) {
    let node = Node {
        width: px(PANEL_LEFT),
        justify_content: JustifyContent::Center,
        ..spot(0.0, top)
    };
    page.spawn(side_by_side(0.0, node)).with_children(|line| {
        line.spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: px(18),
                min_height: px(74),
                padding: UiRect::axes(px(24), px(6)),
                border_radius: BorderRadius::all(px(7)),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(0.94)),
            Pickable::IGNORE,
        ))
        .with_children(|line| {
            line.spawn(pen.letters.text(words, Size::Words, INK));
            if let Some((key, act)) = key {
                pen.key(line, key, &[], Look::Dark, Some(Pick::Deck(act)));
            }
        });
    });
}

/// Where what is typed shows up. It is `lit` while letters go there.
fn search_field(
    page: &mut ChildSpawnerCommands,
    node: Node,
    words: &str,
    hint: &str,
    lit: bool,
    l: &Letters,
) {
    page.spawn((
        Node {
            height: px(46),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(16)),
            border: UiRect::bottom(px(3)),
            overflow: Overflow::clip(),
            ..node
        },
        BackgroundColor(PANEL),
        BorderColor::all(light(TEAL).with_alpha(if lit { 1.0 } else { 0.3 })),
        Pickable::IGNORE,
    ))
    .with_children(|field| {
        let (words, colour) = if words.is_empty() {
            (hint.to_owned(), SOFT)
        } else {
            (format!("{words}|"), INK)
        };
        field.spawn((l.text(&words, Size::Words, colour), TextLayout::no_wrap()));
    });
}

fn over_pool(page: &mut ChildSpawnerCommands, editing: &Editing, found: usize, pen: &Pen) {
    over(page, POOL.top);
    let l = pen.letters;
    let field = Node {
        width: px(410),
        ..spot(BESIDE_BACK, 29.0)
    };
    let naming = editing.naming.is_some();
    let hint = "Type to find a card";
    search_field(page, field, &editing.search, hint, !naming, l);
    let side = editing.identity().side;
    let factions = factions_of(side);
    let wide = 680.0 / factions.len() as f32 - 10.0;
    page.spawn(side_by_side(10.0, spot(642.0, 31.0)))
        .with_children(|toggles| {
            for faction in factions {
                let there = !editing.hidden.contains(&faction);
                let pick = Pick::Deck(Act::Hide(faction));
                pen.toggle(
                    toggles,
                    short(faction),
                    there,
                    colour_of(faction),
                    wide,
                    pick,
                );
            }
        });
    if let Some(suggested) = &editing.suggested {
        over_suggested(page, suggested, &editing.list, pen);
        return;
    }
    page.spawn(side_by_side(10.0, spot(44.0, 92.0)))
        .with_children(|kinds| {
            let ours = |kind: &&str| {
                let mut all = cards::all().iter();
                all.any(|def| def.side == side && kind_of(def) == *kind)
            };
            let all = std::iter::once(None).chain(KINDS.into_iter().filter(ours).map(Some));
            for kind in all {
                let name = kind.unwrap_or("Everything");
                let pick = Pick::Deck(Act::Kind(kind));
                pen.choice(kinds, name, kind == editing.kind, 150.0, pick);
            }
        });
    let found = count(found, "card");
    page.spawn(side_by_side(0.0, spot(1200.0, 100.0)))
        .with_child(l.text(&found, Size::Words, SOFT));
}

/// Whose deck it is, and what it is called.
fn who(
    panel: &mut ChildSpawnerCommands,
    (id, list): (DeckId, &Decklist),
    (editing, published): (Option<&Editing>, Option<&Published>),
    failed: bool,
    portraits: &Portraits,
    hexagons: &mut Assets<Hexagon>,
    l: &Letters,
) {
    /// The room beside the portrait.
    const WORDS: f32 = INSIDE - 116.0;
    let name = identity(list);
    portrait(panel, name, (74.0, 78.0), 54.0, portraits, hexagons);
    let naming = editing.and_then(|editing| editing.naming.as_ref());
    panel
        .spawn((
            Node {
                width: px(WORDS),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Start,
                row_gap: px(4),
                ..spot(138.0, 32.0)
            },
            Pickable::IGNORE,
        ))
        .with_children(|words| {
            let called = match naming {
                Some(new) => format!("{new}|"),
                None => short_name(id, list),
            };
            let colour = if naming.is_some() { LIME } else { INK };
            let mut field = words.spawn((
                Node {
                    max_width: percent(100),
                    min_width: px(200),
                    padding: UiRect::bottom(px(3)),
                    border: UiRect::bottom(px(if editing.is_some() { 3 } else { 0 })),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BorderColor::all(if naming.is_some() { LIME } else { light(TEAL) }),
            ));
            field.with_child((
                l.text(&fitted(&called, Size::Figure, WORDS), Size::Figure, colour),
                TextLayout::no_wrap(),
            ));
            if editing.is_some() {
                field.insert(Hovered(false));
                picked_by(&mut field, Pick::Deck(Act::Rename));
            } else {
                field.insert(Pickable::IGNORE);
            }
            words.spawn(l.text(&cut(title(name), 52), Size::Small, SOFT));
            if naming.is_some() {
                words.spawn(l.text("Enter keeps the name", Size::Small, SOFT));
                return;
            }
            let published = published.filter(|_| !failed && editing.is_none());
            words
                .spawn(side_by_side(18.0, Node::default()))
                .with_children(|line| {
                    if failed {
                        line.spawn(l.text("This could not be saved", Size::Small, WARNING));
                    } else if editing.is_some() {
                        line.spawn(l.text("Kept as you go", Size::Small, SOFT));
                        link(line, "Decks like this", Act::Alike, (INK, light(TEAL)), l);
                    } else if let Some(deck) = published {
                        let by = match (deck.by(), deck.day()) {
                            (None, _) => "Pasted just now".to_owned(),
                            (Some(by), day) if day.is_empty() => format!("By {}", cut(by, 18)),
                            (Some(by), day) => format!("By {}, {day}", cut(by, 18)),
                        };
                        line.spawn(l.text(&by, Size::Small, SOFT));
                    } else if let Some(source) = &list.source {
                        // It may have been changed a lot since.
                        let from = format!("From a deck by {}", cut(&source.by, 20));
                        link(line, &from, Act::OpenPage, (INK, light(TEAL)), l);
                    }
                    link(line, "Copy as text", Act::CopyText, (INK, light(TEAL)), l);
                });
            if let Some(deck) = published.filter(|deck| deck.by().is_some()) {
                words
                    .spawn(side_by_side(6.0, Node::default()))
                    .with_children(|line| l.made_of(line, deck.stats));
            }
        });
}

/// Words that can be clicked, with a line under them as a deck's name has.
pub fn link(
    parent: &mut ChildSpawnerCommands,
    words: &str,
    act: Act,
    (colour, under): (Color, Color),
    l: &Letters,
) {
    let mut link = parent.spawn((
        Node {
            border: UiRect::bottom(px(2)),
            ..default()
        },
        BorderColor::all(under),
        Link { colour, under },
        Hovered(false),
    ));
    link.with_child(l.text(words, Size::Small, colour))
        .observe(pointed_at)
        .observe(left_alone);
    picked_by(&mut link, Pick::Deck(act));
}

/// The colours of a link that is not pointed at.
#[derive(Component)]
pub struct Link {
    colour: Color,
    under: Color,
}

/// Lights links up while they are pointed at, as lines and keys are.
pub fn light_links(
    mut links: Query<(&Link, &Hovered, &Children, &mut BorderColor), Changed<Hovered>>,
    mut words: Query<&mut TextColor>,
) {
    for (link, hovered, inside, mut under) in &mut links {
        let (colour, line) = if hovered.0 {
            (LIME, LIME)
        } else {
            (link.colour, link.under)
        };
        *under = BorderColor::all(line);
        let mut words = words.iter_many_mut(inside);
        while let Some(Ok(mut word)) = words.fetch_next() {
            word.0 = colour;
        }
    }
}

/// Where the measures begin, and how far apart they are.
const MEASURES: f32 = 156.0;
const MEASURE: f32 = 52.0;

/// How much of everything there is and has to be, and what it would be with one
/// more card.
/// Returns where they end.
fn about(
    panel: &mut ChildSpawnerCommands,
    list: &Decklist,
    adding: Option<Name>,
    editing: bool,
    l: &Letters,
) -> f32 {
    let identity = cards::find(&list.deck.identity).expect("every deck has one");
    let adding = adding.and_then(cards::find);
    let CardType::Identity { minimum_deck_size } = identity.card_type else {
        return MEASURES;
    };
    let size = list.size();
    let mut top = MEASURES;
    let mut line = |panel: &mut ChildSpawnerCommands, name: &str, said: String, bad: bool| {
        let node = Node {
            width: px(INSIDE),
            justify_content: JustifyContent::SpaceBetween,
            ..spot(22.0, top)
        };
        panel.spawn(side_by_side(0.0, node)).with_children(|row| {
            row.spawn(l.text(name, Size::Words, SOFT));
            let colour = if bad { WARNING } else { INK };
            row.spawn(l.text(&said, Size::Words, colour));
        });
        let under = top + 29.0;
        top += MEASURE;
        under
    };
    let colour = accent(identity.id).into();
    let said = if size > minimum_deck_size {
        format!("{size}, needs {minimum_deck_size}")
    } else {
        format!("{size} of {minimum_deck_size}")
    };
    let short = size < minimum_deck_size;
    let y = line(panel, "Cards", said, short);
    let more = usize::from(adding.is_some());
    let filled = if short { WARNING } else { colour };
    bar(panel, y, size, more, minimum_deck_size, filled);

    let (spent, limit) = list.influence();
    let said = match limit {
        Some(limit) => format!("{spent} of {limit}"),
        None => format!("{spent}, no limit"),
    };
    let over = limit.is_some_and(|limit| spent > limit);
    let y = line(panel, "Influence", said, over);
    let more = adding.map_or(0, |def| list.influence_of(def));
    panel
        .spawn(side_by_side(8.0, spot(22.0, y)))
        .with_children(|dots| {
            let limit = limit.unwrap_or(spent);
            // More than these would run into the edge.
            for number in 0..limit.max(spent + more).min(26) {
                let colour = match number {
                    _ if number >= spent + more => SOFT.with_alpha(0.25),
                    _ if number >= limit => WARNING,
                    _ if number >= spent => LIME,
                    _ => INK,
                };
                dots.spawn(dot(12.0, colour));
            }
        });

    let subtypes = |wanted: Subtype| {
        let cards = list.deck.cards.iter();
        let ours = cards.filter(move |(id, _)| cards::find(id).is_some_and(|def| def.is(wanted)));
        ours.map(|(_, copies)| copies).sum::<usize>()
    };
    let mut each = Vec::new();
    let ice = if identity.side == Side::Corp {
        "ICE"
    } else {
        "Breaks"
    };
    each.push((ice.to_owned(), SOFT, None));
    if identity.side == Side::Corp {
        let points: u32 = list
            .deck
            .cards
            .iter()
            .filter_map(|(id, copies)| Some((cards::find(id)?.points(), *copies)))
            .map(|(points, copies)| points * u32::try_from(copies).unwrap_or(0))
            .sum();
        let least = agenda_points_for(size.max(minimum_deck_size));
        let said = format!("{points}, needs {least} or {}", least + 1);
        let bad = !(least..=least + 1).contains(&points);
        let y = line(panel, "Agenda points", said, bad);
        let more = adding.map_or(0, CardDef::points);
        let filled = if bad { WARNING } else { colour };
        bar(
            panel,
            y,
            points as usize,
            more as usize,
            least as usize + 1,
            filled,
        );
        for (name, subtype) in [
            ("Barrier", Subtype::Barrier),
            ("Code gate", Subtype::CodeGate),
            ("Sentry", Subtype::Sentry),
        ] {
            let more = adding.is_some_and(|def| def.is(subtype));
            let number = subtypes(subtype) + usize::from(more);
            each.push((
                format!("{name} {number}"),
                if more { LIME } else { INK },
                None,
            ));
        }
    } else {
        for (name, kind) in [
            ("Barrier", IceKind::Barrier),
            ("Code gate", IceKind::CodeGate),
            ("Sentry", IceKind::Sentry),
        ] {
            let mut lacks = None;
            let (tick, colour) = if has_breaker(list, kind) {
                ("\u{2713} ", INK)
            } else if adding.is_some_and(|def| is_breaker(def, kind)) {
                ("\u{2713} ", LIME)
            } else if editing {
                lacks = Some(Act::Suggest(Topic::More(Need::Breaks(kind))));
                ("", if is_settled(list) { WARNING } else { SOFT })
            } else {
                ("", SOFT.with_alpha(0.5))
            };
            each.push((format!("{tick}{name}"), colour, lacks));
        }
    }
    let node = Node {
        width: px(INSIDE),
        justify_content: JustifyContent::SpaceBetween,
        ..spot(22.0, top)
    };
    panel.spawn(side_by_side(0.0, node)).with_children(|row| {
        for (words, colour, act) in each {
            let mut word = row.spawn(Pickable::IGNORE);
            word.insert(Node {
                border: UiRect::bottom(px(if act.is_some() { 2 } else { 0 })),
                ..default()
            });
            word.insert(BorderColor::all(colour));
            word.with_child(l.text(&words, Size::Words, colour));
            if let Some(act) = act {
                word.insert((Pickable::default(), Hovered(false)));
                picked_by(&mut word, Pick::Deck(act));
            }
        }
    });
    top + 44.0
}

/// Whether there is enough in a deck to say what it lacks.
fn is_settled(list: &Decklist) -> bool {
    let identity = cards::find(&list.deck.identity);
    identity.is_some_and(|def| match def.card_type {
        CardType::Identity { minimum_deck_size } => 2 * list.size() >= minimum_deck_size,
        _ => false,
    })
}

fn bar(
    panel: &mut ChildSpawnerCommands,
    top: f32,
    there: usize,
    more: usize,
    most: usize,
    colour: Color,
) {
    let part = |amount: usize| percent((amount as f32 / most.max(1) as f32).min(1.0) * 100.0);
    let node = |width| Node {
        width,
        height: px(8),
        border_radius: BorderRadius::MAX,
        ..spot(0.0, 0.0)
    };
    panel
        .spawn((
            Node {
                left: px(22),
                top: px(top + 2.0),
                ..node(px(INSIDE))
            },
            BackgroundColor(SOFT.with_alpha(0.16)),
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            for (amount, colour) in [(there + more, LIME), (there, colour)] {
                bar.spawn((
                    node(part(amount)),
                    BackgroundColor(colour),
                    Pickable::IGNORE,
                ));
            }
        });
}

/// What the deck breaks, in no more lines than there is room for.
fn problems_of(list: &Decklist, published: Option<&Published>) -> Vec<String> {
    const MOST: usize = 3;
    let mut problems = list.deck.problems();
    let small = |problem: &DeckProblem| matches!(problem, DeckProblem::TooSmall { .. });
    if problems.iter().any(small) {
        // How many points it needs depends on its size, which is not settled yet.
        problems.retain(|problem| !matches!(problem, DeckProblem::AgendaPoints { .. }));
    }
    let lines = problems.iter().map(|problem| cut(&said_of(problem), 46));
    let missing = published.and_then(missing_from);
    let mut lines: Vec<_> = missing.into_iter().chain(lines).collect();
    if lines.len() > MOST {
        let more = lines.len() - (MOST - 1);
        lines.truncate(MOST - 1);
        lines.push(format!("And {more} more"));
    }
    lines
}

/// Says it just above here, in no more lines than there are.
fn say_problems(panel: &mut ChildSpawnerCommands, lines: &[String], bottom: f32, l: &Letters) {
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(2),
                padding: UiRect::left(px(14)),
                border: UiRect::left(px(if lines.is_empty() { 0 } else { 5 })),
                bottom: px(1080.0 - bottom),
                left: px(22),
                position_type: PositionType::Absolute,
                ..default()
            },
            BorderColor::all(WARNING),
            Pickable::IGNORE,
        ))
        .with_children(|said| {
            for line in lines {
                said.spawn(l.text(line, Size::Words, WARNING));
            }
        });
}

/// What playing with a deck is called.
fn play_words(list: &Decklist, you: Side) -> &'static str {
    if side_of(list) == you {
        "Play this deck"
    } else {
        "Play against it"
    }
}

fn large_key(panel: &mut ChildSpawnerCommands, words: &str, pick: Pick, pen: &mut Pen) {
    let large = Vec2::new(INSIDE, 92.0);
    panel
        .spawn(side_by_side(0.0, spot(22.0, 862.0)))
        .with_children(|keys| pen.wide_key(keys, words, None, Look::Main, large, pick));
}

/// A key no wider than its words, as there can be several beside each other.
fn small_key(keys: &mut ChildSpawnerCommands, words: &str, pick: Pick, pen: &mut Pen) {
    let key = pen.key(keys, words, &[], Look::Dark, Some(pick));
    let mut key = keys.commands_mut().entity(key);
    key.entry::<Node>()
        .and_modify(|mut node| node.min_width = px(0));
}

/// What a published deck breaks, and the keys. `copy` is the player's own.
fn what_to_do_with(
    panel: &mut ChildSpawnerCommands,
    deck: &Published,
    copy: Option<DeckId>,
    pen: &mut Pen,
) {
    let id = deck.id();
    let lines = problems_of(&deck.list, Some(deck));
    say_problems(panel, &lines, over_keys(false), pen.letters);
    let (words, then) = if lines.is_empty() {
        (play_words(&deck.list, pen.theme.you), Then::Play)
    } else {
        ("Finish it", Then::Edit)
    };
    large_key(panel, words, Pick::Deck(Act::Keep(id, then)), pen);
    let node = Node {
        width: px(INSIDE),
        height: px(96),
        justify_content: JustifyContent::SpaceBetween,
        ..spot(22.0, 958.0)
    };
    panel.spawn(side_by_side(0.0, node)).with_children(|keys| {
        let small = match copy {
            None => Some(("Keep a copy", Then::Stay)),
            // The large key does that already.
            Some(_) if then == Then::Edit => None,
            Some(_) => Some(("Edit your copy", Then::Edit)),
        };
        if let Some((words, then)) = small {
            small_key(keys, words, Pick::Deck(Act::Keep(id, then)), pen);
        }
        if deck.by().is_some() {
            small_key(keys, "See its page", Pick::Deck(Act::OpenPage), pen);
        }
    });
}

/// What the deck breaks, and the keys.
fn what_to_do(
    panel: &mut ChildSpawnerCommands,
    id: DeckId,
    list: &Decklist,
    editing: Option<&Editing>,
    trying: bool,
    sure: bool,
    pen: &mut Pen,
) {
    let lines = problems_of(list, None);
    say_problems(panel, &lines, over_keys(editing.is_some()), pen.letters);
    let node = Node {
        width: px(INSIDE),
        height: px(96),
        justify_content: if editing.is_some() {
            JustifyContent::End
        } else {
            JustifyContent::SpaceBetween
        },
        ..spot(22.0, 958.0)
    };
    let ready = lines.is_empty();
    let play = play_words(list, pen.theme.you);
    match (editing, ready) {
        (Some(_), _) => {
            panel
                .spawn(side_by_side(0.0, spot(22.0, 958.0)))
                .with_children(|keys| {
                    let (look, pick) = if ready {
                        (Look::Main, Some(Pick::Go(Go::Play(id))))
                    } else {
                        (Look::Dark, None)
                    };
                    pen.key(keys, play, &[], look, pick);
                });
        }
        (None, ready) => {
            let (words, pick) = if ready {
                (play, Pick::Go(Go::Play(id)))
            } else {
                ("Finish it", Pick::Go(Go::Edit(id)))
            };
            large_key(panel, words, pick, pen);
        }
    }
    // The deck is only changed next to the cards.
    if trying {
        return;
    }
    panel.spawn(side_by_side(0.0, node)).with_children(|keys| {
        let mut small = |words, pick| small_key(keys, words, pick, pen);
        match editing {
            Some(editing) => {
                if !editing.before.is_empty() {
                    small("Undo", Pick::Deck(Act::Undo));
                }
                if ready {
                    small("Test it", Pick::Deck(Act::Trial(Do::Open)));
                }
            }
            None if id.is_own() => {
                if ready {
                    small("Edit", Pick::Go(Go::Edit(id)));
                }
                small("Duplicate", Pick::Deck(Act::Copy(id)));
                let words = if sure { "Sure?" } else { "Delete" };
                small(words, Pick::Deck(Act::Delete(id)));
            }
            None => small("Edit a copy", Pick::Go(Go::Edit(id))),
        }
    });
}

#[cfg(test)]
mod tests {
    use icebreach_play::Matchup;

    use super::*;
    use crate::netrunnerdb::tests::with_a_deck;

    fn editing(list: &Decklist) -> (Bench, Library) {
        let mut library = Library::new(None);
        let id = library.add(list.clone());
        let mut bench = Bench::default();
        bench.edit(id, &mut library);
        (bench, library)
    }

    fn app(bench: Bench, library: Library) -> App {
        let table = Table::empty(
            Screen::Editor,
            Side::Runner,
            Matchup::STARTER.players(),
            false,
        );
        let mut app = App::new();
        app.insert_resource(bench)
            .insert_resource(library)
            .insert_resource(Site::new(None))
            .insert_resource(table)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Grid>()
            .init_resource::<Clipboard>()
            .add_message::<KeyboardInput>()
            .add_message::<Pick>()
            .add_systems(Update, (type_in, act, fill).chain());
        app
    }

    fn doing(app: &mut App, acts: &[Act]) {
        for act in acts {
            app.world_mut().write_message(Pick::Deck(*act));
            app.update();
        }
    }

    fn list(app: &App) -> &Decklist {
        let editing = app.world().resource::<Bench>().editing.as_ref();
        &editing.expect("a deck is being changed").list
    }

    #[test]
    fn a_deck_is_made_from_nothing_and_kept() {
        let mut app = app(Bench::default(), Library::new(None));
        let loup = "rene_loup_arcemont_party_animal";
        let gamble = "sure_gamble";
        doing(&mut app, &[Act::New, Act::Begin(loup)]);
        assert_eq!(app.world().resource::<Table>().on, Screen::Editor);
        // No more than three.
        doing(&mut app, &[Act::Add(gamble); 5]);
        assert_eq!(list(&app).copies_of(gamble), 3);
        doing(&mut app, &[Act::Remove(gamble)]);
        let kept = |app: &App| {
            let library = app.world().resource::<Library>();
            let (_, list) = library.own(Side::Runner).next().expect("it was kept");
            list
        };
        assert_eq!(*kept(&app), *list(&app));
        assert_eq!(kept(&app).copies_of(gamble), 2);
        doing(&mut app, &[Act::Undo]);
        assert_eq!(kept(&app).copies_of(gamble), 3);
        // Nothing for the other side gets in, nor anyone else's agendas.
        doing(&mut app, &[Act::Add("hedge_fund"), Act::Add(loup)]);
        assert_eq!(list(&app).size(), 3);
        doing(&mut app, &[Act::Undo, Act::Undo, Act::Undo, Act::Undo]);
        assert_eq!(list(&app).size(), 0);
    }

    #[test]
    fn a_deck_that_comes_with_the_game_is_never_changed() {
        let mut library = Library::new(None);
        let (id, before) = library
            .built_in(Side::Runner)
            .next()
            .expect("there are some");
        let mut bench = Bench::default();
        bench.edit(id, &mut library);
        let card = cards::find(&before.deck.cards[0].0)
            .expect("it is a card")
            .id;
        let mut app = app(bench, library);
        doing(&mut app, &[Act::Remove(card)]);
        let library = app.world().resource::<Library>();
        assert_eq!(library.find(id), Some(&before));
        let (_, own) = library.own(Side::Runner).next().expect("a copy was made");
        assert_eq!(own.size(), before.size() - 1);
    }

    #[test]
    fn a_published_deck_is_played_as_a_copy_of_ones_own() {
        let list = Matchup::ANARCH_AGAINST_WEYLAND.runner();
        let (site, id) = with_a_deck(list, &[]);
        let bench = Bench {
            tab: Tab::Published,
            ..Bench::default()
        };
        let mut app = app(bench, Library::new(None));
        app.insert_resource(site);
        app.world_mut().resource_mut::<Table>().on = Screen::Decks;
        doing(&mut app, &[Act::Whole]);
        let shown = &app.world().resource::<Grid>().cells;
        assert_eq!(shown[0].item, Item::Deck(id));
        assert_eq!(app.world().resource::<Bench>().chosen, Some(id));
        // However often it is asked for, there is one copy.
        let keep = Act::Keep(id, Then::Stay);
        doing(&mut app, &[keep, keep, Act::Keep(id, Then::Play)]);
        let library = app.world().resource::<Library>();
        let own: Vec<_> = library.own(Side::Runner).collect();
        assert_eq!(own.len(), 1);
        assert!(own[0].1.is_same(list));
        let mut picks = app.world_mut().resource_mut::<Messages<Pick>>();
        let play = |pick| matches!(pick, Pick::Go(Go::Play(id)) if id == own[0].0);
        assert!(picks.drain().any(play));
    }

    #[test]
    fn a_deck_that_was_pasted_is_looked_at_before_it_is_kept() {
        let corp = Matchup::STARTER.corp();
        let missing = [("Black Lotus".to_owned(), 2)];
        let text = as_text(corp, &missing);
        let mut site = Site::new(None);
        let paste = site.paste(&text);
        let mut bench = Bench::default();
        bench.take_in(paste, &site);
        assert_eq!(bench.side, Side::Corp);
        let library = Library::new(None);
        let (list, left_out) = bench.listed(&library, &site).expect("it is listed");
        assert_eq!(list.written(), corp.written());
        assert_eq!(left_out, missing);
        // It goes out as it came in.
        assert_eq!(as_text(list, left_out), text);

        let keep = Act::Keep(bench.chosen.expect("it is listed"), Then::Stay);
        let mut app = app(bench, library);
        app.insert_resource(site);
        app.world_mut().resource_mut::<Table>().on = Screen::Decks;
        assert_eq!(app.world().resource::<Library>().own(Side::Corp).count(), 0);
        doing(&mut app, &[keep]);
        let bench = app.world().resource::<Bench>();
        assert!(bench.chosen.is_some_and(DeckId::is_own));

        let mut bench = Bench::default();
        bench.take_in(Paste::Nothing, &Site::new(None));
        assert!(bench.notice.is_some() && bench.chosen.is_none());
    }

    #[test]
    fn decks_like_the_one_being_changed_are_looked_for_and_left_again() {
        let list = Matchup::STARTER.runner();
        let (bench, library) = editing(list);
        let mut app = app(bench, library);
        doing(&mut app, &[Act::Alike]);
        assert_eq!(app.world().resource::<Table>().on, Screen::Decks);
        let wanted = |app: &App| app.world().resource::<Bench>().wanted.alike;
        let (who, deck) = wanted(&app).expect("it looks for somebody");
        assert_eq!(who, list.deck.identity);
        // Back leads to the deck.
        doing(&mut app, &[Act::Back]);
        let mut picks = app.world_mut().resource_mut::<Messages<Pick>>();
        assert!(
            picks
                .drain()
                .any(|pick| matches!(pick, Pick::Go(Go::Edit(id)) if id == deck))
        );
        doing(&mut app, &[Act::Anyone]);
        assert_eq!(wanted(&app), None);
    }

    #[test]
    fn a_kept_deck_remembers_who_published_it() {
        let (site, id) = with_a_deck(Matchup::STARTER.runner(), &[]);
        let mut app = app(Bench::default(), Library::new(None));
        app.insert_resource(site);
        doing(&mut app, &[Act::Keep(id, Then::Stay)]);
        let library = app.world().resource::<Library>();
        let (_, list) = library.own(Side::Runner).next().expect("it was kept");
        assert_eq!(list.source.as_ref().expect("somebody did").by, "Someone");
    }

    #[test]
    fn only_one_line_is_written_down() {
        let mut words = "sure".to_owned();
        write_down(&mut words, " gam\nble");
        assert_eq!(words, "sure gam");
        write_down(&mut words, &"\u{101}".repeat(99));
        assert_eq!(words.chars().count(), 40);
    }

    #[test]
    fn another_order_begins_with_another_deck() {
        let (_, id) = with_a_deck(Matchup::STARTER.runner(), &[]);
        let bench = Bench {
            tab: Tab::Published,
            chosen: Some(id),
            ..Bench::default()
        };
        let mut app = app(bench, Library::new(None));
        doing(&mut app, &[Act::Sort(Sort::Lately)]);
        let chosen = |app: &App| app.world().resource::<Bench>().chosen;
        assert_eq!(chosen(&app), Some(id));
        doing(&mut app, &[Act::Sort(Sort::MostLiked)]);
        assert_ne!(chosen(&app), Some(id));
    }

    #[test]
    fn decks_with_cards_that_are_not_there_are_only_shown_when_asked_for() {
        let list = Matchup::ANARCH_AGAINST_WEYLAND.runner();
        let (site, id) = with_a_deck(list, &[("Black Lotus", 2)]);
        let library = Library::new(None);
        let mut bench = Bench {
            tab: Tab::Published,
            ..Bench::default()
        };
        assert!(decks(&bench, &library, &site).is_empty());
        bench.wanted.incomplete = true;
        assert_eq!(decks(&bench, &library, &site).len(), 1);
        let lines = problems_of(list, site.find(id));
        assert_eq!(lines, ["2 cards not in Icebreach"]);
    }

    #[test]
    fn nothing_changes_a_deck_that_was_left() {
        let (bench, library) = editing(Matchup::STARTER.runner());
        let mut app = app(bench, library);
        doing(&mut app, &[Act::Back, Act::Add("sure_gamble"), Act::Undo]);
        let library = app.world().resource::<Library>();
        let (_, kept) = library.own(Side::Runner).next().expect("it is there");
        assert_eq!(*kept, *Matchup::STARTER.players().runner);
    }

    #[test]
    fn deleting_has_to_be_asked_for_twice() {
        let (bench, library) = editing(Matchup::STARTER.runner());
        let id = bench.chosen.expect("it was just made");
        let mut app = app(bench, library);
        let there = |app: &App| app.world().resource::<Library>().find(id).is_some();
        // Doing anything else in between begins again.
        doing(
            &mut app,
            &[Act::Delete(id), Act::Choose(id), Act::Delete(id)],
        );
        assert!(there(&app));
        doing(&mut app, &[Act::Delete(id)]);
        assert!(!there(&app));
    }

    #[test]
    fn typing_looks_for_a_card_and_names_the_deck() {
        let (bench, library) = editing(Matchup::STARTER.runner());
        let mut app = app(bench, library);
        let press = |app: &mut App, key: Key, text: Option<&str>| {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::KeyA,
                logical_key: key,
                state: ButtonState::Pressed,
                text: text.map(Into::into),
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
        };
        let write = |app: &mut App, words: &str| {
            for letter in words.chars() {
                let letter = letter.to_string();
                press(app, Key::Character((&*letter).into()), Some(&letter));
            }
        };
        write(&mut app, "sure gam");
        let first = app.world().resource::<Grid>().cells[0].item;
        assert_eq!(first, Item::Card("sure_gamble"));
        assert!(app.world_mut().resource_mut::<Bench>().stop());

        doing(&mut app, &[Act::Rename]);
        for _ in 0..60 {
            press(&mut app, Key::Backspace, None);
        }
        write(&mut app, "Mine");
        press(&mut app, Key::Enter, Some("\r"));
        app.update();
        assert_eq!(list(&app).name, "Mine");
        // A deck always has a name.
        doing(&mut app, &[Act::Rename]);
        for _ in 0..60 {
            press(&mut app, Key::Backspace, None);
        }
        press(&mut app, Key::Enter, Some("\r"));
        app.update();
        assert_eq!(list(&app).name, "Mine");
        // Going back keeps what was typed.
        doing(&mut app, &[Act::Rename]);
        write(&mut app, " too");
        doing(&mut app, &[Act::Back]);
        let library = app.world().resource::<Library>();
        let (_, kept) = library.own(Side::Runner).next().expect("it was kept");
        assert_eq!(kept.name, "Mine too");
        assert!(!app.world_mut().resource_mut::<Bench>().stop());
    }

    #[test]
    fn every_card_can_be_found_by_its_name_and_only_where_it_may_go() {
        for matchup in [Matchup::STARTER, Matchup::ANARCH_AGAINST_WEYLAND] {
            for deck in [matchup.corp(), matchup.runner()] {
                let (mut bench, _) = editing(deck);
                let editing = bench.editing.as_mut().expect("it is being changed");
                let pool = editing.pool();
                for (card, _) in &deck.deck.cards {
                    assert!(pool.iter().any(|def| def.id == card), "{card}");
                }
                let side = side_of(deck);
                assert!(pool.iter().all(|def| def.side == side));
                for def in pool.into_iter().step_by(9) {
                    editing.search = def.title.to_uppercase();
                    assert_eq!(editing.pool()[0].id, def.id);
                }
                editing.search = "no card says this".to_owned();
                assert!(editing.pool().is_empty());
            }
        }
    }

    #[test]
    fn beginnings_of_words_are_found_before_their_ends() {
        let (mut bench, _) = editing(Matchup::ANARCH_AGAINST_WEYLAND.corp());
        let editing = bench.editing.as_mut().expect("it is being changed");
        editing.search = "ice".to_owned();
        let pool = editing.pool();
        let place = |id: &str| pool.iter().position(|def| def.id == id);
        assert!(
            place("palisade").expect("it is ice") < place("offworld_office").expect("it ends so")
        );
        editing.search = "space".to_owned();
        assert!(editing.pool().iter().any(|def| def.id == "whitespace"));
    }

    #[test]
    fn hiding_a_faction_and_picking_a_kind_leave_the_others_out() {
        let (mut bench, _) = editing(Matchup::ANARCH_AGAINST_WEYLAND.runner());
        let editing = bench.editing.as_mut().expect("it is being changed");
        assert_eq!(editing.pool()[0].faction, Faction::Anarch);
        editing.kind = Some("Icebreaker");
        editing.hidden = vec![Faction::Anarch, Faction::NeutralRunner];
        let pool = editing.pool();
        assert!(!pool.is_empty());
        for def in pool {
            assert!(def.is_icebreaker());
            assert!(matches!(def.faction, Faction::Criminal | Faction::Shaper));
        }
    }

    #[test]
    fn suggestions_are_shown_until_they_are_left() {
        let (bench, library) = editing(Matchup::ANARCH_AGAINST_WEYLAND.runner());
        let mut app = app(bench, library);
        app.update();
        let items = |app: &App| -> Vec<Item> {
            let cells = &app.world().resource::<Grid>().cells;
            cells.iter().map(|cell| cell.item).collect()
        };
        let all = items(&app);
        let often = Topic::With {
            card: "fermenter",
            rarely: false,
        };
        doing(&mut app, &[Act::Suggest(often)]);
        let found = items(&app);
        assert_eq!(found[0], Item::Card("fermenter"));
        assert!(found.contains(&Item::Card("cookbook")) && found.len() < all.len());
        assert_eq!(app.world().resource::<Grid>().shape, SUGGESTED);
        // They stay where they are as cards go in and out.
        doing(
            &mut app,
            &[Act::Remove("fermenter"), Act::Add("verbal_plasticity")],
        );
        assert_eq!(items(&app), found);
        // Factions can be left out of them too.
        doing(&mut app, &[Act::Hide(Faction::Anarch)]);
        assert!(!items(&app).contains(&Item::Card("cookbook")));
        doing(&mut app, &[Act::Hide(Faction::Anarch), Act::Back]);
        assert_eq!(items(&app), all);
        assert_eq!(app.world().resource::<Table>().on, Screen::Editor);

        let sentries = Topic::More(Need::Breaks(IceKind::Sentry));
        doing(&mut app, &[Act::Suggest(sentries)]);
        assert!(items(&app).contains(&Item::Card("botulus")));
        assert!(app.world_mut().resource_mut::<Bench>().stop());
        app.update();
        assert_eq!(items(&app), all);

        // What was typed among them goes with them.
        for leave in [Act::All, Act::Back] {
            doing(&mut app, &[Act::Suggest(often)]);
            let mut bench = app.world_mut().resource_mut::<Bench>();
            let editing = bench.editing.as_mut().expect("a deck is open");
            editing.search = "no card says this".to_owned();
            doing(&mut app, &[leave]);
            assert_eq!(items(&app), all);
        }
    }

    #[test]
    fn what_is_wrong_is_said_in_a_few_words() {
        let mut list = Matchup::ANARCH_AGAINST_WEYLAND.corp().clone();
        let first = list.deck.cards[0].0.clone();
        list.set_copies(&first, 0);
        let said: Vec<_> = list.deck.problems().iter().map(said_of).collect();
        assert!(said[0].ends_with("cards short") || said[0].ends_with("card short"));
        for side in [Side::Runner, Side::Corp] {
            for cell in someone(side) {
                assert!(matches!(cell.item, Item::Someone(_)));
            }
        }
    }
}
