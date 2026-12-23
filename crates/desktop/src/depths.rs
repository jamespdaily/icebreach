//! What lies under the Corp's side of the table. Each server is a shaft that
//! drops into the network below, and its ice hangs across it as a barrier.

use std::f32::consts::FRAC_PI_2;

use bevy::asset::RenderAssetUsages;
use bevy::math::Affine2;
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use icebreach_engine::Side;
use icebreach_play::show::ServerShown;

use crate::cards::CardArt;
use crate::game::Table;
use crate::layout::{Lane, SERVERS, WIDEST, ice_front, lanes, shaft_front};
use crate::mesh::Shape;
use crate::run::{Head, random};
use crate::table::{Builder, Furniture, InLane, Unreflected, at, glow, surface};
use crate::theme::{CorpLook, Theme};
use crate::turn::{City, Etched, Lit, Sides, Turn};

/// The hole in the table: from left to right, and from near to far.
const HOLE: (Vec2, Vec2) = (Vec2::new(-6.1, 0.06), Vec2::new(6.1, 4.26));
/// How far down the walls between servers go, and the network below them.
const WALLS: f32 = 2.4;
const FLOOR: f32 = 7.0;
/// How far down ice reaches.
const BARRIER: f32 = 1.5;
/// Where the inside of a server is, at the end of a run.
const CORE: Vec2 = Vec2::new(3.1, 1.7);
const PACKETS: u32 = 9;

/// Where a run is once it has got this far up a server's lane. From the front
/// of the shaft it goes down all the way.
pub fn dive(lane: Lane, front: f32, y: f32) -> Vec3 {
    let part = ((y - front) / (CORE.x - front)).clamp(0.0, 1.0);
    at(lane.x, y, 0.12 - (CORE.y + 0.12) * part)
}

/// How far up the lane a run ends.
pub const END: f32 = CORE.x;
/// Where the Runner can still turn back, past the last ice.
pub const DOOR: f32 = 2.3;

