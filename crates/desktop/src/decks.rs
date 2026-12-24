//! Decks of one's own: the shelf with every deck there is, and changing one by
//! dragging cards in and out. What a deck breaks is said beside it, and every
//! change is kept at once.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::ui_render::prelude::MaterialNode;
use icebreach_engine::{
    CardDef, CardType, Deck, DeckProblem, Faction, Side, Subtype, agenda_points_for, cards,
};
use icebreach_play::show::{Name, title};
use icebreach_play::text::{count, subtype};
use icebreach_play::{Decklist, KINDS, kind_of, simplified};

use crate::cards::Hovered;
use crate::choices::{Face, Look, Pen, picked_by};
use crate::decklist::columns;
use crate::game::{Go, Pick, Screen, Table};
use crate::grid::{Carried, Cell, Grid, Item, POOL, SHELF, Shape, Under, cut, dot};
use crate::hud::{INK, LIME, Letters, PANEL, Pin, SOFT, Size, WARNING, light};
use crate::library::{DeckId, Library, side_of};
use crate::menu::{Hexagon, Picked, Portraits, faction_name, identity, spot};
use crate::table::{TEAL, VIEW, at};
use crate::theme::{Theme, accent, colour_of};
use crate::words::plain_text_of;

/// Where the deck itself begins, at the right of everything else.
pub const PANEL_LEFT: f32 = 1340.0;
const PANEL_WIDE: f32 = 580.0;
/// How wide everything in it is.
const INSIDE: f32 = PANEL_WIDE - 52.0;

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
    /// To where the decks were looked at from.
    Back,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Own,
    BuiltIn,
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
}

