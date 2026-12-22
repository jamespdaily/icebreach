//! Words and numbers over the table, and the lists of choices that are not
//! made on the table itself.

use bevy::prelude::*;
use icebreach_play::show::{Shown, title};

use crate::cards::{Card, CardArt, Hovered};
use crate::game::{Happened, Pick, Playback, Preview, Table};
use crate::layout::{HEAP, STACK, Zone, ice_y, lanes};
use crate::run::{Bar, Hologram, WIDTH};
use crate::table::{ServerPad, at};

/// The screen height everything is sized for.
const HEIGHT: f32 = 1080.0;
const INK: Color = Color::srgb(0.93, 0.96, 1.0);
const SOFT: Color = Color::srgb(0.62, 0.80, 0.90);
const PINK: Color = Color::srgb(1.0, 0.36, 0.62);
const LIME: Color = Color::srgb(0.84, 1.0, 0.30);
const PANEL: Color = Color::srgba(0.015, 0.02, 0.045, 0.90);

#[derive(Resource)]
pub struct Letters {
    normal: Handle<Font>,
    bold: Handle<Font>,
    credit: Handle<Image>,
    click: Handle<Image>,
    memory: Handle<Image>,
    agenda: Handle<Image>,
    advancement: Handle<Image>,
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
        }
    }
}

