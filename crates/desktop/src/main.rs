//! Icebreach on the desktop: one living scene with the cards on it, played with
//! the mouse.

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
mod choices;
mod console;
mod counters;
mod credits;
mod damage;
mod decklist;
mod decks;
mod drag;
mod game;
mod grid;
mod helper;
mod hud;
mod landing;
mod layout;
mod lesson;
mod library;
mod likes;
mod log;
mod menu;
mod mesh;
mod moment;
mod netrunnerdb;
mod older;
mod piles;
mod places;
mod report;
mod result;
mod run;
mod saves;
mod scene;
mod settings;
mod shafts;
mod showing;
mod sound;
mod table;
mod theme;
mod trial;
mod turn;
mod why_not;
mod words;

use bevy::camera::Hdr;
use bevy::camera::visibility::VisibilitySystems;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::picking::mesh_picking::{MeshPickingCamera, MeshPickingSettings};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::camera::MipBias;

use check::Check;
use game::{Go, Happened, Pick, Playback, Preview, Screen, Table};
use icebreach_play::Session;

fn main() -> AppExit {
    let check = Check::from_args(std::env::args().skip(1));
    let trouble = report::begin(check.folder());
    let seed = check.seed.unwrap_or_else(game::seed_from_clock);
    let mut chosen = if check.scripted() {
        settings::Remembered::default()
    } else {
        settings::Remembered::last()
    };
    if let Some(backgrounds) = check.backgrounds {
        chosen.settings.backgrounds = backgrounds;
    }
    let library = library::Library::new(check.folder());
    chosen.picked = check.asked(chosen.picked).settled(&library);
    let picked = chosen.picked;
    let mut bench = decks::Bench::default();
    bench.look_through(Screen::Home, picked);
    let players = picked.players(&library);
    let kept = check.game.as_ref().and_then(|file| {
        let kept = saves::open_game(file);
        kept.inspect_err(|error| eprintln!("{} makes no sense: {error}", file.display()))
            .ok()
    });
    let mut table = match check.begins() {
        _ if let Some(mut kept) = kept => {
            kept.sum_up();
            kept
        }
        _ if let Some(lesson) = check.lesson => Table::teaching(lesson),
        Screen::Game if check.punishing => {
            let session = Session::punishing(check.matchup, seed);
            Table::playing(check.matchup.players(), picked.level, session)
        }
        Screen::Game => Table::new(picked.you, players, picked.level, seed),
        Screen::Result => Table::played_out(players, picked.level, seed),
        Screen::Learn => Table::learning(chosen.learned.next()),
        lobby => Table::empty(lobby, picked.you, players, picked.surprise),
    };
    table.skip(check.played);
    let shelf = saves::Shelf::new(check.folder());
    let mut left = menu::Left::default();
    if table.on == Screen::Home {
        left = menu::Left::since(shelf.take_up());
        table = left.home(picked, &library);
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Icebreach".to_owned(),
                    resolution: check.size.into(),
                    mode: chosen.settings.view.mode(),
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
        scene::plugin,
        shafts::plugin,
        choices::plugin,
        menu::plugin,
        moment::plugin,
        showing::plugin,
        damage::plugin,
        landing::plugin,
        result::plugin,
        sound::plugin,
        chosen,
    ))
    .insert_resource(MeshPickingSettings {
        require_markers: true,
        ..default()
    })
    .insert_resource(ClearColor(Color::linear_rgb(0.002, 0.002, 0.006)))
    .insert_resource(GlobalAmbientLight::NONE)
    .insert_resource(theme::Theme::new(&table, chosen.settings.backgrounds))
    .insert_resource(trouble)
    .insert_resource(library)
    .insert_resource(bench)
    .insert_resource(netrunnerdb::Site::new(check.folder()))
    .insert_resource(trial::Trials::new(check.folder()))
    .init_resource::<grid::Grid>()
    .init_resource::<grid::Carried>()
    .init_resource::<settings::Open>()
    .init_resource::<log::Opened>()
    .init_resource::<piles::Looking>()
    .init_resource::<log::Pointed>()
    .insert_resource(left)
    .insert_resource(shelf)
    .insert_resource(table)
    .insert_resource(check.clock())
    .insert_resource(check)
    .init_resource::<Playback>()
    .init_resource::<Preview>()
    .init_resource::<turn::Turn>()
    .init_resource::<drag::Dragging>()
    .init_resource::<drag::Raised>()
    .init_resource::<why_not::Refused>()
    .init_resource::<table::Soft>()
    .init_resource::<cards::CardArt>()
    .init_resource::<cards::Shrinking>()
    .init_resource::<run::RunArt>()
    .init_resource::<hud::Letters>()
    .add_message::<Happened>()
    .add_message::<game::Finished>()
    .add_message::<Pick>()
    .add_message::<cards::Landed>()
    .add_message::<drag::Dropped>()
    .add_systems(Startup, (look, report::note_graphics))
    .add_systems(
        Update,
        (
            (
                cards::shrink_copies,
                keys,
                decks::type_in,
                (check::film, check::drive).chain(),
                hud::fit,
            ),
            (
                game::land,
                game::pick,
                (menu::go, trial::act, decks::act, trial::go_on, report::act).chain(),
                game::play,
                lesson::note,
                drag::forget,
                why_not::forget,
                drag::raise,
            )
                .chain(),
            (
                settings::keep,
                settings::heed,
                settings::draw,
                settings::pace,
                settings::fill_screen,
                report::note_doing,
                saves::keep,
                saves::keep_game,
            ),
            (theme::choose, cards::fetch, cards::find_glows),
            (table::clear, scene::build, counters::build, run::set_up)
                .chain()
                .run_if(resource_changed::<theme::Theme>),
            (
                fit_view,
                (turn::pass, scene::wake).chain(),
                scene::slide,
                scene::light_rings,
                scene::stir,
                table::draw_piles,
                counters::hide_heap,
                drag::light_area,
                drag::draw_slots,
            ),
            lesson::make_room,
            cards::frame
                .run_if(resource_changed::<theme::Theme>.or_else(resource_changed::<game::Table>)),
            (counters::light, counters::throw_coins, counters::fly_coins).chain(),
            (
                cards::deal,
                cards::glide,
                cards::knock,
                cards::cast,
                cards::dim,
                cards::outline,
            )
                .chain(),
            (
                run::power,
                (shafts::raise, shafts::light).chain(),
                shafts::glow_around,
                run::strike,
                run::project,
                run::unfold,
                run::fly,
            )
                .chain(),
            (
                hud::draw,
                (
                    menu::draw,
                    menu::point_out,
                    decks::fill,
                    decks::browse,
                    decks::draw,
                    trial::draw,
                    (grid::scroll, grid::lay_out, grid::carry, grid::read).chain(),
                    decklist::draw,
                    decklist::show_front,
                    lesson::draw,
                    credits::draw,
                    result::draw,
                    result::go_on,
                )
                    .chain(),
                (log::draw, log::scroll, log::tell).chain(),
                (piles::draw, piles::say).chain(),
                choices::aim,
                (choices::light_up, decks::light_links),
                choices::light_subroutines,
                hud::forecast,
                hud::explain,
                hud::look_closer,
                hud::say_landing,
                hud::cover,
                why_not::tell,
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
        (hud::pin, choices::follow_ice)
            .after(TransformSystems::Propagate)
            .before(bevy::ui::UiSystems::Prepare)
            // Or words that were just written stay hidden for a frame.
            .before(VisibilitySystems::VisibilityPropagate),
    );
    let exit = app.run();
    // It also ends like this once the graphics card gives up.
    if exit.is_success() {
        report::end();
    }
    exit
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

/// The camera hangs straight above the middle.
fn look(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Hdr,
        Projection::from(PerspectiveProjection::default()),
        table::overhead(),
        // Colours come out as they were painted.
        Tonemapping::None,
        // Only what is brighter than white glows, or everything would be hazy.
        Bloom {
            intensity: 0.12,
            prefilter: BloomPrefilter {
                threshold: 1.0,
                threshold_softness: 0.2,
            },
            composite_mode: BloomCompositeMode::Additive,
            ..Bloom::NATURAL
        },
        Msaa::Sample4,
        // Picks the larger of two copies of a picture, so that print stays crisp.
        MipBias(-0.5),
        MeshPickingCamera,
    ));
}

