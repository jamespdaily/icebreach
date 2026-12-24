//! Words and numbers over the table, and the lists of choices that are not
//! made on the table itself.

use bevy::prelude::*;
use icebreach_play::show::{Board, CardShown, Name, Scene, ServerShown, title};
use icebreach_play::text::count;

use crate::cards::{Card, CardArt, Hovered};
use crate::choices::{self, Face, Look as KeyLook, Pen};
use crate::console;
use crate::counters::Control;
use crate::drag::Dragging;
use crate::game::{Go, Happened, Pick, Playback, Screen, Table};
use crate::layout::{
    CARD, CONSOLE, CORP_CONSOLE, Grip, HEAP, ICE, KEY, PILE, Place, STACK, Zone, ice_y, lanes,
    places,
};
use crate::shafts::ServerPad;
use crate::table::{TEAL, VIEW, at};
use crate::theme::Theme;
use crate::words::{Look, Piece, text_of};

/// The screen height everything is sized for.
const HEIGHT: f32 = 1080.0;
pub const INK: Color = Color::srgb(0.93, 0.96, 1.0);
pub const SOFT: Color = Color::srgb(0.72, 0.86, 0.95);
const PINK: Color = Color::srgb(1.0, 0.36, 0.62);
pub const LIME: Color = Color::srgb(0.84, 1.0, 0.30);
pub const RED: Color = Color::srgb(1.0, 0.27, 0.22);
/// The colour of a printed virus counter.
const VIRUS: Color = Color::srgb(1.0, 0.55, 0.22);
const POWER: Color = Color::srgb(0.45, 0.85, 1.0);
/// Something that is bad for whoever has it.
pub const WARNING: Color = Color::srgb(1.0, 0.72, 0.2);
pub const PANEL: Color = Color::srgba(0.015, 0.02, 0.045, 0.90);

/// Every size that words are written in, so that the same kind of thing always
/// looks the same.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// What the game is called.
    Name,
    /// Across the whole screen.
    Headline,
    /// The credits someone has.
    Purse,
    Title,
    /// Any other number of something.
    Figure,
    /// On keys, and what is happening.
    Strong,
    Words,
    /// Labels and details.
    Small,
}

impl Size {
    pub fn px(self) -> f32 {
        match self {
            Self::Name => 112.0,
            Self::Headline => 72.0,
            Self::Purse => 42.0,
            Self::Title => 32.0,
            Self::Figure => 26.0,
            Self::Strong => 22.0,
            Self::Words => 20.0,
            Self::Small => 16.0,
        }
    }

    fn bold(self) -> bool {
        !matches!(self, Self::Words | Self::Small)
    }
}

#[derive(Resource)]
pub struct Letters {
    normal: Handle<Font>,
    bold: Handle<Font>,
    pub credit: Handle<Image>,
    pub click: Handle<Image>,
    pub memory: Handle<Image>,
    pub agenda: Handle<Image>,
    advancement: Handle<Image>,
    virus: Handle<Image>,
    pub core: Handle<Image>,
    hq: Handle<Image>,
    rd: Handle<Image>,
    archives: Handle<Image>,
    subroutine: Handle<Image>,
    trash: Handle<Image>,
    recurring: Handle<Image>,
    link: Handle<Image>,
}

impl FromWorld for Letters {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let symbol = |name: &str| assets.load(format!("symbols/{name}.png"));
        Self {
            normal: assets.load("fonts/Inter-SemiBold.otf"),
            bold: assets.load("fonts/Inter-Bold.otf"),
            credit: symbol("credit"),
            click: symbol("click"),
            memory: symbol("mu"),
            agenda: symbol("agenda"),
            advancement: symbol("advancement"),
            virus: symbol("virus"),
            core: symbol("core"),
            hq: symbol("hq"),
            rd: symbol("rd"),
            archives: symbol("archives"),
            subroutine: symbol("subroutine"),
            trash: symbol("trash_ability"),
            recurring: symbol("recurring"),
            link: symbol("link"),
        }
    }
}

impl Letters {
    pub fn text(&self, words: &str, size: Size, colour: Color) -> impl Bundle + use<> {
        self.print(
            words,
            if size.bold() {
                &self.bold
            } else {
                &self.normal
            },
            size,
            colour,
        )
    }

