//! What is held up over the whole table for a moment: an agenda that changes
//! hands, or the damage that is done.

use bevy::prelude::*;

use crate::cards::Card;
use crate::game::{Playback, Screen, Table};
use crate::table::{at, seen};

/// The words open this many seconds after it began, and take this long.
const OPENS: f32 = 0.1;
const OPENING: f32 = 0.2;
/// They are gone this many seconds after it began to leave.
const CLOSING: f32 = 0.16;

pub fn plugin(app: &mut App) {
    app.add_observer(alone)
        .configure_sets(
            Update,
            (Shows::Begin, Shows::Draw)
                .chain()
                .after(crate::cards::deal),
        )
        .add_systems(
            Update,
            (
                go_on.after(Shows::Begin).before(Shows::Draw),
                (slide, stand_in).after(Shows::Draw),
            ),
        );
}

/// When the systems of everything that is held up run.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shows {
    Begin,
    Draw,
}

/// Something being held up. There is only one at a time.
#[derive(Component)]
pub struct Showing {
    /// The cards on the table that are hidden meanwhile, as they are held up.
    pub cards: Vec<String>,
    /// How badly it is torn, from 0 to 1, which its words are too.
    pub torn: f32,
    stays: f32,
    leaves: f32,
    after: f32,
    /// Whether the mouse was pressed while it was held up, and not yet let go.
    pressed: bool,
    /// For how long it has been leaving.
    leaving: Option<f32>,
}

impl Showing {
    /// Stays for some seconds, and takes some more to leave.
    pub fn new(stays: f32, leaves: f32, cards: Vec<String>) -> Self {
        Self {
            cards,
            torn: 0.0,
            stays,
            leaves,
            after: 0.0,
            pressed: false,
            leaving: None,
        }
    }

    /// How many seconds ago it began.
    pub fn after(&self) -> f32 {
        self.after
    }

    pub fn is_leaving(&self) -> bool {
        self.leaving.is_some()
    }

    /// Whether the player just clicked to send it on its way. That is when they
    /// let go: any sooner, and the rest of the click could use a card.
    fn clicked(&mut self, down: bool, up: bool) -> bool {
        // Whatever was pressed as it began was meant for something else.
        self.pressed |= down && self.after > 0.0;
        up && std::mem::take(&mut self.pressed) && self.leaving.is_none()
    }

    /// Lets it go on for some seconds, or sends it on its way.
    pub fn go_on(&mut self, seconds: f32, send: bool) {
        let sent = send && self.after > 0.0;
        self.after += seconds;
        self.leaving = match self.leaving {
            Some(leaving) => Some(leaving + seconds),
            None => (sent || self.after >= self.stays).then_some(0.0),
        };
    }

    pub fn over(&self) -> bool {
        self.leaving.is_some_and(|leaving| leaving >= self.leaves)
    }

    /// How much of its leaving is done, from 0 to 1.
    pub fn gone(&self) -> f32 {
        let part = self.leaving.map_or(0.0, |leaving| leaving / self.leaves);
        part.min(1.0)
    }

    /// How far the band behind the words is open, from 0 to 1.
    pub fn open(&self) -> f32 {
        let opening = ((self.after - OPENS) / OPENING).clamp(0.0, 1.0);
        let closing = self.leaving.map_or(1.0, |leaving| 1.0 - leaving / CLOSING);
        1.0 - (1.0 - opening.min(closing.max(0.0))).powi(3)
    }
}

/// Whatever was held up until now makes way for something new.
fn alone(new: On<Add<Showing>>, mut commands: Commands, all: Query<Entity, With<Showing>>) {
    for old in all.iter().filter(|&old| old != new.entity) {
        commands.entity(old).despawn();
    }
}

/// What lies over the whole table to hold something up.
pub fn sheet() -> impl Bundle {
    let node = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        ..default()
    };
    (node, GlobalZIndex(11), Pickable::IGNORE)
}

/// A pixel of nothing. Drawing one with a shader has it made ready, or the first
/// thing that is held up would begin without it.
pub fn pixel() -> impl Bundle {
    let node = Node {
        position_type: PositionType::Absolute,
        width: px(1),
        height: px(1),
        ..default()
    };
    (node, Pickable::IGNORE)
}

/// Words that slide in from this side.
#[derive(Component)]
struct Beside(f32);

/// A copy of the words that shakes behind them, and to which side.
#[derive(Component)]
struct Ghost(f32);

