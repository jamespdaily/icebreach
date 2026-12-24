//! Words and numbers over the table, and the lists of choices that are not
//! made on the table itself.

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::show::{Board, CardShown, Name, Prompt, Scene, ServerShown, Shown, title};
use icebreach_play::text::count;

use crate::cards::{Card, Hovered};
use crate::counters::{Control, click_spots, hidden_tags};
use crate::drag::Dragging;
use crate::game::{Happened, Pick, Playback, Preview, Table};
use crate::layout::{
    CARD, CORP_CREDITS, CREDITS, Grip, HEAP, ICE, KEY, MEMORY, PILE, Place, SCORED, STACK, STOLEN,
    Zone, ice_y, lanes, places,
};
use crate::run::{BESIDE, Bar, HEIGHT as ICE_HEIGHT, Hologram};
use crate::shafts::ServerPad;
use crate::table::{VIEW, at, seen};
use crate::theme::Theme;
use crate::words::{Look, Piece, text_of};

/// The screen height everything is sized for.
const HEIGHT: f32 = 1080.0;
const INK: Color = Color::srgb(0.93, 0.96, 1.0);
pub const SOFT: Color = Color::srgb(0.62, 0.80, 0.90);
const PINK: Color = Color::srgb(1.0, 0.36, 0.62);
const LIME: Color = Color::srgb(0.84, 1.0, 0.30);
const RED: Color = Color::srgb(1.0, 0.27, 0.22);
/// The colour of a printed virus counter.
const VIRUS: Color = Color::srgb(1.0, 0.55, 0.22);
const POWER: Color = Color::srgb(0.45, 0.85, 1.0);
/// Something the Corp would rather nobody knew.
const SCANDAL: Color = Color::srgb(1.0, 0.72, 0.2);
const SPENT: Color = Color::srgba(1.0, 1.0, 1.0, 0.24);
pub const PANEL: Color = Color::srgba(0.015, 0.02, 0.045, 0.90);

#[derive(Resource)]
pub struct Letters {
    normal: Handle<Font>,
    bold: Handle<Font>,
    credit: Handle<Image>,
    click: Handle<Image>,
    memory: Handle<Image>,
    agenda: Handle<Image>,
    advancement: Handle<Image>,
    virus: Handle<Image>,
    core: Handle<Image>,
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
    pub fn text(&self, words: &str, size: f32, colour: Color) -> impl Bundle + use<> {
        let bold = size >= 22.0;
        self.print(
            words,
            if bold { &self.bold } else { &self.normal },
            size,
            colour,
        )
    }

    fn print(
        &self,
        words: &str,
        font: &Handle<Font>,
        size: f32,
        colour: Color,
    ) -> impl Bundle + use<> {
        (
            Text::new(words),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(size),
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

    fn symbol(&self, image: &Handle<Image>, size: f32, colour: Color) -> impl Bundle + use<> {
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
        const SIZE: f32 = 20.0;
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
                word.spawn(self.symbol(image, SIZE, INK));
            }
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
pub struct Pin(Vec3);

/// The text of the card being pointed at.
#[derive(Component)]
pub struct Closer;

/// What a server would cost to run on, while it is pointed at.
#[derive(Component)]
pub struct Forecast;

/// The words beside a subroutine's bar, or beside the picture of the ice.
#[derive(Component)]
pub struct Words(Option<usize>);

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
            padding: UiRect::horizontal(px(5)),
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
    old: Query<Entity, With<Redrawn>>,
    pads: Query<(&ServerPad, &Hovered)>,
    mut before: Local<(bool, Option<String>)>,
) {
    let busy = playback.busy();
    let pointed = pads.iter().find(|(_, hovered)| hovered.0);
    let pointed = pointed.map(|(pad, _)| pad.0.clone());
    let now = (busy, pointed);
    if !table.is_changed() && *before == now {
        return;
    }
    before.clone_from(&now);
    let pointed = now.1;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let scene = &table.scene;
    let l = &*letters;
    corp(&mut commands, &table, l, pointed.as_deref());
    runner(&mut commands, &table, l, busy);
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
            children![l.text(&table.caption, 24.0, INK)],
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
                children![l.text("Space to skip ahead", 16.0, SOFT)],
            ));
        }
    }
    if let Some(run) = &scene.run {
        ice(&mut commands, run, l);
    }
    if !busy {
        choices(&mut commands, &table, l);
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
                screen.spawn(l.text(ending.title, 72.0, if ending.won { LIME } else { PINK }));
                screen.spawn(l.text(&ending.detail, 24.0, INK));
                button(screen, l, "New game", "", &[], Pick::NewGame, None);
            });
    }
}

