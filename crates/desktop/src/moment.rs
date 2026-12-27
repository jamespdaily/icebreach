//! Holds up an agenda that was just stolen or scored, with the points it brings.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::Side;
use icebreach_play::show::BeatKind;

use crate::cards::Card;
use crate::game::{Happened, Playback, Screen, Table};
use crate::hud::{INK, Letters, SOFT, Size};
use crate::layout::{CARD, Zone};
use crate::table::at;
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
        .add_systems(Update, (hold_up, play_out).chain().after(crate::game::play));
}

#[derive(Clone, Copy, PartialEq, ShaderType)]
struct Numbers {
    first: Vec4,
    second: Vec4,
    third: Vec4,
    card: Vec4,
    time: Vec4,
    points: Vec4,
}

/// All that is drawn of a moment but its words.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Burst {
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
            first: Vec4::ZERO,
            second: Vec4::ZERO,
            third: Vec4::ZERO,
            card: HELD.extend(0.0),
            time: Vec4::ZERO,
            points: Vec4::ZERO,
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

/// An agenda being held up.
#[derive(Component)]
pub struct Moment {
    /// Who got it.
    side: Side,
    after: f32,
    /// For how long it has been on its way to the score area.
    leaving: Option<f32>,
}

impl Moment {
    fn new(side: Side) -> Self {
        Self {
            side,
            after: 0.0,
            leaving: None,
        }
    }

    /// Lets it go on for some seconds. Returns whether the player just sent the
    /// card on its way by pressing something.
    fn go_on(&mut self, seconds: f32, pressed: bool) -> bool {
        // Whatever was pressed as it began was meant for something else.
        let sent = pressed && self.after > 0.0 && self.leaving.is_none();
        self.after += seconds;
        self.leaving = match self.leaving {
            Some(leaving) => Some(leaving + seconds),
            None => (sent || self.after >= STAYS).then_some(0.0),
        };
        sent
    }

    fn over(&self) -> bool {
        self.leaving.is_some_and(|leaving| leaving >= LEAVES)
    }

    /// How far it is on its way, from 0 to 1. It starts slowly.
    fn gone(&self) -> f32 {
        let part = self.leaving.map_or(0.0, |leaving| leaving / LEAVES);
        part.min(1.0).powf(2.2)
    }

    /// How far the band behind the words is open, from 0 to 1.
    fn open(&self) -> f32 {
        let opening = ((self.after - 0.1) / 0.2).clamp(0.0, 1.0);
        let closing = self.leaving.map_or(1.0, |leaving| 1.0 - leaving / 0.16);
        1.0 - (1.0 - opening.min(closing.max(0.0))).powi(3)
    }

    /// Where the card is and how wide, on its way to this place. It comes down
    /// onto the table hard.
    fn card(&self, to: Vec3) -> Vec3 {
        let thrown = 1.0 + 0.5 * (1.0 - self.after / 0.13).max(0.0).powi(2);
        let settling = 1.0 + 0.02 * (-(self.after - 0.13).abs() * 3.0).exp();
        let held = HELD * Vec3::new(1.0, 1.0, thrown * settling);
        held.lerp(to, self.gone())
    }

    /// How badly its picture is torn, from 0 to 1. A Runner breaks something to
    /// get it, and a Corp does not.
    fn torn(&self) -> f32 {
        if self.side == Side::Corp {
            return 0.0;
        }
        let hit = (-(self.after - 0.08).max(0.0) * 2.6).exp();
        // It comes back for a moment, once the card can be read.
        let again = 0.55 * (1.0 - (self.after - 1.35).abs() / 0.14).max(0.0);
        let going = self.leaving.map_or(0.0, |_| 0.7);
        let torn = hit.max(again).max(going);
        if torn < 0.12 { 0.0 } else { torn }
    }
}

/// The words beside the card, and which way they slide in from.
#[derive(Component)]
pub struct Beside(f32);

/// A copy of the words that shakes behind them, and to which side.
#[derive(Component)]
pub struct Ghost(f32);

/// The points of both sides, the Runner's first.
#[derive(Default)]
pub struct Points(u32, u32);

/// Begins a moment.
pub fn hold_up(
    mut commands: Commands,
    mut happened: MessageReader<Happened>,
    table: Res<Table>,
    theme: Res<Theme>,
    letters: Res<Letters>,
    assets: Res<AssetServer>,
    mut bursts: ResMut<Assets<Burst>>,
    old: Query<Entity, With<Moment>>,
    mut before: Local<Points>,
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
        let (had, has, needs) = match side {
            Side::Runner => (before.0, scene.points, scene.points_to_win),
            Side::Corp => (before.1, scene.board.points, scene.board.points_to_win),
        };
        let colours = theme.sparks_of(side);
        let [first, second, third] = colours.map(|colour| colour.to_linear().to_vec4());
        let burst = Burst {
            numbers: Numbers {
                first,
                second,
                third,
                card: Vec4::ZERO,
                time: Vec4::ZERO,
                points: Vec3::new(had as f32, has as f32, needs as f32).extend(0.0),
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
                Moment::new(side),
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
                for (words, top) in [("AGENDA", -121.0), (what, -43.0)] {
                    if side == Side::Runner {
                        for (way, colour) in [(-1.0, colours[0]), (1.0, colours[1])] {
                            all.spawn(beside(-1.0, top)).with_children(|line| {
                                line.spawn((
                                    Ghost(way),
                                    letters.text(words, Size::Headline, colour),
                                    UiTransform::default(),
                                ));
                            });
                        }
                    }
                    all.spawn(beside(-1.0, top)).with_child(letters.text(
                        words,
                        Size::Headline,
                        INK,
                    ));
                }
                all.spawn(beside(1.0, -22.0))
                    .with_child(letters.text(&count, Size::Figure, SOFT));
            });
    }
    *before = Points(scene.points, scene.board.points);
}

