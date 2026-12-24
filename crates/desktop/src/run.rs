//! What a run looks like: power goes from the rig through the net and up the
//! server's shaft, and the ice it meets is thrown up large with what it does.

use bevy::prelude::*;
use icebreach_play::show::{IceShown, Name};

use crate::cards::{Card, CardArt};
use crate::game::{Happened, Preview, Table};
use crate::layout::{CARD, ICE, PORT_Y, Zone, ice_front, lanes};
use crate::mesh::Shape;
use crate::shafts::{DOOR, END};
use crate::table::{ACID, Furniture, HALF_TURN, Soft, at, ease, glow, seen, shine};
use crate::theme::Theme;

/// How wide the ice is thrown up, and how tall.
pub const WIDTH: f32 = 2.1;
pub const HEIGHT: f32 = WIDTH * ICE;
/// Where its words begin, from its middle.
pub const BESIDE: f32 = WIDTH / 2.0 + 0.24;
/// How much room there is for them.
const WORDS: f32 = 3.0;
/// Where the first subroutine is from its middle, and the next from there.
const FIRST_BAR: f32 = -0.06;
const BAR_STEP: f32 = 0.37;
/// How high it floats, and how far up the table.
const FLOAT: (f32, f32) = (1.6, 1.12);
/// How much larger things look at that height than on the table.
const NEARER: f32 = 1.138;

/// What runs reuse.
#[derive(Resource)]
pub struct RunArt {
    pane: Handle<Mesh>,
    edge: Handle<Mesh>,
    bar: Handle<Mesh>,
    cube: Handle<Mesh>,
    blob: Handle<Mesh>,
}

impl FromWorld for RunArt {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        Self {
            pane: meshes.add(
                Shape::default()
                    .sheet(Vec2::new(1.0, CARD) * HEIGHT, 0.045 * HEIGHT, 0.0)
                    .build(),
            ),
            edge: meshes.add(
                Shape::default()
                    .band(Vec2::new(1.0, CARD) * HEIGHT, 0.045 * HEIGHT, 0.025)
                    .build(),
            ),
            bar: meshes.add(
                Shape::default()
                    .sheet(Vec2::new(0.05, 0.30), 0.02, 0.0)
                    .build(),
            ),
            cube: meshes.add(
                Shape::default()
                    .sheet(Vec2::new(1.0, 1.0), 0.05, 0.1)
                    .build(),
            ),
            blob: meshes.add(
                Shape::default()
                    .sheet(Vec2::splat(1.0), 0.0001, 0.0)
                    .build(),
            ),
        }
    }
}

/// The front of the power running up a lane.
#[derive(Component)]
pub struct Head;

/// The line of power behind it: from the rig to the net, and up the server.
#[derive(Component, PartialEq)]
pub enum Line {
    Rig,
    Server,
}

/// The hologram over a piece of ice.
#[derive(Component)]
pub struct Hologram {
    ice: Name,
    /// How far it has opened, from 0 to 1.
    open: f32,
    closing: bool,
}

/// One subroutine, standing under the hologram as a bar of light.
#[derive(Component)]
pub struct Bar {
    pub number: usize,
    colour: LinearRgba,
    /// How long it still flashes after taking effect.
    flash: f32,
}

/// A splinter flying off.
#[derive(Component)]
pub struct Shard {
    speed: Vec3,
    left: f32,
}