fn corp(commands: &mut Commands, table: &Table, l: &Letters, pointed: Option<&str>) {
    let theirs = light(Theme::new(table).corp.accent);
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
        let colour = if here { LIME } else { INK };
        commands
            .spawn(pinned(at(lane.x, 0.28, 0.0)))
            .with_children(|row| {
                if let Some(symbol) = central {
                    row.spawn(l.symbol(symbol, 23.0, colour));
                }
                row.spawn(l.text(&server.name, 20.0, colour));
                if board.mark.as_ref() == Some(&server.name) {
                    row.spawn(l.text("your mark", 18.0, LIME));
                }
                if let Some(count) = cards_in(board, &server.name).filter(|_| here) {
                    row.spawn(l.text(&count.to_string(), 26.0, INK));
                }
            });
    }
    for (left, spot) in click_spots(Side::Corp, board.clicks) {
        gem(commands, l, left, spot);
    }
    commands
        .spawn(pinned(at(CORP_CREDITS.x, CORP_CREDITS.y, 0.0)))
        .insert(Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(2),
            ..default()
        })
        .with_children(|screen| {
            screen
                .spawn((side_by_side(8.0), Pickable::IGNORE))
                .with_children(|row| {
                    row.spawn(l.symbol(&l.credit, 30.0, INK));
                    row.spawn(l.text(&board.credits.to_string(), 40.0, INK));
                });
            // The game has no symbol for this.
            if board.bad_publicity > 0 {
                let publicity = format!("{} bad publicity", board.bad_publicity);
                screen.spawn(l.text(&publicity, 16.0, SCANDAL));
            }
        });
    let points = (board.points, board.points_to_win);
    let scored = at(SCORED.x, SCORED.y, 0.0);
    score(commands, scored, l, "", points, theirs);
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

/// The symbol on a click that is left, or was spent.
fn gem(commands: &mut Commands, l: &Letters, left: bool, spot: Vec3) {
    let colour = if left { Color::WHITE } else { SPENT };
    commands
        .spawn(pinned(spot))
        .with_child(l.symbol(&l.click, 21.0, colour));
}

/// How close someone is to winning.
fn score(
    commands: &mut Commands,
    spot: Vec3,
    l: &Letters,
    word: &str,
    (points, to_win): (u32, u32),
    colour: Color,
) {
    commands.spawn(pinned(spot)).with_children(|row| {
        if !word.is_empty() {
            row.spawn(l.text(word, 18.0, SOFT));
        }
        row.spawn(l.symbol(&l.agenda, 27.0, colour));
        row.spawn(l.text(&points.to_string(), 28.0, INK));
        let of = format!("/ {to_win}");
        row.spawn(l.text(&of, 20.0, SOFT));
    });
}

/// The look of a small count lying on a card.
fn chip() -> impl Bundle {
    BackgroundColor(Color::srgba(0.0, 0.0, 0.02, 0.82))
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
        let amber = Color::srgb(1.0, 0.72, 0.2);
        let on = [
            (credits, Some(&l.credit), INK),
            (advancement, Some(&l.advancement), amber),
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
                        row.spawn(l.text(&count.to_string(), 22.0, colour));
                        if symbol.is_none() {
                            row.spawn(l.text("power", 15.0, colour));
                        }
                    }
                }
                if !note.is_empty() {
                    row.spawn(l.text(&note, 16.0, SOFT));
                }
            });
    }
}

