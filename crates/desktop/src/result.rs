//! What comes after a game: who won and how, and how close it was, turn by turn.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_play::Story;

use crate::choices::{Face, Look, Pen};
use crate::game::{Go, Pick, Screen, Table};
use crate::hud::{INK, Letters, PANEL, PINK, Pin, Redrawn, SOFT, Size, light};
use crate::layout::{KEY, seats};
use crate::menu::{Hexagon, centred, spot};
use crate::table::{VIEW, at, seen};
use crate::theme::Theme;

pub fn plugin(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<Graph>::default());
}

/// Where the line begins, and how large it is.
const LEFT: f32 = 112.0;
const TOP: f32 = 346.0;
const WIDE: f32 = 1000.0;
const HIGH: f32 = 300.0;
/// Room around the line for its glow, as the shader has it.
const GLOW: f32 = 15.0;
/// How many points the shader takes.
const MOST: usize = 64;
/// How many seconds it takes to draw.
const TAKES: f32 = 1.6;

#[derive(Clone, Copy, ShaderType)]
struct Shape {
    colour: Vec4,
    /// How wide and high the line is, how many points it has, and how much of it
    /// is drawn.
    shape: Vec4,
    points: [Vec4; MOST / 4],
}

/// A line that shows how a number went up and down.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Graph {
    #[uniform(0)]
    shape: Shape,
}

impl UiMaterial for Graph {
    fn fragment_shader() -> ShaderRef {
        "shaders/line.wesl".into()
    }
}

impl Graph {
    fn new(points: &[f32], colour: LinearRgba) -> Self {
        let mut all = [Vec4::ZERO; MOST / 4];
        for (number, point) in points.iter().enumerate() {
            all[number / 4][number % 4] = *point;
        }
        Self {
            shape: Shape {
                colour: colour.to_vec4(),
                shape: Vec4::new(WIDE, HIGH, points.len() as f32, 0.0),
                points: all,
            },
        }
    }
}

/// As many of these as the shader takes, evenly spread over all of them.
fn thinned(points: &[f32]) -> Vec<f32> {
    if points.len() <= MOST {
        return points.to_vec();
    }
    let last = points.len() - 1;
    let number = |place: usize| (place * last + (MOST - 1) / 2) / (MOST - 1);
    (0..MOST).map(|place| points[number(place)]).collect()
}

/// The line while it is being drawn, and for how many seconds it has been.
#[derive(Component)]
pub struct Drawing(f32);

/// Something that shows up once the line gets there, from 0 to 1.
#[derive(Component)]
pub struct Reached(f32);