/// A line that begins beside the card, to its left or its right, this far from
/// the middle of the screen.
fn beside(way: f32, top: f32) -> impl Bundle {
    let mut node = Node {
        position_type: PositionType::Absolute,
        top: percent(50),
        margin: UiRect::top(px(top)),
        ..default()
    };
    if way < 0.0 {
        node.right = percent(50);
        node.margin.right = px(BESIDE);
    } else {
        node.left = percent(50);
        node.margin.left = px(BESIDE);
    }
    (Beside(way), node, UiTransform::default(), Pickable::IGNORE)
}

/// Lets a moment go on, and has the card fly to its score area. A click or the
/// space bar sends it there at once.
pub fn play_out(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    mut playback: ResMut<Playback>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    camera: Single<(&Camera, &GlobalTransform)>,
    window: Single<&Window>,
    mut moments: Query<(Entity, &mut Moment, &MaterialNode<Burst>)>,
    mut bursts: ResMut<Assets<Burst>>,
    mut cards: Query<(&Card, &mut Visibility)>,
    mut lines: Query<(&Beside, &mut UiTransform), Without<Ghost>>,
    mut ghosts: Query<(&Ghost, &mut UiTransform), Without<Beside>>,
) {
    let mut coming = None;
    for (entity, mut moment, burst) in &mut moments {
        let pressed = keys.just_pressed(KeyCode::Space) || mouse.just_pressed(MouseButton::Left);
        if moment.go_on(time.delta_secs().min(0.1), pressed) {
            playback.hurry();
        }
        if moment.over() || table.on != Screen::Game {
            commands.entity(entity).despawn();
            continue;
        }
        let key = newest(&table, moment.side);
        let place = cards.iter().find(|(card, _)| card.place.key == key);
        let place = place.map(|(card, _)| &card.place);
        let spot = |x, y| {
            let spot = camera.0.world_to_viewport(camera.1, at(x, y, 0.0)).ok()?;
            let scale = (window.width() / 1920.0).min(window.height() / 1080.0);
            Some((spot - window.size() / 2.0) / scale)
        };
        // Without a place to go to, it goes away where it is.
        let to = place.and_then(|place| {
            let middle = spot(place.at.x, place.at.y)?;
            let edge = spot(place.at.x, place.at.y + place.width * CARD / 2.0)?;
            Some(middle.extend(middle.distance(edge) * 2.0 / CARD))
        });
        let card = moment.card(to.unwrap_or(HELD * Vec3::new(1.0, 1.0, 0.0)));
        let open = moment.open();
        if let Some(mut burst) = bursts.get_mut(&burst.0) {
            burst.numbers.card = card.extend(moment.torn());
            burst.numbers.time = Vec4::new(moment.after, 1.0 - moment.gone(), open, 0.0);
        }
        for (Beside(way), mut line) in &mut lines {
            line.scale.y = open;
            line.translation.x = px(way * 300.0 * (-moment.after * 9.0).exp());
        }
        let tick = (moment.after * 15.0).floor();
        for (Ghost(way), mut ghost) in &mut ghosts {
            let shake = (tick * 2.3 + way).sin() * 13.0 * moment.torn();
            ghost.translation = Val2::px(way * 5.0 + shake, way * -3.0);
        }
        coming = Some(key);
    }
    // It must not lie there already while it is still being held up.
    for (card, mut visible) in &mut cards {
        if matches!(card.place.zone, Zone::Stolen | Zone::Scored) {
            let hidden = coming.as_ref() == Some(&card.place.key);
            visible.set_if_neq(if hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
    }
}

/// What the card is called that a side added to its score area last.
fn newest(table: &Table, side: Side) -> String {
    let (area, agendas) = match side {
        Side::Runner => ("stolen", &table.scene.stolen),
        Side::Corp => ("scored", &table.scene.board.scored),
    };
    format!("{area} {}", agendas.len().saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Vec3 = Vec3::new(700.0, 285.0, 75.0);

    #[test]
    fn an_agenda_is_held_up_and_then_ends_in_its_score_area() {
        let mut moment = Moment::new(Side::Corp);
        let mut seconds = 0.0;
        while !moment.over() {
            moment.go_on(0.05, false);
            seconds += 0.05;
            if moment.leaving.is_none() && moment.after > 0.5 {
                assert!(moment.card(AREA).distance(HELD) < 10.0);
                assert_eq!(moment.open(), 1.0);
            }
        }
        assert!((seconds - LASTS).abs() < 0.11, "{seconds}");
        assert!(moment.card(AREA).distance(AREA) < 0.1);
        assert_eq!(moment.open(), 0.0);
    }

    #[test]
    fn it_can_be_sent_on_at_once() {
        let mut moment = Moment::new(Side::Runner);
        // The key that hurried on to it is not meant for it.
        moment.go_on(0.1, true);
        assert_eq!(moment.leaving, None);
        moment.go_on(0.1, true);
        moment.go_on(LEAVES, false);
        assert!(moment.over());
    }

    #[test]
    fn only_a_stolen_agenda_is_torn_and_it_can_be_read_in_between() {
        let torn = |side, after| {
            let mut moment = Moment::new(side);
            moment.go_on(after, false);
            moment.torn()
        };
        assert!(torn(Side::Runner, 0.1) > 0.8);
        assert_eq!(torn(Side::Runner, 1.1), 0.0);
        assert_eq!(torn(Side::Corp, 0.1), 0.0);
    }
}
