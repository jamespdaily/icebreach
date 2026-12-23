//! What a run looks like: power goes from the rig through a port and up the
//! server's lane, and the ice it meets throws up a hologram of itself.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use icebreach_play::show::{IceShown, Name};

use crate::depths::{DOOR, END, dive};
use crate::game::{Happened, Preview, Table};
use crate::layout::{PORT_Y, ice_front, lanes, shaft_front};
use crate::mesh::Shape;
use crate::table::{ACID, Furniture, StandIn, Unreflected, at, glow};
use crate::theme::Theme;

/// How wide the hologram is. Its picture keeps its own shape.
pub const WIDTH: f32 = 2.1;
const PICTURE: Vec2 = Vec2::new(WIDTH, WIDTH * 525.0 / 485.0);
/// Between one subroutine's bar and the next.
const BAR_STEP: f32 = 0.33;
/// How high it floats, and how far up the table.
const FLOAT: (f32, f32) = (3.6, 0.22);
/// How much larger things look at that height than on the table.
const NEARER: f32 = 1.37;

/// What runs reuse.
#[derive(Resource)]
pub struct RunArt {
    pane: Handle<Mesh>,
    edge: Handle<Mesh>,
    bar: Handle<Mesh>,
    cube: Handle<Mesh>,
    pictures: Vec<(Name, Handle<Image>)>,
}

impl FromWorld for RunArt {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>().clone();
        let ice = [
            "ballista",
            "bran_1_0",
            "diviner",
            "karuna",
            "palisade",
            "pharos",
            "ping",
            "tithe",
            "whitespace",
        ];
        let pictures = ice.map(|name| (name, assets.load(format!("art/{name}.jpg"))));
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        Self {
            pane: meshes.add(Shape::default().sheet(PICTURE, 0.03, 0.0).build()),
            edge: meshes.add(Shape::default().band(PICTURE, 0.03, 0.025).build()),
            bar: meshes.add(
                Shape::default()
                    .sheet(Vec2::new(WIDTH, 0.07), 0.034, 0.05)
                    .build(),
            ),
            cube: meshes.add(
                Shape::default()
                    .sheet(Vec2::new(1.0, 1.0), 0.05, 0.6)
                    .build(),
            ),
            pictures: pictures.to_vec(),
        }
    }
}

/// The colour a piece of ice glows.
pub fn colour_of(ice: Name) -> LinearRgba {
    match ice {
        "bran_1_0" => LinearRgba::rgb(0.55, 0.2, 1.0),
        "karuna" => LinearRgba::rgb(1.0, 0.22, 0.05),
        "palisade" => LinearRgba::rgb(0.15, 1.0, 0.62),
        "tithe" => LinearRgba::rgb(1.0, 0.16, 0.36),
        "diviner" => LinearRgba::rgb(0.2, 0.5, 1.0),
        "ballista" => LinearRgba::rgb(0.55, 0.75, 1.0),
        "pharos" => LinearRgba::rgb(1.0, 0.62, 0.3),
        "ping" => LinearRgba::rgb(1.0, 0.85, 0.05),
        _ => LinearRgba::rgb(0.8, 0.85, 1.0),
    }
}

/// The front of the power running up a lane.
#[derive(Component)]
pub struct Head;