/// Draws the end of a game whenever the table or its colours change.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    mut faces: ResMut<Assets<Face>>,
    mut graphs: ResMut<Assets<Graph>>,
    mut hexagons: ResMut<Assets<Hexagon>>,
) {
    let changed = table.is_changed() || theme.is_changed();
    let Some(ending) = &table.scene.ending else {
        return;
    };
    if !changed || table.on != Screen::Result {
        return;
    }
    let mut pen = Pen {
        letters: &letters,
        theme: *theme,
        faces: &mut faces,
    };
    let l = pen.letters;
    commands.spawn((
        Redrawn,
        Node {
            position_type: PositionType::Absolute,
            width: percent(72),
            height: percent(100),
            ..default()
        },
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::percent(PANEL.with_alpha(0.96), 0.0),
            ColorStop::percent(PANEL.with_alpha(0.86), 72.0),
            ColorStop::percent(PANEL.with_alpha(0.0), 100.0),
        ])),
        Pickable::IGNORE,
    ));
    let how = table.story.as_ref().and_then(|story| story.how.as_ref());
    commands
        .spawn((
            Redrawn,
            Pin(at(-VIEW.x / 2.0, VIEW.y / 2.0, 0.0)),
            Node {
                width: px(1300),
                height: px(1080),
                ..spot(0.0, 0.0)
            },
            GlobalZIndex(8),
            Pickable::IGNORE,
        ))
        .with_children(|page| {
            let colour = if ending.won { INK } else { PINK };
            page.spawn((spot(108.0, 52.0), Pickable::IGNORE))
                .with_child(l.text(ending.title, Size::Name, colour));
            page.spawn((spot(LEFT, 196.0), Pickable::IGNORE))
                .with_child(l.text(how.unwrap_or(&ending.detail), Size::Title, INK));
            if let Some(story) = &table.story {
                page.spawn((spot(LEFT, 264.0), Pickable::IGNORE))
                    .with_child(l.text("Your chance of winning, turn by turn", Size::Words, SOFT));
                graph(page, story, l, &theme, &mut graphs, &mut hexagons);
                let turn = &story.turns[story.decided];
                page.spawn((spot(LEFT, 706.0), Pickable::IGNORE))
                    .with_child(l.text("The turn that decided it", Size::Words, SOFT));
                let words = format!("Turn {}: {}.", story.decided + 1, turn.what);
                page.spawn((
                    Node {
                        max_width: px(WIDE + 60.0),
                        ..spot(LEFT, 736.0)
                    },
                    Pickable::IGNORE,
                ))
                .with_child(l.text(&words, Size::Figure, INK));
            }
            page.spawn((
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(16),
                    ..spot(LEFT, 850.0)
                },
                Pickable::IGNORE,
            ))
            .with_children(|keys| {
                let size = Vec2::new(380.0, 96.0);
                pen.wide_key(keys, "Rematch", None, size, Pick::Rematch);
                for (words, look, to) in [
                    ("Change decks", Look::Other, Go::Matchup),
                    ("See the table", Look::Dark, Go::Table),
                    ("Home", Look::Dark, Go::Home),
                ] {
                    pen.key(keys, words, &[], look, Some(Pick::Go(to)));
                }
            });
        });
    let Some(story) = &table.story else { return };
    let scene = &table.scene;
    let sides = seats(
        table.on,
        scene.identity,
        Some(scene.board.identity),
        story.won,
    );
    for (place, points, of, colour) in [
        (
            &sides[0],
            story.points.0,
            story.points_to_win.0,
            theme.runner.accent,
        ),
        (
            &sides[1],
            story.points.1,
            story.points_to_win.1,
            theme.corp.accent,
        ),
    ] {
        // Under the lowest corner of the portrait.
        let under = place.at.y - place.width * 0.545 - 0.32;
        commands
            .spawn(centred(at(place.at.x, under, 0.0)))
            .with_children(|spot| {
                spot.spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: px(8),
                        padding: UiRect::axes(px(16), px(2)),
                        border_radius: BorderRadius::all(px(9)),
                        ..default()
                    },
                    BackgroundColor(PANEL.with_alpha(0.93)),
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    row.spawn(l.symbol(&l.agenda, 36.0, light(colour)));
                    row.spawn(l.text(&points.to_string(), Size::Purse, INK));
                    row.spawn(l.text(&format!("/ {of}"), Size::Strong, SOFT));
                });
            });
    }
}

