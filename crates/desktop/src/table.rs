//! The hacker's table at night: the Corp's servers, the Runner's home-made
//! rig and the light on them.

use std::f32::consts::PI;

use bevy::asset::RenderAssetUsages;
use bevy::light::{EnvironmentMapLight, GeneratedEnvironmentMapLight};
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use icebreach_engine::Side;
use icebreach_play::Spot;

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::counters::{Control, control_with};
use crate::depths::{self, fade};
use crate::drag::Dragging;
use crate::game::{Pick, Playback, Table};
use crate::layout::{PILE, PORT_Y, ROOT, ROOT_Y, STACK, lanes, shaft_front};
use crate::mesh::Shape;
use crate::theme::{CorpLook, RunnerLook, Theme};
use crate::tracing::Tracing;
use crate::turn::{City, Etched, Lit, Turn};

pub const TEAL: LinearRgba = LinearRgba::rgb(0.0, 0.80, 0.74);
pub const ACID: LinearRgba = LinearRgba::rgb(0.72, 1.0, 0.02);

/// A light and how bright it is outside a run.
#[derive(Component)]
#[require(StandIn)]
pub struct Lamp(pub f32);

/// Whose light it is. It is brighter on their turn.
#[derive(Component)]
pub struct LampOf(Side);

/// A light that only stands in for something glowing. It goes out while light
/// is traced, which does it properly.
#[derive(Component, Default)]
pub struct StandIn;

/// A mesh that only glows and is never seen in a reflection.
#[derive(Component)]
pub struct Unreflected;

/// Part of the table itself, which is built again when the theme changes.
#[derive(Component)]
pub struct Furniture;

/// Something that belongs to one server's strip of the table.
#[derive(Component)]
pub struct InLane;

/// A server the player can point at.
#[derive(Component)]
pub struct ServerPad(pub String);

/// The pile of cards the Runner draws from, or one of the Corp's.
#[derive(Component)]
pub enum Pile {
    Stack,
    Rd,
    Hq,
}

/// How high above the table a card is held while it is dragged.
pub const HALF_WAY_UP: f32 = 2.4;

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
pub fn surface(color: LinearRgba, roughness: f32, metallic: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: color.into(),
        perceptual_roughness: roughness,
        metallic,
        ..default()
    }
}

/// Puts meshes on the table.
pub struct Builder<'a, 'w, 's> {
    pub commands: Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<StandardMaterial>,
}