/// The hole, what is around it and the network at the bottom.
pub fn dig(
    b: &mut Builder,
    images: &mut Assets<Image>,
    corp: &CorpLook,
    city: &Handle<City>,
    etching: Handle<Image>,
) {
    let lines = images.add(lines());
    let flat = |x, y, h| Transform::from_translation(at(x, y, h));
    let (near, far) = HOLE;
    let middle = (near + far) / 2.0;

    // The city shows around the hole.
    let (left, right, bottom, top) = (-13.0, 13.0, -7.1, 7.9);
    for (from, to) in [
        ((left, bottom), (right, near.y)),
        ((left, far.y), (right, top)),
        ((left, near.y), (near.x, far.y)),
        ((far.x, near.y), (right, far.y)),
    ] {
        let (from, to) = (Vec2::from(from), Vec2::from(to));
        let centre = (from + to) / 2.0;
        let sheet = Shape::default().sheet(to - from, 0.0001, 0.0);
        b.commands.spawn((
            Furniture,
            Unreflected,
            Mesh3d(b.meshes.add(sheet.build())),
            MeshMaterial3d(city.clone()),
            flat(centre.x, centre.y, -0.42),
        ));
    }

    // The metal around it.
    let trim = b.materials.add(surface(corp.trim, 0.2, 1.0));
    let size = far - near;
    for (x, y, across, along) in [
        (middle.x, far.y + 0.07, size.x + 0.28, 0.14),
        (middle.x, near.y - 0.07, size.x + 0.28, 0.14),
        (near.x - 0.07, middle.y, 0.14, size.y),
        (far.x + 0.07, middle.y, 0.14, size.y),
    ] {
        b.sheet((across, along), 0.36, &trim, flat(x, y, -0.02));
    }
    let line = b.materials.add(glow(corp.accent, 1.7));
    let rim = Shape::default().band(size, 0.0001, 0.02);
    let rim = b.put(rim, &line, flat(middle.x, middle.y, -0.012));
    b.commands.entity(rim).insert(Lit {
        side: Side::Corp,
        rest: corp.accent * 0.10,
        awake: corp.accent * 3.0,
    });

    // The network: a glowing floor with towers of data on it.
    let floor = b.materials.add(StandardMaterial {
        base_color: Color::BLACK,
        reflectance: 0.0,
        emissive: corp.etching_glow * 0.55,
        emissive_texture: Some(etching),
        ..default()
    });
    let sheet = Shape::default().sheet(Vec2::new(22.0, 8.0), 0.0001, 0.0);
    b.put(sheet, &floor, flat(0.0, 5.6, -FLOOR));
    let streets = b.materials.add(glow(corp.accent, 0.16));
    let mut grid = Shape::default();
    for i in 0..19 {
        let street = Shape::default().sheet(Vec2::new(0.02, 8.0), 0.0001, 0.0);
        grid = grid.with(street, at(-9.9 + 1.1 * i as f32, 5.6, 0.0));
    }
    for i in 0..9 {
        let street = Shape::default().sheet(Vec2::new(22.0, 0.02), 0.0001, 0.0);
        grid = grid.with(street, at(0.0, 2.0 + 0.9 * i as f32, 0.0));
    }
    b.put(grid, &streets, flat(0.0, 0.0, 0.01 - FLOOR));

    // Each tower stands on a block between the streets. Its roof is outlined
    // and its windows are lit from the top down.
    let (mut roofs, mut edges, mut windows) =
        (Shape::default(), Shape::default(), Shape::default());
    for i in 0..18 * 8 {
        let any = |salt: u32| random(i * 11 + salt);
        if any(0) < 0.25 {
            continue;
        }
        let size = Vec2::new(0.4 + 0.45 * any(1), 0.35 + 0.35 * any(2));
        let height = 0.3 + 3.4 * any(3) * any(4);
        let block = Vec2::new(-9.35 + 1.1 * (i % 18) as f32, 2.45 + 0.9 * (i / 18) as f32);
        let top = at(block.x, block.y, height - FLOOR);
        let front = top + Vec3::Z * size.y / 2.0;
        roofs = roofs.with(Shape::default().sheet(size, 0.01, height), top);
        edges = edges.with(Shape::default().band(size, 0.01, 0.014), top);
        windows = windows.with(
            Shape::default().wall(size.x, height),
            front + Vec3::Z * 0.01,
        );
    }
    let black = b.materials.add(StandardMaterial {
        base_color: Color::BLACK,
        reflectance: 0.0,
        ..default()
    });
    b.put(roofs, &black, Transform::default());
    let edge = b.materials.add(glow(corp.accent, 0.75));
    let windows_lit = b.materials.add(barrier(corp.accent * 0.9, &lines));
    for (shape, material) in [(edges, &edge), (windows, &windows_lit)] {
        let glowing = b.put(shape, material, Transform::default());
        b.commands.entity(glowing).insert(Unreflected);
    }
}

/// A server's walls, which light up as a run goes down between them.
#[derive(Component)]
pub struct Wall {
    server: String,
    colour: LinearRgba,
}

/// A bit of data falling down a server.
#[derive(Component)]
pub struct Packet {
    speed: f32,
    start: f32,
}