/// The line of power behind it: from the rig to the port, over the glass, and down the shaft.
#[derive(Component, PartialEq)]
pub enum Line {
    Table,
    Glass,
    Shaft,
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
    theme: Res<Theme>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let runner = theme.runner;
    let mut signal = |color, power| {
        materials.add(StandardMaterial {
            alpha_mode: AlphaMode::Add,
            reflectance: 0.0,
            // It shines through the cards it runs under.
            depth_bias: 4.0e6,
            ..glow(color, power)
        })
    };
    let line = signal(runner.accent, 12.0);
    for part in [Line::Table, Line::Glass, Line::Shaft] {
        commands.spawn((
            Furniture,
            part,
            Unreflected,
            Mesh3d(art.cube.clone()),
            MeshMaterial3d(line.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    commands
        .spawn((
            Furniture,
            Head,
            Unreflected,
            Mesh3d(art.cube.clone()),
            MeshMaterial3d(signal(runner.hot, 22.0)),
            Transform::from_translation(at(0.0, PORT_Y - 0.6, 0.1)),
            Visibility::Hidden,
        ))
        .with_child((
            StandIn,
            PointLight {
                color: runner.light.into(),
                intensity: 40_000.0,
                range: 6.0,
                ..default()
            },
            Transform::from_xyz(0.0, 2.5, 0.0),
        ));
}

/// Sends the power down the server to where the run has got to.
pub fn power(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    theme: Res<Theme>,
    art: Res<RunArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut head: Single<(&mut Transform, &mut Visibility), (With<Head>, Without<Line>)>,
    mut lines: Query<(&Line, &mut Transform, &mut Visibility), Without<Head>>,
    mut inside: Local<bool>,
) {
    let (place, seen) = &mut *head;
    let shown = if table.scene.run.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    seen.set_if_neq(shown);
    let servers = &table.scene.board.servers;
    let running = table.scene.run.as_ref().and_then(|run| {
        let number = servers
            .iter()
            .position(|server| server.name == run.server)?;
        Some((run, &servers[number], lanes(servers.len())[number]))
    });
    let Some((run, server, lane)) = running else {
        place.translation = at(0.0, PORT_Y, 0.1);
        *inside = false;
        for (_, _, mut seen) in &mut lines {
            seen.set_if_neq(Visibility::Hidden);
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
        ice_front(lane, run.ahead, count) - 0.04
    } else if run.ahead == count {
        PORT_Y + 0.12
    } else {
        ice_front(lane, run.ahead - 1, count) - 0.14
    };
    let ease = 1.0 - (-time.delta_secs() * 5.0).exp();
    let y = -place.translation.z;
    let y = y + (to - y) * ease;
    let tremble = (time.elapsed_secs() * 31.0).sin() * 0.008;
    let front = shaft_front(lane, count);
    let tip = dive(lane, front, y) + Vec3::X * tremble;
    **place = Transform::from_translation(tip).with_scale(Vec3::splat(0.12));
    let port = at(lane.x, PORT_Y, 0.12);
    let edge = at(lane.x, front, 0.12);
    // From the top edge of the rig, clear of the cards in it.
    let rig = at(lane.x, -0.4, 0.085);
    for (line, mut place, mut seen) in &mut lines {
        let (from, to) = match line {
            Line::Table => (rig, port),
            Line::Glass if y > front => (port, edge),
            Line::Glass => (port, tip),
            Line::Shaft if y > front => (edge, tip),
            Line::Shaft => (tip, tip),
        };
        let way = to - from;
        *place = Transform::from_translation((from + to) / 2.0)
            .looking_to(way.normalize_or(Vec3::NEG_Z), Vec3::Y)
            .with_scale(Vec3::new(0.035 + tremble.abs(), 0.03, way.length()));
        seen.set_if_neq(if way.length() > 0.001 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let arrived = run.successful && END - y < 0.25;
    if arrived && !std::mem::replace(&mut *inside, arrived) {
        let shard = materials.add(glow(theme.runner.hot, 9.0));
        scatter(&mut commands, &art, &shard, tip, lane.width * 0.8, 60);
    }
}

/// Opens a hologram over the ice being faced, and closes it when it is passed.
pub fn project(
    mut commands: Commands,
    table: Res<Table>,
    art: Res<RunArt>,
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
    // Beside the ice, towards the middle, so that both can be seen.
    let aside = if lane.x < 0.0 { 3.1 } else { -3.1 };
    let x = (lane.x + aside) / NEARER;
    raise(&mut commands, &art, &mut materials, ice, &run.broken, x);
}

fn raise(
    commands: &mut Commands,
    art: &RunArt,
    materials: &mut Assets<StandardMaterial>,
    ice: &IceShown,
    broken: &[bool],
    x: f32,
) {
    let colour = colour_of(ice.name);
    let picture = art.pictures.iter().find(|(name, _)| *name == ice.name);
    // The picture itself is shown as it was painted. Effects go around it.
    let pane = materials.add(StandardMaterial {
        base_color_texture: picture.map(|(_, image)| image.clone()),
        unlit: true,
        ..default()
    });
    let edge = materials.add(glow(colour, 5.0));
    let root = commands
        .spawn((
            Hologram {
                ice: ice.name,
                open: 0.0,
                closing: false,
            },
            Transform::from_translation(at(x, FLOAT.1, FLOAT.0))
                .with_rotation(Quat::from_rotation_x(0.31)),
            Visibility::default(),
        ))
        .id();
    commands.spawn((
        ChildOf(root),
        Unreflected,
        Mesh3d(art.pane.clone()),
        MeshMaterial3d(pane),
        Transform::default(),
    ));
    commands.spawn((
        ChildOf(root),
        Unreflected,
        Mesh3d(art.edge.clone()),
        MeshMaterial3d(edge),
        Transform::default(),
    ));
    commands.spawn((
        ChildOf(root),
        StandIn,
        RectLight {
            color: Color::LinearRgba(colour),
            intensity: 260_000.0,
            range: 9.0,
            width: PICTURE.x,
            height: PICTURE.y,
        },
        Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
    ));
    for number in 0..ice.subroutines.len() {
        if broken.get(number) == Some(&true) {
            continue;
        }
        let z = PICTURE.y / 2.0 + 0.30 + BAR_STEP * number as f32;
        commands.spawn((
            ChildOf(root),
            Unreflected,
            Bar {
                number,
                colour,
                flash: 0.0,
            },
            Mesh3d(art.bar.clone()),
            MeshMaterial3d(materials.add(glow(colour, 6.0))),
            Transform::from_xyz(0.0, 0.0, z),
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
        place.translation.y = FLOAT.0 + (time.elapsed_secs() * 1.4).sin() * 0.03;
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
                let shard = materials.add(glow(bar.colour.mix(&LinearRgba::WHITE, 0.25), 9.0));
                scatter(&mut commands, &art, &shard, place.translation(), WIDTH, 46);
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
            Unreflected,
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
            LinearRgba::rgb(1.0, 0.75, 0.7) * (6.0 + 40.0 * bar.flash)
        } else if breaks.is_some_and(|breaks| breaks.get(bar.number) == Some(&true)) {
            ACID * 9.0
        } else {
            bar.colour * 6.0
        };
        let differs = materials
            .get(&material.0)
            .is_some_and(|now| now.emissive != to);
        if differs && let Some(mut material) = materials.get_mut(&material.0) {
            material.emissive = to;
        }
    }
}