    fn print(
        &self,
        words: &str,
        font: &Handle<Font>,
        size: Size,
        colour: Color,
    ) -> impl Bundle + use<> {
        (
            Text::new(words),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(size.px()),
                ..default()
            },
            TextColor(colour),
            // Whatever is behind it changes all the time.
            TextShadow {
                offset: Vec2::splat(1.5),
                color: Color::srgba(0.0, 0.0, 0.05, 0.8),
            },
            Pickable::IGNORE,
        )
    }

    pub fn symbol(&self, image: &Handle<Image>, size: f32, colour: Color) -> impl Bundle + use<> {
        (
            ImageNode {
                color: colour,
                ..ImageNode::new(image.clone())
            },
            Node {
                width: px(size),
                height: px(size),
                ..default()
            },
            Pickable::IGNORE,
        )
    }

    /// Part of what a card says.
    fn piece(&self, word: &mut ChildSpawnerCommands, piece: &Piece) {
        const SIZE: Size = Size::Words;
        match piece {
            Piece::Letters { text, look } => {
                let (font, colour) = match look {
                    Look::Plain => (&self.normal, INK),
                    Look::Strong => (&self.bold, LIME),
                    Look::Aside => (&self.normal, SOFT),
                };
                word.spawn(self.print(text, font, SIZE, colour));
            }
            Piece::Symbol(symbol) => {
                let image = match symbol.as_str() {
                    "mu" => &self.memory,
                    "subroutine" => &self.subroutine,
                    "trash" => &self.trash,
                    "recurring-credit" => &self.recurring,
                    "link" => &self.link,
                    unit => self.unit(unit),
                };
                word.spawn(self.symbol(image, SIZE.px(), INK));
            }
        }
    }

    /// The arrow that begins every subroutine.
    pub fn subroutine(&self) -> impl Bundle + use<> {
        self.symbol(&self.subroutine, 23.0, INK)
    }

    /// What something costs, after its name.
    pub fn costs(
        &self,
        row: &mut ChildSpawnerCommands,
        costs: &[(u32, &str)],
        size: Size,
        colour: Color,
    ) {
        for (count, unit) in costs.iter().filter(|(count, _)| *count > 0) {
            row.spawn(self.text(&count.to_string(), size, colour));
            row.spawn(self.symbol(self.unit(unit), size.px() * 0.9, colour));
        }
    }

    /// The name of a pile of cards, and how many are in it.
    fn pile(
        &self,
        row: &mut ChildSpawnerCommands,
        symbol: Option<&Handle<Image>>,
        name: &str,
        count: Option<usize>,
    ) {
        if let Some(symbol) = symbol {
            row.spawn(self.symbol(symbol, 20.0, SOFT));
        }
        row.spawn(self.text(name, Size::Words, SOFT));
        if let Some(count) = count {
            row.spawn(self.text(&count.to_string(), Size::Strong, INK));
        }
    }

    fn unit(&self, unit: &str) -> &Handle<Image> {
        match unit {
            "click" => &self.click,
            "virus" => &self.virus,
            _ => &self.credit,
        }
    }
}

/// Drawn again whenever the table changes.
#[derive(Component)]
pub struct Redrawn;

/// Keeps a label over a point of the table.
#[derive(Component)]
pub struct Pin(pub Vec3);

/// The text of the card being pointed at.
#[derive(Component)]
pub struct Closer;

/// What a server would cost to run on, while it is pointed at.
#[derive(Component)]
pub struct Forecast;

/// Red at the edges of the screen when damage is done.
#[derive(Component)]
pub struct Hurt;

pub fn set_up(mut commands: Commands) {
    commands.spawn((
        Hurt,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            border: UiRect::all(px(46)),
            ..default()
        },
        BorderColor::all(Color::NONE),
        Pickable::IGNORE,
    ));
}

/// Sizes everything to the window.
pub fn fit(window: Single<&Window>, mut scale: ResMut<UiScale>) {
    let wide = HEIGHT * VIEW.x / VIEW.y;
    let to = (window.height() / HEIGHT)
        .min(window.width() / wide)
        .max(0.3);
    if (scale.0 - to).abs() > 0.001 {
        scale.0 = to;
    }
}

