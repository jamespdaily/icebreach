//! Learning to play: the list of lessons, and what is written over the table
//! while one of them is taken.

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::{Beside, Hint, Lesson, Outcome};

use crate::choices::{Face, Look, Pen, column, hung, key_column};
use crate::drag::{Dragging, Raised};
use crate::game::{Go, Pick, Screen, Table};
use crate::hud::{INK, LIME, Letters, PANEL, PINK, Redrawn, SOFT, Size, WARNING, light};
use crate::layout::{CARD, Layout, Zone, places};
use crate::menu::{page, spot};
use crate::table::{TEAL, at, seen};
use crate::theme::Theme;

/// What the player has done so far that says how well they know the game.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Learned {
    done: [bool; Lesson::ALL.len()],
    /// They have begun a game of their own.
    pub played: bool,
}

impl Learned {
    pub fn new(lessons: Vec<Lesson>, played: bool) -> Self {
        let done = Lesson::ALL.map(|lesson| lessons.contains(&lesson));
        Self { done, played }
    }

    /// The lessons that were taken to their end, as they are written down.
    pub fn words(self) -> String {
        let done = Lesson::ALL.into_iter().filter(|lesson| self.has(*lesson));
        done.map(Lesson::word).collect::<Vec<_>>().join(", ")
    }

    fn has(self, lesson: Lesson) -> bool {
        self.done[lesson.number() - 1]
    }

    /// Whether they may never have played before.
    pub fn is_new(self) -> bool {
        !self.played && !self.done.contains(&true)
    }

    /// The first lesson that is left to take, or just the first.
    pub fn next(self) -> Lesson {
        let mut left = Lesson::ALL.into_iter();
        let left = left.find(|lesson| !self.has(*lesson));
        left.unwrap_or(Lesson::FirstRun)
    }
}

/// Remembers the lesson whose goal has just been reached.
pub fn note(table: Res<Table>, mut learned: ResMut<Learned>) {
    if let Some(lesson) = table.taking().filter(|_| table.is_changed())
        && !learned.has(lesson)
        && table.outcome().is_some_and(|outcome| outcome.learned)
    {
        learned.done[lesson.number() - 1] = true;
    }
}

/// The colour of a side everywhere on the list.
const fn colour_of(side: Side) -> Color {
    match side {
        Side::Runner => PINK,
        Side::Corp => Color::srgb(0.37, 0.85, 1.0),
    }
}

/// Behind the lesson that is picked.
const PICKED: Color = Color::srgb(0.42, 0.07, 0.22);
/// The picture of a lesson, and where it is.
const PICTURE: Vec2 = Vec2::new(930.0, 523.0);
const RIGHT: f32 = 850.0;
const TOP: f32 = 208.0;

/// Draws the list of lessons, whenever the table or its colours change.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    learned: Res<Learned>,
    letters: Res<Letters>,
    assets: Res<AssetServer>,
    theme: Res<Theme>,
    mut faces: ResMut<Assets<Face>>,
) {
    let picked = table.lesson.filter(|_| table.on == Screen::Learn);
    let Some(picked) = picked.filter(|_| table.is_changed() || theme.is_changed()) else {
        return;
    };
    let mut pen = Pen {
        letters: &letters,
        theme: *theme,
        faces: &mut faces,
    };
    let l = pen.letters;
    commands.spawn((
        Redrawn,
        Node {
            width: percent(100),
            height: percent(100),
            ..spot(0.0, 0.0)
        },
        BackgroundColor(PANEL.with_alpha(0.62)),
        GlobalZIndex(5),
        Pickable::IGNORE,
    ));
    commands
        .spawn((Redrawn, page(Vec2::new(1920.0, 1080.0), 8)))
        .with_children(|page| {
            page.spawn((spot(110.0, 54.0), Pickable::IGNORE))
                .with_child(l.text("Learn to play", Size::Headline, INK));
            page.spawn((spot(114.0, 144.0), Pickable::IGNORE))
                .with_child(l.text("Pick any lesson, in any order.", Size::Strong, SOFT));
            let sides = [
                (Side::Runner, "Playing the Runner", TOP),
                (Side::Corp, "Playing the Corp", 646.0),
            ];
            for (side, heading, top) in sides {
                page.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(112),
                        top: px(top),
                        ..column(AlignItems::Stretch, 10.0)
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|list| {
                    list.spawn(l.text(heading, Size::Words, colour_of(side)));
                    let lessons = Lesson::ALL.into_iter();
                    for lesson in lessons.filter(|lesson| lesson.side() == side) {
                        row(list, lesson, lesson == picked, learned.has(lesson), &pen);
                    }
                });
            }
            page.spawn((spot(102.0, 896.0), Pickable::IGNORE))
                .with_children(|spot| {
                    pen.key(spot, "Home", &[], Look::Dark, Some(Pick::Go(Go::Home)));
                });
            about(page, picked, &assets, &mut pen);
        });
}

