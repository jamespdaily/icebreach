//! Each server is a shaft of light standing in the net. A run climbs it, and
//! ice glows across it.

use bevy::pbr::MaterialPlugin;
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

use icebreach_engine::DecisionKind;
use icebreach_play::Beside;

use crate::cards::{CardArt, Hovered, left_alone, pointed_at};
use crate::drag::Dragging;
use crate::game::{Pick, Playback, Table};
use crate::layout::{ICE, Layout};
use crate::mesh::Shape;
use crate::run::Head;
use crate::scene::SHAFTS;
use crate::table::{ACID, HALF_TURN, Soft, TEAL, at, behind, ease, fade, shine};
use crate::theme::Theme;
use crate::turn::Turn;
use crate::why_not::Refused;

/// Where shafts begin and end.
fn reach(layout: &Layout) -> (f32, f32) {
    let foot = layout.net - layout.inwards * 0.10;
    (foot, layout.root_y + layout.inwards * 0.76)
}

pub fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Shaft>::default());
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
pub struct Numbers {
    /// The Corp's colour, and how bright it is.
    rest: Vec4,
    /// The Runner's, and how far up the run has got, from 0 to 1.
    run: Vec4,
    /// The colour of its edges, if it can be picked, and how bright they are.
    edge: Vec4,
    /// How narrow it is at the net, and a number of its own.
    shape: Vec4,
}

/// The light a server stands in.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Shaft {
    #[uniform(0)]
    numbers: Numbers,
}

