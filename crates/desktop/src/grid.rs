//! Cards in rows that scroll: the decks on the shelf, everyone a deck could be
//! for, and the cards that could go in one. Only those that can be seen are
//! there, because all their pictures at once would fill the memory of a phone.

use std::collections::HashMap;

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::pointer::{PointerId, PointerLocation, PointerPressState};
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::ui_render::prelude::MaterialNode;
use icebreach_play::show::{Name, title};

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::decks::{Act, PANEL_LEFT};
use crate::drag::under;
use crate::game::{Pick, Screen, Table};
use crate::hud::{
    INK, LIME, Letters, PANEL, Pin, SCREEN, SOFT, Size, WARNING, light, say_card, side_by_side,
};
use crate::layout::CARD;
use crate::library::DeckId;
use crate::likes::Stats;
use crate::menu::{Hexagon, Portraits, page, spot};
use crate::table::{TEAL, VIEW, at, ease};

/// What a cell of the grid stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    Card(Name),
    Deck(DeckId),
    /// Somebody a new deck could be for.
    Someone(Name),
    /// A card that is only there to be looked at.
    Exhibit(Name),
    /// A deck that is not there yet.
    New,
    /// One that was copied somewhere else.
    Paste,
}

impl Item {
    /// What a click on it does, if anything.
    fn act(self) -> Option<Act> {
        let act = match self {
            Self::Card(card) => Act::Add(card),
            Self::Deck(id) => Act::Choose(id),
            Self::Someone(who) => Act::Begin(who),
            Self::New => Act::New,
            Self::Paste => Act::Paste,
            Self::Exhibit(_) => return None,
        };
        Some(act)
    }
}

/// What is written under a card.
#[derive(Clone, Debug, PartialEq)]
pub enum Under {
    Words {
        name: String,
        /// How a published deck is liked.
        stats: Stats,
        about: String,
        warning: bool,
    },
    /// How many of it are in the deck, out of how many may be, and what one
    /// costs in influence.
    Copies {
        held: usize,
        most: usize,
        influence: u32,
        colour: LinearRgba,
        /// Why it is suggested, if anything says so, and how many decks have it.
        suggested: Option<(Option<String>, String)>,
    },
}

/// Something to show in the grid.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Cell {
    pub item: Item,
    /// The card whose front is on it.
    pub front: Option<Name>,
    pub chosen: bool,
    /// There can't be more of it.
    pub full: bool,
    pub under: Under,
}

impl Cell {
    /// One with two lines under it, and nothing else to say about it.
    pub fn named(item: Item, front: Option<Name>, name: String, about: String) -> Self {
        Self {
            item,
            front,
            chosen: false,
            full: false,
            under: Under::Words {
                name,
                stats: Stats::default(),
                about,
                warning: false,
            },
        }
    }
}

/// The cells, in their order, and how they are laid out.
#[derive(Resource, Default)]
pub struct Grid {
    pub cells: Vec<Cell>,
    pub shape: Shape,
    /// How far down it is, and where it is going.
    scrolled: f32,
    to: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    /// Where it begins on the screen.
    pub top: f32,
    pub columns: usize,
    /// How wide a card is.
    pub wide: f32,
    /// The room under a card for what is written there.
    pub under: f32,
}

const LEFT: f32 = 44.0;
/// Room above the first row, so that its outline is not cut off.
const ABOVE: f32 = 26.0;
const BETWEEN: f32 = 14.0;
/// How decks and identities stand on the shelf.
pub const SHELF: Shape = Shape {
    top: 104.0,
    columns: 5,
    wide: 208.0,
    under: 64.0,
};
/// How decks from NetrunnerDB do, under more to choose from.
pub const PUBLISHED: Shape = Shape {
    top: 206.0,
    ..SHELF
};
/// How the cards that a deck could have are laid out.
pub const POOL: Shape = Shape {
    top: 150.0,
    columns: 6,
    wide: 190.0,
    under: 36.0,
};
/// How far one notch of the wheel goes.
const NOTCH: f32 = 150.0;
/// Rows beyond the edge that are there already.
const AHEAD: f32 = 1.0;