/// Opens a shaft for every server and closes the rest of the hole with glass.
pub fn open(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    etched: &mut Assets<Etched>,
    images: &mut Assets<Image>,
    assets: &AssetServer,
    corp: &CorpLook,
    servers: &[ServerShown],
) {
    let (near, far) = HOLE;
    let lines = images.add(lines());
    let glass = Glass {
        etching: assets.load(format!("table/{}", corp.etching)),
        corp,
    };
    let packet = meshes.add(Shape::default().wall(0.022, 0.4).build());
    let falling = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Add,
        reflectance: 0.0,
        cull_mode: None,
        ..glow(corp.accent, 1.6)
    });
    let lanes = lanes(servers.len());
    for (number, (server, lane)) in servers.iter().zip(&lanes).enumerate() {
        let front = shaft_front(*lane, server.ice.len());
        let middle = (front + far.y) / 2.0;
        let deep = far.y - front;
        let half = lane.width / 2.0;
        glass.lay(
            commands,
            meshes,
            materials,
            etched,
            Vec2::new(lane.x - half, near.y),
            Vec2::new(lane.x + half, front),
        );
        let mut wall = |width: f32, place: Transform, power: f32| {
            // Walls close together would drown the cards between them.
            let colour = corp.accent * (power * lane.width / WIDEST);
            commands.spawn((
                InLane,
                Unreflected,
                Wall {
                    server: server.name.clone(),
                    colour,
                },
                Mesh3d(meshes.add(Shape::default().wall(width, WALLS).build())),
                MeshMaterial3d(materials.add(barrier(colour, &lines))),
                place,
            ));
        };
        let turned = Quat::from_rotation_y(FRAC_PI_2);
        wall(
            lane.width,
            Transform::from_translation(at(lane.x, far.y - 0.02, -0.03)),
            0.5,
        );
        for side in [-0.5, 0.5] {
            let x = lane.x + side * (lane.width - 0.04);
            wall(
                deep,
                Transform::from_translation(at(x, middle, -0.03)).with_rotation(turned),
                0.32,
            );
        }
        let ring = meshes.add(
            Shape::default()
                .band(Vec2::new(lane.width - 0.07, deep - 0.05), 0.01, 0.014)
                .build(),
        );
        for step in 1..=4 {
            let part = step as f32 / 4.0;
            let colour = corp.accent * (0.5 * (1.0 - 0.75 * part));
            commands.spawn((
                InLane,
                Unreflected,
                Wall {
                    server: server.name.clone(),
                    colour,
                },
                Mesh3d(ring.clone()),
                MeshMaterial3d(materials.add(glow(colour, 1.0))),
                Transform::from_translation(at(lane.x, middle, -WALLS * part)),
            ));
        }
        for i in 0..PACKETS {
            let any = |salt: u32| random((number as u32 * PACKETS + i) * 5 + salt);
            let x = lane.x + (any(1) - 0.5) * lane.width * 0.9;
            commands.spawn((
                InLane,
                Unreflected,
                Packet {
                    speed: 0.05 + 0.12 * any(2),
                    start: any(3),
                },
                Mesh3d(packet.clone()),
                MeshMaterial3d(falling.clone()),
                Transform::from_translation(at(x, front + 0.1 + (deep - 0.2) * any(4), 0.0)),
            ));
        }
    }
    let from = lanes
        .last()
        .map_or(SERVERS.0, |lane| lane.x + lane.width / 2.0);
    let from_here = Vec2::new(from, near.y);
    glass.lay(commands, meshes, materials, etched, from_here, far);
    mark(commands, meshes, materials, assets, corp, from);
}

/// The glass over the parts of the hole that are not open.
struct Glass<'a> {
    etching: Handle<Image>,
    corp: &'a CorpLook,
}

impl Glass<'_> {
    /// Covers a part of the hole. The etching runs on from one part to the
    /// next.
    fn lay(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        etched: &mut Assets<Etched>,
        from: Vec2,
        to: Vec2,
    ) {
        let (near, far) = HOLE;
        let (size, whole) = (to - from, far - near);
        let scale = size / whole;
        let offset = Vec2::new(from.x - near.x, far.y - to.y) / whole;
        let glass = StandardMaterial {
            base_color: self.corp.glass.into(),
            emissive: self.corp.etching_glow,
            emissive_texture: Some(self.etching.clone()),
            // Rough enough not to mirror the lamp as a white spot.
            perceptual_roughness: 0.42,
            reflectance: 0.2,
            uv_transform: Affine2::from_scale_angle_translation(scale, 0.0, offset),
            ..default()
        };
        let middle = (from + to) / 2.0;
        commands.spawn((
            InLane,
            Lit {
                side: Side::Corp,
                rest: self.corp.etching_glow * 0.6,
                awake: self.corp.etching_glow * 1.5,
            },
            Mesh3d(meshes.add(Shape::default().sheet(size, 0.0001, 0.3).build())),
            MeshMaterial3d(materials.add(glass)),
            Transform::from_translation(at(middle.x, middle.y, -0.02)),
        ));
        commands.spawn((
            InLane,
            Unreflected,
            Mesh3d(meshes.add(Shape::default().sheet(size, 0.0001, 0.0).build())),
            MeshMaterial3d(etched.add(Etched {
                sides: Sides::default(),
                part: Vec4::new(scale.x, scale.y, offset.x, offset.y),
                etching: self.etching.clone(),
            })),
            Transform::from_translation(at(middle.x, middle.y, -0.016)),
        ));
    }
}