pub fn pin(
    camera: Single<(&Camera, &GlobalTransform)>,
    scale: Res<UiScale>,
    mut pins: Query<(&Pin, &mut Node)>,
) {
    let (camera, place) = *camera;
    for (pin, mut node) in &mut pins {
        let Ok(spot) = camera.world_to_viewport(place, pin.0) else {
            continue;
        };
        let (left, top) = (px(spot.x / scale.0), px(spot.y / scale.0));
        if node.left != left || node.top != top {
            node.left = left;
            node.top = top;
        }
    }
}

/// A row of things centred on a point of the table.
fn pinned(spot: Vec3) -> impl Bundle {
    (
        Redrawn,
        Pin(spot),
        Node {
            position_type: PositionType::Absolute,
            align_items: AlignItems::Center,
            column_gap: px(6),
            padding: UiRect::axes(px(9), px(3)),
            border_radius: BorderRadius::all(px(7)),
            ..default()
        },
        UiTransform::from_translation(Val2::percent(-50.0, -50.0)),
        Pickable::IGNORE,
    )
}

pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    art: Res<CardArt>,
    mut faces: ResMut<Assets<Face>>,
    old: Query<Entity, With<Redrawn>>,
    pads: Query<(&ServerPad, &Hovered)>,
    mut before: Local<(bool, Option<String>)>,
) {
    let busy = playback.busy();
    let pointed = pads.iter().find(|(_, hovered)| hovered.0);
    let pointed = pointed.map(|(pad, _)| pad.0.clone());
    let now = (busy, pointed);
    let lobby = table.on != Screen::Game;
    if !table.is_changed() && !theme.is_changed() && (lobby || *before == now) {
        return;
    }
    before.clone_from(&now);
    let pointed = now.1;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if lobby {
        return;
    }
    let scene = &table.scene;
    let l = &*letters;
    servers(&mut commands, &table, l, pointed.as_deref());
    piles(&mut commands, &table, l);
    on_cards(&mut commands, &table, l);
    if !table.caption.is_empty() && (busy || scene.run.is_none()) {
        commands.spawn((
            Redrawn,
            Caption,
            Node {
                position_type: PositionType::Absolute,
                top: px(8),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
            children![(
                backed(),
                children![l.text(&table.caption, Size::Strong, INK)]
            )],
        ));
        if busy && !scene.yours {
            commands.spawn((
                Redrawn,
                Caption,
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(57),
                    right: px(24),
                    ..default()
                },
                Pickable::IGNORE,
                children![(
                    backed(),
                    children![l.text("Space to skip ahead", Size::Small, SOFT)]
                )],
            ));
        }
    }
    if let Some(run) = &scene.run {
        let named = run.ice.as_ref().map(|ice| art.glow_of(ice.name));
        choices::ice(&mut commands, run, named.unwrap_or(LinearRgba::WHITE), l);
    }
    let theme = *theme;
    let mut pen = Pen {
        letters: l,
        theme,
        faces: &mut faces,
    };
    console::draw(&mut commands, &table, busy, &mut pen);
    if scene.ending.is_none() || busy {
        choices::draw(&mut commands, &table, busy, &mut pen);
    }
    if let Some(ending) = &scene.ending
        && !busy
    {
        commands
            .spawn((
                Redrawn,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    row_gap: px(18),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.02, 0.78)),
                GlobalZIndex(20),
            ))
            .with_children(|screen| {
                screen.spawn(l.text(
                    ending.title,
                    Size::Headline,
                    if ending.won { LIME } else { PINK },
                ));
                screen.spawn(l.text(&ending.detail, Size::Strong, INK));
                screen
                    .spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: px(18),
                        ..default()
                    })
                    .with_children(|keys| {
                        for (words, look, pick) in [
                            ("Rematch", KeyLook::Main, Pick::Rematch),
                            ("Change decks", KeyLook::Other, Pick::Go(Go::Matchup)),
                            ("Home", KeyLook::Dark, Pick::Go(Go::Home)),
                        ] {
                            pen.key(keys, words, &[], look, Some(pick));
                        }
                    });
            });
    }
}

