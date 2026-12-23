//! What is counted on the table: the Runner's dial with credits, clicks and
//! tags, their memory, and the Corp's screen. What can be done with a number is
//! done by clicking it.

use bevy::prelude::*;

use crate::cards::{CardArt, Hovered, left_alone, pointed_at};
use crate::game::{Happened, Pick, Playback, Table};
use crate::layout::{CARD, CORP_SCREEN, DIAL, HEAP, MEMORY, PILE, STACK};
use crate::mesh::Shape;
use crate::table::{ACID, Builder, TEAL, Unreflected, at, glow, pile_height, surface};
use crate::theme::Theme;

/// How far the dial's edge is from its middle.
const RADIUS: f32 = 0.80;
/// How high the top of its rim is.
const RIM: f32 = 0.165;
/// Where the clicks begin and end around the rim, in degrees.
const CLICKS: (f32, f32) = (-106.0, 106.0);
/// Fewer clicks than this still leave dark ones, to show what a turn has.
const USUAL_CLICKS: u32 = 4;
/// No more tags than this stick out. The last one says how many more there are.
const MOST_TAGS: u32 = 4;
const TAG: Vec2 = Vec2::new(0.27, 0.46);
/// However much money moves, no more coins than this fly.
const MOST_COINS: u32 = 10;

/// Something counted that can be pointed at, and often clicked.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Credits,
    EndTurn,
    Tag,
    Stack,
    Memory,
}

impl Control {
    /// The number of the option that clicking it picks now.
    pub fn option(self, table: &Table) -> Option<usize> {
        match self {
            Self::Credits => table.only("basic", "Gain 1 credit"),
            Self::EndTurn => table.only("turn", "End turn"),
            Self::Tag => table.only("tag", "Remove 1 tag"),
            Self::Stack => table.only("basic", "Draw a card"),
            Self::Memory => None,
        }
    }
}

/// Lit while its control can be used.
#[derive(Component)]
pub struct Outline(Control);

/// The part of the rim that ends the turn: small and dim, or large and bright
/// once it is time to.
#[derive(Component)]
pub struct EndKey {
    ready: bool,
}

#[derive(Component)]
pub struct Click;

#[derive(Component)]
pub struct Chip;

/// A tag, and how far it has come out from under the dial.
#[derive(Component)]
pub struct Tag {
    number: u32,
    out: f32,
}

#[derive(Component)]
pub struct Coin {
    from: Vec3,
    to: Vec3,
    /// Negative until it is this coin's turn.
    age: f32,
}

#[derive(Resource)]
pub struct CounterArt {
    click: Handle<StandardMaterial>,
    spent: Handle<StandardMaterial>,
    chip: Handle<StandardMaterial>,
    empty: Handle<StandardMaterial>,
    end: Handle<StandardMaterial>,
    end_pointed: Handle<StandardMaterial>,
    tag: Handle<StandardMaterial>,
    tag_dim: Handle<StandardMaterial>,
    tag_plain: Handle<StandardMaterial>,
    tag_mesh: Handle<Mesh>,
    chip_mesh: Handle<Mesh>,
    coin: Handle<Mesh>,
    coin_rim: Handle<Mesh>,
    metal: Handle<StandardMaterial>,
    runner_rim: Handle<StandardMaterial>,
    corp_rim: Handle<StandardMaterial>,
}

/// A point on the dial, clockwise from the far side of the table.
fn around(degrees: f32, distance: f32, height: f32) -> Vec3 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    at(DIAL.x + sin * distance, DIAL.y + cos * distance, height)
}

/// The angle in the middle of each click's part of the rim.
pub fn click_spots(clicks: u32) -> impl Iterator<Item = (bool, Vec3)> {
    let of = clicks.max(USUAL_CLICKS);
    let each = (CLICKS.1 - CLICKS.0) / of as f32;
    (0..of).map(move |i| {
        let middle = CLICKS.0 + each * (i as f32 + 0.5);
        (i < clicks, around(middle, 0.78 * RADIUS, RIM))
    })
}

fn tag_angle(number: u32) -> f32 {
    -34.0 - 20.0 * number as f32
}

/// Where to write how many tags are not shown, and that number.
pub fn hidden_tags(tags: u32) -> Option<(Vec3, u32)> {
    let last = MOST_TAGS - 1;
    (tags > MOST_TAGS).then(|| (around(tag_angle(last), 1.02, 0.08), tags - last))
}

