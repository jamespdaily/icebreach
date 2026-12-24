//! What is counted around each side's portrait: credits, clicks, tags and
//! memory. What can be done with a number is done by clicking it.

use bevy::prelude::*;
use icebreach_engine::Side;

use crate::cards::{CardArt, Hovered, left_alone, pointed_at};
use crate::game::{Happened, Pick, Playback, Table};
use crate::layout::{
    CARD, CORP, CORP_CREDITS, CORP_SIZE, CREDITS, Grip, HEAP, KEY, MEMORY, PILE, RUNNER,
    RUNNER_SIZE, STACK,
};
use crate::mesh::Shape;
use crate::table::{ACID, Builder, TEAL, at, ease, flat, glow, pile_height, seen, shine};
use crate::theme::Theme;

/// Fewer clicks than this still leave dark ones, to show what a turn has.
const USUAL_CLICKS: u32 = 4;
const CORP_CLICKS: u32 = 3;
/// No more tags than this stick out. The last one says how many more there are.
const MOST_TAGS: u32 = 4;
const TAG: Vec2 = Vec2::new(0.27, 0.46);
/// However much money moves, no more coins than this fly.
const MOST_COINS: u32 = 10;
/// The key that ends the turn.
const KEY_SIZE: Vec2 = Vec2::new(1.52, 0.52);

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

/// The key that ends the turn: dark, or bright once it is time to.
#[derive(Component)]
pub struct EndKey;

#[derive(Component)]
pub struct Click;

#[derive(Component)]
pub struct Chip;

/// A tag, and how far it has come out from behind the portrait.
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
    corp_click: Handle<StandardMaterial>,
    spent: Handle<StandardMaterial>,
    gem: Handle<Mesh>,
    chip: Handle<StandardMaterial>,
    empty: Handle<StandardMaterial>,
    end: Handle<StandardMaterial>,
    end_pointed: Handle<StandardMaterial>,
    end_dark: Handle<StandardMaterial>,
    tag: Handle<StandardMaterial>,
    tag_dim: Handle<StandardMaterial>,
    tag_plain: Handle<StandardMaterial>,
    tag_mesh: Handle<Mesh>,
    chip_mesh: Handle<Mesh>,
    coin: Handle<Mesh>,
    runner_coin: Handle<StandardMaterial>,
    corp_coin: Handle<StandardMaterial>,
}

/// Where each click goes around its side's portrait, and whether it is left.
pub fn click_spots(side: Side, clicks: u32) -> impl Iterator<Item = (bool, Vec3)> {
    let (middle, far, usual, way) = match side {
        Side::Runner => (RUNNER, RUNNER_SIZE * 0.5 + 0.13, USUAL_CLICKS, 1.0),
        Side::Corp => (CORP, CORP_SIZE * 0.5 + 0.13, CORP_CLICKS, -1.0),
    };
    let of = clicks.max(usual);
    let each = (150.0 / of as f32).min(33.0_f32);
    (0..of).map(move |i| {
        let angle = (each * (i as f32 - (of as f32 - 1.0) / 2.0)).to_radians();
        let (sin, cos) = angle.sin_cos();
        let spot = at(
            middle.x + sin * far,
            middle.y + cos * far * way,
            0.14 + 0.002 * i as f32,
        );
        (i < clicks, spot)
    })
}

/// Where a tag is once it has come out this far, from 0 to 1.
fn tag_spot(number: u32, out: f32) -> Vec3 {
    let there = CREDITS + Vec2::new(-0.05 + 0.31 * number as f32, 0.62);
    let spot = RUNNER.lerp(there, out);
    at(spot.x, spot.y, 0.04 + 0.01 * number as f32)
}

