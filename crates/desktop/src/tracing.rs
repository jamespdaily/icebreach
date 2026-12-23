//! Ray-traced light, for graphics cards that can do it. R turns it on and off.

use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::Exposure;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::pbr::DefaultOpaqueRendererMethod;
use bevy::prelude::*;
use bevy::render::render_resource::WgpuFeatures;
use bevy::render::renderer::RenderDevice;
use bevy::solari::prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins};

use crate::check::Check;
use crate::table::{StandIn, Unreflected};

/// Traced light is measured in the camera's units. This makes 1 the brightest
/// white, as it is for glowing things without ray tracing.
const PLAIN: Exposure = Exposure { ev100: -0.263 };

/// Whether light is being traced.
#[derive(Resource, Default, PartialEq)]
pub struct Tracing(pub bool);

pub fn plugin(app: &mut App) {
    app.add_plugins((SolariPlugins, FrameTimeDiagnosticsPlugin::default()))
        // Ray tracing works from what is seen, so it needs every surface laid
        // out first. Ordinary drawing is better without.
        .insert_resource(DefaultOpaqueRendererMethod::forward())
        .init_resource::<Tracing>()
        .add_systems(Update, ((switch, apply, join).chain(), speed));
}

fn switch(
    keys: Res<ButtonInput<KeyCode>>,
    device: Res<RenderDevice>,
    check: Res<Check>,
    mut tracing: ResMut<Tracing>,
    mut started: Local<bool>,
) {
    let asked = keys.just_pressed(KeyCode::KeyR) || (check.trace && !*started);
    *started = true;
    if !asked {
        return;
    }
    let needed: WgpuFeatures = SolariPlugins::required_wgpu_features();
    if device.features().contains(needed) {
        tracing.0 = !tracing.0;
    } else {
        warn!("This graphics card or its driver can't trace rays");
    }
}

/// Every mesh that light can bounce off.
type Solid = (
    With<Mesh3d>,
    With<MeshMaterial3d<StandardMaterial>>,
    Without<Unreflected>,
);

fn apply(
    mut commands: Commands,
    tracing: Res<Tracing>,
    camera: Single<Entity, With<Camera3d>>,
    solids: Query<(Entity, &Mesh3d), Solid>,
    mut lamps: Query<&mut Visibility, With<StandIn>>,
    mut method: ResMut<DefaultOpaqueRendererMethod>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // It starts off, which needs nothing done.
    if !tracing.is_changed() || tracing.is_added() && !tracing.0 {
        return;
    }
    *method = if tracing.0 {
        DefaultOpaqueRendererMethod::deferred()
    } else {
        DefaultOpaqueRendererMethod::forward()
    };
    // Materials only notice when they are touched themselves.
    for _ in materials.iter_mut() {}
    let mut camera = commands.entity(*camera);
    if tracing.0 {
        camera.insert((
            SolariLighting::default(),
            Msaa::Off,
            TemporalAntiAliasing::default(),
            PLAIN,
        ));
    } else {
        camera
            .remove::<(SolariLighting, TemporalAntiAliasing)>()
            .insert((Msaa::Sample4, Exposure::default()));
    }
    for (entity, mesh) in &solids {
        if tracing.0 {
            commands
                .entity(entity)
                .insert(RaytracingMesh3d(mesh.0.clone()));
        } else {
            commands.entity(entity).remove::<RaytracingMesh3d>();
        }
    }
    for mut lamp in &mut lamps {
        *lamp = if tracing.0 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}

/// Meshes that turn up while light is being traced join in, and new
/// stand-ins stay out.
fn join(
    mut commands: Commands,
    tracing: Res<Tracing>,
    new: Query<(Entity, &Mesh3d), (Added<Mesh3d>, Solid)>,
    mut lamps: Query<&mut Visibility, Added<StandIn>>,
) {
    if tracing.0 {
        for (entity, mesh) in &new {
            commands
                .entity(entity)
                .insert(RaytracingMesh3d(mesh.0.clone()));
        }
        for mut lamp in &mut lamps {
            *lamp = Visibility::Hidden;
        }
    }
}

/// Says in the window's title how smoothly the game is running.
fn speed(
    time: Res<Time<Real>>,
    tracing: Res<Tracing>,
    frames: Res<DiagnosticsStore>,
    mut window: Single<&mut Window>,
    mut next: Local<f32>,
) {
    if time.elapsed_secs() < *next {
        return;
    }
    *next = time.elapsed_secs() + 0.5;
    let rate = frames.get(&FrameTimeDiagnosticsPlugin::FPS);
    let rate = rate.and_then(|rate| rate.smoothed()).unwrap_or(0.0);
    let on = if tracing.0 { "on" } else { "off" };
    window.title = format!("Icebreach, {rate:.0} frames a second, ray tracing {on} (R)");
}