/// How far a name reaches past its card at each side.
const WIDER: f32 = 24.0;

impl Shape {
    /// The room for a name, just short of its edges.
    pub fn for_name(self) -> f32 {
        self.wide + 2.0 * WIDER - 4.0
    }

    fn column(self) -> f32 {
        let free = PANEL_LEFT - 2.0 * LEFT - self.wide * self.columns as f32;
        self.wide + free / (self.columns.max(2) - 1) as f32
    }

    fn row(self) -> f32 {
        self.wide * CARD + self.under + BETWEEN
    }

    fn place(self, number: usize) -> Vec2 {
        let (row, column) = (number / self.columns, number % self.columns);
        Vec2::new(
            LEFT + column as f32 * self.column(),
            ABOVE + row as f32 * self.row(),
        )
    }

    /// The most it can be scrolled with this many cells.
    fn furthest(self, cells: usize) -> f32 {
        let rows = cells.div_ceil(self.columns.max(1));
        let all = ABOVE + rows as f32 * self.row();
        (all - (SCREEN.y - self.top)).max(0.0)
    }

    /// The cells that can be seen, and a row more at each end.
    fn seen(self, scrolled: f32, cells: usize) -> std::ops::Range<usize> {
        if self.columns == 0 {
            return 0..0;
        }
        let row = |y: f32| ((y - ABOVE) / self.row()).max(0.0) as usize;
        let first = row(scrolled - AHEAD * self.row());
        let last = row(scrolled + SCREEN.y - self.top + AHEAD * self.row()) + 1;
        (first * self.columns).min(cells)..(last * self.columns).min(cells)
    }
}

impl Grid {
    /// Goes back to the first row at once.
    pub fn back_to_top(&mut self) {
        self.scrolled = 0.0;
        self.to = 0.0;
    }

    /// Whether there is little left below what can be seen.
    pub fn ends_soon(&self) -> bool {
        let ahead = 2.0 * self.shape.row();
        self.to + ahead >= self.shape.furthest(self.cells.len())
    }

    /// Scrolls just far enough to show this cell.
    pub fn show(&mut self, item: Item) {
        let Some(number) = self.cells.iter().position(|cell| cell.item == item) else {
            return;
        };
        let top = self.shape.place(number).y - ABOVE;
        let bottom = top + ABOVE + self.shape.row() - (SCREEN.y - self.shape.top);
        self.to = self.to.clamp(bottom.min(top), top);
    }
}

/// How far the wheel was turned, if one notch of it goes this far.
pub fn turned(wheel: &mut MessageReader<MouseWheel>, notch: f32) -> f32 {
    let turned = wheel.read().map(|turn| match turn.unit {
        MouseScrollUnit::Line => turn.y * notch,
        MouseScrollUnit::Pixel => turn.y,
    });
    turned.sum()
}

/// Turns the wheel.
pub fn scroll(time: Res<Time>, mut wheel: MessageReader<MouseWheel>, mut grid: ResMut<Grid>) {
    let turned = turned(&mut wheel, NOTCH);
    if grid.cells.is_empty() {
        return;
    }
    let to = (grid.to - turned).clamp(0.0, grid.shape.furthest(grid.cells.len()));
    let left = to - grid.scrolled;
    if to != grid.to {
        grid.to = to;
    }
    if left.abs() > 0.5 {
        grid.scrolled += left * ease(&time, 16.0);
    } else if left != 0.0 {
        grid.scrolled = to;
    }
}

/// What the cells are in.
#[derive(Component)]
pub struct Window;

/// The mark at the right that shows how far down the grid is.
#[derive(Component)]
pub struct Progress;

/// What is under the front of a card.
#[derive(Component)]
pub struct Caption;

#[derive(Component)]
pub struct FrontOf;

/// The two kinds of mark that count copies.
type Marks = Option<[Handle<Hexagon>; 2]>;

