//! The wave of light that runs out over the table from where a card came down.

use bevy::pbr::MaterialPlugin;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use icebreach_engine::Side;

use crate::cards::Landed;
use crate::layout::CARD;
use crate::mesh::Shape;
use crate::theme::Theme;

/// How many seconds a wave takes.
const LASTS: f32 = 0.6;
/// How far it can get to each side of a card, by how wide that is.
const REACH: f32 = 1.3;

pub fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Wave>::default())
        .add_systems(Startup, get_ready)
        .add_systems(Update, spread.after(crate::cards::glide));
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
struct Numbers {
    colour: Vec4,
    /// How much of its time is over, how hard the card came down, how wide the
    /// sheet is by the width of the card, and a number of its own.
    shape: Vec4,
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

/// How big the sheet is that a wave is drawn on, for a card that is 1 wide.
#[derive(Resource)]
struct Sheet(Handle<Mesh>);

/// A wave that began this many seconds ago.
#[derive(Component)]
struct Spreading(f32);

/// Draws one that can't be seen, so that the first real one is not late.
fn get_ready(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut waves: ResMut<Assets<Wave>>,
) {
    let size = Vec2::new(1.0 + 2.0 * REACH, CARD + 2.0 * REACH);
    let sheet = meshes.add(Shape::default().sheet(size, 0.0001, 0.0).build());
    commands.spawn((
        Mesh3d(sheet.clone()),
        MeshMaterial3d(waves.add(Wave {
            numbers: Numbers::default(),
        })),
        Transform::from_scale(Vec3::splat(0.001)),
    ));
    commands.insert_resource(Sheet(sheet));
}

/// Begins a wave under every card that comes down, and has the others run on.
fn spread(
    mut commands: Commands,
    time: Res<Time>,
    theme: Res<Theme>,
    sheet: Res<Sheet>,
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
        let accent = match landed.side {
            Side::Corp => theme.corp.accent,
            Side::Runner => theme.runner.accent,
        };
        let numbers = Numbers {
            colour: accent.to_vec4(),
            shape: Vec4::new(
                0.0,
                landed.force,
                1.0 + 2.0 * REACH,
                landed.at.translation.x + landed.at.translation.z,
            ),
        };
        let mut at = landed.at;
        // Under every card, but over all that is behind the table.
        at.translation.y = -0.01;
        commands.spawn((
            Spreading(0.0),
            Mesh3d(sheet.0.clone()),
            MeshMaterial3d(waves.add(Wave { numbers })),
            at,
        ));
    }
}