impl Material for Shaft {
    fn fragment_shader() -> ShaderRef {
        "shaders/shaft.wesl".into()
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

/// Something that belongs to one server.
#[derive(Component)]
pub struct InLane;

/// A server the player can point at.
#[derive(Component)]
pub struct ServerPad(pub String);

/// The pool of light where a server stands in the net.
#[derive(Component)]
pub struct Pool(String);

/// Raises a shaft for each server whenever there are more or fewer.
pub fn raise(
    mut commands: Commands,
    table: Res<Table>,
    theme: Res<Theme>,
    soft: Res<Soft>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shafts: ResMut<Assets<Shaft>>,
    old: Query<Entity, With<InLane>>,
    mut raised: Local<usize>,
) {
    let servers = &table.scene.board.servers;
    let layout = Layout::of(theme.you);
    let (foot, top) = reach(layout);
    if servers.len() == *raised && !theme.is_changed() {
        return;
    }
    *raised = servers.len();
    for entity in &old {
        commands.entity(entity).despawn();
    }
    for (number, (server, lane)) in servers.iter().zip(layout.lanes(servers.len())).enumerate() {
        let size = Vec2::new(lane.width - 0.06, (top - foot).abs());
        let shaft = shafts.add(Shaft {
            numbers: Numbers {
                shape: Vec4::new(0.76, number as f32, 0.0, 0.0),
                ..default()
            },
        });
        commands
            .spawn((
                InLane,
                ServerPad(server.name.clone()),
                Hovered(false),
                Pickable::default(),
                Mesh3d(meshes.add(Shape::default().sheet(size, 0.0001, 0.0).build())),
                MeshMaterial3d(shaft),
                // Its foot is always in the net.
                behind(lane.x, (top + foot) / 2.0, SHAFTS).with_rotation(Quat::from_rotation_y(
                    if layout.inwards < 0.0 { HALF_TURN } else { 0.0 },
                )),
            ))
            .observe(pointed_at)
            .observe(left_alone)
            .observe(run_on);
        let size = Vec2::new(lane.width * 1.25, 0.62);
        let pool = StandardMaterial {
            emissive_texture: Some(soft.spot.clone()),
            ..shine(theme.corp.accent, 0.0)
        };
        commands.spawn((
            InLane,
            Pool(server.name.clone()),
            Mesh3d(meshes.add(Shape::default().sheet(size, 0.0001, 0.0).build())),
            MeshMaterial3d(materials.add(pool)),
            behind(lane.x, layout.net, SHAFTS - 0.02),
        ));
    }
}

/// Lights the servers the player can run on, the one being pointed at and the
/// one a run is climbing.
pub fn light(
    time: Res<Time>,
    table: Res<Table>,
    playback: Res<Playback>,
    dragging: Res<Dragging>,
    theme: Res<Theme>,
    turn: Res<Turn>,
    head: Single<&Transform, With<Head>>,
    pads: Query<(&ServerPad, &Hovered, &MeshMaterial3d<Shaft>)>,
    pools: Query<(&Pool, &MeshMaterial3d<StandardMaterial>)>,
    mut shafts: ResMut<Assets<Shaft>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let choosing = !playback.busy() && dragging.0.is_none();
    let open = |name: &str| choosing && table.about_server(name).is_some();
    // A card that makes a run has just been played, so nothing else can be done.
    let asked = matches!(
        table.asking(),
        Some(DecisionKind::Server | DecisionKind::NameServer)
    );
    // The server a hint is about. Then no other draws the eye.
    let told = if choosing { table.told() } else { None };
    let meant = match &told {
        Some(Beside::Server(name)) => Some(name),
        _ => None,
    };
    let pulse = 0.8 + 0.2 * (time.elapsed_secs() * 2.5).sin();
    let part = ease(&time, 12.0);
    let run = table.scene.run.as_ref();
    let (foot, top) = reach(table.layout());
    let climbed = ((-head.translation.z - foot) / (top - foot)).clamp(0.02, 1.0);
    for (pad, hovered, handle) in &pads {
        let running = run.is_some_and(|run| run.server == pad.0);
        let (colour, power) = match () {
            () if running => (theme.runner.accent, 0.9),
            () if meant == Some(&pad.0) && !hovered.0 => (TEAL, 2.8 * pulse),
            () if hovered.0 && open(&pad.0) => (ACID, 1.0),
            () if asked && open(&pad.0) => (TEAL, 1.1 * pulse),
            () if open(&pad.0) && told.is_none() => (theme.corp.accent, 0.25),
            () => (theme.corp.accent, 0.0),
        };
        let Some(now) = shafts.get(&handle.0).map(|shaft| shaft.numbers) else {
            continue;
        };
        let rest = (0.55 + 0.45 * turn.corp.max(0.0)) * (1.0 - 0.6 * turn.dark);
        let rest = if meant.is_some_and(|name| *name != pad.0) {
            0.4 * rest
        } else {
            rest
        };
        let edge = colour.to_vec3().extend(power);
        let next = Numbers {
            rest: theme.corp.accent.to_vec3().extend(rest),
            run: theme
                .runner
                .accent
                .to_vec3()
                .extend(if running { climbed } else { 0.0 }),
            edge: now.edge + (edge - now.edge) * part,
            shape: now.shape,
        };
        let moved = (next.edge - now.edge).abs().element_sum() > 0.0005;
        if (moved || next.rest != now.rest || next.run != now.run)
            && let Some(mut shaft) = shafts.get_mut(&handle.0)
        {
            shaft.numbers = next;
        }
        for (pool, material) in &pools {
            if pool.0 == pad.0 {
                let to = match () {
                    () if running => theme.runner.hot * 1.5,
                    () if hovered.0 && open(&pad.0) => ACID * 0.55,
                    () => theme.corp.accent * (0.35 * rest),
                };
                fade(&mut materials, material, to, part);
            }
        }
    }
}

fn run_on(
    click: On<PointerClick>,
    pads: Query<&ServerPad>,
    table: Res<Table>,
    playback: Res<Playback>,
    mut picks: MessageWriter<Pick>,
    mut refused: ResMut<Refused>,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    let Ok(ServerPad(name)) = pads.get(click.entity) else {
        return;
    };
    if let Some(number) = table.about_server(name) {
        picks.write(Pick::Option(number));
    } else if !playback.busy() {
        refused.server(&table, name);
    }
}

/// The light around one piece of ice.
#[derive(Component)]
pub struct Aura {
    ice: String,
    rezzed: bool,
    /// How long it still flashes after being rezzed.
    flash: f32,
}

/// Keeps a light around every piece of ice, which shows how it is doing.
pub fn glow_around(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    art: Res<CardArt>,
    soft: Res<Soft>,
    mut auras: Query<(
        Entity,
        &mut Aura,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut mesh: Local<Option<Handle<Mesh>>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = mesh.get_or_insert_with(|| {
        let size = Vec2::new(1.62, ICE + 0.62);
        meshes.add(Shape::default().sheet(size, 0.0001, 0.0).build())
    });
    let part = ease(&time, 7.0);
    let servers = &table.scene.board.servers;
    let mut standing = HashSet::new();
    let layout = table.layout();
    for (server, lane) in servers.iter().zip(layout.lanes(servers.len())) {
        let count = server.ice.len();
        let run = table.scene.run.as_ref();
        let run = run.filter(|run| run.server == server.name);
        for (number, ice) in server.ice.iter().enumerate() {
            let (y, size) = (layout.ice_y(lane, number, count), layout.ice_size(lane));
            let place = Transform::from_translation(at(lane.x, y, -0.03)).with_scale(Vec3::new(
                size.x,
                1.0,
                size.y / ICE,
            ));
            let facing = run.is_some_and(|run| run.at_ice && run.ahead == number);
            // Nothing stops a run at ice with every subroutine broken.
            let open = run.is_some_and(|run| {
                let broken = run.broken.iter().filter(|&&broken| broken).count();
                run.ice
                    .as_ref()
                    .is_some_and(|ice| broken == ice.subroutines.len())
            });
            let colour = match &ice.ice {
                Some(known) if ice.faceup => art.glow_of(known.name),
                _ => LinearRgba::BLACK,
            };
            let power = match () {
                () if facing && open => 0.15,
                () if facing => 1.2 + 0.25 * (time.elapsed_secs() * 9.0).sin(),
                () => 0.22,
            };
            let old = auras.iter_mut().find(|(_, old, ..)| old.ice == ice.id);
            if let Some((entity, mut aura, mut now, material)) = old {
                standing.insert(entity);
                if ice.faceup && !aura.rezzed {
                    aura.flash = 1.0;
                }
                aura.rezzed = ice.faceup;
                aura.flash = (aura.flash - time.delta_secs() * 1.1).max(0.0);
                now.translation = now.translation.lerp(place.translation, part);
                now.scale = now.scale.lerp(place.scale, part);
                let to = colour * (power + 2.6 * aura.flash);
                fade(&mut materials, material, to, part);
            } else {
                let light = StandardMaterial {
                    emissive_texture: Some(soft.card.clone()),
                    ..shine(LinearRgba::BLACK, 0.0)
                };
                commands.spawn((
                    Aura {
                        ice: ice.id.clone(),
                        rezzed: ice.faceup,
                        flash: 0.0,
                    },
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(materials.add(light)),
                    place,
                ));
            }
        }
    }
    // Those spawned just now are not in the query yet.
    for (entity, ..) in &auras {
        if !standing.contains(&entity) {
            commands.entity(entity).despawn();
        }
    }
}
