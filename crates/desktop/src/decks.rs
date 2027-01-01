//! Decks of one's own: the shelf with every deck there is, and changing one by
//! dragging cards in and out. What a deck breaks is said beside it, and every
//! change is kept at once.

mod editing;
mod page;

pub use self::editing::Editing;
pub use self::page::{INSIDE, PANEL_LEFT, draw, light_links, link, short, side_panel};

use bevy::clipboard::Clipboard;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use icebreach_engine::{CardType, Deck, Faction, Side, cards};
use icebreach_play::Decklist;
use icebreach_play::show::{self, Name, title};
use icebreach_play::text::count;

use self::page::said_of;
use crate::credits;
use crate::game::{Go, Pick, Screen, Table};
use crate::grid::{Cell, Grid, Item, PUBLISHED, SHELF, Shape, Under, cut};
use crate::helper::{Suggested, Topic};
use crate::library::{DeckId, Library, Shelved, side_of};
use crate::likes::{Sort, Stats, this_year};
use crate::menu::{Picked, faction_name, identity, short_name};
use crate::netrunnerdb::{Paste, Published, Search, Site, open_page};
use crate::trial::Do;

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
    let new =
        new.map(|(item, name, about)| Cell::named(item, None, name.to_owned(), about.to_owned()));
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
    let cells = all.into_iter().map(|def| {
        let name = show::short(def.title).to_owned();
        let about = faction_name(def.faction).unwrap_or("No faction").to_owned();
        Cell::named(Item::Someone(def.id), Some(def.id), name, about)
    });
    cells.collect()
}

/// That some of its cards are not in the game, if they are not.
fn missing_from(deck: &Published) -> Option<String> {
    let missing = deck.count_missing();
    (missing > 0).then(|| format!("{} not in Icebreach", count(missing, "card")))
}

#[cfg(test)]
mod tests;