/// The name of every server, and how many cards are in it if that is known.
fn servers(commands: &mut Commands, table: &Table, l: &Letters, pointed: Option<&str>) {
    let board = &table.scene.board;
    let strips = lanes(board.servers.len());
    for (server, lane) in board.servers.iter().zip(&strips) {
        let here = pointed == Some(server.name.as_str());
        let covered =
            Grip::of(&table.scene) == Grip::Laid || table.show.is_some() && lane.x.abs() < 1.7;
        // Whether to run on it is written there instead.
        let asked = here && table.about_server(&server.name).is_some();
        if covered || asked {
            continue;
        }
        let central = match server.name.as_str() {
            "HQ" => Some(&l.hq),
            "R&D" => Some(&l.rd),
            "Archives" => Some(&l.archives),
            _ => None,
        };
        let cards = cards_in(board, &server.name);
        commands
            .spawn((pinned(at(lane.x, 0.28, 0.0)), plate()))
            .with_children(|row| {
                l.pile(row, central, &server.name, cards);
                if board.mark.as_ref() == Some(&server.name) {
                    row.spawn(l.text("your mark", Size::Small, LIME));
                }
            });
    }
}

/// How many cards are in a central server, not counting its root.
fn cards_in(board: &Board, server: &str) -> Option<usize> {
    match server {
        "HQ" => Some(board.hand),
        "R&D" => Some(board.deck),
        "Archives" => Some(board.archives.0.len() + board.archives.1),
        _ => None,
    }
}

/// Dark behind words that lie on the scene, which can be bright.
pub fn plate() -> impl Bundle {
    BackgroundColor(PANEL.with_alpha(0.86))
}

/// A box of its own for words that are not on anything else.
pub fn backed() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(14), px(5)),
            border_radius: BorderRadius::all(px(7)),
            ..default()
        },
        plate(),
        Pickable::IGNORE,
    )
}

/// The look of a small count lying on a card.
fn chip() -> impl Bundle {
    BackgroundColor(PANEL.with_alpha(0.86))
}

/// What is lying on installed cards, over their art so that no printed number
/// is covered.
fn on_cards(commands: &mut Commands, table: &Table, l: &Letters) {
    let scene = &table.scene;
    // The picture of the ice being faced stands in front of the other servers.
    let facing = scene.run.as_ref().filter(|run| run.at_ice);
    let in_sight = |server: &&ServerShown| {
        // So does a card held up for everyone to see.
        table.show.is_none() && facing.is_none_or(|run| run.server == server.name)
    };
    let servers = || scene.board.servers.iter().filter(in_sight);
    let roots = servers().flat_map(|server| &server.root);
    let roots = roots.map(|card| {
        (
            &card.id,
            card.credits,
            card.advancement,
            card.virus,
            card.power,
            match card.bad_publicity {
                0 => String::new(),
                left => format!("{left} bad publicity"),
            },
        )
    });
    let ice = servers().flat_map(|server| &server.ice);
    let ice = ice.map(|piece| {
        let note = piece.note.clone();
        (&piece.id, 0, piece.advancement, piece.virus, 0, note)
    });
    let in_reach = |card: &&CardShown| {
        let protected = |server: &ServerShown| {
            let mut ice = server.ice.iter();
            ice.any(|piece| card.host.as_ref() == Some(&piece.id))
        };
        let mut servers = scene.board.servers.iter();
        !servers.any(|server| protected(server) && !in_sight(&server))
    };
    let rig = scene.rig.iter().filter(in_reach);
    let rig = rig.flat_map(|card| std::iter::once(card).chain(&card.hosted));
    let rig = rig.map(|card| {
        let note = card.note.clone();
        (&card.id, card.credits, 0, card.virus, card.power, note)
    });
    let counts = roots.chain(ice).chain(rig);
    let counts = counts.map(|(id, credits, advancement, virus, power, note)| {
        let on = [
            (credits, Some(&l.credit), INK),
            (advancement, Some(&l.advancement), WARNING),
            (virus, Some(&l.virus), VIRUS),
            // The game has no symbol for these.
            (power, None, POWER),
        ];
        (id.clone(), on.to_vec(), note)
    });
    let on_agendas = |zone: &'static str, on: &[u32]| {
        let agendas = on.iter().enumerate();
        let agendas = agendas.map(|(i, &agenda)| {
            let on = vec![(agenda, Some(&l.agenda), INK)];
            (format!("{zone} {i}"), on, String::new())
        });
        agendas.collect::<Vec<_>>()
    };
    let identity = vec![(scene.board.on_identity, None, POWER)];
    let counts: Vec<_> = counts
        .chain(on_agendas("scored", &scene.board.on_scored))
        .chain(on_agendas("stolen", &scene.on_stolen))
        .chain([("corp".to_owned(), identity, String::new())])
        .filter(|(_, on, note)| !note.is_empty() || on.iter().any(|(count, ..)| *count > 0))
        .collect();
    if counts.is_empty() {
        return;
    }
    let places = places(scene, None);
    for (id, on, note) in counts {
        let Some(place) = places.iter().find(|place| place.key == id) else {
            continue;
        };
        // Of a scored agenda, the next one leaves only the left side to see.
        let aside = if place.zone == Zone::Scored {
            -0.28
        } else {
            0.12
        };
        let art = at(
            place.at.x + place.width * aside,
            place.at.y + place.width * 0.12,
            place.height + 0.05,
        );
        commands
            .spawn(pinned(art))
            .insert(chip())
            .with_children(|row| {
                for (count, symbol, colour) in on {
                    if count > 0 {
                        if let Some(symbol) = symbol {
                            row.spawn(l.symbol(symbol, 20.0, colour));
                        }
                        row.spawn(l.text(&count.to_string(), Size::Strong, colour));
                        if symbol.is_none() {
                            row.spawn(l.text("power", Size::Small, colour));
                        }
                    }
                }
                if !note.is_empty() {
                    row.spawn(l.text(&note, Size::Small, SOFT));
                }
            });
    }
}

