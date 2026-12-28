//! The wave of light that runs out over the table from where a card came down.

use bevy::pbr::MaterialPlugin;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

use crate::cards::Landed;
use crate::layout::{CARD, STRIP};
use crate::mesh::Shape;
use crate::theme::Theme;

/// How many seconds a wave takes.
const LASTS: f32 = 0.6;
/// How far it can get to each side of a card, by how wide that is.
const REACH: f32 = 1.3;
/// The same for the Corp's own ice, which is too low for so much light.
const STRIP_REACH: f32 = 0.8;

pub fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Wave>::default())
        .add_systems(Startup, get_ready)
        .add_systems(Update, spread.after(crate::cards::glide));
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
struct Numbers {
    colour: Vec4,
    /// How much of its time is over, how hard the card came down, how far it can
    /// get, and a number of its own.
    shape: Vec4,
    /// How wide and how tall the card is.
    size: Vec4,
}

#[derive(Asset, AsBindGroup, Clone, TypePath)]
struct Wave {
    #[uniform(0)]
    numbers: Numbers,
}

impl Material for Wave {
    fn fragment_shader() -> ShaderRef {
        "shaders/landing.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// What a wave is drawn on, by what it comes out from under: with as much room on
/// every side as it can reach.
#[derive(Resource)]
struct Sheets {
    card: Handle<Mesh>,
    strip: Handle<Mesh>,
}

/// A wave that began this many seconds ago.
#[derive(Component)]
struct Spreading(f32);

/// Draws one that can't be seen, so that the first real one is not late.
fn get_ready(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut waves: ResMut<Assets<Wave>>,
) {
    let mut sheet = |size: Vec2, reach: f32| {
        meshes.add(
            Shape::default()
                .sheet(size + 2.0 * reach, 0.0001, 0.0)
                .build(),
        )
    };
    let sheets = Sheets {
        card: sheet(Vec2::new(1.0, CARD), REACH),
        strip: sheet(STRIP, STRIP_REACH),
    };
    commands.spawn((
        Mesh3d(sheets.card.clone()),
        MeshMaterial3d(waves.add(Wave {
            numbers: Numbers::default(),
        })),
        Transform::from_scale(Vec3::splat(0.001)),
    ));
    commands.insert_resource(sheets);
}

/// Begins a wave under every card that comes down, and has the others run on.
fn spread(
    mut commands: Commands,
    time: Res<Time>,
    theme: Res<Theme>,
    sheets: Res<Sheets>,
    mut landed: MessageReader<Landed>,
    mut waves: ResMut<Assets<Wave>>,
    mut spreading: Query<(Entity, &mut Spreading, &MeshMaterial3d<Wave>)>,
) {
    for (entity, mut wave, material) in &mut spreading {
        wave.0 += time.delta_secs().min(0.05);
        if wave.0 >= LASTS {
            commands.entity(entity).despawn();
        } else if let Some(mut material) = waves.get_mut(&material.0) {
            material.numbers.shape.x = wave.0 / LASTS;
        }
    }
    for landed in landed.read() {
        let (sheet, size, reach) = if landed.is_strip {
            (&sheets.strip, STRIP, STRIP_REACH)
        } else {
            (&sheets.card, Vec2::new(1.0, CARD), REACH)
        };
        let numbers = Numbers {
            size: size.extend(0.0).extend(0.0),
            colour: theme.accent_of(landed.side).to_vec4(),
            shape: Vec4::new(
                0.0,
                landed.force,
                reach,
                landed.at.translation.x + landed.at.translation.z,
            ),
        };
        let mut at = landed.at;
        // Under every card, but over all that is behind the table.
        at.translation.y = -0.01;
        commands.spawn((
            Spreading(0.0),
            Mesh3d(sheet.clone()),
            MeshMaterial3d(waves.add(Wave { numbers })),
            at,
        ));
    }
}