/// Where to write how many tags are not shown, and that number.
pub fn hidden_tags(tags: u32) -> Option<(Vec3, u32)> {
    let last = MOST_TAGS - 1;
    (tags > MOST_TAGS).then(|| (tag_spot(last, 1.0), tags - last))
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
    let there = |spot: Vec2, height| Transform::from_translation(at(spot.x, spot.y, height));
    let night = b
        .materials
        .add(flat(Color::srgba(0.05, 0.025, 0.12, 0.94), None));

    // Where the pointer finds the Runner's credits and memory. Nothing of it
    // is seen.
    let unseen = b.materials.add(shine(LinearRgba::BLACK, 0.0));
    let credits = Shape::default().sheet(Vec2::new(1.3, 0.6), 0.05, 0.0);
    let credits = b.put(credits, &unseen, there(CREDITS, 0.01));
    let line = Shape::default().band(Vec2::new(1.24, 0.6), 0.28, 0.025);
    let line = b.put(line, &cards.ready, there(CREDITS, 0.012));
    b.commands.entity(line).insert(Outline(Control::Credits));
    let memory = Shape::default().sheet(Vec2::new(1.1, 0.6), 0.05, 0.0);
    let memory = b.put(memory, &unseen, there(MEMORY, 0.01));

    let end = b.materials.add(glow(runner.accent, 0.9));
    let key = b.put(Shape::default().key(KEY_SIZE), &night, there(KEY, 0.02));
    b.commands.entity(key).insert(EndKey);
    let line = b.materials.add(glow(runner.hot, 1.0));
    let line = b.put(
        Shape::default().key_band(KEY_SIZE, 0.026),
        &line,
        there(KEY, 0.021),
    );
    b.commands.entity(line).insert(Outline(Control::EndTurn));

    // The stack's outline, and one for a heap with nothing in it yet.
    let pile = Vec2::new(PILE, PILE * CARD);
    let edge = |width| Shape::default().band(pile, 0.04, width);
    let stack = b.put(edge(0.03), &cards.ready, there(STACK, 0.004));
    b.commands.entity(stack).insert(Outline(Control::Stack));
    let faint = b
        .materials
        .add(flat(Color::srgba(1.0, 1.0, 1.0, 0.25), None));
    b.put(edge(0.012), &faint, there(HEAP, 0.0));
    for (entity, control) in [
        (credits, Control::Credits),
        (key, Control::EndTurn),
        (memory, Control::Memory),
    ] {
        control_with(&mut b.commands, entity, control);
    }

    let yellow = Color::srgb(0.95, 0.74, 0.12);
    let printed = |light: f32| {
        flat(
            Color::srgb(light, light, light),
            Some(assets.load("table/tag.jpg")),
        )
    };
    let coin = |colour: LinearRgba| StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..flat(
            colour.mix(&LinearRgba::WHITE, 0.45).into(),
            Some(assets.load("symbols/credit.png")),
        )
    };
    let art = CounterArt {
        click: b.materials.add(glow(runner.clicks, 1.05)),
        corp_click: b.materials.add(glow(corp.accent, 0.8)),
        spent: night.clone(),
        gem: b.meshes.add(
            Shape::default()
                .sheet(Vec2::splat(0.215), 0.025, 0.0)
                .build(),
        ),
        chip: b.materials.add(glow(TEAL, 1.1)),
        empty: night.clone(),
        end,
        end_pointed: b.materials.add(glow(runner.clicks, 1.35)),
        end_dark: night,
        tag: b.materials.add(printed(1.0)),
        tag_dim: b.materials.add(printed(0.45)),
        tag_plain: b.materials.add(flat(yellow, None)),
        tag_mesh: b.meshes.add(Shape::default().sheet(TAG, 0.03, 0.0).build()),
        chip_mesh: b.meshes.add(
            Shape::default()
                .sheet(Vec2::new(1.0, 0.09), 0.02, 0.0)
                .build(),
        ),
        coin: b.meshes.add(
            Shape::default()
                .sheet(Vec2::splat(0.3), 0.0001, 0.0)
                .build(),
        ),
        runner_coin: b.materials.add(coin(ACID)),
        corp_coin: b.materials.add(coin(corp.accent)),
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

/// Sets a gem around each portrait for every click.
pub fn show_clicks(
    mut commands: Commands,
    table: Res<Table>,
    art: Res<CounterArt>,
    old: Query<Entity, With<Click>>,
    mut shown: Local<Option<(u32, u32)>>,
) {
    let clicks = (table.scene.clicks, table.scene.board.clicks);
    if *shown == Some(clicks) && !art.is_changed() {
        return;
    }
    *shown = Some(clicks);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    for (side, clicks, lit) in [
        (Side::Runner, clicks.0, &art.click),
        (Side::Corp, clicks.1, &art.corp_click),
    ] {
        for (left, spot) in click_spots(side, clicks) {
            let on_a_corner = Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
            commands.spawn((
                Click,
                Mesh3d(art.gem.clone()),
                MeshMaterial3d(if left { lit } else { &art.spent }.clone()),
                Transform::from_translation(spot).with_rotation(on_a_corner),
            ));
        }
    }
}

/// Draws a chip for each unit of memory, filled from the left.
pub fn show_memory(
    mut commands: Commands,
    table: Res<Table>,
    art: Res<CounterArt>,
    old: Query<Entity, With<Chip>>,
    mut shown: Local<Option<(u32, u32)>>,
) {
    let memory = table.scene.memory;
    if *shown == Some(memory) && !art.is_changed() {
        return;
    }
    *shown = Some(memory);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let (used, limit) = memory;
    let each = (1.0 / limit.max(1) as f32).min(0.2);
    for i in 0..limit {
        let off = i as f32 - (limit as f32 - 1.0) / 2.0;
        commands.spawn((
            Chip,
            Mesh3d(art.chip_mesh.clone()),
            MeshMaterial3d(if i < used { &art.chip } else { &art.empty }.clone()),
            Transform::from_translation(at(MEMORY.x + each * off, MEMORY.y - 0.14, 0.015))
                .with_scale(Vec3::new(each - 0.03, 1.0, 1.0)),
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
    key: Single<(&mut MeshMaterial3d<StandardMaterial>, &mut Visibility), With<EndKey>>,
) {
    let usable = |control: Control| !playback.busy() && control.option(&table).is_some();
    let pointed = |wanted: Control| {
        let mut controls = controls.iter();
        controls.any(|(control, hovered)| *control == wanted && hovered.0)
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
    let (mut key, mut visible) = key.into_inner();
    // What can be done in a run is there instead.
    visible.set_if_neq(seen(
        table.scene.run.is_none() && Grip::of(&table.scene) != Grip::Laid,
    ));
    let colour = match () {
        () if !usable(Control::EndTurn) => &art.end_dark,
        () if pointed(Control::EndTurn) => &art.end_pointed,
        () => &art.end,
    };
    if key.0 != *colour {
        key.0 = colour.clone();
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

/// Slides tags out from behind the portrait, and back when they are gone.
pub fn slide_tags(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    mut tags: Query<(Entity, &mut Tag, &mut Transform, &Hovered)>,
) {
    let part = ease(&time, 9.0);
    for (entity, mut tag, mut place, hovered) in &mut tags {
        let wanted = tag.number < table.scene.tags;
        let to = match (wanted, hovered.0) {
            (false, _) => 0.0,
            (true, false) => 1.0,
            (true, true) => 1.04,
        };
        if (tag.out - to).abs() < 0.001 {
            if !wanted {
                commands.entity(entity).despawn();
            }
            continue;
        }
        tag.out += (to - tag.out) * part;
        *place = Transform::from_translation(tag_spot(tag.number, tag.out));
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
        let (spot, aside, coin) = if beat.runner {
            (CREDITS, Vec2::new(1.8, 1.9), &art.runner_coin)
        } else {
            (CORP_CREDITS, Vec2::new(-1.9, -0.6), &art.corp_coin)
        };
        let home = at(spot.x - 0.2, spot.y, 0.3);
        let away = at(spot.x + aside.x, spot.y + aside.y, 1.2);
        let (from, to) = if gained { (away, home) } else { (home, away) };
        for i in 0..beat.amount.min(MOST_COINS) {
            let aside = Vec3::new((i * 7 % 5) as f32 - 2.0, 0.0, (i * 3 % 5) as f32 - 2.0) * 0.07;
            commands.spawn((
                Coin {
                    from: from + aside,
                    to: to + aside,
                    age: -0.04 * i as f32,
                },
                Mesh3d(art.coin.clone()),
                MeshMaterial3d(coin.clone()),
                Transform::from_translation(from + aside),
                Visibility::Hidden,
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
    for (entity, mut coin, mut place, mut visible) in &mut coins {
        coin.age += time.delta_secs().min(0.05);
        if coin.age >= FLIGHT {
            commands.entity(entity).despawn();
        } else if coin.age >= 0.0 {
            let along = coin.age / FLIGHT;
            let hop = Vec3::Y * (along * (1.0 - along) * 2.4);
            place.translation = coin.from.lerp(coin.to, along) + hop;
            place.rotation = Quat::from_rotation_z(along * 6.3);
            visible.set_if_neq(Visibility::Inherited);
        }
    }
}