fn piles(commands: &mut Commands, table: &Table, l: &Letters) {
    let scene = &table.scene;
    for (spot, name, count) in [
        (STACK, "Stack", scene.deck),
        (HEAP, "Heap", scene.heap.len()),
    ] {
        let above = at(spot.x, spot.y + PILE * CARD / 2.0 + 0.18, 0.0);
        commands
            .spawn((pinned(above), plate()))
            .with_children(|row| l.pile(row, None, name, Some(count)));
    }
}

/// A colour of the table, made light enough to read.
pub fn light(colour: LinearRgba) -> Color {
    colour.mix(&LinearRgba::WHITE, 0.22).into()
}

fn side_by_side(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(gap),
        ..default()
    }
}

/// The part of the console that counts core damage.
#[derive(Component)]
pub struct CoreDamage;

/// Makes it jump when more is taken.
pub fn pop(
    time: Res<Time>,
    mut happened: MessageReader<Happened>,
    mut lines: Query<&mut UiTransform, With<CoreDamage>>,
    mut left: Local<f32>,
) {
    if happened
        .read()
        .any(|Happened(beat)| beat.kind == "core_damage")
    {
        *left = 1.0;
    }
    if *left > 0.0 {
        *left = (*left - time.delta_secs().min(0.05) * 1.6).max(0.0);
        for mut line in &mut lines {
            line.scale = Vec2::splat(1.0 + 0.9 * *left * *left);
        }
    }
}

