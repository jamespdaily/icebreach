//! Learning to play: the list of lessons, and what is written over the table
//! while one of them is taken.

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::{Beside, Hint, Lesson};

use crate::choices::{Cut, Face, Look, Pen, column, hung};
use crate::game::{Go, Pick, Screen, Table};
use crate::hud::{INK, LIME, Letters, PANEL, PINK, Redrawn, SOFT, Size, light};
use crate::layout::{CARD, Layout};
use crate::menu::{page, spot};
use crate::table::{TEAL, at};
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
        let left = left.find(|lesson| lesson.is_ready() && !self.has(*lesson));
        left.unwrap_or(Lesson::FirstRun)
    }
}

/// Remembers the lesson whose goal has just been reached.
pub fn note(table: Res<Table>, mut learned: ResMut<Learned>) {
    if let Some(lesson) = table.taking().filter(|_| table.is_changed())
        && !learned.has(lesson)
        && table.learned().is_some()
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
    let words = if lesson.is_ready() { INK } else { SOFT };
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
                lines.spawn(l.text(lesson.title(), Size::Strong, words));
                lines.spawn(l.text(lesson.about(), Size::Small, SOFT));
            });
        if done {
            tick(inside);
        } else if !lesson.is_ready() {
            inside.spawn(l.text("Coming soon", Size::Small, SOFT));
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
    let mut frame = page.spawn((
        Node {
            width: px(PICTURE.x),
            height: px(PICTURE.y),
            border: UiRect::left(px(4)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            column_gap: px(26),
            ..spot(RIGHT, TOP)
        },
        BorderColor::all(colour),
        BackgroundColor(PANEL.with_alpha(0.7)),
        Pickable::IGNORE,
    ));
    if lesson.is_ready() {
        frame.with_child((
            ImageNode::new(assets.load(picture(lesson))),
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            Pickable::IGNORE,
        ));
    } else {
        frame.with_children(|frame| {
            for card in lesson.cards() {
                frame.spawn((
                    ImageNode::new(assets.load(front(card))),
                    Node {
                        width: px(268),
                        height: px(268.0 * CARD),
                        border_radius: BorderRadius::all(px(13)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
        });
    }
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
            if lesson.is_ready() {
                let begin = Pick::Go(Go::Teach(lesson));
                pen.wide_key(spot, "Start", None, Look::Main, size, begin);
            } else {
                pen.shape(spot, None, Look::Dark, Cut::Pointed, size, |inside, l| {
                    inside.spawn(l.text("Coming soon", Size::Figure, SOFT));
                });
            }
        });
}

fn front(card: &str) -> String {
    format!("fronts/{card}.jpg")
}

fn picture(lesson: Lesson) -> String {
    format!("lessons/{}.jpg", lesson.word())
}

/// The goal of the lesson being taken, and what the player can do about it now.
pub fn guide(commands: &mut Commands, table: &Table, lesson: Lesson, busy: bool, pen: &mut Pen) {
    let Some((goal, wants)) = lesson.goal() else {
        return;
    };
    let l = pen.letters;
    let learned = table.learned().filter(|_| !busy);
    let done = learned.is_some();
    commands
        .spawn((Redrawn, page(Vec2::new(480.0, 1080.0), 7)))
        .with_children(|page| {
            page.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(18),
                    top: px(84),
                    ..column(AlignItems::Start, 12.0)
                },
                Pickable::IGNORE,
            ))
            .with_children(|over| {
                let colour = if done { LIME } else { colour_of(lesson.side()) };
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
                        if done {
                            tick(line);
                        }
                        line.spawn(l.text(goal, Size::Strong, INK));
                    });
                    band.spawn(l.text(wants, Size::Small, SOFT));
                });
                if done {
                    return;
                }
                over.spawn((
                    Node {
                        // So that the point of the first is under the band.
                        margin: UiRect::left(px(-10)),
                        column_gap: px(8),
                        ..default()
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
        });
    let hints = if let Some(learned) = learned {
        Some((HIGH, LIME, vec![learned]))
    } else {
        let step = table.hints().filter(|_| !busy);
        step.and_then(|step| Some((beside(table, step.beside)?, light(TEAL), step.hints)))
    };
    let Some(((place, by), colour, hints)) = hints else {
        return;
    };
    commands
        .spawn(hung(at(place.x, place.y, 0.0), by, AlignItems::Start))
        .with_children(|list| {
            for hint in &hints {
                let (wide, title) = if done {
                    (520.0, Size::Title)
                } else {
                    (378.0, Size::Strong)
                };
                list.spawn(told(wide, colour))
                    .with_children(|band| say(band, hint, title, l));
            }
        });
}

/// Where the end of a lesson is told, and how much of its own size it is moved by.
const HIGH: (Vec2, Vec2) = (Vec2::new(1.7, 2.33), Vec2::ZERO);

/// Where hints about something stand, in the same way.
fn beside(table: &Table, what: Beside) -> Option<(Vec2, Vec2)> {
    let layout = table.layout();
    Some(match what {
        Beside::Server(name) => {
            let lane = layout.lane_of(&table.scene.board, name)?;
            let edge = lane.x + lane.width / 2.0 + 0.08;
            (Vec2::new(edge, HIGH.0.y), Vec2::ZERO)
        }
        Beside::EndTurn => {
            let key = layout.key;
            (Vec2::new(key.x - 1.1, key.y), Vec2::new(-1.0, -0.5))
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
pub fn go_on(commands: &mut Commands, lesson: Lesson, pen: &mut Pen) {
    let key = Layout::of(pen.theme.you).key;
    let end = at(key.x + 0.86, key.y, 0.0);
    let next = lesson.next();
    let next = next.map(|next| (format!("Next: {}", next.title()), Go::Teach(next)));
    let mut keys = vec![
        ("All lessons".to_owned(), Go::Learn),
        ("Again".to_owned(), Go::Teach(lesson)),
    ];
    keys.splice(0..0, next);
    commands
        .spawn(hung(
            end - Vec3::Z * 0.36,
            Vec2::new(-1.0, 0.0),
            AlignItems::End,
        ))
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
            let files = if lesson.is_ready() {
                vec![picture(lesson)]
            } else {
                lesson.cards().map(front).to_vec()
            };
            for file in files {
                assert!(assets.join(&file).is_file(), "{file} is missing");
            }
        }
    }

    #[test]
    fn nobody_is_new_once_they_have_played_or_learned_something() {
        assert!(Learned::default().is_new());
        assert!(!Learned::new(Vec::new(), true).is_new());
        assert!(!Learned::new(vec![Lesson::FirstRun], false).is_new());
    }
}