fn runner(commands: &mut Commands, table: &Table, l: &Letters, busy: bool) {
    let scene = &table.scene;
    commands
        .spawn(pinned(at(CREDITS.x, CREDITS.y, 0.0)))
        .with_children(|row| {
            let size = if scene.credits < 10 { 58.0 } else { 50.0 };
            row.spawn(l.symbol(&l.credit, size * 0.7, INK));
            row.spawn(l.text(&scene.credits.to_string(), size, INK));
            if scene.run_credits > 0 {
                row.spawn(l.text(&format!("+{}", scene.run_credits), 28.0, LIME));
            }
        });
    for (left, spot) in click_spots(Side::Runner, scene.clicks) {
        gem(commands, l, left, spot);
    }
    let can_end = !busy && Control::EndTurn.option(table).is_some();
    let words = match (scene.yours, can_end) {
        // What can be done in the run is there instead.
        _ if scene.run.is_some() => None,
        (_, true) => Some(("End turn", Color::WHITE)),
        (true, false) => Some(("End turn", SOFT.with_alpha(0.55))),
        // The first turn has not begun.
        (false, false) if Grip::of(&table.scene) == Grip::Laid => None,
        (false, false) => Some(("Corp\u{2019}s turn", SOFT.with_alpha(0.75))),
    };
    if let Some((words, colour)) = words {
        commands
            .spawn(pinned(at(KEY.x, KEY.y, 0.02)))
            .with_child(l.text(words, 24.0, colour));
    }
    if let Some((spot, more)) = hidden_tags(scene.tags) {
        let dark = Color::srgb(0.16, 0.10, 0.0);
        commands
            .spawn(pinned(spot))
            .with_child(l.text(&format!("+{more}"), 20.0, dark));
    }

    commands
        .spawn(pinned(at(MEMORY.x, MEMORY.y + 0.12, 0.0)))
        .with_children(|row| {
            let (used, limit) = scene.memory;
            row.spawn(l.symbol(&l.memory, 24.0, INK));
            row.spawn(l.text(&format!("{used} / {limit}"), 23.0, INK));
        });

    let stolen = at(STOLEN.x, STOLEN.y, 0.0);
    let points = (scene.points, scene.points_to_win);
    score(commands, stolen, l, "Stolen", points, INK);
    for (spot, name, count) in [
        (STACK, "Stack", scene.deck),
        (HEAP, "Heap", scene.heap.len()),
    ] {
        commands
            .spawn(pinned(at(spot.x, spot.y + PILE * CARD / 2.0 + 0.18, 0.0)))
            .with_children(|row| {
                row.spawn(l.text(name, 17.0, SOFT));
                row.spawn(l.text(&count.to_string(), 20.0, INK));
            });
    }
    if scene.core_damage > 0 {
        commands
            .spawn((pinned(at(-5.0, -3.84, 0.0)), CoreDamage))
            .with_children(|row| {
                // Past a handful, a number is easier to read.
                let symbols = scene.core_damage.min(4);
                row.spawn((side_by_side(0.0), Pickable::IGNORE))
                    .with_children(|row| {
                        for _ in 0..symbols {
                            row.spawn(l.symbol(&l.core, 24.0, RED));
                        }
                    });
                let words = format!("{} core damage", scene.core_damage);
                row.spawn(l.text(&words, 16.0, RED));
                let keep = format!("Max hand size {}", scene.maximum_hand_size);
                row.spawn((
                    Node {
                        margin: UiRect::left(px(12)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_child(l.text(&keep, 16.0, INK));
            });
    }
}

/// A colour of the table, made light enough to read.
fn light(colour: LinearRgba) -> Color {
    colour.mix(&LinearRgba::WHITE, 0.22).into()
}

fn side_by_side(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(gap),
        ..default()
    }
}

/// The line that says what core damage has done.
#[derive(Component)]
pub struct CoreDamage;

/// Makes that line jump when more is taken.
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

/// The name and strength of the ice being faced, and what it does.
fn ice(commands: &mut Commands, run: &icebreach_play::show::RunShown, l: &Letters) {
    let Some(ice) = run.ice.as_ref().filter(|_| run.at_ice) else {
        return;
    };
    let about = format!("{}, strength {}", ice.kind, ice.strength);
    let name = (None, ice.title, about.as_str(), 36.0);
    let subroutines = ice.subroutines.iter().enumerate();
    let subroutines =
        subroutines.map(|(i, (main, more))| (Some(i), main.as_str(), more.as_str(), 22.0));
    for (bar, main, more, size) in std::iter::once(name).chain(subroutines) {
        commands
            .spawn((
                Redrawn,
                Words(bar),
                Node {
                    position_type: PositionType::Absolute,
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::new(px(8), px(60), px(5), px(5)),
                    ..default()
                },
                away_to_the_right(),
                UiTransform::from_translation(Val2::percent(0.0, -50.0)),
                Pickable::IGNORE,
                Visibility::Hidden,
            ))
            .with_children(|words| {
                words.spawn(l.text(main, size, INK));
                if !more.is_empty() {
                    words.spawn(l.text(more, 16.0, SOFT));
                }
            });
    }
}

/// Dark behind the start of a line, so that it can be read over anything.
fn away_to_the_right() -> BackgroundGradient {
    let stops = [(0.86, 0.0), (0.78, 60.0), (0.0, 100.0)];
    let stops = stops.map(|(dark, along)| ColorStop::percent(PANEL.with_alpha(dark), along));
    BackgroundGradient::from(LinearGradient::to_right(stops.into()))
}

/// Keeps each subroutine's words beside its bar, for as long as it stands.
pub fn follow_bars(
    camera: Single<(&Camera, &GlobalTransform)>,
    scale: Res<UiScale>,
    bars: Query<(&Bar, &GlobalTransform)>,
    holograms: Query<&GlobalTransform, With<Hologram>>,
    mut words: Query<(&Words, &mut Node, &mut Visibility)>,
) {
    let (camera, view) = *camera;
    let beside = BESIDE;
    for (words, mut node, mut visible) in &mut words {
        let spot = match words.0 {
            Some(number) => bars
                .iter()
                .find(|(bar, _)| bar.number == number)
                .map(|(_, place)| place.transform_point(Vec3::X * 0.11)),
            None => holograms.iter().next().map(|place| {
                place.transform_point(Vec3::new(beside - 0.09, 0.0, 0.3 - ICE_HEIGHT / 2.0))
            }),
        };
        let spot = spot.and_then(|spot| camera.world_to_viewport(view, spot).ok());
        visible.set_if_neq(seen(spot.is_some()));
        if let Some(spot) = spot {
            node.left = px(spot.x / scale.0);
            node.top = px(spot.y / scale.0);
        }
    }
}

/// Everything that can be picked but is not on the table.
fn choices(commands: &mut Commands, table: &Table, l: &Letters) {
    let Some(prompt) = &table.scene.prompt else {
        return;
    };
    let numbered = prompt.options.iter().enumerate();
    if let Some(card) = &table.menu {
        let uses: Vec<_> = numbered
            .filter(|(_, option)| option.card.as_ref() == Some(card))
            .collect();
        let onto_ice = uses.iter().all(|(_, option)| option.onto.is_some());
        let (title, detail) = if onto_ice {
            (
                "Install it on which ice?",
                "You can also click the ice itself.",
            )
        } else {
            ("Choose one", "")
        };
        panel(commands, l, title, detail, &uses, true, true);
        return;
    }
    if prompt.kind == "Server" || prompt.kind == "NameServer" {
        // The servers themselves are picked on the table.
        let others: Vec<_> = numbered
            .filter(|(_, option)| option.server.is_none())
            .collect();
        let detail = format!("{} Pick one that is lit up.", prompt.detail);
        panel(
            commands,
            l,
            &prompt.title,
            detail.trim(),
            &others,
            false,
            true,
        );
        undo(commands, table, l);
        return;
    }
    if !table.picked_in_place() && table.scene.run.is_some() {
        beside_the_key(commands, l, prompt, &numbered.collect::<Vec<_>>());
        return;
    }
    if !table.picked_in_place() {
        panel(
            commands,
            l,
            &prompt.title,
            &prompt.detail,
            &numbered.collect::<Vec<_>>(),
            false,
            Grip::of(&table.scene) == Grip::Fan,
        );
        return;
    }
    if prompt.kind != "Action" && prompt.kind != "EndTurn" {
        commands
            .spawn((
                Redrawn,
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(48),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|line| {
                line.spawn((
                    Node {
                        padding: UiRect::axes(px(20), px(6)),
                        border_radius: BorderRadius::all(px(20)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    Pickable::IGNORE,
                ))
                .with_child(l.text(&prompt.title, 26.0, LIME));
            });
    }
    undo(commands, table, l);
}

fn undo(commands: &mut Commands, table: &Table, l: &Letters) {
    if table.scene.can_undo {
        commands
            .spawn((
                Redrawn,
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(56),
                    right: px(18),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|row| button(row, l, "Undo", "", &[], Pick::Undo, None));
    }
}

/// What can be done in a run, one above the other where the key that ends the
/// turn is, so that the run itself stays in sight.
fn beside_the_key(
    commands: &mut Commands,
    l: &Letters,
    prompt: &Prompt,
    options: &[(usize, &Shown)],
) {
    commands
        .spawn((
            Redrawn,
            Node {
                position_type: PositionType::Absolute,
                bottom: percent(33),
                right: px(18),
                width: px(330),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                row_gap: px(9),
                padding: UiRect::all(px(14)),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(0.8)),
            GlobalZIndex(8),
            Pickable::IGNORE,
        ))
        .with_children(|list| {
            list.spawn(l.text(&prompt.title, 24.0, LIME));
            if !prompt.detail.is_empty() {
                list.spawn(l.text(&prompt.detail, 17.0, INK));
            }
            for (number, option) in options {
                button(
                    list,
                    l,
                    &option.label,
                    &option.detail,
                    &option.costs,
                    Pick::Option(*number),
                    Some(*number),
                );
            }
        });
}

fn panel(
    commands: &mut Commands,
    l: &Letters,
    title: &str,
    detail: &str,
    options: &[(usize, &Shown)],
    menu: bool,
    above_hand: bool,
) {
    commands
        .spawn((
            Redrawn,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(if above_hand { 292 } else { 16 }),
                left: px(0),
                // Beside the grip's place there is the stack.
                right: px(if above_hand { 0 } else { 120 }),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(8),
            Pickable::IGNORE,
        ))
        .with_children(|across| {
            across
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(px(26), px(16)),
                        row_gap: px(9),
                        max_width: px(1180),
                        border_radius: BorderRadius::all(px(12)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderColor::all(Color::srgba(0.1, 0.8, 0.9, 0.45)),
                ))
                .with_children(|panel| {
                    panel.spawn(l.text(title, 24.0, INK));
                    if !detail.is_empty() {
                        panel.spawn(l.text(detail, 17.0, SOFT));
                    }
                    panel
                        .spawn((
                            Node {
                                flex_wrap: FlexWrap::Wrap,
                                justify_content: JustifyContent::Center,
                                column_gap: px(10),
                                row_gap: px(10),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|list| {
                            for (number, option) in options {
                                button(
                                    list,
                                    l,
                                    &option.label,
                                    &option.detail,
                                    &option.costs,
                                    Pick::Option(*number),
                                    Some(*number),
                                );
                            }
                            if menu {
                                button(list, l, "Cancel", "", &[], Pick::CloseMenu, None);
                            }
                        });
                });
        });
}

const IDLE: Color = Color::srgba(0.05, 0.14, 0.20, 0.94);
/// The same lime as anything else that is pointed at, but dark enough to read on.
const LIT: Color = Color::srgb(0.24, 0.36, 0.05);

fn button(
    parent: &mut ChildSpawnerCommands,
    l: &Letters,
    label: &str,
    detail: &str,
    costs: &[(u32, &str)],
    pick: Pick,
    number: Option<usize>,
) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(16), px(6)),
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(8)),
                ..default()
            },
            BackgroundColor(IDLE),
            BorderColor::all(Color::srgba(0.1, 0.85, 0.9, 0.7)),
        ))
        .with_children(|inside| {
            inside
                .spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: px(7),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    row.spawn(l.text(label, 18.0, INK));
                    for (count, unit) in costs.iter().filter(|(count, _)| *count > 0) {
                        row.spawn(l.text(&count.to_string(), 22.0, LIME));
                        row.spawn(l.symbol(l.unit(unit), 20.0, LIME));
                    }
                });
            if !detail.is_empty() {
                inside.spawn(l.text(detail, 15.0, SOFT));
            }
        })
        .observe(move |_: On<PointerClick>, mut picks: MessageWriter<Pick>| {
            picks.write(pick);
        })
        .observe(
            move |over: On<PointerOver>,
                  mut colours: Query<&mut BackgroundColor>,
                  mut preview: ResMut<Preview>| {
                if let Ok(mut colour) = colours.get_mut(over.entity) {
                    colour.0 = LIT;
                }
                preview.set_if_neq(Preview(number));
            },
        )
        .observe(
            |out: On<PointerOut>,
             mut colours: Query<&mut BackgroundColor>,
             mut preview: ResMut<Preview>| {
                if let Ok(mut colour) = colours.get_mut(out.entity) {
                    colour.0 = IDLE;
                }
                preview.set_if_neq(Preview(None));
            },
        );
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
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(1.0)),
            BorderColor::all(SOFT.with_alpha(0.5)),
            GlobalZIndex(9),
            Pickable::IGNORE,
        ))
        .with_children(|panel| {
            panel.spawn(l.text(title(name), 26.0, INK));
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
            .with_child(letters.text(&says, 24.0, if lands { LIME } else { INK }));
        });
}

