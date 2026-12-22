//! The hacker's table at night: the Corp's black glass, the Runner's home-made
//! rig, the clutter around them and the light on it all.

use std::f32::consts::{PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::GeneratedEnvironmentMapLight;
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};

use crate::cards::Hovered;
use crate::game::{Pick, Playback, Table};
use crate::layout::{PORT_Y, STACK, lanes};
use crate::mesh::{Shape, curve};
use crate::tracing::Tracing;

pub const MAGENTA: LinearRgba = LinearRgba::rgb(1.0, 0.015, 0.30);
pub const TEAL: LinearRgba = LinearRgba::rgb(0.0, 0.80, 0.74);
pub const ACID: LinearRgba = LinearRgba::rgb(0.72, 1.0, 0.02);
pub const VIOLET: LinearRgba = LinearRgba::rgb(0.36, 0.08, 1.0);
const CYAN: LinearRgba = LinearRgba::rgb(0.05, 0.75, 1.0);

/// A light and how bright it is outside a run.
#[derive(Component)]
#[require(StandIn)]
pub struct Lamp(pub f32);

/// A light that only stands in for something glowing. It goes out while light
/// is traced, which does it properly.
#[derive(Component, Default)]
pub struct StandIn;

/// A mesh that only glows and is never seen in a reflection.
#[derive(Component)]
pub struct Unreflected;

/// Something that belongs to one server's strip of the table.
#[derive(Component)]
pub struct InLane;

/// A server the player can point at.
#[derive(Component)]
pub struct ServerPad(pub String);

#[derive(Component)]
pub struct EndTurnKey;

/// The pile of cards the Runner draws from, or one of the Corp's.
#[derive(Component)]
pub enum Pile {
    Stack,
    Rd,
    Hq,
}

/// Table units, seen from above, to a point in the scene.
pub fn at(x: f32, y: f32, height: f32) -> Vec3 {
    Vec3::new(x, height, -y)
}

/// A material that glows without needing light.
pub fn glow(color: LinearRgba, power: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::BLACK,
        emissive: color * power,
        ..default()
    }
}

/// A plain surface.
fn surface(color: LinearRgba, roughness: f32, metallic: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: color.into(),
        perceptual_roughness: roughness,
        metallic,
        ..default()
    }
}

/// Puts meshes on the table.
struct Builder<'a, 'w, 's> {
    commands: Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    materials: &'a mut Assets<StandardMaterial>,
}

impl Builder<'_, '_, '_> {
    fn put(
        &mut self,
        shape: Shape,
        material: &Handle<StandardMaterial>,
        place: Transform,
    ) -> Entity {
        let mesh = Mesh3d(self.meshes.add(shape.build()));
        self.commands
            .spawn((mesh, MeshMaterial3d(material.clone()), place))
            .id()
    }

    fn cable(
        &mut self,
        points: &[(f32, f32, f32)],
        radius: f32,
        material: &Handle<StandardMaterial>,
    ) {
        let points: Vec<Vec3> = points.iter().map(|&(x, y, h)| at(x, y, h)).collect();
        let shape = Shape::default().tube(&curve(&points), radius);
        self.put(shape, material, Transform::default());
    }

    fn sheet(
        &mut self,
        size: (f32, f32),
        depth: f32,
        material: &Handle<StandardMaterial>,
        place: Transform,
    ) -> Entity {
        let size = Vec2::from(size);
        let corner = (size.min_element() * 0.08).min(0.06);
        self.put(Shape::default().sheet(size, corner, depth), material, place)
    }
}

