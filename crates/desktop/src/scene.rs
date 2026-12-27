//! The place each side is in, painted in layers that slide past each other,
//! and the net that runs between them.

use bevy::pbr::MaterialPlugin;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use icebreach_engine::Side;
use icebreach_play::show::BeatKind;

use crate::game::{Happened, Table};
use crate::layout::Layout;
use crate::mesh::Shape;
use crate::places::Weather;
use crate::table::{Builder, CAMERA, Furniture, behind, ease, fade, shine};
use crate::theme::Theme;
use crate::turn::Turn;

/// How far behind the table the farthest layer is, and each one after it.
const DEEPEST: f32 = 1.6;
const APART: f32 = 0.1;
/// Between the sky and what stands in front of it.
const SKY: f32 = DEEPEST - 0.5 * APART;
/// What is between the scenery and the table, from the back.
const RINGS: f32 = 1.2;
const AIR: f32 = 1.15;
pub const NET: f32 = 1.1;
pub const SHAFTS: f32 = 1.0;
/// How wide the pictures are.
const WIDE: f32 = 19.556;
/// How tall the Corp's are when they are not stretched any further.
const TALL: f32 = 4.504;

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
    /// Which weather it is.
    #[uniform(1)]
    kind: Vec4,
}

impl Material for Air {
    fn fragment_shader() -> ShaderRef {
        "shaders/air.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        // Light has no alpha, so it only adds. Smoke has some.
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Whose place it is part of, and how much its lights flicker.
#[derive(Component)]
pub struct Of(Side, f32);

/// Something that slides away from the pointer: from where, and how far.
#[derive(Component)]
pub struct Slides {
    from: Vec3,
    by: Vec2,
}

/// A ring above the Corp's city. It lights up with the Corp's agenda points.
#[derive(Component)]
pub struct Ring(u32);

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
    let Theme { runner, corp, .. } = *theme;
    let layout = Layout::of(theme.you);
    let mut b = Builder {
        commands,
        meshes: &mut meshes,
        materials: &mut materials,
    };
    for (side, painted, (y, tall), light) in [
        (
            Side::Corp,
            theme.corp_place,
            layout.corp_place,
            LinearRgba::rgb(1.0, 0.78, 0.4),
        ),
        (
            Side::Runner,
            theme.runner_place,
            layout.runner_place,
            runner.hot,
        ),
    ] {
        // The larger one keeps its shape, and reaches past the sides of the screen.
        let size = Vec2::new(WIDE * (tall / TALL).max(1.0), tall);
        // The far one ends at the net, or it would cover the sky of the other.
        let shown = if side == theme.you {
            1.0
        } else {
            ((y + 0.5 * tall - layout.net) / tall).min(1.0)
        };
        let sheet = b.meshes.add(Shape::default().upper(size, shown).build());
        for (number, file) in painted.files().into_iter().enumerate() {
            let layer = layers.add(Layer {
                picture: assets.load(file),
                tone: Vec4::new(0.5, 0.7, 0.0, 0.0),
                opaque: number == 0,
            });
            // The rooftops of whoever is at the bottom stand in front of the sky
            // of the other.
            let nearer = if side == theme.you { 0.02 } else { 0.0 };
            let depth = DEEPEST - APART * number as f32 - nearer;
            let place = behind(0.0, y, depth);
            b.commands.spawn((
                Furniture,
                Of(side, painted.flicker[number]),
                Slides {
                    from: place.translation,
                    by: painted.slides[number],
                },
                Mesh3d(sheet.clone()),
                MeshMaterial3d(layer),
                place,
            ));
        }
        let air = airs.add(Air {
            colour: light.to_vec3().extend(0.8),
            kind: Vec4::splat(f32::from(painted.weather as u8)),
        });
        let depth = match painted.weather {
            Weather::Traffic => SKY,
            _ => AIR,
        };
        b.commands.spawn((
            Furniture,
            Mesh3d(sheet),
            MeshMaterial3d(air),
            behind(0.0, y, depth),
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
        behind(0.0, layout.net, NET),
    ));

    let ring = Shape::default().band(Vec2::splat(0.40), 0.1999, 0.07);
    let ring = b.meshes.add(ring.build());
    for number in 0..table.scene.board.points_to_win {
        let material = b.materials.add(shine(corp.accent, 0.0));
        // Around the cable of the elevator, wherever the picture is.
        let (middle, tall) = layout.corp_place;
        let larger = tall / TALL;
        let up = middle + (0.34 * number as f32 - 0.544) * larger;
        let place = behind(5.57 * larger, up, RINGS);
        b.commands.spawn((
            Furniture,
            Ring(number),
            Slides {
                from: place.translation,
                by: theme.corp_place.slides[2],
            },
            Mesh3d(ring.clone()),
            MeshMaterial3d(material),
            place.with_scale(place.scale * Vec3::new(1.0, 1.0, 0.27)),
        ));
    }
}

/// Slides the layers past each other as the pointer moves. Pointing at the left
/// of the screen moves them right.
pub fn slide(
    time: Res<Time>,
    window: Single<&Window>,
    mut now: Local<Vec2>,
    mut layers: Query<(&Slides, &mut Transform)>,
    new: Query<(), Added<Slides>>,
) {
    let pointer = window.cursor_position();
    let to = pointer.map_or(Vec2::ZERO, |spot| {
        1.0 - 2.0 * spot / window.size().max(Vec2::ONE)
    });
    let next = *now + (to - *now) * ease(&time, 3.0);
    if next.distance(*now) < 0.0002 && new.is_empty() {
        return;
    }
    *now = next;
    for (slides, mut place) in &mut layers {
        let by = slides.by * next;
        place.translation = slides.from + Vec3::new(by.x, 0.0, by.y);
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
        let awake = turn.of(side.0).max(0.0);
        // Whoever lost goes dark and grey.
        let left = 1.0 - (-turn.of(side.0)).max(0.0);
        if let Some(mut layer) = layers.get_mut(&layer.0) {
            layer.tone = Vec4::new(
                (0.84 + 0.16 * awake) * (1.0 - 0.50 * turn.dark) * (0.45 + 0.55 * left),
                (0.92 + 0.08 * awake) * (0.2 + 0.8 * left),
                side.1 * (0.45 + 0.25 * awake),
                0.0,
            );
        }
    }
}

/// Lights a ring for every agenda point.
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
    let Theme { runner, corp, .. } = *theme;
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
        let on = table.scene.run.as_ref().and_then(|run| {
            let lane = table.layout().lane_of(&table.scene.board, &run.server)?;
            Some(lane.x)
        });
        let (colour, power) = match beat.kind {
            BeatKind::Turn => (mine, 1.5),
            BeatKind::NetDamage | BeatKind::MeatDamage | BeatKind::CoreDamage => {
                (LinearRgba::rgb(1.0, 0.03, 0.05), 1.6)
            }
            BeatKind::RunBegan | BeatKind::RunSucceeded | BeatKind::RunEnded => {
                (runner.accent, 1.2)
            }
            BeatKind::Stolen | BeatKind::Scored => (LinearRgba::rgb(1.0, 0.6, 0.1), 2.0),
            _ => continue,
        };
        *wave = Some((colour.to_vec3() * power, 0.0, on.unwrap_or(0.0)));
    }
    let (colour, after, from) = wave.unwrap_or((Vec3::ZERO, 9.0, 0.0));
    let numbers = Numbers {
        runner: runner.accent.to_vec4(),
        corp: corp.accent.to_vec4(),
        power: Vec4::new(turn.runner.max(0.0), turn.corp.max(0.0), turn.dark, 0.0),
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