/// What it would take to get into the server being pointed at.
pub fn forecast(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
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
            row.spawn(l.text(&format!("Run {}", server.name), 22.0, INK));
            row.spawn(l.symbol(&l.click, 21.0, light(Theme::new(&table).runner.clicks)));
            if let Some(held) = cards_in(&table.scene.board, &server.name) {
                row.spawn(l.text(&count(held, "card"), 17.0, SOFT));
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
                    row.spawn(l.text("Unrezzed", 18.0, SOFT));
                }
                (Some(_), None) => {
                    row.spawn(l.text("Can't break", 20.0, PINK));
                }
                (Some(_), Some(costs)) => {
                    let with: Vec<&str> = toll
                        .iter()
                        .flat_map(|toll| &toll.with)
                        .map(|name| title(name))
                        .collect();
                    row.spawn(l.text(&with.join(", "), 17.0, SOFT));
                    for (count, unit) in costs.iter().filter(|(count, _)| *count > 0) {
                        row.spawn(l.text(&count.to_string(), 24.0, LIME));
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
        Control::Memory => plain(
            "Memory".to_owned(),
            format!("Your programs use {} of {}", scene.memory.0, scene.memory.1),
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

/// Explains the number being pointed at.
pub fn explain(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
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
        Control::Credits => (at(CREDITS.x + 0.3, CREDITS.y + 0.72, 0.0), LIME),
        Control::EndTurn => (at(KEY.x - 0.75, KEY.y - 0.72, 0.0), LIME),
        Control::Tag => (
            at(CREDITS.x + 0.6, CREDITS.y + 1.25, 0.0),
            Color::srgb(1.0, 0.77, 0.19),
        ),
        Control::Stack => (at(STACK.x, STACK.y + 1.15, 0.0), LIME),
        Control::Memory => (at(MEMORY.x + 0.75, MEMORY.y + 0.62, 0.0), SOFT),
    };
    commands
        .spawn((pinned(spot), Explanation))
        .insert((
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(16), px(10)),
                row_gap: px(4),
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(10)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(edge),
            GlobalZIndex(9),
        ))
        .with_children(|tip| {
            tip.spawn((side_by_side(7.0), Pickable::IGNORE))
                .with_children(|row| {
                    row.spawn(l.text(&title, 22.0, INK));
                    for (count, unit, short) in costs {
                        let colour = match (short, unit) {
                            (true, _) => RED,
                            (false, "click") => light(Theme::new(&table).runner.clicks),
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
                            22.0,
                            colour,
                        ));
                        row.spawn(l.symbol(l.unit(unit), 22.0, colour));
                    }
                });
            if !note.is_empty() {
                tip.spawn(l.text(&note, 17.0, SOFT));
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