pub fn set_up(
    mut commands: Commands,
    art: Res<RunArt>,
    soft: Res<Soft>,
    theme: Res<Theme>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let runner = theme.runner;
    let mut signal = |colour: LinearRgba, power| {
        materials.add(StandardMaterial {
            emissive_texture: Some(soft.spot.clone()),
            ..shine(colour, power)
        })
    };
    let line = signal(runner.hot, 3.0);
    let around = signal(runner.accent, 1.6);
    for part in [Line::Rig, Line::Server] {
        commands.spawn((
            Furniture,
            part,
            Mesh3d(art.blob.clone()),
            MeshMaterial3d(line.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    commands
        .spawn((
            Furniture,
            Head,
            Mesh3d(art.blob.clone()),
            MeshMaterial3d(signal(runner.hot, 3.0)),
            Transform::from_translation(at(0.0, PORT_Y, 0.02)),
            Visibility::Hidden,
        ))
        .with_child((
            Mesh3d(art.blob.clone()),
            MeshMaterial3d(around),
            Transform::from_xyz(0.0, -0.002, 0.0).with_scale(Vec3::splat(2.6)),
        ));
}

/// Sends the power up the server to where the run has got to.
pub fn power(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    theme: Res<Theme>,
    art: Res<RunArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut head: Single<(&mut Transform, &mut Visibility), (With<Head>, Without<Line>)>,
    mut lines: Query<(&Line, &mut Transform, &mut Visibility), Without<Head>>,
    cards: Query<&Card>,
    mut inside: Local<bool>,
) {
    let (place, visible) = &mut *head;
    visible.set_if_neq(seen(table.scene.run.is_some()));
    let servers = &table.scene.board.servers;
    let running = table.scene.run.as_ref().and_then(|run| {
        let number = servers
            .iter()
            .position(|server| server.name == run.server)?;
        Some((run, &servers[number], lanes(servers.len())[number]))
    });
    let Some((run, server, lane)) = running else {
        place.translation = at(0.0, PORT_Y, 0.02);
        *inside = false;
        for (_, _, mut visible) in &mut lines {
            visible.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let count = server.ice.len();
    let to = if run.successful {
        END
    } else if run.ahead == 0 && !run.at_ice {
        DOOR
    } else if run.at_ice {
        // Pressed against the ice.
        ice_front(lane, run.ahead, count) - 0.02
    } else if run.ahead == count {
        PORT_Y + 0.2
    } else {
        ice_front(lane, run.ahead - 1, count) - 0.14
    };
    let y = -place.translation.z;
    let y = y + (to - y) * ease(&time, 5.0);
    let beat = (time.elapsed_secs() * 13.0).sin() * 0.5 + 0.5;
    let tip = at(lane.x, y, 0.02);
    **place = Transform::from_translation(tip).with_scale(Vec3::new(
        0.75 + 0.1 * beat,
        1.0,
        0.42 + 0.06 * beat,
    ));
    let port = at(lane.x, PORT_Y, -0.01);
    // From the nearest card in the rig.
    let rig = cards
        .iter()
        .map(|card| &card.place)
        .filter(|place| place.zone == Zone::Rig)
        .map(|place| place.at + Vec2::Y * (place.width * CARD / 2.0))
        .min_by(|a, b| {
            let far = |spot: &Vec2| spot.distance(Vec2::new(lane.x, PORT_Y));
            far(a).total_cmp(&far(b))
        })
        .unwrap_or(Vec2::new(lane.x, -0.7));
    let rig = at(rig.x, rig.y - 0.1, -0.01);
    for (line, mut place, mut visible) in &mut lines {
        let (from, to) = match line {
            Line::Rig => (rig, port),
            Line::Server => (port, tip.with_y(-0.01)),
        };
        let way = to - from;
        *place = Transform::from_translation((from + to) / 2.0)
            .looking_to(way.normalize_or(Vec3::NEG_Z), Vec3::Y)
            // It fades out towards its ends, so they overlap.
            .with_scale(Vec3::new(0.16 + 0.05 * beat, 1.0, way.length() * 1.35));
        visible.set_if_neq(seen(way.length() > 0.001));
    }
    let arrived = run.successful && END - y < 0.25;
    if arrived && !std::mem::replace(&mut *inside, arrived) {
        let shard = materials.add(glow(theme.runner.hot, 1.8));
        scatter(&mut commands, &art, &shard, tip, lane.width * 0.8, 60);
    }
}

/// Opens a hologram over the ice being faced, and closes it when it is passed.
pub fn project(
    mut commands: Commands,
    table: Res<Table>,
    art: Res<RunArt>,
    cards: Res<CardArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut open: Query<&mut Hologram>,
) {
    if !table.is_changed() {
        return;
    }
    let run = table.scene.run.as_ref().filter(|run| run.at_ice);
    let ice = run.and_then(|run| run.ice.as_ref());
    let mut standing = false;
    for mut hologram in &mut open {
        if ice.is_some_and(|ice| ice.name == hologram.ice) && !hologram.closing {
            standing = true;
        } else {
            hologram.closing = true;
        }
    }
    let (Some(run), Some(ice), false) = (run, ice, standing) else {
        return;
    };
    let servers = &table.scene.board.servers;
    let number = servers.iter().position(|server| server.name == run.server);
    let lane = lanes(servers.len())[number.unwrap_or(0)];
    // Beside the ice and clear of it, with room to the right for its words.
    let aside = lane.width / 2.0 + 0.1 + WIDTH * NEARER / 2.0;
    let x = if lane.x < 0.9 {
        lane.x + aside
    } else {
        lane.x - aside - WORDS
    };
    let x = x / NEARER;
    raise(
        &mut commands,
        &art,
        &cards,
        &mut materials,
        ice,
        &run.broken,
        x,
    );
}

fn raise(
    commands: &mut Commands,
    art: &RunArt,
    cards: &CardArt,
    materials: &mut Assets<StandardMaterial>,
    ice: &IceShown,
    broken: &[bool],
    x: f32,
) {
    let colour = cards.glow_of(ice.name);
    let edge = materials.add(glow(colour.mix(&LinearRgba::WHITE, 0.2), 1.25));
    let root = commands
        .spawn((
            Hologram {
                ice: ice.name,
                open: 0.0,
                closing: false,
            },
            Transform::from_translation(at(x, FLOAT.1, FLOAT.0)),
            Visibility::default(),
        ))
        .id();
    // Sideways, as ice lies.
    let turn = Quat::from_rotation_y(-HALF_TURN / 2.0);
    commands.spawn((
        ChildOf(root),
        Mesh3d(cards.shadow_mesh.clone()),
        MeshMaterial3d(cards.shadow.clone()),
        Transform::from_xyz(0.06, -0.02, 0.1)
            .with_rotation(turn)
            .with_scale(Vec3::splat(HEIGHT)),
    ));
    commands.spawn((
        ChildOf(root),
        Mesh3d(art.pane.clone()),
        MeshMaterial3d(cards.front(ice.name)),
        Transform::from_rotation(turn),
    ));
    commands.spawn((
        ChildOf(root),
        Mesh3d(art.edge.clone()),
        MeshMaterial3d(edge),
        Transform::from_rotation(turn),
    ));
    for number in 0..ice.subroutines.len() {
        if broken.get(number) == Some(&true) {
            continue;
        }
        let z = FIRST_BAR + BAR_STEP * number as f32;
        commands.spawn((
            ChildOf(root),
            Bar {
                number,
                colour,
                flash: 0.0,
            },
            Mesh3d(art.bar.clone()),
            MeshMaterial3d(materials.add(glow(colour, 1.2))),
            Transform::from_xyz(BESIDE - 0.09, 0.0, z),
        ));
    }
}

pub fn unfold(
    mut commands: Commands,
    time: Res<Time>,
    mut holograms: Query<(Entity, &mut Hologram, &mut Transform)>,
) {
    for (entity, mut hologram, mut place) in &mut holograms {
        let speed = if hologram.closing { -4.5 } else { 2.2 };
        hologram.open = (hologram.open + time.delta_secs() * speed).clamp(0.0, 1.0);
        if hologram.closing && hologram.open == 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        // First a line of light, then the whole picture.
        let across = (hologram.open * 2.5).min(1.0);
        let down = ((hologram.open - 0.3) / 0.7).clamp(0.01, 1.0);
        let ease = |t: f32| 1.0 - (1.0 - t).powi(3);
        place.scale = Vec3::new(ease(across), 1.0, ease(down));
        place.translation.y = FLOAT.0 + (time.elapsed_secs() * 1.4).sin() * 0.04;
    }
}

/// Breaks bars, and flashes the ones that take effect.
pub fn strike(
    mut commands: Commands,
    mut happened: MessageReader<Happened>,
    art: Res<RunArt>,
    mut bars: Query<(Entity, &mut Bar, &GlobalTransform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for Happened(beat) in happened.read() {
        let hit = bars.iter_mut().find(|(_, bar, _)| bar.number == beat.index);
        match (beat.kind, hit) {
            ("subroutine_broken", Some((entity, bar, place))) => {
                let shard = materials.add(glow(bar.colour.mix(&LinearRgba::WHITE, 0.25), 1.6));
                let words = place.translation() + Vec3::X * (WORDS / 3.0);
                scatter(&mut commands, &art, &shard, words, WORDS * 0.66, 60);
                commands.entity(entity).despawn();
            }
            ("subroutine_fired", Some((_, mut bar, _))) => bar.flash = 1.0,
            _ => {}
        }
    }
}

/// Throws splinters out from a line this wide.
fn scatter(
    commands: &mut Commands,
    art: &RunArt,
    material: &Handle<StandardMaterial>,
    from: Vec3,
    width: f32,
    count: u32,
) {
    for i in 0..count {
        let any = |salt: u32| random(i * 7 + salt);
        let along = (any(1) - 0.5) * width;
        let size = 0.02 + 0.06 * any(2) * any(3);
        commands.spawn((
            Shard {
                speed: Vec3::new(
                    along * 1.6 + any(4) - 0.5,
                    1.0 + 2.6 * any(5),
                    3.0 * (any(6) - 0.4),
                ),
                left: 0.6 + 0.8 * any(0),
            },
            Mesh3d(art.cube.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(from + Vec3::X * along)
                .with_rotation(Quat::from_rotation_y(any(1) * 6.0))
                .with_scale(Vec3::new(size * 2.5, size, size)),
        ));
    }
}

/// An unpredictable-looking number from 0 to 1. Only for looks.
pub fn random(n: u32) -> f32 {
    let mixed = n.wrapping_add(1).wrapping_mul(2_654_435_761);
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(2_246_822_519);
    (mixed >> 8) as f32 / (1 << 24) as f32
}

pub fn fly(
    mut commands: Commands,
    time: Res<Time>,
    mut shards: Query<(Entity, &mut Shard, &mut Transform)>,
) {
    let step = time.delta_secs();
    for (entity, mut shard, mut place) in &mut shards {
        shard.left -= step;
        if shard.left <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        shard.speed.y -= 6.0 * step;
        place.translation += shard.speed * step;
        place.rotate_local_x(step * 9.0);
        place.rotate_y(step * 5.0);
        if shard.left < 0.3 {
            place.scale *= 1.0 - (step * 6.0).min(0.9);
        }
    }
}

/// Colours the bars: those the option being pointed at would break, and those
/// taking effect.
pub fn colour_bars(
    time: Res<Time>,
    table: Res<Table>,
    preview: Res<Preview>,
    mut bars: Query<(&mut Bar, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let option = preview.0.and_then(|number| table.options().get(number));
    let breaks = option.and_then(|option| option.breaks.as_ref());
    for (mut bar, material) in &mut bars {
        bar.flash = (bar.flash - time.delta_secs() * 1.2).max(0.0);
        let to = if bar.flash > 0.0 {
            LinearRgba::rgb(1.0, 0.75, 0.7) * (1.2 + 3.0 * bar.flash)
        } else if breaks.is_some_and(|breaks| breaks.get(bar.number) == Some(&true)) {
            ACID * 1.4
        } else {
            bar.colour * 1.2
        };
        let differs = materials
            .get(&material.0)
            .is_some_and(|now| now.emissive != to);
        if differs && let Some(mut material) = materials.get_mut(&material.0) {
            material.emissive = to;
        }
    }
}