fn row(list: &mut ChildSpawnerCommands, lesson: Lesson, picked: bool, done: bool, pen: &Pen) {
    let l = pen.letters;
    let colour = colour_of(lesson.side());
    let (bar, behind) = if picked {
        (Color::WHITE, PICKED)
    } else {
        (colour, PANEL)
    };
    let node = Node {
        width: px(640),
        height: px(66),
        padding: UiRect::axes(px(16), px(6)),
        align_items: AlignItems::Center,
        column_gap: px(18),
        ..default()
    };
    let pick = Pick::Go(Go::Lesson(lesson));
    pen.entry(list, node, (bar, picked), behind, pick, |inside| {
        let number = lesson.number().to_string();
        inside.spawn(l.text(&number, Size::Figure, if picked { INK } else { colour }));
        inside
            .spawn((
                Node {
                    flex_grow: 1.0,
                    ..column(AlignItems::Start, 0.0)
                },
                Pickable::IGNORE,
            ))
            .with_children(|lines| {
                lines.spawn(l.text(lesson.title(), Size::Strong, INK));
                lines.spawn(l.text(lesson.about(), Size::Small, SOFT));
            });
        if done {
            tick(inside);
        }
    });
}

/// The mark of something that has been done.
fn tick(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        Node {
            width: px(11),
            height: px(21),
            margin: UiRect::new(px(6), px(8), px(0), px(5)),
            border: UiRect::new(px(0), px(4), px(0), px(4)),
            ..default()
        },
        BorderColor::all(LIME),
        UiTransform::from_rotation(Rot2::degrees(42.0)),
        Pickable::IGNORE,
    ));
}

/// What there is to know about a lesson before it begins.
fn about(page: &mut ChildSpawnerCommands, lesson: Lesson, assets: &AssetServer, pen: &mut Pen) {
    let l = pen.letters;
    let colour = colour_of(lesson.side());
    page.spawn((
        Node {
            width: px(PICTURE.x),
            height: px(PICTURE.y),
            border: UiRect::left(px(4)),
            ..spot(RIGHT, TOP)
        },
        BorderColor::all(colour),
        BackgroundColor(PANEL),
        Pickable::IGNORE,
    ))
    .with_child((
        ImageNode::new(assets.load(picture(lesson))),
        Node {
            width: percent(100),
            height: percent(100),
            ..default()
        },
        Pickable::IGNORE,
    ));
    page.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(RIGHT),
            top: px(TOP + PICTURE.y),
            width: px(PICTURE.x),
            height: px(136),
            padding: UiRect::axes(px(22), px(14)),
            border: UiRect::left(px(4)),
            ..column(AlignItems::Start, 6.0)
        },
        BorderColor::all(colour),
        BackgroundColor(PANEL),
        Pickable::IGNORE,
    ))
    .with_children(|words| {
        let title = format!("{}. {}", lesson.number(), lesson.title());
        words.spawn(l.text(&title, Size::Title, INK));
        words.spawn(l.text(lesson.more(), Size::Words, SOFT));
    });
    page.spawn((spot(RIGHT, 896.0), Pickable::IGNORE))
        .with_children(|spot| {
            let size = Vec2::new(330.0, 84.0);
            let begin = Pick::Go(Go::Teach(lesson));
            pen.wide_key(spot, "Start", None, Look::Main, size, begin);
        });
}

fn picture(lesson: Lesson) -> String {
    format!("lessons/{}.jpg", lesson.word())
}

/// Hints, which make room for a card that is dragged, and those about a card in
/// the hand for one that is raised.
#[derive(Component)]
pub struct Hints {
    by_hand: bool,
}