/// Keeps a card for every cell that can be seen, and moves those that are there
/// already, so that no picture is loaded twice.
pub fn lay_out(
    mut commands: Commands,
    grid: Res<Grid>,
    carried: Res<Carried>,
    assets: Res<AssetServer>,
    letters: Res<Letters>,
    portraits: Res<Portraits>,
    mut hexagons: ResMut<Assets<Hexagon>>,
    mut marks: Local<Marks>,
    windows: Query<(Entity, &Window, &ChildOf)>,
    mut old: Query<(
        Entity,
        &mut Cell,
        &Hovered,
        &mut Node,
        &mut Outline,
        &Children,
    )>,
    captions: Query<Entity, With<Caption>>,
    mut fronts: Query<&mut ImageNode, With<FrontOf>>,
    mut progress: Query<&mut Node, (With<Progress>, Without<Cell>)>,
    mut shaped: Local<Option<Shape>>,
) {
    let shape = grid.shape;
    let window = windows.iter().next();
    if grid.cells.is_empty() || *shaped != Some(shape) {
        for (.., page) in &windows {
            commands.entity(page.parent()).despawn();
        }
        *shaped = (!grid.cells.is_empty()).then(|| {
            window_for(&mut commands, shape);
            shape
        });
        return;
    }
    let Some((window, ..)) = window else { return };
    let marks = marks.get_or_insert_with(|| {
        let picture = portraits.unknown.clone();
        [
            Hexagon::hollow(LinearRgba::rgb(0.42, 0.52, 0.68), picture.clone()),
            Hexagon::filled(LinearRgba::rgb(0.86, 0.92, 1.0), 10.0, picture),
        ]
        .map(|mark| hexagons.add(mark))
    });
    let seen = shape.seen(grid.scrolled, grid.cells.len());
    let mut wanted: HashMap<Item, usize> = seen
        .map(|number| (grid.cells[number].item, number))
        .collect();
    let spot = |number| shape.place(number) - Vec2::new(0.0, grid.scrolled);
    let lifted = carried.0.as_ref().filter(|load| !load.out);
    for (entity, mut cell, hovered, mut node, mut outline, children) in &mut old {
        let Some(number) = wanted.remove(&cell.item) else {
            commands.entity(entity).despawn();
            continue;
        };
        let spot = spot(number);
        if node.left != px(spot.x) || node.top != px(spot.y) {
            (node.left, node.top) = (px(spot.x), px(spot.y));
        }
        let now = &grid.cells[number];
        if *cell != *now {
            if cell.under != now.under {
                for caption in captions.iter_many(children).flatten() {
                    commands.entity(caption).despawn();
                }
                commands
                    .entity(entity)
                    .with_children(|inside| caption(inside, shape, now, marks, &letters));
            }
            cell.clone_from(now);
        }
        outline.set_if_neq(around(now, hovered.0 && carried.0.is_none()));
        let away = lifted.is_some_and(|load| Item::Card(load.card) == now.item);
        let mut pictures = fronts.iter_many_mut(children);
        while let Some(mut picture) = pictures.fetch_next() {
            let Ok(picture) = &mut picture else { continue };
            let colour = shade(now.full && !hovered.0, away);
            if picture.color != colour {
                picture.color = colour;
            }
        }
    }
    for number in wanted.into_values() {
        let cell = &grid.cells[number];
        let spot = spot(number);
        commands.entity(window).with_children(|window| {
            let mut card = window.spawn((
                cell.clone(),
                Hovered(false),
                around(cell, false),
                Node {
                    width: px(shape.wide),
                    height: px(shape.wide * CARD),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::all(px(shape.wide * 0.045)),
                    ..crate::menu::spot(spot.x, spot.y)
                },
                BackgroundColor(PANEL),
            ));
            card.with_children(|inside| {
                match cell.front {
                    Some(name) => {
                        // Until its picture is there.
                        inside.spawn((
                            letters.text(title(name), Size::Small, SOFT),
                            TextLayout::justify(Justify::Center),
                        ));
                        inside.spawn((
                            FrontOf,
                            ImageNode {
                                color: shade(cell.full, false),
                                ..ImageNode::new(assets.load(format!("fronts/{name}.jpg")))
                            },
                            Node {
                                width: percent(100),
                                height: percent(100),
                                border_radius: BorderRadius::all(px(shape.wide * 0.045)),
                                ..crate::menu::spot(0.0, 0.0)
                            },
                            Pickable::IGNORE,
                        ));
                    }
                    None => {
                        let (words, size) = match cell.item {
                            Item::Paste => ("Ctrl+V", Size::Purse),
                            _ => ("+", Size::Name),
                        };
                        inside.spawn(letters.text(words, size, light(TEAL)));
                    }
                }
                caption(inside, shape, cell, marks, &letters);
            })
            .observe(pointed_at)
            .observe(left_alone);
            let act = cell.item.act();
            card.observe(
                move |click: On<PointerClick>,
                      carried: Res<Carried>,
                      mut picks: MessageWriter<Pick>| {
                    let act = match (click.button, act) {
                        (PointerButton::Primary, Some(act)) => act,
                        (PointerButton::Secondary, Some(Act::Add(card))) => Act::Remove(card),
                        _ => return,
                    };
                    // Putting a card back where it was is not picking it.
                    if carried.0.is_none() {
                        picks.write(Pick::Deck(act));
                    }
                },
            );
            if let Item::Card(name) = cell.item {
                let card = card.id();
                loose(window.commands_mut(), card, name, false);
            }
        });
    }
    let furthest = shape.furthest(grid.cells.len());
    for mut bar in &mut progress {
        let high = SCREEN.y - shape.top - 24.0;
        let part = high / (high + furthest);
        let along = grid.scrolled / furthest.max(1.0) * (1.0 - part);
        let shown = if furthest > 0.0 { part * high } else { 0.0 };
        let (top, height) = (px(12.0 + along * high), px(shown));
        if bar.top != top || bar.height != height {
            (bar.top, bar.height) = (top, height);
        }
    }
}