impl Builder<'_, '_, '_> {
    pub fn put(
        &mut self,
        shape: Shape,
        material: &Handle<StandardMaterial>,
        place: Transform,
    ) -> Entity {
        let mesh = Mesh3d(self.meshes.add(shape.build()));
        self.commands
            .spawn((Furniture, mesh, MeshMaterial3d(material.clone()), place))
            .id()
    }

    pub fn sheet(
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
    mut commands: Commands,
    theme: Res<Theme>,
    old: Query<Entity, With<Furniture>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut cities: ResMut<Assets<City>>,
    assets: Res<AssetServer>,
) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Theme { runner, corp } = *theme;
    let picture = |name: &str| assets.load(format!("table/{name}"));
    let mut b = Builder {
        commands,
        meshes: &mut meshes,
        materials: &mut materials,
    };

    let steel = |part: Affine2| StandardMaterial {
        base_color: runner.front_tint,
        base_color_texture: Some(picture(runner.front)),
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
        base_color_texture: Some(picture(runner.board)),
        emissive: LinearRgba::WHITE * 0.2,
        emissive_texture: Some(picture(runner.board_glow)),
        // Dull enough not to mirror the lights as grey patches.
        perceptual_roughness: 0.62,
        reflectance: 0.3,
        uv_transform: part(0.0, 0.40, 1.0, 0.56),
        ..default()
    });
    let frame = b.materials.add(surface(corp.trim, 0.2, 1.0));
    let alu = b
        .materials
        .add(surface(LinearRgba::rgb(0.30, 0.31, 0.36), 0.5, 1.0));

    let flat = |x, y, h| Transform::from_translation(at(x, y, h));
    depths::dig(
        &mut b,
        &mut images,
        corp,
        &cities.add(City::default()),
        picture(corp.etching),
    );
    b.sheet((12.6, 3.95), 0.30, &frame, flat(0.0, -2.0, -0.12));
    let board = b.sheet((12.4, 2.5), 0.04, &board, flat(0.0, -1.34, -0.07));
    b.commands.entity(board).insert(Lit {
        side: Side::Runner,
        rest: LinearRgba::WHITE * 0.09,
        awake: LinearRgba::WHITE * 0.45,
    });
    let line = b.materials.add(glow(runner.accent, 0.1));
    let rim = Shape::default().band(Vec2::new(12.60, 3.86), 0.02, 0.022);
    let rim = b.put(rim, &line, flat(0.0, -2.04, 0.006));
    b.commands.entity(rim).insert((
        Unreflected,
        Lit {
            side: Side::Runner,
            rest: runner.accent * 0.10,
            awake: runner.accent * 3.4,
        },
    ));
    b.sheet((12.5, 1.5), 0.12, &front, flat(0.0, -3.28, -0.02));
    b.sheet((12.5, 0.18), 0.12, &alu, flat(0.0, PORT_Y, 0.03));

    if let Some(mark) = runner.mark {
        let material = b.materials.add(StandardMaterial {
            // Kept dark, like the board it is painted on.
            base_color: LinearRgba::gray(0.16).into(),
            base_color_texture: Some(picture(mark)),
            alpha_mode: AlphaMode::Mask(0.5),
            perceptual_roughness: 0.42,
            ..default()
        });
        b.sheet((2.1, 2.1), 0.0, &material, flat(1.3, -1.32, -0.012));
    }

    light_it(&mut b, runner, corp);
    panels(&mut b, runner, corp);
}

fn light_it(b: &mut Builder, runner: &RunnerLook, corp: &CorpLook) {
    // From the player's side, where neither the glass nor the board mirrors it.
    let lamp = 7_200_000.0;
    b.commands.spawn((
        Furniture,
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
        Transform::from_translation(at(-2.5, -8.0, 13.0))
            .looking_at(at(0.0, 0.2, 0.0), Vec3::NEG_Z),
        Lamp(lamp),
    ));
    // Each side's light comes from where they sit.
    for (side, color, y, power) in [
        (Side::Runner, runner.light, -7.5, 260_000.0),
        (Side::Corp, corp.light, 8.0, 900_000.0),
    ] {
        b.commands.spawn((
            Furniture,
            RectLight {
                color: color.into(),
                intensity: power,
                range: 24.0,
                width: 10.0,
                height: 1.6,
            },
            Transform::from_translation(at(0.0, y, 3.4)).looking_at(at(0.0, 0.0, 0.0), Vec3::Y),
            Lamp(power),
            LampOf(side),
        ));
    }
}

/// Glowing panels out of the camera's sight, which light the table when light
/// is traced. Lamps can't be.
#[derive(Component)]
pub struct Panel(LinearRgba);

fn panels(b: &mut Builder, runner: &RunnerLook, corp: &CorpLook) {
    let middle = at(0.0, 0.0, 0.0);
    for (color, power, spot, size) in [
        (
            LinearRgba::rgb(1.0, 0.86, 0.74),
            // On the player's side, where the glass can't mirror it.
            80.0,
            at(0.0, -9.0, 8.0),
            (7.0, 3.0),
        ),
        (runner.light, 80.0, at(0.0, -8.0, 3.5), (8.0, 1.2)),
        (corp.light, 80.0, at(0.0, 9.0, 4.5), (8.0, 1.2)),
    ] {
        let material = b.materials.add(glow(color, power));
        // Its top faces the table.
        let turn = Quat::from_rotation_arc(Vec3::Y, (middle - spot).normalize());
        let place = Transform::from_translation(spot).with_rotation(turn);
        let panel = b.sheet(size, 0.0, &material, place);
        b.commands.entity(panel).insert(Panel(color * power));
    }
}