/// Hides hints that are in the way.
pub fn make_room(
    dragging: Res<Dragging>,
    raised: Res<Raised>,
    mut hints: Query<(&Hints, &mut Visibility)>,
) {
    for (hints, mut visible) in &mut hints {
        let covers = dragging.0.is_some() || hints.by_hand && raised.0.is_some();
        visible.set_if_neq(seen(!covers));
    }
}

/// The colour of how a lesson went.
const fn went(outcome: &Outcome) -> Color {
    if outcome.learned { LIME } else { WARNING }
}

/// The goal of the lesson being taken, and what the player can do about it now.
pub fn guide(commands: &mut Commands, table: &Table, lesson: Lesson, busy: bool, pen: &mut Pen) {
    let (goal, wants) = lesson.goal();
    let l = pen.letters;
    let outcome = table.outcome().filter(|_| !busy);
    let left = match table.you() {
        Side::Runner => 18.0,
        // Past the stack and the heap.
        Side::Corp => 342.0,
    };
    commands
        .spawn((Redrawn, page(Vec2::new(800.0, 1080.0), 7)))
        .with_children(|page| {
            page.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(left),
                    top: px(84),
                    ..column(AlignItems::Start, 12.0)
                },
                Pickable::IGNORE,
            ))
            .with_children(|over| {
                let colour = outcome.as_ref().map_or(colour_of(lesson.side()), went);
                over.spawn(told(430.0, colour)).with_children(|band| {
                    let name = format!("Lesson {}: {}", lesson.number(), lesson.title());
                    band.spawn(l.text(&name, Size::Small, SOFT));
                    band.spawn((
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: px(8),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|line| {
                        if outcome.as_ref().is_some_and(|outcome| outcome.learned) {
                            tick(line);
                        }
                        line.spawn(l.text(goal, Size::Strong, INK));
                    });
                    band.spawn(l.text(wants, Size::Small, SOFT));
                });
            });
            if outcome.is_some() {
                return;
            }
            // Next to the menu, clear of ice that is held up.
            page.spawn((
                Node {
                    column_gap: px(8),
                    ..spot(132.0, 20.0)
                },
                Pickable::IGNORE,
            ))
            .with_children(|keys| {
                for (words, to) in [
                    ("Start over", Go::Teach(lesson)),
                    ("All lessons", Go::Learn),
                ] {
                    pen.key(keys, words, &[], Look::Dark, Some(Pick::Go(to)));
                }
            });
        });
    if let Some(outcome) = outcome {
        let spot = match table.you() {
            Side::Runner => Vec2::new(1.75, -0.5),
            Side::Corp => Vec2::new(3.1, LOW),
        };
        commands
            .spawn(hung(at(spot.x, spot.y, 0.0), Vec2::ZERO, AlignItems::Start))
            .with_children(|list| {
                let mut band = list.spawn(told(520.0, went(&outcome)));
                band.with_children(|band| say(band, &outcome.says, Size::Title, l));
            });
        return;
    }
    let Some(step) = table.hints().filter(|_| !busy) else {
        return;
    };
    let Some((spot, by)) = beside(table, &step.beside) else {
        return;
    };
    commands
        .spawn(hung(at(spot.x, spot.y, 0.0), by, AlignItems::Start))
        .insert(Hints {
            by_hand: matches!(step.beside, Beside::Card(_)),
        })
        .with_children(|list| {
            for hint in &step.hints {
                let mut band = list.spawn(told(378.0, light(TEAL)));
                band.with_children(|band| say(band, hint, Size::Strong, l));
            }
        });
}

/// How far up the tops of hints about servers are, for the Runner and the Corp.
const HIGH: f32 = 2.33;
const LOW: f32 = -1.5;