pub fn build(
    commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    cards: Res<CardArt>,
    theme: Res<Theme>,
) {
    let Theme { runner, corp } = *theme;
    let mut b = Builder {
        commands,
        meshes: &mut meshes,
        materials: &mut materials,
    };
    let round = |points: &[(f32, f32)]| -> Shape {
        let points: Vec<Vec2> = points.iter().copied().map(Vec2::from).collect();
        Shape::default().turned(&points)
    };
    let metal = b.materials.add(StandardMaterial {
        emissive: LinearRgba::rgb(0.012, 0.014, 0.022),
        ..surface(LinearRgba::rgb(0.10, 0.11, 0.14), 0.4, 0.5)
    });
    let dark = b.materials.add(StandardMaterial {
        emissive: LinearRgba::rgb(0.003, 0.012, 0.018),
        ..surface(LinearRgba::rgb(0.006, 0.02, 0.03), 0.3, 0.0)
    });
    let black = b
        .materials
        .add(surface(LinearRgba::rgb(0.012, 0.012, 0.018), 0.5, 0.0));
    let off = b
        .materials
        .add(surface(LinearRgba::rgb(0.03, 0.035, 0.05), 0.5, 0.0));

    let dial = at(DIAL.x, DIAL.y, 0.0);
    let on_dial = |height: f32| Transform::from_translation(dial + Vec3::Y * height);
    let body = [
        (0.0, 0.0),
        (0.76, 0.0),
        (RADIUS, 0.04),
        (RADIUS, 0.12),
        (0.76, 0.16),
        (0.50, 0.16),
        (0.47, 0.10),
        (0.0, 0.10),
    ];
    b.put(round(&body), &metal, on_dial(0.0));
    let middle = Shape::default().sheet(Vec2::splat(0.96), 0.4799, 0.0);
    let middle = b.put(middle, &dark, on_dial(0.105));
    let ring = Shape::default().band(Vec2::splat(0.98), 0.4899, 0.045);
    let ring = b.put(ring, &cards.ready, on_dial(0.165));
    b.commands
        .entity(ring)
        .insert((Outline(Control::Credits), Unreflected));

    let dim = b.materials.add(StandardMaterial {
        emissive: runner.accent * 0.10,
        ..surface(LinearRgba::rgb(0.10, 0.012, 0.04), 0.5, 0.0)
    });
    let end = b.materials.add(glow(runner.accent, 1.5));
    let turn = |degrees: f32| degrees.to_radians();
    let idle = Shape::default().arc(0.53, 0.725, turn(112.0), turn(248.0));
    let idle = b.put(idle, &dim, on_dial(RIM));
    let ready = Shape::default().arc(0.50, 0.83, turn(109.0), turn(251.0));
    let ready = b.put(ready, &end, on_dial(RIM + 0.02));
    b.commands.entity(idle).insert(EndKey { ready: false });
    b.commands
        .entity(ready)
        .insert((EndKey { ready: true }, Visibility::Hidden));

    // The stack's outline, and one for a heap with nothing in it yet.
    let pile = Vec2::new(PILE, PILE * CARD);
    let edge = |width| Shape::default().band(pile, 0.04, width);
    let on_table = |spot: Vec2, height| Transform::from_translation(at(spot.x, spot.y, height));
    let stack = b.put(edge(0.03), &cards.ready, on_table(STACK, 0.004));
    b.commands
        .entity(stack)
        .insert((Outline(Control::Stack), Unreflected));
    b.put(edge(0.012), &off, on_table(HEAP, 0.0));
    let holder = b.sheet((0.40, 1.9), 0.05, &black, on_table(MEMORY, 0.0));
    b.sheet((1.34, 0.62), 0.03, &black, on_table(CORP_SCREEN, 0.0));
    for (entity, control) in [
        (middle, Control::Credits),
        (idle, Control::EndTurn),
        (ready, Control::EndTurn),
        (holder, Control::Memory),
    ] {
        control_with(&mut b.commands, entity, control);
    }

    let yellow = LinearRgba::rgb(0.90, 0.51, 0.013);
    let printed = |light: f32| StandardMaterial {
        base_color: Color::srgb(light, light, light),
        base_color_texture: Some(assets.load("table/tag.jpg")),
        emissive: LinearRgba::WHITE * 0.45 * light,
        emissive_texture: Some(assets.load("table/tag.jpg")),
        perceptual_roughness: 0.5,
        ..default()
    };
    let coin = [
        (0.0, 0.0),
        (0.10, 0.0),
        (0.11, 0.01),
        (0.11, 0.03),
        (0.10, 0.04),
        (0.0, 0.04),
    ];
    let art = CounterArt {
        click: b.materials.add(glow(runner.clicks, 1.3)),
        spent: off.clone(),
        chip: b.materials.add(glow(TEAL, 0.7)),
        empty: off,
        end,
        end_pointed: b.materials.add(glow(runner.accent, 3.2)),
        tag: b.materials.add(printed(1.0)),
        tag_dim: b.materials.add(printed(0.35)),
        tag_plain: b.materials.add(StandardMaterial {
            emissive: yellow * 0.45,
            ..surface(yellow, 0.5, 0.0)
        }),
        tag_mesh: b
            .meshes
            .add(Shape::default().sheet(TAG, 0.03, 0.03).build()),
        chip_mesh: b.meshes.add(
            Shape::default()
                .sheet(Vec2::new(0.29, 1.0), 0.02, 0.0)
                .build(),
        ),
        coin: b.meshes.add(round(&coin).build()),
        coin_rim: b.meshes.add(
            Shape::default()
                .band(Vec2::splat(0.17), 0.0849, 0.016)
                .build(),
        ),
        metal,
        runner_rim: b.materials.add(glow(ACID, 1.6)),
        corp_rim: b.materials.add(glow(corp.accent, 1.8)),
    };
    b.commands.insert_resource(art);
}