/// Keeps everything on the screen, whatever shape the window is.
fn fit_view(window: Single<&Window>, mut camera: Single<&mut Projection>) {
    let shape = window.width() / window.height().max(1.0);
    let tall = table::VIEW.y.max(table::VIEW.x / shape);
    let wanted = 2.0 * (tall / 2.0 / table::CAMERA).atan();
    let now = match **camera {
        Projection::Perspective(ref now) => now.fov,
        _ => return,
    };
    if (now - wanted).abs() > 1e-4
        && let Projection::Perspective(view) = &mut **camera
    {
        view.fov = wanted;
    }
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut playback: ResMut<Playback>,
    table: Res<Table>,
    mut view: ResMut<settings::View>,
    mut picks: MessageWriter<Pick>,
    mut settings: ResMut<settings::Open>,
    mut log: ResMut<log::Opened>,
    mut looking: ResMut<piles::Looking>,
    dragging: Res<drag::Dragging>,
    mut bench: ResMut<decks::Bench>,
) {
    // Letters are for typing where decks are looked for and changed.
    let decks = table.on.is_among_decks();
    if keys.just_pressed(KeyCode::F11) {
        *view = view.other();
    }
    if keys.just_pressed(KeyCode::Space) {
        playback.hurry();
    }
    if keys.just_pressed(KeyCode::KeyU) && !decks {
        picks.write(Pick::Undo);
    }
    if keys.just_pressed(KeyCode::KeyL) && table.on == Screen::Game {
        log.0 = !log.0;
    }
    if keys.just_pressed(KeyCode::Escape) {
        // It closes what is open, or opens the settings if nothing is.
        if looking.0.is_some() && !settings.0 {
            looking.0 = None;
            return;
        }
        if log.0 && table.on == Screen::Game && !settings.0 {
            log.0 = false;
            return;
        }
        let nothing = table.menu.is_none() && dragging.0.is_none();
        let before_a_game = matches!(table.on, Screen::Matchup | Screen::Learn | Screen::Credits);
        if decks && !settings.0 {
            if table.on == Screen::Trial || !bench.stop() {
                picks.write(Pick::Deck(decks::Act::Back));
            }
        } else if settings.0 || nothing && !before_a_game {
            settings.0 = !settings.0;
        } else if before_a_game {
            picks.write(Pick::Go(Go::Home));
        } else {
            picks.write(Pick::CloseMenu);
        }
    }
}