/// The line, and who got points where.
fn graph(
    page: &mut ChildSpawnerCommands,
    story: &Story,
    l: &Letters,
    theme: &Theme,
    graphs: &mut Assets<Graph>,
    hexagons: &mut Assets<Hexagon>,
) {
    /// How far a mark reaches from its middle.
    const REACH: f32 = 20.0;
    page.spawn((
        Node {
            width: px(WIDE),
            height: px(2),
            ..spot(LEFT, TOP + HIGH / 2.0 - 1.0)
        },
        BackgroundColor(Color::WHITE.with_alpha(0.16)),
        Pickable::IGNORE,
    ));
    page.spawn((
        Node {
            height: px(24),
            align_items: AlignItems::Center,
            ..spot(LEFT + WIDE + 14.0, TOP + HIGH / 2.0 - 12.0)
        },
        Pickable::IGNORE,
    ))
    .with_child(l.text("50%", Size::Small, SOFT));
    let chances: Vec<f32> = story.chances().collect();
    page.spawn((
        Drawing(0.0),
        MaterialNode(graphs.add(Graph::new(&thinned(&chances), theme.runner.accent))),
        Node {
            width: px(WIDE + 2.0 * GLOW),
            height: px(HIGH + 2.0 * GLOW),
            ..spot(LEFT - GLOW, TOP - GLOW)
        },
        Pickable::IGNORE,
    ));
    let mut middle =
        |along: f32, chance: f32, inside: &mut dyn FnMut(&mut ChildSpawnerCommands)| {
            page.spawn((
                Reached(along),
                Visibility::Hidden,
                Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    width: px(0),
                    height: px(0),
                    ..spot(LEFT + along * WIDE, TOP + (1.0 - chance) * HIGH)
                },
                Pickable::IGNORE,
            ))
            .with_children(inside);
        };
    let along = |number: usize| (number + 1) as f32 / story.turns.len() as f32;
    let round = |wide: f32, border: f32, fill: Color| {
        (
            Node {
                position_type: PositionType::Absolute,
                width: px(wide),
                height: px(wide),
                border: UiRect::all(px(border)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BorderColor::all(Color::WHITE),
            BackgroundColor(fill),
            Pickable::IGNORE,
        )
    };
    for (number, turn) in story.turns.iter().enumerate() {
        let (yours, theirs) = turn.points;
        let decided = number == story.decided;
        if !decided && yours <= 0 && theirs <= 0 {
            continue;
        }
        middle(along(number), turn.chance, &mut |mark| {
            if decided {
                mark.spawn(round(58.0, 3.0, PANEL.with_alpha(0.5)));
            }
            if yours <= 0 && theirs <= 0 {
                mark.spawn(round(24.0, 0.0, Color::WHITE));
                return;
            }
            let look = if yours > 0 {
                theme.runner.accent
            } else {
                theme.corp.accent
            };
            mark.spawn((
                MaterialNode(hexagons.add(Hexagon::filled(look, REACH, l.agenda.clone()))),
                Node {
                    position_type: PositionType::Absolute,
                    width: px(4.0 * REACH),
                    height: px(4.0 * REACH),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            mark.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child(l.symbol(&l.agenda, 25.0, Color::srgb(0.03, 0.03, 0.08)));
            // What the Runner got stands above it, and what the Corp got below.
            for (who, points, up) in [("You", yours, -46.0), ("Corp", theirs, 46.0)] {
                if points > 0 {
                    mark.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            ..default()
                        },
                        UiTransform::from_translation(Val2::px(0.0, up)),
                        Pickable::IGNORE,
                    ))
                    .with_child((
                        l.text(&format!("{who} +{points}"), Size::Small, INK),
                        TextLayout::no_wrap(),
                    ));
                }
            }
        });
    }
}

/// Goes on drawing the line, and shows what it has reached.
pub fn go_on(
    time: Res<Time>,
    mut lines: Query<(&mut Drawing, &MaterialNode<Graph>)>,
    mut graphs: ResMut<Assets<Graph>>,
    mut marks: Query<(&Reached, &mut Visibility)>,
) {
    for (mut drawing, graph) in &mut lines {
        if drawing.0 >= TAKES {
            continue;
        }
        drawing.0 += time.delta_secs();
        // It slows down towards the end.
        let left = 1.0 - (drawing.0 / TAKES).min(1.0);
        let drawn = 1.0 - left * left;
        if let Some(mut graph) = graphs.get_mut(&graph.0) {
            graph.shape.shape.w = drawn;
        }
        for (reached, mut visible) in &mut marks {
            visible.set_if_neq(seen(reached.0 <= drawn + 0.001));
        }
    }
}

/// The way back from the table as it was when the game ended.
pub fn way_back(commands: &mut Commands, pen: &mut Pen) {
    commands
        .spawn(centred(at(KEY.x, KEY.y, 0.0)))
        .with_children(|spot| {
            let back = Some(Pick::Go(Go::Result));
            pen.key(spot, "Result", &[], Look::Main, back);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_game_keeps_its_beginning_and_end() {
        let short: Vec<f32> = (0..9).map(|n| n as f32).collect();
        assert_eq!(thinned(&short), short);
        let long: Vec<f32> = (0..200).map(|n| n as f32).collect();
        let points = thinned(&long);
        assert_eq!(
            (points.len(), points[0], points[MOST - 1]),
            (MOST, 0.0, 199.0)
        );
        assert!(points.is_sorted());
    }
}