pub fn build(
    commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
) {
    let picture = |name: &str| assets.load(format!("table/{name}"));
    let mut b = Builder {
        commands,
        meshes: &mut meshes,
        materials: &mut materials,
    };

    let bench = b.materials.add(StandardMaterial {
        base_color_texture: Some(picture("bench.jpg")),
        perceptual_roughness: 0.6,
        ..default()
    });
    let steel = |part: Affine2| StandardMaterial {
        base_color: Color::srgb(0.62, 0.62, 0.72),
        base_color_texture: Some(picture("steel.jpg")),
        metallic_roughness_texture: Some(picture("steel-mr.jpg")),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        uv_transform: part,
        ..default()
    };
    let part = |x: f32, y: f32, w: f32, h: f32| {
        Affine2::from_scale_angle_translation(Vec2::new(w, h), 0.0, Vec2::new(x, y))
    };
    let front = b.materials.add(steel(part(0.0, 0.62, 1.0, 0.36)));
    let board = b.materials.add(StandardMaterial {
        // Kept dark, so that it stays behind the cards.
        base_color: Color::srgb(0.42, 0.42, 0.5),
        base_color_texture: Some(picture("pcb.jpg")),
        emissive: LinearRgba::WHITE * 0.35,
        emissive_texture: Some(picture("pcb-glow.jpg")),
        perceptual_roughness: 0.42,
        uv_transform: part(0.0, 0.40, 1.0, 0.56),
        ..default()
    });
    let glass = b.materials.add(StandardMaterial {
        base_color: Color::linear_rgb(0.004, 0.006, 0.012),
        emissive: CYAN * 0.55,
        emissive_texture: Some(picture("hex.jpg")),
        perceptual_roughness: 0.16,
        reflectance: 0.5,
        ..default()
    });
    let emblem = b.materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(0.02, 0.42, 0.62) * 0.16,
        emissive_texture: Some(picture("emblem.jpg")),
        alpha_mode: AlphaMode::Add,
        reflectance: 0.0,
        ..default()
    });
    let chrome = b
        .materials
        .add(surface(LinearRgba::rgb(0.10, 0.11, 0.14), 0.2, 1.0));
    let alu = b
        .materials
        .add(surface(LinearRgba::rgb(0.32, 0.33, 0.37), 0.36, 1.0));
    let black = b
        .materials
        .add(surface(LinearRgba::rgb(0.012, 0.012, 0.018), 0.5, 0.0));
    let rubber = b
        .materials
        .add(surface(LinearRgba::rgb(0.02, 0.02, 0.026), 0.62, 0.0));
    let pink = b
        .materials
        .add(surface(LinearRgba::rgb(0.75, 0.01, 0.20), 0.45, 0.0));
    let yellow = b
        .materials
        .add(surface(LinearRgba::rgb(0.62, 0.78, 0.02), 0.32, 0.0));
    let blue = b
        .materials
        .add(surface(LinearRgba::rgb(0.02, 0.35, 0.45), 0.45, 0.0));
    let line = b.materials.add(glow(CYAN, 1.7));

    // The bench, and the two halves of the table.
    let flat = |x, y, h| Transform::from_translation(at(x, y, h));
    b.sheet((26.0, 15.0), 0.0, &bench, flat(0.0, 0.4, -0.42));
    b.sheet((12.5, 4.45), 0.34, &chrome, flat(0.0, 2.17, -0.07));
    b.sheet((12.6, 3.95), 0.30, &chrome, flat(0.0, -2.0, -0.12));
    b.sheet((12.2, 4.18), 0.05, &glass, flat(0.0, 2.17, -0.02));
    let rim = Shape::default().band(Vec2::new(12.2, 4.18), 0.06, 0.028);
    b.put(rim, &line, flat(0.0, 2.17, -0.015));
    let emblem = b.sheet((3.9, 3.9), 0.0, &emblem, flat(-0.8, 2.1, -0.012));
    b.commands.entity(emblem).insert(Unreflected);
    b.sheet((12.4, 2.5), 0.04, &board, flat(0.0, -1.34, -0.07));
    b.sheet((12.5, 1.5), 0.12, &front, flat(0.0, -3.28, -0.02));
    b.sheet((12.5, 0.18), 0.12, &alu, flat(0.0, PORT_Y, 0.03));

    // The Runner's screen and the key that ends the turn.
    let screen = b.materials.add(StandardMaterial {
        emissive: LinearRgba::rgb(0.0, 0.10, 0.10) * 0.5,
        ..surface(LinearRgba::rgb(0.004, 0.012, 0.018), 0.14, 0.0)
    });
    b.sheet((2.5, 0.94), 0.10, &black, flat(-4.75, -2.98, 0.06));
    b.sheet((2.34, 0.78), 0.02, &screen, flat(-4.75, -2.98, 0.075));
    b.sheet((1.6, 0.94), 0.10, &black, flat(5.3, -3.02, 0.06));
    let key = b.materials.add(StandardMaterial {
        emissive: MAGENTA * 0.35,
        ..surface(LinearRgba::rgb(0.9, 0.02, 0.26), 0.35, 0.0)
    });
    let key = b.sheet((1.34, 0.7), 0.2, &key, flat(5.3, -3.02, 0.24));
    b.commands
        .entity(key)
        .insert((EndTurnKey, Pickable::default()))
        .observe(end_turn);

    // Cables, and the things that end up on a desk.
    b.cable(
        &[
            (6.05, -0.5, 0.03),
            (6.3, -1.2, 0.05),
            (6.7, -1.8, -0.3),
            (8.2, -1.2, -0.36),
        ],
        0.045,
        &rubber,
    );
    b.cable(
        &[
            (6.1, -1.6, 0.03),
            (6.45, -2.0, -0.1),
            (6.9, -2.6, -0.34),
            (8.4, -2.4, -0.36),
        ],
        0.032,
        &pink,
    );
    b.cable(
        &[
            (-6.1, -0.5, 0.02),
            (-6.3, -0.9, -0.1),
            (-6.6, -0.7, -0.34),
            (-6.9, -1.5, -0.36),
            (-6.6, -2.2, -0.36),
            (-7.0, -2.9, -0.36),
            (-8.4, -3.0, -0.36),
        ],
        0.05,
        &blue,
    );
    let mug = [
        (0.0, 0.0),
        (0.33, 0.0),
        (0.36, 0.05),
        (0.36, 0.78),
        (0.35, 0.80),
        (0.32, 0.78),
        (0.32, 0.55),
    ];
    let mug: Vec<Vec2> = mug.map(Vec2::from).to_vec();
    b.put(
        Shape::default().turned(&mug),
        &yellow,
        flat(-7.0, 2.35, -0.42),
    );
    let coffee = b
        .materials
        .add(surface(LinearRgba::rgb(0.045, 0.015, 0.005), 0.08, 0.0));
    b.put(
        Shape::default().sheet(Vec2::splat(0.64), 0.3199, 0.0),
        &coffee,
        flat(-7.0, 2.35, 0.2),
    );
    b.cable(
        &[
            (-7.25, 2.58, 0.2),
            (-7.46, 2.75, 0.1),
            (-7.44, 2.78, -0.15),
            (-7.25, 2.6, -0.25),
        ],
        0.06,
        &yellow,
    );
    let ring = |radius: f32| -> Vec<Vec3> {
        (0..=48)
            .map(|i| i as f32 / 48.0 * TAU)
            .map(|turn| Vec3::new(turn.cos() * radius, 0.0, turn.sin() * radius))
            .collect()
    };
    let teal = b.materials.add(glow(TEAL, 5.0));
    b.put(
        Shape::default().tube(&ring(0.46), 0.06),
        &black,
        flat(7.05, 2.9, -0.3),
    );
    b.put(
        Shape::default().tube(&ring(0.40), 0.014),
        &teal,
        flat(7.05, 2.9, -0.24),
    );
    let blade = b
        .materials
        .add(surface(LinearRgba::rgb(0.10, 0.12, 0.16), 0.4, 0.0));
    let fan = b
        .commands
        .spawn((flat(7.05, 2.9, -0.3), Visibility::default(), Spin))
        .id();
    for i in 0..7 {
        let turn = Quat::from_rotation_y(i as f32 / 7.0 * TAU);
        let place = Transform::from_translation(turn * Vec3::X * 0.22)
            .with_rotation(turn * Quat::from_rotation_x(0.5));
        let blade = b.sheet((0.27, 0.15), 0.012, &blade, place);
        b.commands.entity(blade).insert(ChildOf(fan));
    }
    b.cable(
        &[
            (7.05, 2.42, -0.33),
            (6.95, 2.1, -0.37),
            (7.15, 1.7, -0.37),
            (6.7, 1.35, -0.37),
        ],
        0.022,
        &pink,
    );
    let turned = Quat::from_rotation_y(0.18);
    b.sheet(
        (0.62, 1.05),
        0.08,
        &black,
        flat(7.1, 0.55, -0.34).with_rotation(turned),
    );
    let phone = b.materials.add(glow(VIOLET, 0.6));
    b.sheet(
        (0.54, 0.94),
        0.0,
        &phone,
        flat(7.1, 0.55, -0.335).with_rotation(turned),
    );
    let orange = b
        .materials
        .add(surface(LinearRgba::rgb(1.0, 0.10, 0.02), 0.4, 0.0));
    b.cable(&[(-7.35, 0.7, -0.35), (-7.0, 0.84, -0.35)], 0.05, &orange);
    b.cable(&[(-7.0, 0.84, -0.35), (-6.6, 1.0, -0.35)], 0.016, &alu);
    for (name, x, y, width, height, turn) in [
        ("s1.png", -2.35, -2.68, 1.0, 0.0, -0.05),
        ("s5.png", 2.52, -2.72, 0.42, 0.0, -0.2),
        ("s6.png", 1.55, -2.66, 0.8, 0.0, 0.03),
    ] {
        let sticker = b.materials.add(StandardMaterial {
            base_color_texture: Some(picture(name)),
            alpha_mode: AlphaMode::Mask(0.5),
            perceptual_roughness: 0.42,
            ..default()
        });
        let height = if height == 0.0 {
            width * sticker_shape(name)
        } else {
            height
        };
        let place = flat(x, y, -0.012).with_rotation(Quat::from_rotation_y(turn));
        b.sheet((width, height), 0.0, &sticker, place);
    }

    light_it(&mut b);
    panels(&mut b);
}

