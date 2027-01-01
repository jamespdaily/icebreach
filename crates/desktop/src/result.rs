//! What comes after a game: who won and how, how close it was, turn by turn, and
//! what became of the credits.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::Side;
use icebreach_play::Story;
use icebreach_play::money::largest;

use crate::choices::{Face, Look, Pen};
use crate::game::{Chart, Go, Pick, Screen, Table};
use crate::hud::{HEIGHT, INK, Letters, PANEL, PINK, Redrawn, SOFT, Size, light};
use crate::layout::{Layout, seats};
use crate::log;
use crate::menu::{Hexagon, centred, page, spot};
use crate::table::{at, seen};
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
    /// How much light there is under it.
    under: Vec4,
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
    fn new(points: &[f32], colour: LinearRgba, under: f32) -> Self {
        let mut all = [Vec4::ZERO; MOST / 4];
        for (number, point) in points.iter().enumerate() {
            all[number / 4][number % 4] = *point;
        }
        Self {
            shape: Shape {
                colour: colour.to_vec4(),
                shape: Vec4::new(WIDE, HIGH, points.len() as f32, 0.0),
                under: Vec4::splat(under),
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
        .spawn((Redrawn, page(Vec2::new(1300.0, HEIGHT), 8)))
        .with_children(|page| {
            let colour = if ending.won { INK } else { PINK };
            page.spawn((spot(108.0, 52.0), Pickable::IGNORE))
                .with_child(l.text(ending.title, Size::Name, colour));
            page.spawn((spot(LEFT, 196.0), Pickable::IGNORE))
                .with_child(l.text(how.unwrap_or(&ending.detail), Size::Title, INK));
            if let Some(story) = &table.story {
                page.spawn((
                    Node {
                        column_gap: px(14),
                        ..spot(LEFT, 258.0)
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|tabs| {
                    for (words, wide, chart) in [
                        ("Chance of winning", 220.0, Chart::Chance),
                        ("Credits", 220.0, Chart::Credits),
                        ("Log", 220.0, Chart::Log),
                    ] {
                        let pick = Pick::Go(Go::Chart(chart));
                        pen.choice(tabs, words, chart == table.chart, wide, pick);
                    }
                });
                let mut brush = Brush {
                    theme: *theme,
                    graphs: &mut graphs,
                    hexagons: &mut hexagons,
                };
                match table.chart {
                    Chart::Chance => chance(page, story, l, &mut brush),
                    Chart::Credits => credits(page, story, l, &mut brush),
                    Chart::Log => log::rounds(page, story, l, *theme),
                }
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
                let (main, others): (_, &[_]) = if table.tried_out {
                    let back = ("Back to the test", Pick::Go(Go::Trial));
                    (back, &[("See the table", Look::Dark, Go::Table)])
                } else {
                    let others = &[
                        ("Change decks", Look::Other, Go::Matchup),
                        ("See the table", Look::Dark, Go::Table),
                        ("Home", Look::Dark, Go::Home),
                        ("Save game file", Look::Dark, Go::KeepGame),
                    ];
                    (("Rematch", Pick::Rematch), others)
                };
                pen.wide_key(keys, main.0, None, Look::Main, size, main.1);
                for &(words, look, to) in others {
                    pen.key(keys, words, &[], look, Some(Pick::Go(to)));
                }
            });
        });
    let Some(story) = &table.story else { return };
    let scene = &table.scene;
    let sides = seats(
        table.on,
        scene.you,
        |side| Some(table.identity(side)),
        story.won,
    );
    for (place, points, of, colour) in [
        (
            &sides[0],
            story.points.0,
            story.points_to_win.0,
            theme.accent(),
        ),
        (
            &sides[1],
            story.points.1,
            story.points_to_win.1,
            theme.accent_of(scene.you.opponent()),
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

/// How likely the player was to win.
fn chance(page: &mut ChildSpawnerCommands, story: &Story, l: &Letters, brush: &mut Brush) {
    rule(page, 0.5);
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
    brush.line(page, &chances, brush.theme.accent(), 1.0);
    let mark = |number: usize, _| chances[number + 1];
    brush.marks(page, story, Some(story.decided), l, mark);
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

/// How many credits both players had, and what became of them.
fn credits(page: &mut ChildSpawnerCommands, story: &Story, l: &Letters, brush: &mut Brush) {
    let (yours, theirs): (Vec<u32>, Vec<u32>) = story.credits().unzip();
    let top = ceiling(yours.iter().chain(&theirs).copied().max().unwrap_or(0));
    let part = |credits: u32| credits as f32 / top as f32;
    for credits in [0, top / 2, top] {
        rule(page, part(credits));
        page.spawn((
            Node {
                width: px(60),
                height: px(24),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::End,
                ..spot(LEFT - 74.0, TOP + (1.0 - part(credits)) * HIGH - 12.0)
            },
            Pickable::IGNORE,
        ))
        .with_child(l.text(&credits.to_string(), Size::Small, SOFT));
    }
    let parts = |credits: &[u32]| credits.iter().map(|credits| part(*credits)).collect();
    let heights: [Vec<f32>; 2] = [parts(&yours), parts(&theirs)];
    let they = brush.theme.you.opponent();
    let (you, them) = (brush.theme.accent(), brush.theme.accent_of(they));
    // Only yours has light under it, so that they differ in more than colour.
    brush.line(page, &heights[1], them, 0.0);
    brush.line(page, &heights[0], you, 1.0);
    brush.marks(page, story, None, l, |number, yours| {
        heights[usize::from(!yours)][number + 1]
    });
    let ends = [yours, theirs].map(|credits| credits.last().copied().unwrap_or(0));
    let places = apart(ends.map(|credits| (1.0 - part(credits)) * HIGH));
    for ((who, colour), (credits, place)) in [("You", you), (name_of(they), them)]
        .into_iter()
        .zip(ends.into_iter().zip(places))
    {
        page.spawn((
            Reached(1.0),
            Visibility::Hidden,
            Node {
                height: px(NAME),
                align_items: AlignItems::Center,
                column_gap: px(7),
                ..spot(LEFT + WIDE + 26.0, TOP + place - NAME / 2.0)
            },
            Pickable::IGNORE,
        ))
        .with_children(|name| {
            name.spawn((
                Node {
                    width: px(12),
                    height: px(12),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(light(colour)),
                Pickable::IGNORE,
            ));
            let words = format!("{who} {credits}");
            name.spawn((l.text(&words, Size::Words, INK), TextLayout::no_wrap()));
        });
    }
    breakdown(page, story, name_of(they), l);
}

/// What a side is called.
pub const fn name_of(side: Side) -> &'static str {
    match side {
        Side::Runner => "Runner",
        Side::Corp => "Corp",
    }
}

/// How many credits the top of the chart stands for, if this is the most anyone
/// had.
fn ceiling(most: u32) -> u32 {
    most.max(1).next_multiple_of(10)
}

/// How high the name at the end of a line is.
const NAME: f32 = 28.0;

/// These two places, moved away from each other if names there would overlap.
fn apart([a, b]: [f32; 2]) -> [f32; 2] {
    let missing = NAME - (a - b).abs();
    if missing <= 0.0 {
        return [a, b];
    }
    let away = if a <= b {
        missing / 2.0
    } else {
        -missing / 2.0
    };
    [a - away, b + away]
}

/// Both players' totals, and where the player's credits came from and went.
fn breakdown(page: &mut ChildSpawnerCommands, story: &Story, other: &str, l: &Letters) {
    /// How many lines each list has.
    const LINES: usize = 5;
    let (you, them) = &story.money;
    let turns = story.turns.len() as f32;
    let each = |credits: u32| format!("{:.1}", credits as f32 / turns);
    let totals = [
        (
            "Gained",
            you.gained().to_string(),
            them.gained().to_string(),
        ),
        (
            "Spent or lost",
            you.spent().to_string(),
            them.spent().to_string(),
        ),
        ("Gained per turn", each(you.gained()), each(them.gained())),
    ];
    let others = |others| format!("{others} others");
    let lists = [
        ("Where yours came from", largest(&you.from, LINES, others)),
        (
            "Where yours went",
            largest(&you.to, LINES, |_| "Everything else".to_owned()),
        ),
    ];
    let column = |wide: f32| {
        (
            Node {
                width: px(wide),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            Pickable::IGNORE,
        )
    };
    let line = |lines: &mut ChildSpawnerCommands, name: &str, soft: bool, numbers: &[&str]| {
        lines
            .spawn((
                Node {
                    height: px(26),
                    align_items: AlignItems::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|line| {
                line.spawn((
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_child((l.text(name, Size::Words, SOFT), TextLayout::no_wrap()));
                for number in numbers {
                    line.spawn((
                        Node {
                            width: px(64),
                            justify_content: JustifyContent::End,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_child(l.text(
                        number,
                        Size::Words,
                        if soft { SOFT } else { INK },
                    ));
                }
            });
    };
    page.spawn((
        Node {
            column_gap: px(56),
            ..spot(LEFT, 690.0)
        },
        Pickable::IGNORE,
    ))
    .with_children(|columns| {
        columns.spawn(column(290.0)).with_children(|lines| {
            line(lines, "", true, &["You", other]);
            for (name, yours, theirs) in &totals {
                line(lines, name, false, &[yours, theirs]);
            }
        });
        for (title, shares) in &lists {
            columns.spawn(column(330.0)).with_children(|lines| {
                lines
                    .spawn((
                        Node {
                            height: px(26),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_child(l.text(title, Size::Words, INK));
                if shares.is_empty() {
                    line(lines, "Nothing at all", false, &[]);
                }
                for (name, credits) in shares {
                    line(lines, name, false, &[&credits.to_string()]);
                }
            });
        }
    });
}

/// A thin line across the chart, this far up.
fn rule(page: &mut ChildSpawnerCommands, up: f32) {
    page.spawn((
        Node {
            width: px(WIDE),
            height: px(2),
            ..spot(LEFT, TOP + (1.0 - up) * HIGH - 1.0)
        },
        BackgroundColor(Color::WHITE.with_alpha(0.16)),
        Pickable::IGNORE,
    ));
}

/// Draws lines and what is on them.
struct Brush<'a> {
    theme: Theme,
    graphs: &'a mut Assets<Graph>,
    hexagons: &'a mut Assets<Hexagon>,
}

impl Brush<'_> {
    /// A line through these points, from 0 to 1, with this much light under it.
    fn line(
        &mut self,
        page: &mut ChildSpawnerCommands,
        points: &[f32],
        colour: LinearRgba,
        under: f32,
    ) {
        let graph = Graph::new(&thinned(points), colour, under);
        page.spawn((
            Drawing(0.0),
            MaterialNode(self.graphs.add(graph)),
            Node {
                width: px(WIDE + 2.0 * GLOW),
                height: px(HIGH + 2.0 * GLOW),
                ..spot(LEFT - GLOW, TOP - GLOW)
            },
            Pickable::IGNORE,
        ));
    }

    /// Who got points where, and the turn that decided it. `height` says how far
    /// up the mark of a turn is, for the player or for their opponent.
    fn marks(
        &mut self,
        page: &mut ChildSpawnerCommands,
        story: &Story,
        decided: Option<usize>,
        l: &Letters,
        height: impl Fn(usize, bool) -> f32,
    ) {
        /// How far a mark reaches from its middle.
        const REACH: f32 = 20.0;
        let they = self.theme.you.opponent();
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
        let mut labels: Vec<Rect> = Vec::new();
        // With a line for each of them, a mark is on that of whoever got the points.
        let named = decided.is_some();
        for (number, turn) in story.turns.iter().enumerate() {
            let (yours, theirs) = turn.points;
            let decided = decided == Some(number);
            if !decided && yours <= 0 && theirs <= 0 {
                continue;
            }
            let along = (number + 1) as f32 / story.turns.len() as f32;
            let up = height(number, yours > 0);
            let middle = Vec2::new(along * WIDE, (1.0 - up) * HIGH);
            page.spawn((
                Reached(along),
                Visibility::Hidden,
                Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    width: px(0),
                    height: px(0),
                    ..spot(LEFT + middle.x, TOP + middle.y)
                },
                Pickable::IGNORE,
            ))
            .with_children(|mark| {
                if decided {
                    mark.spawn(round(58.0, 3.0, PANEL.with_alpha(0.5)));
                }
                if yours <= 0 && theirs <= 0 {
                    mark.spawn(round(24.0, 0.0, Color::WHITE));
                    return;
                }
                let look = if yours > 0 {
                    self.theme.accent()
                } else {
                    self.theme.accent_of(they)
                };
                mark.spawn((
                    MaterialNode(
                        self.hexagons
                            .add(Hexagon::filled(look, REACH, l.agenda.clone())),
                    ),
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
                .with_child(l.symbol(
                    &l.agenda,
                    25.0,
                    Color::srgb(0.03, 0.03, 0.08),
                ));
                // What the player got stands above it, and what their opponent got below, unless
                // there is no room there.
                let below = if up < 0.15 && yours <= 0 { -46.0 } else { 46.0 };
                for (who, points, up) in [("You", yours, -46.0), (name_of(they), theirs, below)] {
                    if points > 0 {
                        let words = if named || (yours > 0 && theirs > 0) {
                            format!("{who} +{points}")
                        } else {
                            format!("+{points}")
                        };
                        let up = clear_of(&mut labels, middle, up, words.len());
                        mark.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                ..default()
                            },
                            UiTransform::from_translation(Val2::px(0.0, up)),
                            Pickable::IGNORE,
                        ))
                        .with_child((l.text(&words, Size::Small, INK), TextLayout::no_wrap()));
                    }
                }
            });
        }
    }
}

/// How far up or down from the middle of its mark a label with this many letters
/// goes to be clear of those before it: this far, or else further out.
fn clear_of(before: &mut Vec<Rect>, middle: Vec2, mut up: f32, letters: usize) -> f32 {
    let size = Vec2::new(letters as f32 * 9.0 + 6.0, 20.0);
    loop {
        let place = Rect::from_center_size(middle + Vec2::new(0.0, up), size);
        if before.iter().all(|it| it.intersect(place).is_empty()) {
            before.push(place);
            return up;
        }
        up += up.signum() * 4.0;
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
    let key = Layout::of(pen.theme.you).key;
    commands
        .spawn(centred(at(key.x, key.y, 0.0)))
        .with_children(|spot| {
            let back = Some(Pick::Go(Go::Result));
            pen.key(spot, "Result", &[], Look::Main, back);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_at_the_ends_of_lines_never_overlap() {
        assert_eq!(apart([10.0, 90.0]), [10.0, 90.0]);
        assert_eq!(apart([50.0, 50.0]), [36.0, 64.0]);
        assert_eq!(apart([60.0, 50.0]), [69.0, 41.0]);
    }

    #[test]
    fn labels_of_agendas_stolen_close_together_never_overlap() {
        let mut before = Vec::new();
        let alone = clear_of(&mut before, Vec2::new(100.0, 50.0), -46.0, 6);
        assert_eq!(alone, -46.0);
        // The next turn is close by, and the one after is not.
        let close = clear_of(&mut before, Vec2::new(130.0, 50.0), -46.0, 6);
        assert!(close <= -66.0);
        let far = clear_of(&mut before, Vec2::new(300.0, 50.0), -46.0, 6);
        assert_eq!(far, -46.0);
    }

    #[test]
    fn the_top_of_the_chart_is_a_round_number() {
        assert_eq!([0, 9, 10, 11, 64].map(ceiling), [10, 10, 10, 20, 70]);
    }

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
