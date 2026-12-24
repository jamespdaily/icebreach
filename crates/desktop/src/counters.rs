//! What is counted around each side's portrait: credits, clicks, tags and
//! memory. What can be done with a number is done by clicking it.

use bevy::prelude::*;
use icebreach_engine::Side;

use crate::cards::{CardArt, Hovered, left_alone, pointed_at};
use crate::game::{Happened, Pick, Playback, Table};
use crate::layout::{
    CARD, CORP, CORP_CREDITS, CORP_SIZE, CREDITS, HEAP, PILE, RUNNER, RUNNER_SIZE, STACK,
};
use crate::mesh::Shape;
use crate::table::{ACID, Builder, at, flat, glow, pile_height, seen};
use crate::theme::Theme;

/// Fewer clicks than this still leave dark ones, to show what a turn has.
const USUAL_CLICKS: u32 = 4;
const CORP_CLICKS: u32 = 3;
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
    CoreDamage,
}

impl Control {
    /// The number of the option that clicking it picks now.
    pub fn option(self, table: &Table) -> Option<usize> {
        match self {
            Self::Credits => table.only("basic", "Gain 1 credit"),
            Self::EndTurn => table.only("turn", "End turn"),
            Self::Tag => table.only("tag", "Remove 1 tag"),
            Self::Stack => table.only("basic", "Draw a card"),
            Self::Memory | Self::CoreDamage => None,
        }
    }
}

/// Lit while its control can be used.
#[derive(Component)]
pub struct Outline(Control);

#[derive(Component)]
pub struct Click;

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

pub fn build(
    commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    cards: Res<CardArt>,
    theme: Res<Theme>,
) {
    let Theme { runner, corp, .. } = *theme;
    let mut b = Builder {
        commands,
        meshes: &mut meshes,
        materials: &mut materials,
    };
    let there = |spot: Vec2, height| Transform::from_translation(at(spot.x, spot.y, height));
    let night = b
        .materials
        .add(flat(Color::srgba(0.05, 0.025, 0.12, 0.94), None));

    // The stack's outline, and one for a heap with nothing in it yet.
    let pile = Vec2::new(PILE, PILE * CARD);
    let edge = |width| Shape::default().band(pile, 0.04, width);
    let stack = b.put(edge(0.03), &cards.ready, there(STACK, 0.004));
    b.commands.entity(stack).insert(Outline(Control::Stack));
    let faint = b
        .materials
        .add(flat(Color::srgba(1.0, 1.0, 1.0, 0.25), None));
    b.put(edge(0.012), &faint, there(HEAP, 0.0));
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
        spent: night,
        gem: b.meshes.add(
            Shape::default()
                .sheet(Vec2::splat(0.215), 0.025, 0.0)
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

/// Lights whatever can be used now.
pub fn light(
    table: Res<Table>,
    playback: Res<Playback>,
    cards: Res<CardArt>,
    controls: Query<(&Control, &Hovered)>,
    mut outlines: Query<(
        &Outline,
        &mut Transform,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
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