/// The Corp's mark on the glass to the right of its servers, for as long as
/// there is room for it.
fn mark(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &AssetServer,
    corp: &CorpLook,
    from: f32,
) {
    let room = SERVERS.1 - from;
    if room > 1.5 {
        let mark = StandardMaterial {
            emissive_texture: Some(assets.load(format!("table/{}", corp.emblem))),
            alpha_mode: AlphaMode::Add,
            reflectance: 0.0,
            ..glow(corp.emblem_glow, 1.0)
        };
        let size = Vec2::splat(room.min(3.7));
        commands.spawn((
            InLane,
            Unreflected,
            Lit {
                side: Side::Corp,
                rest: corp.emblem_glow * 0.6,
                awake: corp.emblem_glow * 2.4,
            },
            Mesh3d(meshes.add(Shape::default().sheet(size, 0.03, 0.0).build())),
            MeshMaterial3d(materials.add(mark)),
            Transform::from_translation(at(from + room / 2.0, 2.16, -0.012)),
        ));
    }
}

/// Light hanging down in lines.
fn barrier(colour: LinearRgba, lines: &Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        emissive_texture: Some(lines.clone()),
        alpha_mode: AlphaMode::Add,
        reflectance: 0.0,
        cull_mode: None,
        ..glow(colour, 1.0)
    }
}