impl Bench {
    /// Comes to the shelf from another screen, to the deck that was picked.
    pub fn look_through(&mut self, from: Screen, picked: Picked) {
        *self = Self {
            tab: if picked.runner.is_own() {
                Tab::Own
            } else {
                Tab::BuiltIn
            },
            chosen: Some(picked.runner),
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
        self.editing = Some(Editing {
            id,
            list,
            before: Vec::new(),
            kind: None,
            hidden: Vec::new(),
            search: String::new(),
            naming: None,
        });
    }

    /// Whether Escape has something to stop here, which it then does.
    pub fn stop(&mut self) -> bool {
        self.sure = false;
        let making = std::mem::take(&mut self.making);
        let Some(editing) = &mut self.editing else {
            return making;
        };
        let naming = editing.naming.take().is_some();
        let searching = !std::mem::take(&mut editing.search).is_empty();
        naming || searching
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
    fn shelved(&self, library: &Library) -> Vec<crate::library::Shelved> {
        match self.tab {
            Tab::Own => library.own(self.side).collect(),
            Tab::BuiltIn => library.built_in(self.side).collect(),
        }
    }

    /// Lists the first deck there is if the one that was is no longer there.
    fn choose_one(&mut self, library: &Library) {
        let shelved = self.shelved(library);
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

    /// The cards that could be in it and are being looked for. Those of its own
    /// faction come first and neutral ones next, by kind and then by name.
    fn pool(&self) -> Vec<&'static CardDef> {
        let identity = self.identity();
        let search = simplified(&self.search);
        let wanted = |def: &&CardDef| {
            let kind = self.kind.is_none_or(|kind| kind_of(def) == kind);
            let shown = !self.hidden.contains(&def.faction);
            let said = || {
                let text = SEARCHED.get(def.id);
                let text = text.expect("every card is there");
                // Part of a word is only enough in a name, or "ice" would
                // find everything that says "twice".
                let title = simplified(def.title);
                let found = |word: &str| begins_word(text, word) || title.contains(word);
                search.split_whitespace().all(found)
            };
            def.copies_with(identity) > 0 && kind && shown && said()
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

/// Whether a word in the text begins like this.
fn begins_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        !before.is_some_and(char::is_alphanumeric)
    })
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
    mut table: ResMut<Table>,
    mut commands: Commands,
) {
    for pick in picks.read() {
        let Pick::Deck(act) = *pick else { continue };
        let asked = std::mem::take(&mut bench.sure);
        match act {
            Act::Tab(tab) => {
                bench.tab = tab;
                bench.making = false;
                bench.choose_one(&library);
            }
            Act::Side(side) => {
                bench.side = side;
                bench.choose_one(&library);
            }
            Act::Choose(id) => bench.chosen = Some(id),
            Act::New => bench.making = true,
            Act::Begin(who) => {
                let name = title(who);
                let id = library.add(Decklist {
                    name: name.split_once(':').map_or(name, |(who, _)| who).to_owned(),
                    deck: Deck::new(who),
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
                    bench.choose_one(&library);
                } else {
                    bench.sure = true;
                }
            }
            Act::Back => {
                bench.leave(&mut library);
                if !std::mem::take(&mut bench.making) {
                    let to = match (table.on, bench.from) {
                        (Screen::Editor, _) => Go::Decks,
                        (_, Screen::Matchup) => Go::Matchup,
                        _ => Go::Home,
                    };
                    commands.write_message(Pick::Go(to));
                }
            }
            act => {
                let Some(editing) = &mut bench.editing else {
                    continue;
                };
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

/// Letters look for a card, unless the deck is being named.
pub fn type_in(
    mut typed: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    table: Res<Table>,
    mut bench: ResMut<Bench>,
    mut picks: MessageWriter<Pick>,
) {
    /// More would not fit where it is shown.
    const MOST: usize = 40;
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
    if table.on != Screen::Editor || pressed.is_empty() {
        return;
    }
    let Some(editing) = &mut bench.editing else {
        return;
    };
    for key in pressed {
        let naming = editing.naming.is_some();
        let words = editing.naming.as_mut().unwrap_or(&mut editing.search);
        match &key.logical_key {
            Key::Character(letter) if command => {
                if letter.eq_ignore_ascii_case("z") {
                    picks.write(Pick::Deck(Act::Undo));
                }
            }
            Key::Backspace => drop(words.pop()),
            Key::Enter if naming => {
                picks.write(Pick::Deck(Act::Rename));
            }
            _ => {
                let letters = key.text.iter().flat_map(|text| text.chars());
                for letter in letters.filter(|letter| !letter.is_control()) {
                    if words.chars().count() < MOST {
                        words.push(letter);
                    }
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
    mut grid: ResMut<Grid>,
    mut about: Local<String>,
) {
    if !table.is_changed() && !bench.is_changed() && !library.is_changed() {
        return;
    }
    let (cells, shape, now) = match (table.on, &bench.editing) {
        (Screen::Decks, _) => {
            let cells = if bench.making {
                someone(bench.side)
            } else {
                decks(&bench, &library)
            };
            let now = format!("{:?} {:?} {}", bench.side, bench.tab, bench.making);
            (cells, SHELF, now)
        }
        (Screen::Editor, Some(editing)) => {
            let shown = (&editing.kind, &editing.hidden, &editing.search);
            let cells = editing.pool().into_iter().map(|def| in_pool(editing, def));
            (cells.collect(), POOL, format!("{:?} {shown:?}", editing.id))
        }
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

fn decks(bench: &Bench, library: &Library) -> Vec<Cell> {
    let new = Cell {
        item: Item::New,
        front: None,
        chosen: false,
        full: false,
        under: Under::Words {
            name: "New deck".to_owned(),
            about: "Pick an identity first".to_owned(),
            warning: false,
        },
    };
    let decks = bench.shelved(library).into_iter().map(|(id, list)| {
        let problems = list.deck.problems();
        let problem = problems.first().map(said_of);
        Cell {
            item: Item::Deck(id),
            front: Some(identity(&list)),
            chosen: Some(id) == bench.chosen,
            full: false,
            under: Under::Words {
                name: list.name.clone(),
                warning: problem.is_some(),
                about: problem.map_or_else(|| count(list.size(), "card"), |said| cut(&said, 28)),
            },
        }
    });
    let new = (bench.tab == Tab::Own).then_some(new);
    new.into_iter().chain(decks).collect()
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
            name: def
                .title
                .split_once(':')
                .map_or(def.title, |(who, _)| who)
                .to_owned(),
            about: faction_name(def.faction).unwrap_or("No faction").to_owned(),
            warning: false,
        },
    });
    cells.collect()
}

fn in_pool(editing: &Editing, def: &'static CardDef) -> Cell {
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
        },
    }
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
        Screen::Editor => (bench.editing.as_ref(), None),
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
        (_, Some(id)) => library.find(id).map(|list| (id, &**list)),
        _ => None,
    };
    commands
        .spawn((
            Page,
            Pin(at(-VIEW.x / 2.0, VIEW.y / 2.0, 0.0)),
            Node {
                width: px(1920),
                height: px(1080),
                ..spot(0.0, 0.0)
            },
            GlobalZIndex(7),
            Pickable::IGNORE,
        ))
        .with_children(|page| {
            match editing {
                Some(editing) => over_pool(page, editing, grid.cells.len(), &pen),
                None => over_shelf(page, &bench, &pen),
            }
            let top = Node {
                align_items: AlignItems::Center,
                height: px(62),
                ..spot(36.0, if editing.is_some() { 16.0 } else { 21.0 })
            };
            page.spawn((top, Pickable::IGNORE)).with_children(|key| {
                let back = Some(Pick::Deck(Act::Back));
                pen.key(key, "Back", &[], Look::Dark, back);
            });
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
                        who(panel, list, editing, failed, &portraits, &mut hexagons, &letters);
                        let top = about(panel, list, adding, &letters);
                        panel
                            .spawn((spot(22.0, top), Pickable::IGNORE))
                            .with_children(|under| {
                                let out = editing.is_some();
                                let said = problems_of(list).len() as f32 * 29.0;
                                let tall = over_keys(out) - said - 12.0 - top;
                                columns(under, list, INSIDE, tall, adding, out, &letters);
                            });
                        what_to_do(panel, id, list, editing, bench.sure, &mut pen);
                    }
                    None => {
                        let words = if bench.making {
                            "Everyone brings an ability, a smallest deck and influence to spend."
                        } else {
                            "Nothing here yet. Make a new deck, or copy one that comes with Icebreach."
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

fn row(gap: f32, node: Node) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(gap),
            ..node
        },
        Pickable::IGNORE,
    )
}

fn over_shelf(page: &mut ChildSpawnerCommands, bench: &Bench, pen: &Pen) {
    over(page, SHELF.top);
    let l = pen.letters;
    let words = if bench.making {
        "Who is it for?"
    } else {
        "Decks"
    };
    page.spawn((spot(212.0, 26.0), Pickable::IGNORE))
        .with_child(l.text(words, Size::Purse, INK));
    page.spawn(row(12.0, spot(530.0, 32.0)))
        .with_children(|tabs| {
            for (name, tab, wide) in [
                ("Yours", Tab::Own, 140.0),
                ("Comes with Icebreach", Tab::BuiltIn, 260.0),
            ] {
                let chosen = tab == bench.tab;
                pen.choice(tabs, name, chosen, wide, Pick::Deck(Act::Tab(tab)));
            }
        });
    page.spawn(row(12.0, spot(1052.0, 32.0)))
        .with_children(|sides| {
            for (name, side) in [("Runner", Side::Runner), ("Corp", Side::Corp)] {
                let pick = Pick::Deck(Act::Side(side));
                pen.choice(sides, name, side == bench.side, 120.0, pick);
            }
        });
}

/// What to call a faction where there is little room.
const fn short(faction: Faction) -> &'static str {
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

fn over_pool(page: &mut ChildSpawnerCommands, editing: &Editing, found: usize, pen: &Pen) {
    over(page, POOL.top);
    let l = pen.letters;
    let naming = editing.naming.is_some();
    page.spawn((
        Node {
            width: px(410),
            height: px(46),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(16)),
            border: UiRect::bottom(px(3)),
            overflow: Overflow::clip(),
            ..spot(212.0, 24.0)
        },
        BackgroundColor(PANEL),
        BorderColor::all(light(TEAL).with_alpha(if naming { 0.3 } else { 1.0 })),
        Pickable::IGNORE,
    ))
    .with_children(|field| {
        let (words, colour) = if editing.search.is_empty() {
            ("Type to find a card".to_owned(), SOFT)
        } else {
            (format!("{}|", editing.search), INK)
        };
        field.spawn((l.text(&words, Size::Words, colour), TextLayout::no_wrap()));
    });
    let side = editing.identity().side;
    let ours = cards::all().iter().filter(|def| def.side == side);
    let mut factions: Vec<_> = ours.map(|def| def.faction).collect();
    factions.sort_by_key(|faction| (faction.is_neutral(), *faction as usize));
    factions.dedup();
    let wide = 680.0 / factions.len() as f32 - 10.0;
    page.spawn(row(10.0, spot(642.0, 26.0)))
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
    page.spawn(row(10.0, spot(44.0, 92.0)))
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
    page.spawn(row(0.0, spot(1200.0, 100.0)))
        .with_child(l.text(&found, Size::Words, SOFT));
}

/// Whose deck it is, and what it is called.
fn who(
    panel: &mut ChildSpawnerCommands,
    list: &Decklist,
    editing: Option<&Editing>,
    failed: bool,
    portraits: &Portraits,
    hexagons: &mut Assets<Hexagon>,
    l: &Letters,
) {
    const REACH: f32 = 54.0;
    let name = identity(list);
    let picture = portraits.of(name).clone();
    panel.spawn((
        MaterialNode(hexagons.add(Hexagon::portrait(accent(name), REACH, picture))),
        Node {
            width: px(4.0 * REACH),
            height: px(4.0 * REACH),
            ..spot(74.0 - 2.0 * REACH, 78.0 - 2.0 * REACH)
        },
        Pickable::IGNORE,
    ));
    let naming = editing.and_then(|editing| editing.naming.as_ref());
    panel
        .spawn((
            Node {
                width: px(INSIDE - 116.0),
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
                None => list.name.clone(),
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
                l.text(&cut(&called, 31), Size::Figure, colour),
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
            } else if failed {
                words.spawn(l.text("This could not be saved", Size::Small, WARNING));
            } else if editing.is_some() {
                words.spawn(l.text("Kept as you go", Size::Small, SOFT));
            }
        });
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
        panel.spawn(row(0.0, node)).with_children(|row| {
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
    panel.spawn(row(8.0, spot(22.0, y))).with_children(|dots| {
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
    each.push((ice.to_owned(), SOFT));
    if identity.side == Side::Corp {
        let points: u32 = list
            .deck
            .cards
            .iter()
            .filter_map(|(id, copies)| Some((points_of(cards::find(id)?), *copies)))
            .map(|(points, copies)| points * u32::try_from(copies).unwrap_or(0))
            .sum();
        let least = agenda_points_for(size.max(minimum_deck_size));
        let said = format!("{points}, needs {least} or {}", least + 1);
        let bad = !(least..=least + 1).contains(&points);
        let y = line(panel, "Agenda points", said, bad);
        let more = adding.map_or(0, points_of);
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
            each.push((format!("{name} {number}"), if more { LIME } else { INK }));
        }
    } else {
        // Whatever breaks anything breaks this too.
        let breaks = |def: &CardDef, subtype| {
            def.is_icebreaker() && (def.is(subtype) || def.is(Subtype::Ai))
        };
        for (name, subtype) in [
            ("Barrier", Subtype::Fracter),
            ("Code gate", Subtype::Decoder),
            ("Sentry", Subtype::Killer),
        ] {
            let mut cards = list.deck.cards.iter().filter_map(|(id, _)| cards::find(id));
            let (tick, colour) = if cards.any(|def| breaks(def, subtype)) {
                ("\u{2713} ", INK)
            } else if adding.is_some_and(|def| breaks(def, subtype)) {
                ("\u{2713} ", LIME)
            } else {
                ("", SOFT.with_alpha(0.5))
            };
            each.push((format!("{tick}{name}"), colour));
        }
    }
    let node = Node {
        width: px(INSIDE),
        justify_content: JustifyContent::SpaceBetween,
        ..spot(22.0, top)
    };
    panel.spawn(row(0.0, node)).with_children(|row| {
        for (words, colour) in each {
            row.spawn(l.text(&words, Size::Words, colour));
        }
    });
    top + 44.0
}

const fn points_of(def: &CardDef) -> u32 {
    match def.card_type {
        CardType::Agenda { points, .. } => points,
        _ => 0,
    }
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
fn problems_of(list: &Decklist) -> Vec<String> {
    const MOST: usize = 3;
    let mut problems = list.deck.problems();
    let small = |problem: &DeckProblem| matches!(problem, DeckProblem::TooSmall { .. });
    if problems.iter().any(small) {
        // How many points it needs depends on its size, which is not settled yet.
        problems.retain(|problem| !matches!(problem, DeckProblem::AgendaPoints { .. }));
    }
    let lines = problems.iter().map(|problem| cut(&said_of(problem), 46));
    let mut lines: Vec<_> = lines.collect();
    if lines.len() > MOST {
        let more = lines.len() - (MOST - 1);
        lines.truncate(MOST - 1);
        lines.push(format!("And {more} more"));
    }
    lines
}

/// What the deck breaks, and the keys.
fn what_to_do(
    panel: &mut ChildSpawnerCommands,
    id: DeckId,
    list: &Decklist,
    editing: Option<&Editing>,
    sure: bool,
    pen: &mut Pen,
) {
    let l = pen.letters;
    let lines = problems_of(list);
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(2),
                padding: UiRect::left(px(14)),
                border: UiRect::left(px(if lines.is_empty() { 0 } else { 5 })),
                bottom: px(1080.0 - over_keys(editing.is_some())),
                left: px(22),
                position_type: PositionType::Absolute,
                ..default()
            },
            BorderColor::all(WARNING),
            Pickable::IGNORE,
        ))
        .with_children(|said| {
            for line in &lines {
                said.spawn(l.text(line, Size::Words, WARNING));
            }
        });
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
    // The player is always the Runner.
    let play = if side_of(list) == Side::Corp {
        "Play against it"
    } else {
        "Play this deck"
    };
    match (editing, ready) {
        (Some(_), _) => {
            panel
                .spawn(row(0.0, spot(22.0, 958.0)))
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
            let large = Vec2::new(INSIDE, 92.0);
            panel
                .spawn(row(0.0, spot(22.0, 862.0)))
                .with_children(|keys| pen.wide_key(keys, words, None, large, pick));
        }
    }
    panel.spawn(row(0.0, node)).with_children(|keys| {
        let mut small = |words, pick| pen.key(keys, words, &[], Look::Dark, Some(pick));
        match editing {
            Some(editing) => {
                if !editing.before.is_empty() {
                    small("Undo", Pick::Deck(Act::Undo));
                }
            }
            None if id.is_own() => {
                if ready {
                    small("Edit", Pick::Go(Go::Edit(id)));
                }
                small("Copy", Pick::Deck(Act::Copy(id)));
                let words = if sure { "Really delete" } else { "Delete" };
                small(words, Pick::Deck(Act::Delete(id)));
            }
            None => {
                small("Edit a copy", Pick::Go(Go::Edit(id)));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use icebreach_play::Matchup;

    use super::*;

    fn editing(list: &Decklist) -> (Bench, Library) {
        let mut library = Library::new(None);
        let id = library.add(list.clone());
        let mut bench = Bench::default();
        bench.edit(id, &mut library);
        (bench, library)
    }

    fn app(bench: Bench, library: Library) -> App {
        let table = Table::empty(Screen::Editor, Matchup::STARTER.players(), false);
        let mut app = App::new();
        app.insert_resource(bench)
            .insert_resource(library)
            .insert_resource(table)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Grid>()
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