/// Shows what the card being pointed at says, large enough to read. Cards in the
/// grip and those held up are that large themselves.
pub fn look_closer(
    mut commands: Commands,
    camera: Single<(&Camera, &GlobalTransform)>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    letters: Res<Letters>,
    cards: Query<(&Card, &Hovered)>,
    old: Query<Entity, With<Closer>>,
    mut shown: Local<Option<(Name, Place)>>,
) {
    let small = |card: &Card| !matches!(card.place.zone, Zone::Hand | Zone::Show);
    let mut pointed = cards
        .iter()
        .filter(|(card, hovered)| hovered.0 && small(card));
    let reading = pointed.find_map(|(card, _)| Some((card.place.name?, card.place.clone())));
    if reading == *shown {
        return;
    }
    shown.clone_from(&reading);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some((name, place)) = reading else {
        return;
    };
    // Right beside the card, on the side with more room, and growing towards
    // the middle of the screen.
    let tall = if place.zone == Zone::Ice { ICE } else { CARD };
    let half = Vec2::new(place.width, place.width * tall) / 2.0;
    let corner = |way: Vec2| {
        let spot = place.at + half * way;
        let spot = camera
            .0
            .world_to_viewport(camera.1, at(spot.x, spot.y, 0.0));
        spot.unwrap_or_default() / scale.0
    };
    let screen = window.size() / scale.0;
    let (from, to) = (corner(Vec2::new(-1.0, 1.0)), corner(Vec2::new(1.0, -1.0)));
    let middle = (from + to) / 2.0;
    let on_left = middle.x > screen.x / 2.0;
    let below = middle.y < screen.y / 2.0;
    let l = &*letters;
    commands
        .spawn((
            Closer,
            Node {
                position_type: PositionType::Absolute,
                top: if below { px(from.y.max(12.0)) } else { auto() },
                bottom: if below {
                    auto()
                } else {
                    px((screen.y - to.y).max(12.0))
                },
                left: if on_left { auto() } else { px(to.x + 18.0) },
                right: if on_left {
                    px(screen.x - from.x + 18.0)
                } else {
                    auto()
                },
                width: px(480),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(24), px(18)),
                row_gap: px(12),
                border: UiRect::left(px(4)),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(0.97)),
            BorderColor::all(light(TEAL)),
            GlobalZIndex(9),
            Pickable::IGNORE,
        ))
        .with_children(|panel| {
            panel.spawn(l.text(title(name), Size::Figure, INK));
            for line in text_of(name) {
                let row = Node {
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    column_gap: px(6),
                    row_gap: px(3),
                    ..default()
                };
                panel.spawn((row, Pickable::IGNORE)).with_children(|row| {
                    for word in line {
                        row.spawn((side_by_side(1.0), Pickable::IGNORE))
                            .with_children(|whole| {
                                for piece in word {
                                    l.piece(whole, &piece);
                                }
                            });
                    }
                });
            }
        });
}

/// The line at the top saying what just happened.
#[derive(Component)]
pub struct Caption;

/// The line saying what dropping the held card would do.
#[derive(Component)]
pub struct Saying;