/// Changes what the glass and steel reflect along with everything else.
pub fn reflect(
    mut commands: Commands,
    theme: Res<Theme>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<Entity, With<Camera3d>>,
) {
    let room = room(&mut images, *theme);
    // It is only worked out for a camera that has none yet.
    commands
        .entity(*camera)
        .remove::<EnvironmentMapLight>()
        .insert(room);
}

/// What the glass and steel reflect: a dark room with neon in it.
fn room(images: &mut Assets<Image>, theme: Theme) -> GeneratedEnvironmentMapLight {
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
                let light = room_light(way.normalize(), theme);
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
fn room_light(way: Vec3, theme: Theme) -> Vec3 {
    let near = |to: Vec3, size: f32| {
        let off = way.dot(to.normalize()).clamp(-1.0, 1.0).acos();
        (1.0 - off / size).clamp(0.0, 1.0).powi(2)
    };
    let dark = Vec3::new(0.05, 0.04, 0.12) * (0.6 + 0.6 * way.y.max(0.0));
    let front = theme.runner.light.to_vec3() * 7.0 * near(Vec3::new(-0.3, 0.45, 1.0), 0.5);
    let back = theme.corp.light.to_vec3() * 6.0 * near(Vec3::new(0.3, 0.45, -1.0), 0.5);
    let lamp = Vec3::new(1.0, 0.93, 0.86) * 2.2 * near(Vec3::new(-0.2, 1.0, -0.5), 0.35);
    // A sign on the far wall, seen as a streak in the glass.
    let across = way.x / (-way.z).max(0.001);
    let up = way.y / (-way.z).max(0.001);
    let sign = way.z < 0.0 && (up - 1.55).abs() < 0.05 && across.abs() < 1.3;
    let sign = if sign {
        theme.runner.light.to_vec3() * 4.0
    } else {
        Vec3::ZERO
    };
    dark + front + back + lamp + sign
}

/// Draws a strip for each server whenever there are more or fewer servers or
/// pieces of ice.
pub fn draw_lanes(
    mut commands: Commands,
    table: Res<Table>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut etched: ResMut<Assets<Etched>>,
    mut images: ResMut<Assets<Image>>,
    assets: Res<AssetServer>,
    theme: Res<Theme>,
    old: Query<Entity, With<InLane>>,
    mut drawn: Local<Vec<usize>>,
) {
    let servers = &table.scene.board.servers;
    let ice = || servers.iter().map(|server| server.ice.len());
    if ice().eq(drawn.iter().copied()) && !theme.is_changed() {
        return;
    }
    *drawn = ice().collect();
    for entity in &old {
        commands.entity(entity).despawn();
    }
    depths::open(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut etched,
        &mut images,
        &assets,
        theme.corp,
        servers,
    );
    let ring = materials.add(surface(LinearRgba::rgb(0.10, 0.11, 0.14), 0.2, 1.0));
    let dark = materials.add(surface(LinearRgba::rgb(0.01, 0.01, 0.015), 0.5, 0.0));
    for (server, lane) in servers.iter().zip(lanes(servers.len())) {
        let front = shaft_front(lane, server.ice.len());
        let shaft = Vec2::new(lane.width - 0.1, 4.10 - front);
        let frame = meshes.add(Shape::default().band(shaft, 0.05, 0.012).build());
        // The way to a server can be clicked as well as the server.
        let size = Vec2::new(lane.width - 0.1, 3.9);
        commands.spawn((
            InLane,
            Frame(server.name.clone()),
            Mesh3d(frame),
            MeshMaterial3d(materials.add(glow(theme.corp.accent, 0.4))),
            Transform::from_translation(at(lane.x, (4.10 + front) / 2.0, -0.008)),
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
            .observe(pointed_at)
            .observe(left_alone)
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
        let light = materials.add(glow(theme.runner.accent, 1.2));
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

/// The line around a server's strip, teal while the server can be run on.
#[derive(Component)]
pub struct Frame(pub String);

/// The ring of light where a server's cable plugs in.
#[derive(Component)]
pub struct Port(pub String);

/// Lights the servers the player can run on, and the one being pointed at.
pub fn light_lanes(
    time: Res<Time>,
    table: Res<Table>,
    playback: Res<Playback>,
    dragging: Res<Dragging>,
    theme: Res<Theme>,
    pads: Query<(&ServerPad, &Hovered, &MeshMaterial3d<StandardMaterial>)>,
    frames: Query<(&Frame, &MeshMaterial3d<StandardMaterial>)>,
    ports: Query<(&Port, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let held = |name: &str| dragging.onto(&Spot::Server(name.to_owned()));
    let open = |name: &str| match held(name) {
        Some((can, _)) => can,
        None => !playback.busy() && table.about_server(name).is_some(),
    };
    let ease = 1.0 - (-time.delta_secs() * 12.0).exp();
    let mut pointed = None;
    let mut fade =
        |handle: &MeshMaterial3d<StandardMaterial>, to| fade(&mut materials, handle, to, ease);
    for (pad, hovered, material) in &pads {
        let here = held(&pad.0).map_or(hovered.0, |(_, will)| will);
        let lit = here && open(&pad.0);
        if lit {
            pointed = Some(pad.0.as_str());
        }
        fade(material, TEAL * if lit { 0.07 } else { 0.0 });
    }
    for (frame, material) in &frames {
        let to = match () {
            () if pointed == Some(frame.0.as_str()) => ACID * 1.6,
            () if open(&frame.0) => TEAL * 1.1,
            () => theme.corp.accent * 0.22,
        };
        fade(material, to);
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
        fade(material, theme.runner.accent * power);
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

/// How tall a pile of this many cards is.
pub fn pile_height(cards: usize) -> f32 {
    0.011 * cards as f32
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
            let stack = matches!(pile, Pile::Stack);
            let entity = commands.spawn((
                pile,
                Mesh3d(assets.pile.clone()),
                MeshMaterial3d(back.clone()),
                Transform::default(),
            ));
            let entity = entity.id();
            if stack {
                control_with(&mut commands, entity, Control::Stack);
            }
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
            Pile::Stack => (table.scene.deck, STACK.x, STACK.y, PILE),
            Pile::Rd => (board.deck, lane("R&D"), ROOT_Y, ROOT),
            Pile::Hq => (board.hand, lane("HQ"), ROOT_Y, ROOT),
        };
        let tall = pile_height(count);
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
    mut rects: Query<(&mut RectLight, &Lamp, &LampOf)>,
    turn: Res<Turn>,
    mut room: Single<&mut GeneratedEnvironmentMapLight>,
    mut ambient: ResMut<GlobalAmbientLight>,
    tracing: Res<Tracing>,
    panels: Query<(&Panel, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let to = if table.scene.run.is_some() { 1.0 } else { 0.0 };
    if (to - *dimmed).abs() < 0.001 && *dimmed != 0.0 && !tracing.is_changed() && !turn.is_changed()
    {
        return;
    }
    *dimmed += (to - *dimmed) * (1.0 - (-time.delta_secs() * 3.0).exp());
    let left = |least: f32| 1.0 + (least - 1.0) * *dimmed;
    for (mut light, lamp) in &mut spots {
        light.intensity = lamp.0 * left(0.28);
    }
    for (mut light, lamp, side) in &mut rects {
        light.intensity = lamp.0 * left(0.45) * (0.25 + 0.95 * turn.of(side.0));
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
