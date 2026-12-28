//! Holds up an agenda that was just stolen or scored, with the points it brings.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::Side;
use icebreach_play::show::BeatKind;

use crate::cards::Card;
use crate::game::{Happened, Table};
use crate::hud::{INK, Letters, SOFT, Size};
use crate::layout::{CARD, agenda_key};
use crate::showing::{Showing, Shows, beside, haunted, spot};
use crate::theme::Theme;

/// How many seconds the agenda is held up.
const STAYS: f32 = 1.9;
/// How many seconds it takes to get to the score area.
const LEAVES: f32 = 0.42;
/// How many seconds all of it takes.
pub const LASTS: f32 = STAYS + LEAVES;
/// Where the card is held, from the middle of a screen of 1920 by 1080, and how
/// wide it is.
const HELD: Vec3 = Vec3::new(0.0, -40.0, 430.0);
/// How far from the middle the words beside the card begin.
const BESIDE: f32 = 276.0;

pub fn plugin(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<Burst>::default())
        .add_systems(Startup, get_ready)
        .add_systems(
            Update,
            (hold_up.in_set(Shows::Begin), play_out.in_set(Shows::Draw)),
        );
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
struct Numbers {
    first: Vec4,
    second: Vec4,
    third: Vec4,
    card: Vec4,
    time: Vec4,
    points: Vec3,
}

/// All that is drawn of a moment but its words.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
struct Burst {
    #[uniform(0)]
    numbers: Numbers,
    #[texture(1)]
    #[sampler(2)]
    front: Handle<Image>,
}

impl UiMaterial for Burst {
    fn fragment_shader() -> ShaderRef {
        "shaders/moment.wesl".into()
    }
}