/// Says what dropping the held card here would do, or where it can go.
pub fn say_landing(
    mut commands: Commands,
    dragging: Res<Dragging>,
    letters: Res<Letters>,
    old: Query<Entity, With<Saying>>,
    mut captions: Query<&mut Visibility, With<Caption>>,
    mut shown: Local<Option<(String, bool)>>,
) {
    // It takes the place of the caption.
    let caption = if dragging.0.is_some() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut seen in &mut captions {
        seen.set_if_neq(caption);
    }
    let says = dragging.0.as_ref().map(|held| {
        if let Some(landing) = held.landing() {
            return (landing.does.clone(), true);
        }
        let hint = match () {
            () if held.landings.is_empty() => "You can't play this now",
            () if held.landings.iter().any(|to| to.on.is_some()) => {
                "Drop it on a card that is lit up"
            }
            () => "Drop it on the table",
        };
        (hint.to_owned(), false)
    });
    if says == *shown {
        return;
    }
    shown.clone_from(&says);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some((says, lands)) = says else { return };
    commands
        .spawn((
            Saying,
            Node {
                position_type: PositionType::Absolute,
                top: px(12),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(10),
            Pickable::IGNORE,
        ))
        .with_children(|line| {
            line.spawn((
                Node {
                    padding: UiRect::axes(px(20), px(8)),
                    border_radius: BorderRadius::all(px(10)),
                    ..default()
                },
                BackgroundColor(PANEL.with_alpha(0.96)),
                Pickable::IGNORE,
            ))
            .with_child(letters.text(
                &says,
                Size::Strong,
                if lands { LIME } else { INK },
            ));
        });
}

/// What it would take to get into the server being pointed at.
pub fn forecast(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
    theme: Res<Theme>,
    letters: Res<Letters>,
    pads: Query<(&ServerPad, &Hovered)>,
    old: Query<Entity, With<Forecast>>,
    mut shown: Local<Option<String>>,
) {
    let open = |name: &str| !playback.busy() && table.about_server(name).is_some();
    let pointed = pads
        .iter()
        .find(|(pad, hovered)| hovered.0 && open(&pad.0))
        .map(|(pad, _)| pad.0.clone());
    if pointed == *shown && !table.is_changed() {
        return;
    }
    shown.clone_from(&pointed);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let servers = &table.scene.board.servers;
    let Some(number) = servers
        .iter()
        .position(|server| Some(&server.name) == pointed.as_ref())
    else {
        return;
    };
    let (server, lane) = (&servers[number], lanes(servers.len())[number]);
    let l = &*letters;
    commands
        .spawn((pinned(at(lane.x, 0.28, 0.0)), Forecast, chip()))
        .with_children(|row| {
            row.spawn(l.text(&format!("Run {}", server.name), Size::Strong, INK));
            row.spawn(l.symbol(&l.click, 21.0, light(theme.runner.clicks)));
            if let Some(held) = cards_in(&table.scene.board, &server.name) {
                row.spawn(l.text(&count(held, "card"), Size::Small, SOFT));
            }
        });
    let tolls = table.forecast(&server.name);
    for (i, piece) in server.ice.iter().enumerate() {
        let spot = at(lane.x, ice_y(lane, i, server.ice.len()), 0.0);
        let toll = tolls.iter().find(|toll| toll.id == piece.id);
        let costs = toll.and_then(|toll| toll.costs.as_ref());
        commands
            .spawn((pinned(spot), Forecast, chip()))
            .with_children(|row| match (&piece.ice, costs) {
                (None, _) => {
                    row.spawn(l.text("Unrezzed", Size::Small, SOFT));
                }
                (Some(_), None) => {
                    row.spawn(l.text("Can't break", Size::Words, PINK));
                }
                (Some(_), Some(costs)) => {
                    let with: Vec<&str> = toll
                        .iter()
                        .flat_map(|toll| &toll.with)
                        .map(|name| title(name))
                        .collect();
                    row.spawn(l.text(&with.join(", "), Size::Small, SOFT));
                    for (count, unit) in costs.iter().filter(|(count, _)| *count > 0) {
                        row.spawn(l.text(&count.to_string(), Size::Strong, LIME));
                        row.spawn(l.symbol(l.unit(unit), 22.0, LIME));
                    }
                }
            });
    }
}

/// What the number being pointed at means, or what clicking it would do.
#[derive(Component)]
pub struct Explanation;

struct Explained {
    title: String,
    /// What it costs, and whether the Runner is short of it.
    costs: Vec<(u32, &'static str, bool)>,
    note: String,
}

fn explained(control: Control, table: &Table) -> Explained {
    let scene = &table.scene;
    let option = control.option(table).map(|number| &table.options()[number]);
    let costs = option.map(|option| {
        let costs = option.costs.iter();
        costs.map(|&(count, unit)| (count, unit, false)).collect()
    });
    let costs: Vec<_> = costs.unwrap_or_default();
    let can = option.is_some();
    let plain = |title: String, note: String| Explained {
        title,
        costs: costs.clone(),
        note,
    };
    match control {
        Control::Credits if can => plain("Gain 1 credit".to_owned(), String::new()),
        Control::Credits if scene.run_credits > 0 => plain(
            count(scene.credits as usize, "credit"),
            format!("and {} more for this run only", scene.run_credits),
        ),
        Control::Credits => plain(count(scene.credits as usize, "credit"), String::new()),
        Control::EndTurn => plain(
            if scene.yours {
                "End turn"
            } else {
                "The Corp's turn"
            }
            .to_owned(),
            ending_note(scene, can),
        ),
        Control::Tag if can => plain("Remove 1 tag".to_owned(), String::new()),
        Control::Tag if scene.yours && table.asking() == "Action" => Explained {
            title: "Remove 1 tag".to_owned(),
            costs: vec![(1, "click", false), (2, "credit", true)],
            note: format!("You have {}", count(scene.credits as usize, "credit")),
        },
        Control::Tag => plain(
            count(scene.tags as usize, "tag"),
            "While you are tagged, the Corp can trash your resources".to_owned(),
        ),
        Control::Stack => plain(
            if can { "Draw a card" } else { "Your stack" }.to_owned(),
            format!("{} left", count(scene.deck, "card")),
        ),
        Control::Points => plain(
            format!("{} agenda points", scene.points),
            format!("Steal {} to win", scene.points_to_win),
        ),
        Control::CorpPoints => plain(
            format!("{} agenda points", scene.board.points),
            format!("The Corp wins at {}", scene.board.points_to_win),
        ),
        Control::Memory => plain(
            "Memory".to_owned(),
            format!("Your programs use {} of {}", scene.memory.0, scene.memory.1),
        ),
        Control::CoreDamage => plain(
            format!("{} core damage", scene.core_damage),
            format!("Your max hand size is {}", scene.maximum_hand_size),
        ),
    }
}

/// What ending the turn would do, or why it can't end yet.
fn ending_note(scene: &Scene, can: bool) -> String {
    if !scene.yours {
        return String::new();
    }
    if !can {
        return match scene.clicks {
            0 => String::new(),
            clicks => format!(
                "You still have {} to spend",
                count(clicks as usize, "click")
            ),
        };
    }
    let Ok(keep) = usize::try_from(scene.maximum_hand_size) else {
        return "Your max hand size is below 0, so this will flatline you".to_owned();
    };
    match scene.hand.len().saturating_sub(keep) {
        0 => String::new(),
        over => format!(
            "You will discard {} (max hand size {keep})",
            count(over, "card")
        ),
    }
}

/// Clear of every number in the Runner's console.
fn over_console() -> Vec3 {
    at(CONSOLE.x + 1.0, CONSOLE.y + 0.42, 0.0)
}

/// Explains the number being pointed at.
pub fn explain(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
    theme: Res<Theme>,
    letters: Res<Letters>,
    controls: Query<(&Control, &Hovered)>,
    old: Query<Entity, With<Explanation>>,
    mut shown: Local<Option<Control>>,
) {
    let pointed = controls.iter().find(|(_, hovered)| hovered.0);
    let pointed = pointed.map(|(control, _)| *control);
    let pointed = pointed.filter(|_| !playback.busy());
    if pointed == *shown && !table.is_changed() {
        return;
    }
    *shown = pointed;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some(control) = pointed else {
        return;
    };
    let l = &*letters;
    let Explained { title, costs, note } = explained(control, &table);
    let (spot, edge) = match control {
        Control::EndTurn => (at(KEY.x - 0.75, KEY.y - 0.72, 0.0), LIME),
        Control::Stack => (at(STACK.x, STACK.y + 1.15, 0.0), LIME),
        Control::Credits => (over_console(), LIME),
        Control::Tag => (over_console(), WARNING),
        Control::Memory | Control::Points => (over_console(), SOFT),
        Control::CorpPoints => (at(CORP_CONSOLE.x - 0.75, CORP_CONSOLE.y - 1.0, 0.0), SOFT),
        Control::CoreDamage => (over_console(), RED),
    };
    commands
        .spawn((pinned(spot), Explanation))
        .insert((
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(16), px(10)),
                row_gap: px(4),
                border: UiRect::left(px(4)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(edge),
            GlobalZIndex(9),
        ))
        .with_children(|tip| {
            tip.spawn((side_by_side(7.0), Pickable::IGNORE))
                .with_children(|row| {
                    row.spawn(l.text(&title, Size::Strong, INK));
                    for (count, unit, short) in costs {
                        let colour = match (short, unit) {
                            (true, _) => RED,
                            (false, "click") => light(theme.runner.clicks),
                            _ => INK,
                        };
                        row.spawn((
                            Node {
                                margin: UiRect::left(px(8)),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(l.text(
                            &count.to_string(),
                            Size::Strong,
                            colour,
                        ));
                        row.spawn(l.symbol(l.unit(unit), 22.0, colour));
                    }
                });
            if !note.is_empty() {
                tip.spawn(l.text(&note, Size::Small, SOFT));
            }
        });
}

/// Flashes the edges of the screen when damage is done.
pub fn hurt(
    time: Res<Time>,
    mut happened: MessageReader<Happened>,
    mut edge: Single<&mut BorderColor, With<Hurt>>,
    mut left: Local<f32>,
) {
    if happened
        .read()
        .any(|Happened(beat)| matches!(beat.kind, "damage" | "core_damage") && beat.amount > 0)
    {
        *left = 1.0;
    }
    if *left > 0.0 {
        *left = (*left - time.delta_secs() * 1.1).max(0.0);
        **edge = BorderColor::all(Color::srgba(1.0, 0.03, 0.12, *left * 0.55));
    }
}