/// Where hints about something stand, and how much of their own size they are
/// moved by.
fn beside(table: &Table, what: &Beside) -> Option<(Vec2, Vec2)> {
    const GAP: f32 = 0.08;
    const ABOVE: Vec2 = Vec2::new(0.0, -1.0);
    /// Half as wide as they are.
    const HALF: f32 = 1.4;
    let layout = table.layout();
    let scene = &table.scene;
    Some(match what {
        // The only place on this side that nothing else needs.
        Beside::Server(_) | Beside::Card(_) if layout.you == Side::Corp => {
            (Vec2::new(3.5, LOW), Vec2::ZERO)
        }
        // Next to all of them, so that none is covered.
        Beside::Server(name) => {
            layout.lane_of(&scene.board, name)?;
            let last = layout.lanes(scene.board.servers.len()).pop()?;
            let edge = last.x + last.width / 2.0 + GAP;
            (Vec2::new(edge, HIGH), Vec2::ZERO)
        }
        Beside::Card(card) => {
            let places = places(scene, None);
            let place = places.iter().find(|place| place.key == *card)?;
            let top = place.at.y + place.width * CARD / 2.0 + GAP;
            // Above it, but to the left of what is installed there.
            let rig = places.iter().filter(|place| place.zone == Zone::Rig);
            let clear = rig.map(|place| place.at.x - place.width / 2.0 - HALF - GAP);
            let x = clear.fold(place.at.x, f32::min);
            (Vec2::new(x, top), Vec2::new(-0.5, -1.0))
        }
        Beside::Deck => {
            // Over the number of cards in it.
            let top = layout.pile * CARD / 2.0 + 0.4;
            (layout.stack + Vec2::new(-1.4, top), ABOVE)
        }
        Beside::Credits => {
            let corner = layout.corner(layout.you);
            (
                corner.portrait + Vec2::new(-0.6, corner.size / 2.0 + GAP),
                ABOVE,
            )
        }
        Beside::EndTurn => {
            let left = layout.key - Vec2::new(1.1, 0.0);
            match layout.you {
                Side::Runner => (left, Vec2::new(-1.0, -0.5)),
                // Above the names of the servers.
                Side::Corp => (left - Vec2::new(0.0, GAP), Vec2::new(-1.0, -1.0)),
            }
        }
    })
}

/// A dark band with a bar of light at its left, for words that are not for
/// picking.
fn told(wide: f32, colour: Color) -> impl Bundle {
    (
        Node {
            width: px(wide),
            padding: UiRect::new(px(16), px(18), px(11), px(13)),
            border: UiRect::left(px(4)),
            ..column(AlignItems::Start, 3.0)
        },
        BorderColor::all(colour),
        BackgroundColor(PANEL.with_alpha(0.96)),
        Pickable::IGNORE,
    )
}

fn say(band: &mut ChildSpawnerCommands, hint: &Hint, size: Size, l: &Letters) {
    band.spawn((
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|line| {
        for (i, words) in hint.title.split("[click]").enumerate() {
            if i > 0 {
                line.spawn(l.symbol(&l.click, size.px(), INK));
            }
            if !words.is_empty() {
                line.spawn(l.text(words.trim(), size, INK));
            }
        }
    });
    band.spawn(l.text(&hint.text, Size::Words, SOFT));
}

/// What there is to do once a lesson is over.
pub fn go_on(commands: &mut Commands, table: &Table, lesson: Lesson, pen: &mut Pen) {
    let again = ("Again".to_owned(), Go::Teach(lesson));
    let all = ("All lessons".to_owned(), Go::Learn);
    let keys = if table.outcome().is_some_and(|outcome| outcome.learned) {
        let game = || ("Play a full game".to_owned(), Go::FirstGame(lesson.side()));
        let next = |next: Lesson| (format!("Next: {}", next.title()), Go::Teach(next));
        let game = lesson.leads_to_a_game().then(game);
        let next = lesson.next().map(next);
        game.into_iter().chain(next).chain([all, again]).collect()
    } else {
        vec![again, all]
    };
    commands
        .spawn(key_column(Layout::of(pen.theme.you)))
        .with_children(|column| {
            for (i, (words, to)) in keys.into_iter().enumerate() {
                let look = if i == 0 { Look::Main } else { Look::Dark };
                pen.key(column, &words, &[], look, Some(Pick::Go(to)));
            }
        });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn every_lesson_has_its_pictures() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for lesson in Lesson::ALL {
            let file = picture(lesson);
            assert!(assets.join(&file).is_file(), "{file} is missing");
        }
    }

    #[test]
    fn nobody_is_new_once_they_have_played_or_learned_something() {
        assert!(Learned::default().is_new());
        assert!(!Learned::new(Vec::new(), true).is_new());
        assert!(!Learned::new(vec![Lesson::FirstRun], false).is_new());
    }
}
