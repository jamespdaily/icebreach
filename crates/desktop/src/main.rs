//! Icebreach on the desktop: the table in 3D, played with the mouse.

// A game should not open a console window beside itself.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![expect(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "a system's arguments are everything it reads and changes"
)]

mod banner;
mod cards;
mod check;
mod circuit;
mod counters;
mod depths;
mod drag;
mod game;
mod hud;
mod layout;
mod mesh;
mod run;
mod table;
mod theme;
mod tracing;
mod turn;
mod words;

use bevy::camera::visibility::VisibilitySystems;
use bevy::camera::{CameraMainTextureUsages, Hdr};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::picking::mesh_picking::{MeshPickingCamera, MeshPickingSettings};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::window::{MonitorSelection, WindowMode};

use check::Check;
use game::{Happened, Pick, Playback, Preview, Table};
use icebreach_play::Session;

fn main() -> AppExit {
    let check = Check::from_args(std::env::args().skip(1));
    let seed = check.seed.unwrap_or_else(game::seed_from_clock);
    let matchup = check.matchup;
    let mut table = if check.punishing {
        Table::playing(matchup, Session::punishing(matchup, seed))
    } else {
        Table::new(matchup, seed)
    };
    table.skip(check.played);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Icebreach".to_owned(),
                    resolution: check.size.into(),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: asset_folder(),
                ..default()
            }),
    )
    .add_plugins((
        MeshPickingPlugin,
        MaterialPlugin::<circuit::Circuit>::default(),
        MaterialPlugin::<turn::Etched>::default(),
        MaterialPlugin::<turn::City>::default(),
        tracing::plugin,
    ))
    .insert_resource(MeshPickingSettings {
        require_markers: true,
        ..default()
    })
    .insert_resource(ClearColor(Color::linear_rgb(0.002, 0.002, 0.006)))
    .insert_resource(theme::Theme::new(&table))
    .insert_resource(table)
    .insert_resource(check.clock())
    .insert_resource(check)
    .init_resource::<Playback>()
    .init_resource::<Preview>()
    .init_resource::<turn::Turn>()
    .init_resource::<drag::Dragging>()
    .init_resource::<drag::Raised>()
    .init_resource::<cards::CardArt>()
    .init_resource::<run::RunArt>()
    .init_resource::<hud::Letters>()
    .add_message::<Happened>()
    .add_message::<Pick>()
    .add_message::<drag::Dropped>()
    .add_systems(Startup, (look, hud::set_up))
    .add_systems(
        Update,
        (
            (cards::shrink_copies, keys, check::drive, hud::fit),
            (
                game::land,
                game::pick,
                game::play,
                drag::forget,
                drag::raise,
            )
                .chain(),
            (theme::choose, cards::fetch, cards::find_glows),
            (
                table::build,
                circuit::lay,
                counters::build,
                run::set_up,
                table::reflect,
            )
                .chain()
                .run_if(resource_changed::<theme::Theme>),
            (
                (turn::pass, turn::wake).chain(),
                table::draw_lanes,
                table::light_lanes,
                table::draw_piles,
                table::dim,
                drag::light_area,
                circuit::react,
            ),
            (
                counters::show_clicks,
                counters::show_memory,
                counters::light,
                counters::deal_tags,
                counters::slide_tags,
                counters::throw_coins,
                counters::fly_coins,
            )
                .chain(),
            (cards::deal, cards::glide, cards::outline).chain(),
            (
                run::power,
                depths::light_walls,
                depths::hang,
                depths::fall,
                run::strike,
                run::project,
                run::unfold,
                run::fly,
                run::colour_bars,
            )
                .chain(),
            (
                hud::draw,
                hud::forecast,
                hud::explain,
                hud::look_closer,
                hud::say_landing,
                hud::hurt,
                banner::announce,
                banner::unfold,
                hud::pop,
            )
                .chain(),
        )
            .chain(),
    )
    .add_systems(
        PostUpdate,
        (hud::pin, hud::follow_bars)
            .after(TransformSystems::Propagate)
            .before(bevy::ui::UiSystems::Prepare)
            // Or words that were just written stay hidden for a frame.
            .before(VisibilitySystems::VisibilityPropagate),
    );
    app.run()
}

/// The assets lie beside the game once it is packed up, and in the project
/// while it is being worked on.
fn asset_folder() -> String {
    let beside = std::env::current_exe().ok().and_then(|game| {
        let folder = game.parent()?.join("assets");
        folder
            .is_dir()
            .then(|| folder.to_string_lossy().into_owned())
    });
    beside.unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/assets").to_owned())
}

/// The camera stays still, straight above and tipped very slightly.
fn look(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        // Ray tracing writes to the picture directly.
        CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        Hdr,
        Projection::from(PerspectiveProjection {
            fov: 0.571,
            ..default()
        }),
        Transform::from_translation(table::at(0.0, -4.2, 13.2))
            .looking_at(table::at(0.0, 0.33, 0.0), Vec3::Y),
        Tonemapping::KhronosPbrNeutral,
        // Only what is brighter than white glows, or everything would be hazy.
        Bloom {
            intensity: 0.1,
            prefilter: BloomPrefilter {
                threshold: 1.0,
                threshold_softness: 0.2,
            },
            composite_mode: BloomCompositeMode::Additive,
            ..Bloom::NATURAL
        },
        Msaa::Sample4,
        MeshPickingCamera,
    ));
}

fn keys(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut playback: ResMut<Playback>,
    mut table: ResMut<Table>,
    mut asked: Local<Option<f32>>,
    mut window: Single<&mut Window>,
    mut picks: MessageWriter<Pick>,
) {
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
    if keys.just_pressed(KeyCode::F2) && !playback.busy() {
        let now = time.elapsed_secs();
        // Asks once first, because the game being played is lost.
        if asked.take().is_some_and(|then| now - then < 5.0) {
            picks.write(Pick::OtherDecks);
        } else {
            *asked = Some(now);
            let next = table.matchup.next().title();
            table.caption = format!("Press F2 again to leave this game and play {next}");
        }
    }
    if keys.just_pressed(KeyCode::Space) {
        playback.hurry();
    }
    if keys.just_pressed(KeyCode::KeyU) {
        picks.write(Pick::Undo);
    }
    if keys.just_pressed(KeyCode::Escape) {
        picks.write(Pick::CloseMenu);
    }
}