fn window_for(commands: &mut Commands, shape: Shape) {
    commands.spawn((page(SCREEN, 6),)).with_children(|page| {
        page.spawn((
            Window,
            Node {
                width: px(PANEL_LEFT),
                height: px(SCREEN.y - shape.top),
                overflow: Overflow::clip(),
                ..spot(0.0, shape.top)
            },
            Pickable::IGNORE,
        ))
        .with_child((
            Progress,
            Node {
                width: px(5),
                border_radius: BorderRadius::MAX,
                ..spot(PANEL_LEFT - 16.0, 12.0)
            },
            BackgroundColor(INK.with_alpha(0.55)),
            Pickable::IGNORE,
        ));
    });
}

/// What is around a card.
fn around(cell: &Cell, pointed: bool) -> Outline {
    let colour = match () {
        () if pointed => LIME,
        () if cell.chosen => Color::WHITE,
        () if matches!(cell.item, Item::New | Item::Paste) => light(TEAL),
        () => Color::NONE,
    };
    Outline::new(px(4), px(0), colour)
}

fn shade(full: bool, away: bool) -> Color {
    let bright = match () {
        () if away => 0.25,
        () if full => 0.4,
        () => 1.0,
    };
    Color::srgb(bright, bright, bright)
}

fn caption(
    card: &mut ChildSpawnerCommands,
    shape: Shape,
    cell: &Cell,
    [empty, one]: &[Handle<Hexagon>; 2],
    l: &Letters,
) {
    let below = |node| {
        (
            Caption,
            Node {
                position_type: PositionType::Absolute,
                top: px(shape.wide * CARD + 6.0),
                ..node
            },
            Pickable::IGNORE,
        )
    };
    match &cell.under {
        Under::Words {
            name,
            stats,
            about,
            warning,
        } => {
            let lines = Node {
                left: px(-WIDER),
                right: px(-WIDER),
                width: auto(),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(2),
                padding: UiRect::vertical(px(3)),
                border_radius: BorderRadius::all(px(7)),
                overflow: Overflow::clip(),
                ..default()
            };
            card.spawn((below(lines), crate::hud::plate()))
                .with_children(|lines| {
                    let name = fitted(name, Size::Label, shape.for_name());
                    lines.spawn((l.text(&name, Size::Label, INK), TextLayout::no_wrap()));
                    let colour = if *warning { WARNING } else { SOFT };
                    let line = side_by_side(5.0, Node::default());
                    lines.spawn(line).with_children(|line| {
                        l.liked(line, *stats);
                        let about = l.text(about, Size::Small, colour);
                        line.spawn((about, TextLayout::no_wrap()));
                    });
                });
        }
        Under::Copies {
            held,
            most,
            influence,
            colour,
            suggested,
        } => {
            let row = Node {
                width: percent(100),
                height: px(26),
                align_items: AlignItems::Center,
                column_gap: px(3),
                ..default()
            };
            card.spawn(below(row)).with_children(|row| {
                for number in 0..*most.max(held) {
                    // Its node leaves room for a glow.
                    row.spawn((
                        MaterialNode(if number < *held { one } else { empty }.clone()),
                        Node {
                            width: px(44),
                            height: px(44),
                            margin: UiRect::horizontal(px(-11)),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                }
                row.spawn((
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                for _ in 0..*influence {
                    row.spawn(dot(10.0, Color::from(*colour)));
                }
            });
            if let Some((why, share)) = suggested {
                // As wide as there is room for between two cards.
                let lines = Node {
                    top: px(shape.wide * CARD + 38.0),
                    left: px(-8),
                    right: px(-8),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(px(8), px(4)),
                    border_radius: BorderRadius::all(px(7)),
                    ..below(Node::default()).1
                };
                card.spawn((Caption, lines, Pickable::IGNORE, crate::hud::plate()))
                    .with_children(|lines| {
                        for (words, colour) in [(why.as_ref(), LIME), (Some(share), SOFT)] {
                            let Some(words) = words else { continue };
                            lines.spawn((
                                l.text(words, Size::Small, colour),
                                TextLayout::justify(Justify::Center),
                            ));
                        }
                    });
            }
        }
    }
}

/// A point of influence.
pub fn dot(size: f32, colour: Color) -> impl Bundle {
    (
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.0,
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(colour),
        Pickable::IGNORE,
    )
}

/// No more than this many letters of something.
pub fn cut(words: &str, most: usize) -> String {
    if words.chars().count() <= most {
        return words.to_owned();
    }
    let kept: String = words.chars().take(most - 1).collect();
    format!("{}…", kept.trim_end())
}

/// As much of something as there is room for on a line this wide.
pub fn fitted(words: &str, size: Size, wide: f32) -> String {
    let long = |words: &str| words.chars().map(width).sum::<f32>() * size.px();
    if long(words) <= wide {
        return words.to_owned();
    }
    let all = words.chars().count();
    let shorter = (2..all).rev().map(|most| cut(words, most));
    let mut fits = shorter.filter(|words| long(words) <= wide);
    fits.next().unwrap_or_default()
}

/// About how wide a letter of bold Inter is, for one that is 1 high.
fn width(letter: char) -> f32 {
    match letter {
        ' ' | '!' | '\'' | ',' | '.' | ':' | ';' | 'I' | 'i' | 'j' | 'l' | '’' => 0.27,
        'f' | 'r' | 't' | '(' | ')' | '/' | '1' | '[' | ']' | '|' => 0.38,
        '"' | '*' | '-' | '?' | 's' => 0.53,
        'M' | 'm' | 'w' => 0.88,
        'W' | '%' | '@' | '…' => 1.0,
        // Those from far away are wider, and in another font.
        letter if letter > '\u{2fff}' => 1.0,
        'A' | 'C' | 'D' | 'G' | 'H' | 'K' | 'N' | 'O' | 'Q' | 'U' | 'V' | 'X' | 'Y' | '&' => 0.74,
        letter if letter.is_uppercase() => 0.68,
        _ => 0.6,
    }
}

/// A card on its way into the deck or out of it.
#[derive(Resource, Default)]
pub struct Carried(pub Option<Load>);

pub struct Load {
    pub card: Name,
    /// It comes out of the deck.
    pub out: bool,
    /// Where the pointer is, on a screen of the usual size.
    at: Vec2,
    by: PointerId,
}

impl Load {
    /// Whether it does something when it is let go of here.
    pub fn arrives(&self) -> bool {
        (self.at.x < PANEL_LEFT) == self.out
    }
}

/// Lets a card be dragged, from here into the deck or `out` of it.
pub fn loose(commands: &mut Commands, entity: Entity, card: Name, out: bool) {
    /// How far the pointer moves before it is more than a click.
    const SLACK: f32 = 8.0;
    commands
        .entity(entity)
        .observe(move |drag: On<PointerDrag>, mut carried: ResMut<Carried>| {
            if drag.button != PointerButton::Primary || drag.distance.length() < SLACK {
                return;
            }
            if carried.0.is_none() {
                carried.0 = Some(Load {
                    card,
                    out,
                    by: drag.pointer.id,
                    // Until it is carried there.
                    at: Vec2::new(if out { SCREEN.x } else { 0.0 }, 0.0),
                });
            }
        });
}

/// The card under the pointer while it is dragged.
#[derive(Component)]
pub struct Ghost(Name);

pub fn carry(
    mut commands: Commands,
    assets: Res<AssetServer>,
    camera: Single<(&Camera, &GlobalTransform)>,
    table: Res<Table>,
    pointers: Query<(&PointerId, &PointerLocation, &PointerPressState)>,
    mut carried: ResMut<Carried>,
    mut picks: MessageWriter<Pick>,
    mut ghosts: Query<(Entity, &Ghost, &mut Pin)>,
) {
    const WIDE: f32 = 190.0;
    if table.on != Screen::Editor {
        carried.0 = None;
    }
    // The name it was dragged by may be gone, as the list is drawn again, so the
    // pointer says where it is and when it is let go of.
    if let Some(load) = carried.0.as_mut() {
        let by = pointers.iter().find(|(id, ..)| **id == load.by);
        let spot = by.and_then(|(_, place, _)| place.location());
        if let Some(spot) = spot.and_then(|spot| under(*camera, spot.position, 0.0)) {
            let corner = at(-VIEW.x / 2.0, VIEW.y / 2.0, 0.0);
            load.at = (spot - corner).xz() * SCREEN.y / VIEW.y;
        }
        if !by.is_some_and(|(.., press)| press.is_primary_pressed()) {
            if load.arrives() {
                let act = if load.out { Act::Remove } else { Act::Add };
                picks.write(Pick::Deck(act(load.card)));
            }
            carried.0 = None;
        }
    }
    let place = |load: &Load| {
        let spot = load.at * VIEW.y / SCREEN.y;
        at(spot.x - VIEW.x / 2.0, VIEW.y / 2.0 - spot.y, 0.0)
    };
    let load = carried.0.as_ref();
    let mut there = false;
    for (entity, ghost, mut pin) in &mut ghosts {
        match load.filter(|load| load.card == ghost.0) {
            Some(load) => {
                pin.0 = place(load);
                there = true;
            }
            None => commands.entity(entity).despawn(),
        }
    }
    let Some(load) = load.filter(|_| !there) else {
        return;
    };
    commands.spawn((
        Ghost(load.card),
        Pin(place(load)),
        Node {
            position_type: PositionType::Absolute,
            width: px(WIDE),
            height: px(WIDE * CARD),
            border_radius: BorderRadius::all(px(9)),
            ..default()
        },
        // Mostly beside the pointer, so that the deck can still be read.
        UiTransform {
            translation: Val2::percent(-82.0, -45.0),
            rotation: Rot2::degrees(-5.0),
            ..default()
        },
        ImageNode::new(assets.load(format!("fronts/{}.jpg", load.card))),
        Outline::new(px(4), px(0), LIME),
        GlobalZIndex(20),
        Pickable::IGNORE,
    ));
}

/// What the card being pointed at says.
#[derive(Component)]
pub struct Reading;

/// Shows the text of the card being pointed at, once the pointer rests on it.
pub fn read(
    mut commands: Commands,
    time: Res<Time>,
    window: Single<&bevy::window::Window>,
    scale: Res<UiScale>,
    letters: Res<Letters>,
    carried: Res<Carried>,
    cells: Query<(&Cell, &Hovered, &ComputedNode, &UiGlobalTransform)>,
    old: Query<Entity, With<Reading>>,
    mut rested: Local<(Option<Name>, f32)>,
) {
    const REST: f32 = 0.18;
    let pointed = cells
        .iter()
        .find(|(_, hovered, ..)| hovered.0 && carried.0.is_none());
    let name = pointed.and_then(|(cell, ..)| cell.front);
    if rested.0 != name {
        *rested = (name, 0.0);
        for entity in &old {
            commands.entity(entity).despawn();
        }
    }
    let before = rested.1;
    rested.1 += time.delta_secs();
    let (Some(name), Some((_, _, node, place))) = (name, pointed) else {
        return;
    };
    if before > REST || rested.1 <= REST {
        return;
    }
    let half = node.size() / 2.0 * node.inverse_scale_factor();
    let middle = place.translation * node.inverse_scale_factor();
    let screen = window.size() / scale.0;
    say_card(
        &mut commands,
        Reading,
        name,
        None,
        (middle - half, middle + half),
        screen,
        // Never over the deck.
        middle.x > PANEL_LEFT / 2.0,
        &[],
        &letters,
    );
}

#[cfg(test)]
mod tests {
    use icebreach_engine::Side;

    use super::*;
    use crate::library::Library;
    use crate::menu::short_name;

    #[test]
    fn cards_stand_side_by_side_beside_the_deck() {
        for number in 0..12 {
            let place = POOL.place(number);
            assert!(place.x >= LEFT && place.x + POOL.wide <= PANEL_LEFT - LEFT + 0.1);
        }
        assert!(POOL.place(1).x - POOL.place(0).x > POOL.wide);
        assert!(POOL.place(6).y - POOL.place(0).y > POOL.wide * CARD);
    }

    #[test]
    fn only_what_can_be_seen_is_there() {
        assert_eq!(POOL.seen(0.0, 0), 0..0);
        assert_eq!(POOL.seen(0.0, 5), 0..5);
        for scrolled in [0.0, 333.0, 2000.0, POOL.furthest(300)] {
            let seen = POOL.seen(scrolled, 300);
            assert!(seen.len() <= 6 * 7, "{seen:?}");
            for number in 0..300 {
                let top = POOL.place(number).y - scrolled;
                let visible = top < 930.0 && top + POOL.wide * CARD > 0.0;
                assert!(!visible || seen.contains(&number), "{number} at {scrolled}");
            }
        }
        // The last row ends inside the screen.
        let end = POOL.place(299).y + POOL.row() - POOL.furthest(300);
        assert!((end - 930.0).abs() < 1.0);
    }

    #[test]
    fn it_scrolls_no_further_than_it_has_to() {
        let cell = |number| {
            let item = Item::Deck(DeckId::Own(number));
            Cell::named(item, None, String::new(), String::new())
        };
        let mut grid = Grid {
            cells: (0..60).map(cell).collect(),
            shape: POOL,
            ..default()
        };
        grid.show(Item::Deck(DeckId::Own(3)));
        assert_eq!(grid.to, 0.0);
        grid.show(Item::Deck(DeckId::Own(59)));
        assert!((grid.to - POOL.furthest(60)).abs() < 1.0);
        grid.show(Item::Deck(DeckId::Own(0)));
        assert_eq!(grid.to, 0.0);
    }

    #[test]
    fn long_names_are_cut_short() {
        assert_eq!(cut("Loup", 21), "Loup");
        assert_eq!(cut("Tāo tricks and more", 11), "Tāo tricks…");
    }

    #[test]
    fn a_long_name_is_cut_where_the_room_ends() {
        let fits = |words: &str| fitted(words, Size::Label, SHELF.for_name()) == words;
        let library = Library::new(None);
        for side in [Side::Runner, Side::Corp] {
            for (id, list) in library.built_in(side) {
                let name = short_name(id, &list);
                assert!(fits(&name), "{name}");
            }
        }
        // As many letters, but wider ones.
        assert!(!fits("WHO WOULD WIN: MOMMA OR WARM MEWS?"));
        assert_eq!(fitted("Mammoth", Size::Label, 60.0), "Mam…");
        assert_eq!(fitted("Mammoth", Size::Label, 1.0), "");
    }
}