/// How tall each sticker is for a width of 1.
fn sticker_shape(name: &str) -> f32 {
    match name {
        "s1.png" => 0.32,
        "s6.png" => 0.28,
        _ => 1.0,
    }
}

/// Turns the fan.
#[derive(Component)]
pub struct Spin;

pub fn spin(time: Res<Time>, mut fans: Query<&mut Transform, With<Spin>>) {
    for mut fan in &mut fans {
        fan.rotate_y(time.delta_secs() * 9.0);
    }
}

fn light_it(b: &mut Builder) {
    let lamp = 4_200_000.0;
    b.commands.spawn((
        SpotLight {
            color: Color::srgb(1.0, 0.95, 0.90),
            intensity: lamp,
            range: 30.0,
            radius: 0.4,
            shadow_maps_enabled: true,
            outer_angle: 0.85,
            inner_angle: 0.35,
            ..default()
        },
        Transform::from_translation(at(-1.5, 2.5, 11.0))
            .looking_at(at(0.0, -0.4, 0.0), Vec3::NEG_Z),
        Lamp(lamp),
    ));
    for (color, x, power) in [
        (Color::linear_rgb(1.0, 0.02, 0.30), -9.5, 700_000.0),
        (Color::linear_rgb(0.02, 0.45, 1.0), 9.5, 700_000.0),
    ] {
        b.commands.spawn((
            RectLight {
                color,
                intensity: power,
                range: 24.0,
                width: 3.0,
                height: 2.0,
            },
            Transform::from_translation(at(x, 1.5, 3.4)).looking_at(at(0.0, 0.0, 0.0), Vec3::Y),
            Lamp(power),
        ));
    }
}