/// A line this far from the middle of the screen, to its left or its right, whose
/// top is this far below it.
pub fn beside(way: f32, apart: f32, top: f32) -> impl Bundle {
    let mut node = Node {
        position_type: PositionType::Absolute,
        top: percent(50),
        margin: UiRect::top(px(top)),
        ..default()
    };
    if way < 0.0 {
        node.right = percent(50);
        node.margin.right = px(apart);
    } else {
        node.left = percent(50);
        node.margin.left = px(apart);
    }
    (Beside(way), node, UiTransform::default(), Pickable::IGNORE)
}

/// What `write` writes, and behind it two copies in these colours that shake as
/// it is torn.
pub fn haunted<B: Bundle>(
    all: &mut ChildSpawnerCommands,
    place: impl Fn() -> B,
    ink: Color,
    ghosts: Option<[Color; 2]>,
    write: impl Fn(&mut ChildSpawnerCommands, Color),
) {
    for (way, colour) in [-1.0, 1.0].into_iter().zip(ghosts.into_iter().flatten()) {
        all.spawn(place()).with_children(|line| {
            line.spawn((Ghost(way), Node::default(), UiTransform::default()))
                .with_children(|line| write(line, colour));
        });
    }
    all.spawn(place()).with_children(|line| write(line, ink));
}

/// Where a point of the table is on a screen of 1920 by 1080, from its middle.
pub fn spot(
    camera: (&Camera, &GlobalTransform),
    window: &Window,
    scale: &UiScale,
    point: Vec2,
) -> Option<Vec2> {
    let place = at(point.x, point.y, 0.0);
    let spot = camera.0.world_to_viewport(camera.1, place).ok()?;
    Some((spot - window.size() / 2.0) / scale.0)
}

/// Time passes. A click or the space bar sends it on its way at once.
fn go_on(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    mut playback: ResMut<Playback>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut shown: Query<(Entity, &mut Showing)>,
) {
    for (entity, mut showing) in &mut shown {
        let left = MouseButton::Left;
        let clicked = showing.clicked(mouse.just_pressed(left), mouse.just_released(left));
        // The space bar hurries everything on by itself.
        if clicked {
            playback.hurry();
        }
        let send = clicked || keys.just_pressed(KeyCode::Space);
        showing.go_on(time.delta_secs().min(0.1), send);
        if showing.over() || table.on != Screen::Game {
            commands.entity(entity).despawn();
        }
    }
}

fn slide(
    shown: Query<&Showing>,
    mut lines: Query<(&Beside, &mut UiTransform), Without<Ghost>>,
    mut ghosts: Query<(&Ghost, &mut UiTransform), Without<Beside>>,
) {
    let Some(showing) = shown.iter().last() else {
        return;
    };
    for (Beside(way), mut line) in &mut lines {
        line.scale.y = showing.open();
        line.translation.x = px(way * 300.0 * (-showing.after * 9.0).exp());
    }
    let tick = (showing.after * 15.0).floor();
    for (Ghost(way), mut ghost) in &mut ghosts {
        let shake = (tick * 2.3 + way).sin() * 13.0 * showing.torn;
        ghost.translation = Val2::px(way * 5.0 + shake, way * -3.0);
    }
}

/// A card must not lie on the table already while it is still held up. Any card
/// is seen again after that, as it may have gone elsewhere since.
fn stand_in(shown: Query<&Showing>, mut cards: Query<(&Card, &mut Visibility)>) {
    for (card, mut visible) in &mut cards {
        let up = shown
            .iter()
            .any(|showing| showing.cards.contains(&card.place.key));
        visible.set_if_neq(seen(!up));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_can_be_sent_on_at_once() {
        let mut showing = Showing::new(1.9, 0.4, Vec::new());
        // The key that hurried on to it is not meant for it.
        showing.go_on(0.1, true);
        assert!(!showing.is_leaving());
        showing.go_on(0.1, true);
        showing.go_on(0.4, false);
        assert!(showing.over());
    }

    #[test]
    fn a_click_sends_it_on_when_the_button_is_let_go() {
        let mut showing = Showing::new(1.9, 0.4, Vec::new());
        // This one began before it was held up.
        assert!(!showing.clicked(true, false));
        showing.go_on(0.1, false);
        assert!(!showing.clicked(false, true));
        assert!(!showing.clicked(true, false));
        assert!(showing.clicked(false, true));
        showing.go_on(0.1, true);
        assert!(!showing.clicked(true, true), "it is on its way already");
    }

    #[test]
    fn its_words_open_and_are_gone_before_it_is() {
        let mut showing = Showing::new(1.0, 0.4, Vec::new());
        assert_eq!(showing.open(), 0.0);
        showing.go_on(0.5, false);
        assert_eq!(showing.open(), 1.0);
        showing.go_on(0.5, false);
        showing.go_on(0.2, false);
        assert_eq!(showing.open(), 0.0);
        assert!(!showing.over());
    }
}