impl Letters {
    fn text(&self, words: &str, size: f32, colour: Color) -> impl Bundle + use<> {
        (
            Text::new(words),
            TextFont {
                font: if size >= 22.0 {
                    self.bold.clone()
                } else {
                    self.normal.clone()
                }
                .into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(colour),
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

    fn unit(&self, unit: &str) -> &Handle<Image> {
        match unit {
            "click" => &self.click,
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

/// The big picture of the card being pointed at.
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
        Closer,
        ImageNode::default(),
        Node {
            position_type: PositionType::Absolute,
            top: px(150),
            ..default()
        },
        Visibility::Hidden,
        GlobalZIndex(5),
        Pickable::IGNORE,
    ));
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
    let to = (window.height() / HEIGHT).max(0.3);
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
    mut was_busy: Local<bool>,
) {
    let busy = playback.busy();
    if !table.is_changed() && *was_busy == busy {
        return;
    }
    *was_busy = busy;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let scene = &table.scene;
    let l = &*letters;
    corp(&mut commands, &table, l);
    runner(&mut commands, &table, l, busy);
    if !table.caption.is_empty() && (busy || scene.run.is_none()) {
        commands.spawn((
            Redrawn,
            Node {
                position_type: PositionType::Absolute,
                top: px(16),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
            children![l.text(&table.caption, 26.0, INK)],
        ));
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

fn corp(commands: &mut Commands, table: &Table, l: &Letters) {
    let board = &table.scene.board;
    let strips = lanes(board.servers.len());
    for (server, lane) in board.servers.iter().zip(&strips) {
        let count = match server.name.as_str() {
            "HQ" => Some(board.hand),
            "R&D" => Some(board.deck),
            "Archives" => Some(board.archives.0.len() + board.archives.1),
            _ => None,
        };
        commands
            .spawn(pinned(at(lane.x, 4.50, 0.0)))
            .with_children(|row| {
                row.spawn(l.text(&server.name, 19.0, SOFT));
                if let Some(count) = count {
                    row.spawn(l.text(&count.to_string(), 22.0, INK));
                }
            });
        for card in &server.root {
            for (count, symbol, colour) in [
                (card.credits, &l.credit, INK),
                (
                    card.advancement,
                    &l.advancement,
                    Color::srgb(1.0, 0.72, 0.2),
                ),
            ] {
                if count > 0 {
                    commands
                        .spawn(pinned(at(lane.x, 2.98, 0.1)))
                        .insert(chip())
                        .with_children(|row| {
                            row.spawn(l.symbol(symbol, 20.0, colour));
                            row.spawn(l.text(&count.to_string(), 22.0, colour));
                        });
                }
            }
        }
    }
    commands
        .spawn(pinned(at(5.28, 2.52, 0.0)))
        .with_children(|row| {
            row.spawn(l.symbol(&l.credit, 24.0, INK));
            row.spawn(l.text(&board.credits.to_string(), 30.0, INK));
        });
    let points = format!("{} of {} points", board.points, table.scene.points_to_win);
    commands
        .spawn(pinned(at(5.28, 2.10, 0.0)))
        .with_child(l.text(&points, 18.0, SOFT));
}

/// The look of a small count lying on a card.
fn chip() -> impl Bundle {
    BackgroundColor(Color::srgba(0.0, 0.0, 0.02, 0.82))
}

fn runner(commands: &mut Commands, table: &Table, l: &Letters, busy: bool) {
    let scene = &table.scene;
    commands
        .spawn(pinned(at(-5.24, -2.82, 0.1)))
        .with_children(|row| {
            row.spawn(l.symbol(&l.credit, 34.0, INK));
            row.spawn(l.text(&scene.credits.to_string(), 42.0, INK));
            if scene.run_credits > 0 {
                row.spawn(l.text(&format!("+{}", scene.run_credits), 28.0, LIME));
            }
        });
    commands
        .spawn(pinned(at(-4.22, -2.82, 0.1)))
        .with_children(|row| {
            for i in 0..scene.clicks.max(4) {
                let left = i < scene.clicks;
                let colour = if left {
                    INK
                } else {
                    Color::srgba(0.6, 0.8, 0.9, 0.22)
                };
                row.spawn(l.symbol(&l.click, 27.0, colour));
            }
        });
    let (used, limit) = scene.memory;
    commands
        .spawn(pinned(at(-4.22, -3.16, 0.1)))
        .with_children(|row| {
            row.spawn(l.symbol(&l.memory, 24.0, SOFT));
            row.spawn(l.text(&format!("{used} of {limit}"), 20.0, SOFT));
        });
    let points = format!("{} of {}", scene.points, scene.points_to_win);
    commands
        .spawn(pinned(at(5.35, -1.60, 0.0)))
        .with_children(|row| {
            row.spawn(l.symbol(&l.agenda, 22.0, INK));
            row.spawn(l.text(&points, 20.0, INK));
        });
    for (spot, name, count) in [
        (STACK, "Stack", scene.deck),
        (HEAP, "Heap", scene.heap.len()),
    ] {
        commands
            .spawn(pinned(at(spot.x, -2.44, 0.0)))
            .with_children(|row| {
                row.spawn(l.text(name, 17.0, SOFT));
                row.spawn(l.text(&count.to_string(), 20.0, INK));
            });
    }
    let label = if scene.yours {
        "End turn"
    } else {
        "Corp's turn"
    };
    let can_end = !busy && table.options().iter().any(|option| option.group == "turn");
    let colour = if can_end {
        INK
    } else {
        Color::srgba(1.0, 1.0, 1.0, 0.35)
    };
    commands
        .spawn(pinned(at(5.3, -3.02, 0.26)))
        .with_child(l.text(label, 23.0, colour));
}

/// The name and strength of the ice being faced, and what it does.
fn ice(commands: &mut Commands, run: &icebreach_play::show::RunShown, l: &Letters) {
    let Some(ice) = run.ice.as_ref().filter(|_| run.at_ice) else {
        return;
    };
    let about = format!("{}, strength {}", ice.kind, ice.strength);
    let name = (None, ice.title, about.as_str(), 34.0);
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
                    ..default()
                },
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

/// Keeps each subroutine's words beside its bar, for as long as it stands.
pub fn follow_bars(
    camera: Single<(&Camera, &GlobalTransform)>,
    scale: Res<UiScale>,
    bars: Query<(&Bar, &GlobalTransform)>,
    holograms: Query<&GlobalTransform, With<Hologram>>,
    mut words: Query<(&Words, &mut Node, &mut Visibility)>,
) {
    let (camera, view) = *camera;
    let beside = WIDTH / 2.0 + 0.1;
    for (words, mut node, mut seen) in &mut words {
        let spot = match words.0 {
            Some(number) => bars
                .iter()
                .find(|(bar, _)| bar.number == number)
                .map(|(_, place)| place.transform_point(Vec3::X * beside)),
            None => holograms
                .iter()
                .next()
                .map(|place| place.transform_point(Vec3::new(beside, 0.0, -0.8))),
        };
        let spot = spot.and_then(|spot| camera.world_to_viewport(view, spot).ok());
        seen.set_if_neq(if spot.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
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
        panel(commands, l, "Choose one", "", &uses, true, true);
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
            table.scene.run.is_none(),
        );
        return;
    }
    if prompt.kind != "Action" && prompt.kind != "EndTurn" {
        commands
            .spawn((
                Redrawn,
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(50),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child(l.text(&prompt.title, 28.0, LIME));
    }
    for (number, option) in numbered {
        let spot = match (option.group, option.label.as_str()) {
            ("basic", "Draw a card") => at(STACK.x, STACK.y, 0.4),
            ("basic", _) => at(-5.24, -3.22, 0.1),
            _ => continue,
        };
        commands.spawn(pinned(spot)).with_children(|row| {
            let label = if option.label == "Draw a card" {
                "Draw"
            } else {
                &option.label
            };
            button(row, l, label, "", &[], Pick::Option(number), Some(number));
        });
    }
    if table.scene.can_undo {
        commands
            .spawn((
                Redrawn,
                Node {
                    position_type: PositionType::Absolute,
                    top: px(16),
                    right: px(18),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|row| button(row, l, "Undo", "", &[], Pick::Undo, None));
    }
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
                width: percent(100),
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
const LIT: Color = Color::srgb(0.74, 0.03, 0.32);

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

/// Shows the card being pointed at large enough to read.
pub fn look_closer(
    camera: Single<(&Camera, &GlobalTransform)>,
    window: Single<&Window>,
    art: Res<CardArt>,
    cards: Query<(&Card, &Hovered)>,
    mut closer: Single<(&mut ImageNode, &mut Node, &mut Visibility), With<Closer>>,
) {
    let (image, node, seen) = &mut *closer;
    let pointed = cards
        .iter()
        .find(|(card, hovered)| hovered.0 && !matches!(card.place.zone, Zone::Hand | Zone::Show));
    let picture = pointed.and_then(|(card, _)| {
        let name = card.place.name?;
        Some((name, art.pictures.get(name)?, card.place.at))
    });
    let Some((name, picture, spot)) = picture else {
        seen.set_if_neq(Visibility::Hidden);
        return;
    };
    let sideways = icebreach_play::show::is_ice(name);
    image.image = picture.clone();
    node.width = px(if sideways { 760 } else { 430 });
    // On the far side of the screen from the card, so as not to cover it.
    let (camera, view) = *camera;
    let x = camera
        .world_to_viewport(view, at(spot.x, spot.y, 0.0))
        .map_or(0.0, |spot| spot.x);
    let far_left = x > window.width() / 2.0;
    node.left = if far_left { px(36) } else { auto() };
    node.right = if far_left { auto() } else { px(36) };
    seen.set_if_neq(Visibility::Inherited);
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
        .spawn((pinned(at(lane.x, 0.36, 0.2)), Forecast, chip()))
        .with_child(l.text(&format!("Run {}", server.name), 22.0, INK));
    let tolls = table.forecast(&server.name);
    for (i, piece) in server.ice.iter().enumerate() {
        let spot = at(lane.x, ice_y(lane, i, server.ice.len()), 0.2);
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

/// Flashes the edges of the screen when damage is done.
pub fn hurt(
    time: Res<Time>,
    mut happened: MessageReader<Happened>,
    mut edge: Single<&mut BorderColor, With<Hurt>>,
    mut left: Local<f32>,
) {
    if happened
        .read()
        .any(|Happened(beat)| beat.kind == "damage" && beat.amount > 0)
    {
        *left = 1.0;
    }
    if *left > 0.0 {
        *left = (*left - time.delta_secs() * 1.1).max(0.0);
        **edge = BorderColor::all(Color::srgba(1.0, 0.03, 0.12, *left * 0.55));
    }
}