/// Upright lines that fade on the way down.
fn lines() -> Image {
    const WIDE: u32 = 128;
    const TALL: u32 = 64;
    let mut data = Vec::with_capacity((WIDE * TALL * 4) as usize);
    for y in 0..TALL {
        let down = y as f32 / (TALL - 1) as f32;
        for x in 0..WIDE {
            let line = random(x / 2 + 900).powi(4);
            let light = (0.22 + 0.78 * line) * (1.0 - down).powf(1.6);
            let value = (light * 255.0) as u8;
            data.extend([value, value, value, 255]);
        }
    }
    Image::new(
        Extent3d {
            width: WIDE,
            height: TALL,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

pub fn fall(time: Res<Time>, mut packets: Query<(&Packet, &mut Transform)>) {
    for (packet, mut place) in &mut packets {
        let part = (time.elapsed_secs() * packet.speed + packet.start).fract();
        place.translation.y = -0.1 - part * (FLOOR - 0.6);
    }
}

/// Lights a server's walls in the Runner's colour once a run is inside.
pub fn light_walls(
    time: Res<Time>,
    table: Res<Table>,
    theme: Res<Theme>,
    turn: Res<Turn>,
    head: Single<&Transform, With<Head>>,
    walls: Query<(&Wall, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ease = 1.0 - (-time.delta_secs() * 6.0).exp();
    let inside = (-head.translation.z / END).clamp(0.0, 1.0);
    let beat = 1.0 + 0.25 * (time.elapsed_secs() * 7.0).sin();
    let run = table.scene.run.as_ref();
    for (wall, material) in &walls {
        let running = run.is_some_and(|run| run.server == wall.server);
        let to = if running {
            let strength =
                wall.colour.to_vec3().max_element() * (1.0 + 7.0 * inside.powi(2) * beat);
            wall.colour * (1.0 - inside) + theme.runner.accent * (strength * inside)
        } else {
            wall.colour * (0.65 + 0.6 * turn.corp)
        };
        fade(&mut materials, material, to, ease);
    }
}

/// Moves a glow part of the way to another. It leaves the material alone once
/// it is there, because every change is sent to the graphics card.
pub fn fade(
    materials: &mut Assets<StandardMaterial>,
    handle: &Handle<StandardMaterial>,
    to: LinearRgba,
    ease: f32,
) {
    let Some(now) = materials.get(handle).map(|material| material.emissive) else {
        return;
    };
    let next = now + (to - now) * ease;
    let moved = (next.to_vec3() - now.to_vec3()).abs().element_sum();
    if moved > 0.0005
        && let Some(mut material) = materials.get_mut(handle)
    {
        material.emissive = next;
    }
}

/// The barrier under one piece of ice.
#[derive(Component)]
pub struct Barrier {
    ice: String,
    rezzed: bool,
    /// How long it still flashes after being rezzed.
    flash: f32,
}

/// Hangs a barrier under every piece of ice, and shows how it is doing.
pub fn hang(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    theme: Res<Theme>,
    art: Res<CardArt>,
    mut barriers: Query<(
        Entity,
        &mut Barrier,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut picture: Local<Option<Handle<Image>>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let picture = picture.get_or_insert_with(|| images.add(lines()));
    let ease = 1.0 - (-time.delta_secs() * 7.0).exp();
    let servers = &table.scene.board.servers;
    let mut standing = HashSet::new();
    for (server, lane) in servers.iter().zip(lanes(servers.len())) {
        let count = server.ice.len();
        let run = table.scene.run.as_ref();
        let run = run.filter(|run| run.server == server.name);
        for (number, ice) in server.ice.iter().enumerate() {
            let place = Transform::from_translation(at(
                lane.x,
                ice_front(lane, number, count) + 0.02,
                -0.02,
            ))
            .with_scale(Vec3::new(lane.width - 0.08, 1.0, 1.0));
            let facing = run.is_some_and(|run| run.at_ice && run.ahead == number);
            let passed =
                run.is_some_and(|run| number > run.ahead || (number == run.ahead && !run.at_ice));
            // Nothing stops a run at ice with every subroutine broken.
            let open = run.is_some_and(|run| {
                let broken = run.broken.iter().filter(|&&broken| broken).count();
                run.ice
                    .as_ref()
                    .is_some_and(|ice| broken == ice.subroutines.len())
            });
            let colour = match &ice.ice {
                Some(ice) => art.glow_of(ice.name) * 1.5,
                None => theme.corp.accent * 0.6,
            };
            let power = match () {
                () if facing && open => 0.4,
                () if facing => 3.0 + 0.6 * (time.elapsed_secs() * 9.0).sin(),
                () if passed => 0.12,
                () => 1.0,
            };
            let old = barriers.iter_mut().find(|(_, old, ..)| old.ice == ice.id);
            if let Some((entity, mut barrier, mut now, material)) = old {
                standing.insert(entity);
                if ice.ice.is_some() && !barrier.rezzed {
                    barrier.flash = 1.0;
                }
                barrier.rezzed = ice.ice.is_some();
                barrier.flash = (barrier.flash - time.delta_secs() * 1.1).max(0.0);
                now.translation = now.translation.lerp(place.translation, ease);
                now.scale = now.scale.lerp(place.scale, ease);
                let to = colour * (power + 9.0 * barrier.flash);
                fade(&mut materials, material, to, ease);
            } else {
                commands.spawn((
                    Furniture,
                    Unreflected,
                    Barrier {
                        ice: ice.id.clone(),
                        rezzed: ice.ice.is_some(),
                        flash: 0.0,
                    },
                    Mesh3d(meshes.add(Shape::default().wall(1.0, BARRIER).build())),
                    MeshMaterial3d(materials.add(barrier(LinearRgba::BLACK, picture))),
                    place,
                ));
            }
        }
    }
    // Those spawned just now are not in the query yet.
    for (entity, ..) in &barriers {
        if !standing.contains(&entity) {
            commands.entity(entity).despawn();
        }
    }
}