/// Makes a mesh something to point at and click.
pub fn control_with(commands: &mut Commands, entity: Entity, control: Control) {
    commands
        .entity(entity)
        .insert((control, Hovered(false), Pickable::default()))
        .observe(pointed_at)
        .observe(left_alone)
        .observe(use_control);
}

fn use_control(
    click: On<PointerClick>,
    controls: Query<&Control>,
    table: Res<Table>,
    mut picks: MessageWriter<Pick>,
) {
    let control = controls.get(click.entity).ok();
    if let Some(number) = control.and_then(|control| control.option(&table)) {
        picks.write(Pick::Option(number));
    }
}

/// Draws a part of the rim for each click.
pub fn show_clicks(
    mut commands: Commands,
    table: Res<Table>,
    art: Res<CounterArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    old: Query<Entity, With<Click>>,
    mut shown: Local<Option<u32>>,
) {
    let clicks = table.scene.clicks;
    if *shown == Some(clicks) {
        return;
    }
    *shown = Some(clicks);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let of = clicks.max(USUAL_CLICKS);
    let each = (CLICKS.1 - CLICKS.0) / of as f32;
    for i in 0..of {
        let from = CLICKS.0 + each * i as f32;
        let (from, to) = (from + 2.0, from + each - 2.0);
        let part = Shape::default().arc(0.53, 0.725, from.to_radians(), to.to_radians());
        commands.spawn((
            Click,
            Mesh3d(meshes.add(part.build())),
            MeshMaterial3d(if i < clicks { &art.click } else { &art.spent }.clone()),
            Transform::from_translation(at(DIAL.x, DIAL.y, RIM)),
        ));
    }
}

/// Draws a chip for each unit of memory, filled from the bottom.
pub fn show_memory(
    mut commands: Commands,
    table: Res<Table>,
    art: Res<CounterArt>,
    old: Query<Entity, With<Chip>>,
    mut shown: Local<Option<(u32, u32)>>,
) {
    let memory = table.scene.memory;
    if *shown == Some(memory) {
        return;
    }
    *shown = Some(memory);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let (used, limit) = memory;
    let each = (1.15 / limit.max(1) as f32).min(0.24);
    for i in 0..limit {
        let y = MEMORY.y - 0.80 + each * (i as f32 + 0.5);
        let filled = i < used;
        commands.spawn((
            Chip,
            Mesh3d(art.chip_mesh.clone()),
            MeshMaterial3d(if filled { &art.chip } else { &art.empty }.clone()),
            Transform::from_translation(at(MEMORY.x, y, if filled { 0.03 } else { 0.01 }))
                .with_scale(Vec3::new(1.0, 1.0, each - 0.05)),
        ));
    }
}