/// Glowing panels out of the camera's sight, which light the table when light
/// is traced. Lamps can't be.
#[derive(Component)]
pub struct Panel(LinearRgba);

fn panels(b: &mut Builder) {
    let middle = at(0.0, 0.0, 0.0);
    for (color, power, spot, size) in [
        (
            LinearRgba::rgb(1.0, 0.86, 0.74),
            // On the player's side, where the glass can't mirror it.
            80.0,
            at(0.0, -9.0, 8.0),
            (7.0, 3.0),
        ),
        (
            LinearRgba::rgb(1.0, 0.02, 0.30),
            80.0,
            at(-9.5, 1.5, 4.5),
            (4.0, 2.0),
        ),
        (
            LinearRgba::rgb(0.02, 0.45, 1.0),
            80.0,
            at(9.5, 1.5, 4.5),
            (4.0, 2.0),
        ),
    ] {
        let material = b.materials.add(glow(color, power));
        // Its top faces the table.
        let turn = Quat::from_rotation_arc(Vec3::Y, (middle - spot).normalize());
        let place = Transform::from_translation(spot).with_rotation(turn);
        let panel = b.sheet(size, 0.0, &material, place);
        b.commands.entity(panel).insert(Panel(color * power));
    }
}

/// What the glass and steel reflect: a dark room with neon in it.
pub fn room(images: &mut Assets<Image>) -> GeneratedEnvironmentMapLight {
    const SIZE: usize = 128;
    let mut data = Vec::with_capacity(SIZE * SIZE * 6 * 8);
    for face in 0..6 {
        for v in 0..SIZE {
            for u in 0..SIZE {
                let a = (u as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
                let b = (v as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
                let way = match face {
                    0 => Vec3::new(1.0, -b, -a),
                    1 => Vec3::new(-1.0, -b, a),
                    2 => Vec3::new(a, 1.0, b),
                    3 => Vec3::new(a, -1.0, -b),
                    4 => Vec3::new(a, -b, 1.0),
                    _ => Vec3::new(-a, -b, -1.0),
                };
                let light = room_light(way.normalize());
                for value in [light.x, light.y, light.z, 1.0] {
                    data.extend(half::f16::from_f32(value).to_le_bytes());
                }
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    GeneratedEnvironmentMapLight {
        environment_map: images.add(image),
        intensity: 420.0,
        ..default()
    }
}

/// How bright the room is looking one way.
fn room_light(way: Vec3) -> Vec3 {
    let near = |to: Vec3, size: f32| {
        let off = way.dot(to.normalize()).clamp(-1.0, 1.0).acos();
        (1.0 - off / size).clamp(0.0, 1.0).powi(2)
    };
    let dark = Vec3::new(0.05, 0.04, 0.12) * (0.6 + 0.6 * way.y.max(0.0));
    let pink = Vec3::new(1.0, 0.02, 0.34) * 7.0 * near(Vec3::new(-1.0, 0.45, 0.1), 0.5);
    let blue = Vec3::new(0.02, 0.5, 1.0) * 6.0 * near(Vec3::new(1.0, 0.45, -0.2), 0.5);
    let lamp = Vec3::new(1.0, 0.93, 0.86) * 2.2 * near(Vec3::new(-0.2, 1.0, -0.5), 0.35);
    // A sign on the far wall, seen as a streak in the glass.
    let across = way.x / (-way.z).max(0.001);
    let up = way.y / (-way.z).max(0.001);
    let sign = way.z < 0.0 && (up - 1.55).abs() < 0.05 && across.abs() < 1.3;
    let sign = if sign {
        Vec3::new(1.0, 0.03, 0.32) * 4.0
    } else {
        Vec3::ZERO
    };
    dark + pink + blue + lamp + sign
}

/// Draws a strip for each server whenever their number changes.
pub fn draw_lanes(
    mut commands: Commands,
    table: Res<Table>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<InLane>>,
    mut drawn: Local<usize>,
) {
    let servers = &table.scene.board.servers;
    if servers.len() == *drawn {
        return;
    }
    *drawn = servers.len();
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let line = materials.add(glow(CYAN, 0.75));
    let ring = materials.add(surface(LinearRgba::rgb(0.10, 0.11, 0.14), 0.2, 1.0));
    let dark = materials.add(surface(LinearRgba::rgb(0.01, 0.01, 0.015), 0.5, 0.0));
    for (server, lane) in servers.iter().zip(lanes(servers.len())) {
        let size = Vec2::new(lane.width - 0.1, 3.9);
        let frame = meshes.add(Shape::default().band(size, 0.05, 0.012).build());
        commands.spawn((
            InLane,
            Mesh3d(frame),
            MeshMaterial3d(line.clone()),
            Transform::from_translation(at(lane.x, 2.15, -0.008)),
        ));
        // Its own material, so that it can light up alone.
        let pad = materials.add(StandardMaterial {
            alpha_mode: AlphaMode::Add,
            reflectance: 0.0,
            ..glow(TEAL, 0.0)
        });
        commands
            .spawn((
                InLane,
                Unreflected,
                ServerPad(server.name.clone()),
                Hovered(false),
                Pickable::default(),
                Mesh3d(meshes.add(Shape::default().sheet(size, 0.05, 0.0).build())),
                MeshMaterial3d(pad),
                Transform::from_translation(at(lane.x, 2.15, -0.006)),
            ))
            .observe(|over: On<PointerOver>, mut pads: Query<&mut Hovered>| {
                if let Ok(mut pad) = pads.get_mut(over.entity) {
                    pad.0 = true;
                }
            })
            .observe(|out: On<PointerOut>, mut pads: Query<&mut Hovered>| {
                if let Ok(mut pad) = pads.get_mut(out.entity) {
                    pad.0 = false;
                }
            })
            .observe(run_on);
        let port = [
            (0.0, 0.06),
            (0.06, 0.06),
            (0.06, 0.10),
            (0.12, 0.10),
            (0.12, 0.0),
        ];
        let port: Vec<Vec2> = port.iter().rev().map(|&(r, y)| Vec2::new(r, y)).collect();
        commands.spawn((
            InLane,
            Mesh3d(meshes.add(Shape::default().turned(&port).build())),
            MeshMaterial3d(ring.clone()),
            Transform::from_translation(at(lane.x, PORT_Y, 0.03)),
        ));
        commands.spawn((
            InLane,
            Mesh3d(
                meshes.add(
                    Shape::default()
                        .sheet(Vec2::splat(0.13), 0.0649, 0.0)
                        .build(),
                ),
            ),
            MeshMaterial3d(dark.clone()),
            Transform::from_translation(at(lane.x, PORT_Y, 0.095)),
        ));
        let light = materials.add(glow(MAGENTA, 1.2));
        commands.spawn((
            InLane,
            Port(server.name.clone()),
            Mesh3d(
                meshes.add(
                    Shape::default()
                        .band(Vec2::splat(0.17), 0.0849, 0.03)
                        .build(),
                ),
            ),
            MeshMaterial3d(light),
            Transform::from_translation(at(lane.x, PORT_Y, 0.135)),
        ));
    }
}

/// The ring of light where a server's cable plugs in.
#[derive(Component)]
pub struct Port(pub String);

/// Lights the servers the player can run on, and the one being pointed at.
pub fn light_lanes(
    time: Res<Time>,
    table: Res<Table>,
    playback: Res<Playback>,
    pads: Query<(&ServerPad, &Hovered, &MeshMaterial3d<StandardMaterial>)>,
    ports: Query<(&Port, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let open = |name: &str| !playback.busy() && table.about_server(name).is_some();
    let ease = 1.0 - (-time.delta_secs() * 12.0).exp();
    let mut pointed = None;
    let mut fade = |handle: &MeshMaterial3d<StandardMaterial>, to: LinearRgba| {
        let Some(now) = materials.get(&handle.0).map(|material| material.emissive) else {
            return;
        };
        let next = now + (to - now) * ease;
        let moved = (next.red - now.red).abs() + (next.green - now.green).abs();
        if moved > 0.0005
            && let Some(mut material) = materials.get_mut(&handle.0)
        {
            material.emissive = next;
        }
    };
    for (pad, hovered, material) in &pads {
        let lit = hovered.0 && open(&pad.0);
        if lit {
            pointed = Some(pad.0.as_str());
        }
        fade(material, TEAL * if lit { 0.07 } else { 0.0 });
    }
    let pulse = 0.8 + 0.2 * (time.elapsed_secs() * 2.5).sin();
    for (port, material) in &ports {
        let running = table
            .scene
            .run
            .as_ref()
            .is_some_and(|run| run.server == port.0);
        let power = match () {
            () if running => 14.0,
            () if pointed == Some(port.0.as_str()) => 10.0,
            () if open(&port.0) => 3.5 * pulse,
            () => 0.25,
        };
        fade(material, MAGENTA * power);
    }
}

fn run_on(
    click: On<PointerClick>,
    pads: Query<&ServerPad>,
    table: Res<Table>,
    mut picks: MessageWriter<Pick>,
) {
    let server = pads.get(click.entity).ok();
    if let Some(number) = server.and_then(|pad| table.about_server(&pad.0)) {
        picks.write(Pick::Option(number));
    }
}

fn end_turn(_: On<PointerClick>, table: Res<Table>, mut picks: MessageWriter<Pick>) {
    if let Some(number) = table
        .options()
        .iter()
        .position(|option| option.group == "turn")
    {
        picks.write(Pick::Option(number));
    }
}

/// Presses the key down when the turn can't end.
pub fn move_key(
    time: Res<Time>,
    table: Res<Table>,
    playback: Res<Playback>,
    mut key: Single<&mut Transform, With<EndTurnKey>>,
) {
    let ready = !playback.busy() && table.options().iter().any(|option| option.group == "turn");
    let to = if ready { 0.24 } else { 0.10 };
    key.translation.y += (to - key.translation.y) * (1.0 - (-time.delta_secs() * 14.0).exp());
}

/// Keeps each pile as tall as the number of cards in it.
pub fn draw_piles(
    mut commands: Commands,
    table: Res<Table>,
    assets: Res<crate::cards::CardArt>,
    mut piles: Query<(&Pile, &mut Transform, &mut Visibility)>,
    new: Query<(), Added<Pile>>,
) {
    if !table.is_changed() && new.is_empty() {
        return;
    }
    if piles.is_empty() {
        for pile in [Pile::Stack, Pile::Rd, Pile::Hq] {
            let back = if matches!(pile, Pile::Stack) {
                &assets.runner_back
            } else {
                &assets.corp_back
            };
            commands.spawn((
                pile,
                Mesh3d(assets.pile.clone()),
                MeshMaterial3d(back.clone()),
                Transform::default(),
                NoFrustumCulling,
            ));
        }
        return;
    }
    let board = &table.scene.board;
    let servers = &board.servers;
    let strips = lanes(servers.len());
    let lane = |name: &str| {
        let number = servers.iter().position(|server| server.name == name);
        number.map_or(0.0, |number| strips[number].x)
    };
    for (pile, mut place, mut seen) in &mut piles {
        let (count, x, y, width) = match pile {
            Pile::Stack => (table.scene.deck, STACK.x, STACK.y, 0.7),
            Pile::Rd => (board.deck, lane("R&D"), 3.36, 0.78),
            Pile::Hq => (board.hand, lane("HQ"), 3.36, 0.78),
        };
        let tall = 0.016 * count as f32;
        *place = Transform::from_translation(at(x, y, tall)).with_scale(Vec3::new(
            width,
            tall.max(0.001),
            width,
        ));
        *seen = if count > 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Dims the room while a run is on.
pub fn dim(
    time: Res<Time>,
    table: Res<Table>,
    mut dimmed: Local<f32>,
    mut spots: Query<(&mut SpotLight, &Lamp)>,
    mut rects: Query<(&mut RectLight, &Lamp)>,
    mut room: Single<&mut GeneratedEnvironmentMapLight>,
    mut ambient: ResMut<GlobalAmbientLight>,
    tracing: Res<Tracing>,
    panels: Query<(&Panel, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let to = if table.scene.run.is_some() { 1.0 } else { 0.0 };
    if (to - *dimmed).abs() < 0.001 && *dimmed != 0.0 && !tracing.is_changed() {
        return;
    }
    *dimmed += (to - *dimmed) * (1.0 - (-time.delta_secs() * 3.0).exp());
    let left = |least: f32| 1.0 + (least - 1.0) * *dimmed;
    for (mut light, lamp) in &mut spots {
        light.intensity = lamp.0 * left(0.28);
    }
    for (mut light, lamp) in &mut rects {
        light.intensity = lamp.0 * left(0.45);
    }
    // Traced light already bounces around the room.
    let around = if tracing.0 { 0.0 } else { 1.0 };
    room.intensity = 420.0 * left(0.4) * around;
    ambient.brightness = 60.0 * left(0.5) * around;
    for (panel, material) in &panels {
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.emissive = panel.0 * left(0.35);
        }
    }
}

/// Half a turn.
pub const HALF_TURN: f32 = PI;
