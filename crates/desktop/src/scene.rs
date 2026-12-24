//! The place each side is in, painted in layers that slide past each other,
//! and the net that runs between them.

use bevy::pbr::MaterialPlugin;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use icebreach_engine::Side;

use crate::game::{Happened, Table};
use crate::layout::{PORT_Y, lanes};
use crate::mesh::Shape;
use crate::table::{Builder, CAMERA, Furniture, behind, ease, fade, shine};
use crate::theme::Theme;
use crate::turn::Turn;

/// How far behind the table the farthest layer is, and each one after it.
const DEEPEST: f32 = 1.6;
const APART: f32 = 0.1;
/// What is between the scenery and the table, from the back.
const RINGS: f32 = 1.2;
const AIR: f32 = 1.15;
pub const NET: f32 = 1.1;
pub const SHAFTS: f32 = 1.0;
/// How far each layer slides, from the farthest.
const SLIDES: [f32; 4] = [0.0, 0.04, 0.09, 0.16];
/// Where the pictures go, in table units: the middle and the size.
const CORP: (f32, Vec2) = (2.044, Vec2::new(19.556, 4.504));
const RUNNER: (f32, Vec2) = (-2.178, Vec2::new(19.556, 4.237));

pub fn plugin(app: &mut App) {
    app.add_plugins((
        MaterialPlugin::<Layer>::default(),
        MaterialPlugin::<Net>::default(),
        MaterialPlugin::<Air>::default(),
    ));
}

/// One layer of a place.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Layer {
    #[texture(0)]
    #[sampler(1)]
    picture: Handle<Image>,
    /// How bright it is, how colourful, and how much its lights flicker.
    #[uniform(2)]
    tone: Vec4,
    opaque: bool,
}

impl Material for Layer {
    fn fragment_shader() -> ShaderRef {
        "shaders/layer.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.opaque {
            AlphaMode::Opaque
        } else {
            AlphaMode::Blend
        }
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
pub struct Numbers {
    runner: Vec4,
    corp: Vec4,
    /// How awake the Runner and the Corp are, and how dark a run makes it.
    power: Vec4,
    /// The colour of the last wave, and how many seconds ago it began.
    wave: Vec4,
    /// Where it began.
    origin: Vec4,
}

/// The net between the two sides.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Net {
    #[uniform(0)]
    numbers: Numbers,
}

