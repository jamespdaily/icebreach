//! Drawing the decks, and the one that is being looked at or changed.

use bevy::prelude::*;
use icebreach_engine::{
    CardDef, CardType, DeckProblem, Faction, IceKind, Side, Subtype, agenda_points_for, cards,
};
use icebreach_play::helper::{self, Need};
use icebreach_play::show::{self, Name, title};
use icebreach_play::text::count;
use icebreach_play::{Decklist, KINDS, kind_of};

use super::editing::Editing;
use super::{Act, Bench, Tab, Then, Wanted, missing_from};
use crate::cards::{Hovered, left_alone, pointed_at};
use crate::choices::{BESIDE_BACK, Face, Look, Pen, picked_by};
use crate::decklist::{Beside, can_be_read, columns};
use crate::game::{Go, Pick, Screen, Table};
use crate::grid::{Carried, Grid, POOL, PUBLISHED, SHELF, cut, dot, fitted};
use crate::helper::{COMPARED, Topic, beside_others, has_breaker, is_breaker, over_suggested};
use crate::hud::{
    HEIGHT, INK, LIME, Letters, PANEL, SCREEN, SOFT, Size, WARNING, light, side_by_side,
};
use crate::library::{DeckId, Library, side_of};
use crate::likes::Sort;
use crate::menu::{Hexagon, Portraits, backdrop, identity, page, portrait, short_name, spot};
use crate::netrunnerdb::{Published, Site, State};
use crate::table::TEAL;
use crate::theme::{Theme, accent, colour_of};
use crate::trial::Do;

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
    commands.spawn((Page, backdrop(0.8)));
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
            page(SCREEN, 7),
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
                side_panel(),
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
            height: px(HEIGHT),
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
pub(super) fn who(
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
pub(super) fn about(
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
pub(super) fn problems_of(list: &Decklist, published: Option<&Published>) -> Vec<String> {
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
                bottom: px(HEIGHT - bottom),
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

/// Where there is more to read, beside the grid.
pub fn side_panel() -> Node {
    Node {
        width: px(PANEL_WIDE),
        height: px(SCREEN.y),
        ..spot(PANEL_LEFT, 0.0)
    }
}

const PANEL_WIDE: f32 = 580.0;

/// How wide everything in it is.
pub const INSIDE: f32 = PANEL_WIDE - 52.0;

/// Where the deck itself begins, at the right of everything else.
pub const PANEL_LEFT: f32 = 1340.0;

/// What is wrong with a deck, in a few words.
pub(super) fn said_of(problem: &DeckProblem) -> String {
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
