//! The numbers that can be pointed at. What can be done with one is done by
//! clicking it.

use bevy::prelude::*;

use crate::cards::{CardArt, Hovered, left_alone, pointed_at};
use crate::game::{Happened, Pick, Playback, Screen, Table};
use crate::layout::{CARD, CORP_CREDITS, CREDITS, HEAP, PILE, STACK};
use crate::mesh::Shape;
use crate::table::{ACID, Builder, at, flat, pile_height, seen};
use crate::theme::Theme;

/// However much money moves, no more coins than this fly.
const MOST_COINS: u32 = 10;
/// Something counted that can be pointed at, and often clicked.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Credits,
    EndTurn,
    Tag,
    Stack,
    Points,
    CorpPoints,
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
            Self::Points | Self::CorpPoints | Self::Memory | Self::CoreDamage => None,
        }
    }
}

/// Lit while its control can be used.
#[derive(Component)]
pub struct Outline(Control);

#[derive(Component)]
pub struct Coin {
    from: Vec3,
    to: Vec3,
    /// Negative until it is this coin's turn.
    age: f32,
}

#[derive(Resource)]
pub struct CounterArt {
    coin: Handle<Mesh>,
    runner_coin: Handle<StandardMaterial>,
    corp_coin: Handle<StandardMaterial>,
}

/// Where the heap goes, while nothing is in it.
#[derive(Component)]
pub struct HeapOutline;

/// There is no heap without a game.
pub fn hide_heap(
    table: Res<Table>,
    mut outlines: Query<&mut Visibility, With<HeapOutline>>,
    new: Query<(), Added<HeapOutline>>,
) {
    if table.is_changed() || !new.is_empty() {
        for mut outline in &mut outlines {
            *outline = seen(table.on == Screen::Game);
        }
    }
}

pub fn build(
    commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    cards: Res<CardArt>,
    theme: Res<Theme>,
) {
    let corp = theme.corp;
    let mut b = Builder {
        commands,
        meshes: &mut meshes,
        materials: &mut materials,
    };
    let there = |spot: Vec2, height| Transform::from_translation(at(spot.x, spot.y, height));

    // The stack's outline, and one for a heap with nothing in it yet.
    let pile = Vec2::new(PILE, PILE * CARD);
    let edge = |width| Shape::default().band(pile, 0.04, width);
    let stack = b.put(edge(0.03), &cards.ready, there(STACK, 0.004));
    b.commands.entity(stack).insert(Outline(Control::Stack));
    let faint = b
        .materials
        .add(flat(Color::srgba(1.0, 1.0, 1.0, 0.25), None));
    let heap = b.put(edge(0.012), &faint, there(HEAP, 0.0));
    b.commands.entity(heap).insert(HeapOutline);
    let coin = |colour: LinearRgba| StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..flat(
            colour.mix(&LinearRgba::WHITE, 0.45).into(),
            Some(assets.load("symbols/credit.png")),
        )
    };
    let art = CounterArt {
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