/// Has the shader made ready by drawing a pixel of nothing with it. Otherwise the
/// first moment would begin with only its words.
fn get_ready(mut commands: Commands, mut bursts: ResMut<Assets<Burst>>) {
    let nothing = Burst {
        numbers: Numbers {
            card: HELD.extend(0.0),
            ..default()
        },
        front: Handle::default(),
    };
    commands.spawn((
        MaterialNode(bursts.add(nothing)),
        Node {
            position_type: PositionType::Absolute,
            width: px(1),
            height: px(1),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// An agenda being held up, and who got it.
#[derive(Component)]
struct Moment(Side);

fn show(key: String) -> Showing {
    Showing::new(STAYS, LEAVES, vec![key])
}

/// How far the card is on its way, from 0 to 1. It starts slowly.
fn gone(showing: &Showing) -> f32 {
    showing.gone().powf(2.2)
}

/// Where the card is and how wide, on its way to this place. It comes down onto
/// the table hard.
fn card(showing: &Showing, to: Vec3) -> Vec3 {
    let after = showing.after();
    let thrown = 1.0 + 0.5 * (1.0 - after / 0.13).max(0.0).powi(2);
    let settling = 1.0 + 0.02 * (-(after - 0.13).abs() * 3.0).exp();
    let held = HELD * Vec3::new(1.0, 1.0, thrown * settling);
    held.lerp(to, gone(showing))
}

/// How badly its picture is torn, from 0 to 1. A Runner breaks something to get
/// it, and a Corp does not.
fn torn(side: Side, showing: &Showing) -> f32 {
    if side == Side::Corp {
        return 0.0;
    }
    let after = showing.after();
    let hit = (-(after - 0.08).max(0.0) * 2.6).exp();
    // It comes back for a moment, once the card can be read.
    let again = 0.55 * (1.0 - (after - 1.35).abs() / 0.14).max(0.0);
    let going = if showing.is_leaving() { 0.7 } else { 0.0 };
    let torn = hit.max(again).max(going);
    if torn < 0.12 { 0.0 } else { torn }
}

/// How many points a side had before an agenda of this worth. What the agenda
/// did at once can have changed the points too, so what the table last showed
/// counts, unless that had the agenda in it already.
fn points_before(shown: u32, has: u32, worth: u32) -> u32 {
    shown.min(has.saturating_sub(worth))
}

/// Begins a moment.
fn hold_up(
    mut commands: Commands,
    // The points the table showed a frame ago, the Runner's first.
    mut shown: Local<(u32, u32)>,
    mut happened: MessageReader<Happened>,
    table: Res<Table>,
    theme: Res<Theme>,
    letters: Res<Letters>,
    assets: Res<AssetServer>,
    mut bursts: ResMut<Assets<Burst>>,
    old: Query<Entity, With<Showing>>,
) {
    let scene = &table.scene;
    for Happened(beat) in happened.read() {
        let (side, what) = match beat.kind {
            BeatKind::Stolen => (Side::Runner, "STOLEN"),
            BeatKind::Scored => (Side::Corp, "SCORED"),
            _ => continue,
        };
        let Some(agenda) = beat.cards.first() else {
            continue;
        };
        for entity in &old {
            commands.entity(entity).despawn();
        }
        let (shown, has, needs, agendas) = match side {
            Side::Runner => (shown.0, scene.points, scene.points_to_win, &scene.stolen),
            Side::Corp => {
                let board = &scene.board;
                (shown.1, board.points, board.points_to_win, &board.scored)
            }
        };
        let had = points_before(shown, has, beat.amount);
        let key = agenda_key(side, agendas.len().saturating_sub(1));
        let colours = theme.sparks_of(side);
        let [first, second, third] = colours.map(|colour| colour.to_linear().to_vec4());
        let burst = Burst {
            numbers: Numbers {
                first,
                second,
                third,
                points: Vec3::new(had as f32, has as f32, needs as f32),
                ..default()
            },
            front: assets.load(format!("fronts/{agenda}.jpg")),
        };
        let whose = match (side == table.you(), side) {
            (true, _) => "You have",
            (_, Side::Runner) => "The Runner has",
            (_, Side::Corp) => "The Corp has",
        };
        let count = format!("{whose} {has} of {needs} points");
        commands
            .spawn((
                Moment(side),
                show(key),
                MaterialNode(bursts.add(burst)),
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                GlobalZIndex(11),
                Pickable::IGNORE,
            ))
            .with_children(|all| {
                let ghosts = (side == Side::Runner).then_some([colours[0], colours[1]]);
                for (words, top) in [("AGENDA", -121.0), (what, -43.0)] {
                    let place = || beside(-1.0, BESIDE, top);
                    haunted(all, place, INK, ghosts, |line, colour| {
                        line.spawn(letters.text(words, Size::Headline, colour));
                    });
                }
                all.spawn(beside(1.0, BESIDE, -22.0))
                    .with_child(letters.text(&count, Size::Figure, SOFT));
            });
    }
    *shown = (scene.points, scene.board.points);
}

/// Has the card fly to its score area once it was seen.
fn play_out(
    camera: Single<(&Camera, &GlobalTransform)>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    mut moments: Query<(&Moment, &mut Showing, &MaterialNode<Burst>)>,
    mut bursts: ResMut<Assets<Burst>>,
    cards: Query<&Card>,
) {
    for (Moment(side), mut showing, burst) in &mut moments {
        let place = cards
            .iter()
            .map(|card| &card.place)
            .find(|place| showing.cards.contains(&place.key));
        // Without a place to go to, it goes away where it is.
        let to = place.and_then(|place| {
            let up = Vec2::Y * place.width * CARD / 2.0;
            let middle = spot(*camera, &window, &scale, place.at)?;
            let edge = spot(*camera, &window, &scale, place.at + up)?;
            Some(middle.extend(middle.distance(edge) * 2.0 / CARD))
        });
        let card = card(&showing, to.unwrap_or(HELD * Vec3::new(1.0, 1.0, 0.0)));
        showing.torn = torn(*side, &showing);
        let left = 1.0 - gone(&showing);
        let pixels = scale.0 * window.scale_factor();
        if let Some(mut burst) = bursts.get_mut(&burst.0) {
            burst.numbers.card = card.extend(showing.torn);
            burst.numbers.time = Vec4::new(showing.after(), left, showing.open(), pixels);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Vec3 = Vec3::new(700.0, 285.0, 75.0);

    #[test]
    fn an_agenda_is_held_up_and_then_ends_in_its_score_area() {
        let mut showing = show(String::new());
        let mut seconds = 0.0;
        while !showing.over() {
            showing.go_on(0.05, false);
            seconds += 0.05;
            if !showing.is_leaving() && showing.after() > 0.5 {
                assert!(card(&showing, AREA).distance(HELD) < 10.0);
            }
        }
        assert!((seconds - LASTS).abs() < 0.11, "{seconds}");
        assert!(card(&showing, AREA).distance(AREA) < 0.1);
    }

    #[test]
    fn every_point_an_agenda_brings_is_new() {
        assert_eq!(points_before(2, 4, 2), 2);
        // It was worth more as soon as it was scored.
        assert_eq!(points_before(1, 3, 1), 1);
        // The table showed it a little early.
        assert_eq!(points_before(4, 4, 2), 2);
    }

    #[test]
    fn only_a_stolen_agenda_is_torn_and_it_can_be_read_in_between() {
        let torn = |side, after| {
            let mut showing = show(String::new());
            showing.go_on(after, false);
            super::torn(side, &showing)
        };
        assert!(torn(Side::Runner, 0.1) > 0.8);
        assert_eq!(torn(Side::Runner, 1.1), 0.0);
        assert_eq!(torn(Side::Corp, 0.1), 0.0);
    }
}