/// Lights whatever can be used now.
pub fn light(
    table: Res<Table>,
    playback: Res<Playback>,
    art: Res<CounterArt>,
    cards: Res<CardArt>,
    controls: Query<(&Control, &Hovered)>,
    mut outlines: Query<
        (
            &Outline,
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<EndKey>,
    >,
    mut keys: Query<(
        &EndKey,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let usable = |control: Control| !playback.busy() && control.option(&table).is_some();
    let pointed = |wanted: Control| {
        let mut controls = controls.iter();
        controls.any(|(control, hovered)| *control == wanted && hovered.0)
    };
    let seen = |yes| {
        if yes {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for (outline, mut place, mut visible, mut material) in &mut outlines {
        if outline.0 == Control::Stack {
            place.translation.y = pile_height(table.scene.deck) + 0.004;
        }
        visible.set_if_neq(seen(usable(outline.0)));
        let colour = if pointed(outline.0) {
            &cards.pointed
        } else {
            &cards.ready
        };
        if material.0 != *colour {
            material.0 = colour.clone();
        }
    }
    let ending = usable(Control::EndTurn);
    for (key, mut visible, mut material) in &mut keys {
        visible.set_if_neq(seen(key.ready == ending));
        let colour = if pointed(Control::EndTurn) {
            &art.end_pointed
        } else {
            &art.end
        };
        if key.ready && material.0 != *colour {
            material.0 = colour.clone();
        }
    }
}

/// Adds a tag for each the Runner has, up to a few.
pub fn deal_tags(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
    art: Res<CounterArt>,
    mut tags: Query<(&Tag, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let scene = &table.scene;
    let wanted = scene.tags.min(MOST_TAGS);
    let there = |number: u32| tags.iter().any(|(tag, _)| tag.number == number);
    for number in (0..wanted).filter(|number| !there(*number)) {
        let tag = commands
            .spawn((
                Tag { number, out: 0.0 },
                Mesh3d(art.tag_mesh.clone()),
                MeshMaterial3d(art.tag.clone()),
                Transform::default(),
            ))
            .id();
        control_with(&mut commands, tag, Control::Tag);
    }
    // Dim when the Runner could act but can't afford to be rid of it.
    let acting = !playback.busy() && table.asking() == "Action";
    let stuck = acting && Control::Tag.option(&table).is_none();
    for (tag, mut material) in &mut tags {
        let colour = match () {
            () if hidden_tags(scene.tags).is_some() && tag.number == MOST_TAGS - 1 => {
                &art.tag_plain
            }
            () if stuck => &art.tag_dim,
            () => &art.tag,
        };
        if material.0 != *colour {
            material.0 = colour.clone();
        }
    }
}

/// Slides tags out from under the dial, and back when they are gone.
pub fn slide_tags(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    mut tags: Query<(Entity, &mut Tag, &mut Transform, &Hovered)>,
) {
    let ease = 1.0 - (-time.delta_secs().min(0.05) * 9.0).exp();
    for (entity, mut tag, mut place, hovered) in &mut tags {
        let wanted = tag.number < table.scene.tags;
        let to = match (wanted, hovered.0) {
            (false, _) => 0.0,
            (true, false) => 1.0,
            (true, true) => 1.25,
        };
        if (tag.out - to).abs() < 0.001 {
            if !wanted {
                commands.entity(entity).despawn();
            }
            continue;
        }
        tag.out += (to - tag.out) * ease;
        let angle = tag_angle(tag.number);
        let distance = 0.50 + 0.44 * tag.out;
        let height = 0.04 + 0.012 * tag.number as f32;
        *place = Transform::from_translation(around(angle, distance, height))
            .with_rotation(Quat::from_rotation_y(-angle.to_radians()));
    }
}

/// Throws coins to whoever gains credits, and away from whoever spends them.
pub fn throw_coins(
    mut commands: Commands,
    mut happened: MessageReader<Happened>,
    art: Res<CounterArt>,
) {
    for Happened(beat) in happened.read() {
        let gained = match beat.kind {
            "credits_gained" => true,
            "credits_spent" => false,
            _ => continue,
        };
        let (home, away, rim) = if beat.runner {
            let away = at(DIAL.x - 2.6, DIAL.y + 1.6, 1.2);
            (at(DIAL.x, DIAL.y, 0.3), away, &art.runner_rim)
        } else {
            let away = at(CORP_SCREEN.x - 1.6, CORP_SCREEN.y + 0.3, 1.2);
            (at(CORP_SCREEN.x, CORP_SCREEN.y, 0.2), away, &art.corp_rim)
        };
        let (from, to) = if gained { (away, home) } else { (home, away) };
        for i in 0..beat.amount.min(MOST_COINS) {
            let aside = Vec3::new((i * 7 % 5) as f32 - 2.0, 0.0, (i * 3 % 5) as f32 - 2.0) * 0.07;
            commands
                .spawn((
                    Coin {
                        from: from + aside,
                        to: to + aside,
                        age: -0.04 * i as f32,
                    },
                    Mesh3d(art.coin.clone()),
                    MeshMaterial3d(art.metal.clone()),
                    Transform::from_translation(from + aside),
                    Visibility::Hidden,
                ))
                .with_child((
                    Mesh3d(art.coin_rim.clone()),
                    MeshMaterial3d(rim.clone()),
                    Transform::from_xyz(0.0, 0.043, 0.0),
                ));
        }
    }
}

pub fn fly_coins(
    mut commands: Commands,
    time: Res<Time>,
    mut coins: Query<(Entity, &mut Coin, &mut Transform, &mut Visibility)>,
) {
    const FLIGHT: f32 = 0.42;
    for (entity, mut coin, mut place, mut seen) in &mut coins {
        coin.age += time.delta_secs().min(0.05);
        if coin.age >= FLIGHT {
            commands.entity(entity).despawn();
        } else if coin.age >= 0.0 {
            let along = coin.age / FLIGHT;
            let hop = Vec3::Y * (along * (1.0 - along) * 2.4);
            place.translation = coin.from.lerp(coin.to, along) + hop;
            place.rotation = Quat::from_rotation_x(along * 7.0);
            seen.set_if_neq(Visibility::Inherited);
        }
    }
}