impl Material for Net {
    fn fragment_shader() -> ShaderRef {
        "shaders/net.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// What drifts in front of a place.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Air {
    #[uniform(0)]
    colour: Vec4,
    /// Which kind it is: 0 for traffic, 1 for embers.
    #[uniform(1)]
    kind: Vec4,
}

impl Material for Air {
    fn fragment_shader() -> ShaderRef {
        "shaders/air.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Whose place it is part of.
#[derive(Component)]
pub struct Of(Side);

/// Something that slides sideways as the pointer moves: from where, and how
/// far.
#[derive(Component)]
pub struct Slides {
    from: f32,
    by: f32,
}

/// A ring on the space elevator. It lights up with the Corp's agenda points.
#[derive(Component)]
pub struct Ring(u32);

/// The pictures of a place, from the farthest layer.
pub fn files(scene: &str) -> [String; 4] {
    std::array::from_fn(|number| {
        let kind = if number == 0 { "jpg" } else { "png" };
        format!("scene/{scene}-{number}.{kind}")
    })
}

pub fn build(
    commands: Commands,
    theme: Res<Theme>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut layers: ResMut<Assets<Layer>>,
    mut nets: ResMut<Assets<Net>>,
    mut airs: ResMut<Assets<Air>>,
    assets: Res<AssetServer>,
    table: Res<Table>,
) {
    let Theme { runner, corp } = *theme;
    let mut b = Builder {
        commands,
        meshes: &mut meshes,
        materials: &mut materials,
    };
    for (side, scene, (y, size), kind, light) in [
        (
            Side::Corp,
            corp.scene,
            CORP,
            0.0,
            LinearRgba::rgb(1.0, 0.78, 0.4),
        ),
        (Side::Runner, runner.scene, RUNNER, 1.0, runner.hot),
    ] {
        let sheet = b
            .meshes
            .add(Shape::default().sheet(size, 0.0001, 0.0).build());
        for (number, file) in files(scene).into_iter().enumerate() {
            let layer = layers.add(Layer {
                picture: assets.load(file),
                tone: Vec4::new(0.5, 0.7, 0.0, 0.0),
                opaque: number == 0,
            });
            // The Runner's rooftops stand in front of the Corp's sky.
            let depth = DEEPEST - APART * number as f32 - kind * 0.02;
            let place = behind(0.0, y, depth);
            b.commands.spawn((
                Furniture,
                Of(side),
                Slides {
                    from: 0.0,
                    by: SLIDES[number],
                },
                Mesh3d(sheet.clone()),
                MeshMaterial3d(layer),
                place,
            ));
        }
        let air = airs.add(Air {
            colour: light.to_vec3().extend(0.8),
            kind: Vec4::splat(kind),
        });
        b.commands.spawn((
            Furniture,
            Mesh3d(sheet),
            MeshMaterial3d(air),
            behind(0.0, y, AIR),
        ));
    }
    let net = nets.add(Net {
        numbers: Numbers::default(),
    });
    let sheet = Shape::default().sheet(Vec2::new(19.5, 1.6), 0.0001, 0.0);
    b.commands.spawn((
        Furniture,
        Mesh3d(b.meshes.add(sheet.build())),
        MeshMaterial3d(net),
        behind(0.0, PORT_Y, NET),
    ));

    let ring = Shape::default().band(Vec2::splat(0.40), 0.1999, 0.07);
    let ring = b.meshes.add(ring.build());
    for number in 0..table.scene.board.points_to_win {
        let material = b.materials.add(shine(corp.accent, 0.0));
        let (x, y) = (5.57, 1.50 + 0.34 * number as f32);
        let place = behind(x, y, RINGS);
        b.commands.spawn((
            Furniture,
            Ring(number),
            Slides {
                from: place.translation.x,
                by: SLIDES[2],
            },
            Mesh3d(ring.clone()),
            MeshMaterial3d(material),
            place.with_scale(place.scale * Vec3::new(1.0, 1.0, 0.27)),
        ));
    }
}

/// Slides the layers past each other as the pointer moves.
pub fn slide(
    time: Res<Time>,
    window: Single<&Window>,
    mut now: Local<f32>,
    mut layers: Query<(&Slides, &mut Transform)>,
) {
    let pointer = window.cursor_position();
    let to = pointer.map_or(0.0, |spot| 1.0 - 2.0 * spot.x / window.width().max(1.0));
    let next = *now + (to - *now) * ease(&time, 3.0);
    if (next - *now).abs() < 0.0002 {
        return;
    }
    *now = next;
    for (slides, mut place) in &mut layers {
        place.translation.x = slides.from + slides.by * next;
    }
}

/// Wakes the place of whoever's turn it is, and darkens both in a run.
pub fn wake(
    turn: Res<Turn>,
    theme: Res<Theme>,
    places: Query<(&Of, &MeshMaterial3d<Layer>)>,
    mut layers: ResMut<Assets<Layer>>,
) {
    if !turn.is_changed() && !theme.is_changed() {
        return;
    }
    for (side, layer) in &places {
        let awake = turn.of(side.0);
        if let Some(mut layer) = layers.get_mut(&layer.0) {
            layer.tone = Vec4::new(
                (0.60 + 0.40 * awake) * (1.0 - 0.50 * turn.dark),
                0.82 + 0.18 * awake,
                0.45 + 0.25 * awake,
                0.0,
            );
        }
    }
}

/// Lights a ring of the elevator for every agenda point.
pub fn light_rings(
    time: Res<Time>,
    table: Res<Table>,
    theme: Res<Theme>,
    rings: Query<(&Ring, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (ring, material) in &rings {
        let to = if ring.0 < table.scene.board.points {
            LinearRgba::rgb(1.3, 0.72, 0.16)
        } else {
            theme.corp.accent * 0.30
        };
        fade(&mut materials, material, to, ease(&time, 5.0));
    }
}

/// Sends a wave through the net for what happens in the game.
pub fn stir(
    time: Res<Time>,
    table: Res<Table>,
    theme: Res<Theme>,
    turn: Res<Turn>,
    mut happened: MessageReader<Happened>,
    mut nets: ResMut<Assets<Net>>,
    mut wave: Local<Option<(Vec3, f32, f32)>>,
) {
    let Theme { runner, corp } = *theme;
    if let Some((_, after, _)) = wave.as_mut() {
        *after += time.delta_secs();
    }
    for Happened(beat) in happened.read() {
        let mine = if beat.runner {
            runner.accent
        } else {
            corp.accent
        };
        // It starts at the server a run is on, or in the middle.
        let servers = &table.scene.board.servers;
        let on = table.scene.run.as_ref().and_then(|run| {
            let number = servers
                .iter()
                .position(|server| server.name == run.server)?;
            Some(lanes(servers.len())[number].x)
        });
        let (colour, power) = match beat.kind {
            "turn" => (mine, 1.5),
            "damage" | "core_damage" => (LinearRgba::rgb(1.0, 0.03, 0.05), 1.6),
            "run_began" | "run_succeeded" | "run_ended" => (runner.accent, 1.2),
            "stolen" | "scored" => (LinearRgba::rgb(1.0, 0.6, 0.1), 2.0),
            _ => continue,
        };
        *wave = Some((colour.to_vec3() * power, 0.0, on.unwrap_or(0.0)));
    }
    let (colour, after, from) = wave.unwrap_or((Vec3::ZERO, 9.0, 0.0));
    let numbers = Numbers {
        runner: runner.accent.to_vec4(),
        corp: corp.accent.to_vec4(),
        power: Vec4::new(turn.runner, turn.corp, turn.dark, 0.0),
        wave: colour.extend(after.min(9.0)),
        origin: Vec4::splat(from * (CAMERA + NET) / CAMERA),
    };
    let old = nets.iter().find(|(_, net)| net.numbers != numbers);
    let Some(id) = old.map(|(id, _)| id) else {
        return;
    };
    if let Some(mut net) = nets.get_mut(id) {
        net.numbers = numbers;
    }
}
