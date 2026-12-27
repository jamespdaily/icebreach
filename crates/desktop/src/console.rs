//! The numbers of both sides. What each has comes out from behind its portrait:
//! credits, and under them how close it is to winning and whatever else it has.
//! The clicks that are left are beside the player's credits, and draw a card.

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::show::Scene;

use crate::choices::{Cut, Look, Pen, fading};
use crate::counters::{Control, control_with};
use crate::game::Table;
use crate::hud::{
    CoreDamage, INK, LIME, Letters, PANEL, Pin, RED, Redrawn, SOFT, Size, WARNING, light,
    side_by_side,
};
use crate::layout::Grip;
use crate::table::{TEAL, at};
use crate::theme::Theme;

const NEAR_CREDITS: Vec2 = Vec2::new(272.0, 60.0);
const FAR_CREDITS: Vec2 = Vec2::new(172.0, 54.0);
const TAGS: Vec2 = Vec2::new(188.0, 40.0);
const CLICK: Vec2 = Vec2::new(48.0, 42.0);
/// How many clicks a turn has. Those that were spent are still shown, dark.
const RUNNER_CLICKS: u32 = 4;
const CORP_CLICKS: u32 = 3;

pub fn draw(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    let you = table.you();
    far(commands, table, you.opponent(), pen);
    near(commands, table, you, busy, pen);
    if table.scene.tags > 0 {
        tagged(commands, table, busy, pen);
    }
    if Grip::of(&table.scene) != Grip::Laid {
        clicks(commands, table, pen);
    }
}

/// What the opponent has, which is only there to be read.
fn far(commands: &mut Commands, table: &Table, side: Side, pen: &mut Pen) {
    let scene = &table.scene;
    let accent = pen.theme.accent_of(side);
    commands
        .spawn(beside(table.layout().corner(side).console, AlignItems::End))
        .insert(UiTransform::from_translation(Val2::percent(-100.0, 0.0)))
        .with_children(|console| {
            // Dark enough for white to be read on any faction's colour.
            let look = Look::Plain(accent * 0.45);
            pen.shape(
                console,
                None,
                look,
                Cut::ToTheLeft,
                FAR_CREDITS,
                |blade, l| {
                    blade
                        .spawn(side_by_side(9.0, Node::default()))
                        .with_children(|row| {
                            purse(row, scene, side, 32.0, INK, l);
                        });
                },
            );
            let l = pen.letters;
            let mut line = console.spawn(side_by_side(16.0, Node::default()));
            line.insert(line_node(FAR_CREDITS.x, JustifyContent::End));
            line.insert(fading_to_the_left());
            line.with_children(|line| stats(line, table, side, &pen.theme, l));
            if side == Side::Corp && scene.board.bad_publicity > 0 {
                let mut line = console.spawn(side_by_side(0.0, Node::default()));
                line.insert(line_node(FAR_CREDITS.x, JustifyContent::End));
                line.insert(fading_to_the_left());
                line.with_children(|line| publicity(line, scene, l));
            }
        });
}

/// What the player has. Clicking the credits gains another.
fn near(commands: &mut Commands, table: &Table, side: Side, busy: bool, pen: &mut Pen) {
    let scene = &table.scene;
    let usable = !busy && Control::Credits.option(table).is_some();
    commands
        .spawn(beside(
            table.layout().corner(side).console,
            AlignItems::Start,
        ))
        .with_children(|console| {
            let look = if usable { Look::Other } else { Look::Dark };
            let control = Some(Control::Credits);
            pen.shape(
                console,
                control,
                look,
                Cut::ToTheRight,
                NEAR_CREDITS,
                |blade, l| {
                    blade
                        .spawn((
                            Node {
                                width: percent(100),
                                padding: UiRect::new(px(18), px(46), px(0), px(0)),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::SpaceBetween,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|blade| {
                            blade
                                .spawn(side_by_side(10.0, Node::default()))
                                .with_children(|row| {
                                    purse(row, scene, side, 36.0, LIME, l);
                                });
                            if usable {
                                blade.spawn(l.text("+1", Size::Figure, INK));
                            }
                        });
                },
            );

            let l = pen.letters;
            let mut line = console.spawn(side_by_side(20.0, Node::default()));
            line.insert(line_node(NEAR_CREDITS.x + 60.0, JustifyContent::Start));
            line.insert(fading(PANEL, 0.86));
            line.with_children(|line| {
                stats(line, table, side, &pen.theme, l);
                if side == Side::Corp && scene.board.bad_publicity > 0 {
                    publicity(line, scene, l);
                }
            });
        });
}

/// The credits of a side, and in this colour what the Runner has only for the run.
fn purse(
    row: &mut ChildSpawnerCommands,
    scene: &Scene,
    side: Side,
    symbol: f32,
    more: Color,
    l: &Letters,
) {
    row.spawn(l.symbol(&l.credit, symbol, INK));
    row.spawn(l.text(&credits(scene, side).to_string(), Size::Purse, INK));
    if side == Side::Runner && scene.run_credits > 0 {
        let extra = format!("+{}", scene.run_credits);
        row.spawn(l.text(&extra, Size::Figure, more));
    }
}

pub fn credits(scene: &Scene, side: Side) -> u32 {
    match side {
        Side::Runner => scene.credits,
        Side::Corp => scene.board.credits,
    }
}

/// How close a side is to winning, and whatever else is counted of it.
fn stats(line: &mut ChildSpawnerCommands, table: &Table, side: Side, theme: &Theme, l: &Letters) {
    let scene = &table.scene;
    if side == Side::Corp {
        let board = &scene.board;
        let (of, colour) = (Some(board.points_to_win), light(theme.corp.accent));
        let points = stat(line, &l.agenda, board.points, of, colour, l);
        ring(line, points, table, side);
        control_with(line.commands_mut(), points, Control::CorpPoints);
        return;
    }
    let (of, colour) = (Some(scene.points_to_win), light(theme.runner.clicks));
    let points = stat(line, &l.agenda, scene.points, of, colour, l);
    control_with(line.commands_mut(), points, Control::Points);
    ring(line, points, table, side);
    let (used, limit) = scene.memory;
    let memory = stat(line, &l.memory, used, Some(limit), light(TEAL), l);
    control_with(line.commands_mut(), memory, Control::Memory);
    if scene.core_damage > 0 {
        let core = stat(line, &l.core, scene.core_damage, None, RED, l);
        line.commands_mut().entity(core).insert(CoreDamage);
        control_with(line.commands_mut(), core, Control::CoreDamage);
    }
}

/// Marks the points that the goal of a lesson was about.
fn ring(line: &mut ChildSpawnerCommands, points: Entity, table: &Table, side: Side) {
    if side == table.you() && table.outcome().is_some_and(|outcome| outcome.learned) {
        let ring = Outline::new(px(2), px(6), LIME);
        line.commands_mut().entity(points).insert(ring);
    }
}

/// The game has no symbol for this.
fn publicity(line: &mut ChildSpawnerCommands, scene: &Scene, l: &Letters) {
    let publicity = format!("{} bad publicity", scene.board.bad_publicity);
    line.spawn((
        l.text(&publicity, Size::Small, WARNING),
        TextLayout::no_wrap(),
    ));
}

/// A strip across the Runner's portrait: the Corp knows who they are.
fn tagged(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    let spot = table.layout().tagged;
    let usable = !busy && Control::Tag.option(table).is_some();
    let look = if usable { Look::Warning } else { Look::Warned };
    commands
        .spawn((
            Redrawn,
            Pin(at(spot.x, spot.y, 0.0)),
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            UiTransform {
                translation: Val2::percent(-50.0, -50.0),
                rotation: Rot2::degrees(-9.0),
                ..default()
            },
            GlobalZIndex(1),
            Pickable::IGNORE,
        ))
        .with_children(|strip| {
            pen.shape(
                strip,
                Some(Control::Tag),
                look,
                Cut::Straight,
                TAGS,
                |strip, l| {
                    let words = match table.scene.tags {
                        1 => "TAGGED".to_owned(),
                        tags => format!("TAGGED \u{d7}{tags}"),
                    };
                    let dark = Color::srgb(0.13, 0.06, 0.0);
                    strip
                        .spawn((l.text(&words, Size::Strong, dark), TextLayout::no_wrap()))
                        .remove::<TextShadow>();
                },
            );
        });
}

/// The clicks of whoever's turn it is.
fn clicks(commands: &mut Commands, table: &Table, pen: &mut Pen) {
    let scene = &table.scene;
    let spot = table.layout().clicks;
    let (left, usual, colour) = if scene.runners_turn {
        (scene.clicks, RUNNER_CLICKS, pen.theme.runner.clicks)
    } else {
        (scene.board.clicks, CORP_CLICKS, pen.theme.corp.accent)
    };
    commands
        .spawn((
            Redrawn,
            Pin(at(spot.x, spot.y, 0.0)),
            Node {
                position_type: PositionType::Absolute,
                column_gap: px(2),
                ..default()
            },
            UiTransform::from_translation(Val2::percent(-100.0, -50.0)),
            Pickable::IGNORE,
        ))
        .with_children(|clicks| {
            for i in 0..left.max(usual) {
                let (look, ink, control) = if i < left {
                    let control = scene.yours().then_some(Control::Clicks);
                    (Look::Plain(colour * 0.8), INK, control)
                } else {
                    (Look::Dark, SOFT.with_alpha(0.35), None)
                };
                pen.shape(clicks, control, look, Cut::Pointed, CLICK, |click, l| {
                    click.spawn(l.symbol(&l.click, 26.0, ink));
                });
            }
        });
}

/// Something counted, and how many there can be or are needed.
fn stat(
    line: &mut ChildSpawnerCommands,
    symbol: &Handle<Image>,
    count: u32,
    of: Option<u32>,
    colour: Color,
    l: &Letters,
) -> Entity {
    line.spawn((side_by_side(6.0, Node::default()), UiTransform::default()))
        .with_children(|stat| {
            stat.spawn(l.symbol(symbol, 26.0, colour));
            stat.spawn(side_by_side(1.0, Node::default()))
                .with_children(|numbers| {
                    numbers.spawn(l.text(&count.to_string(), Size::Figure, INK));
                    if let Some(of) = of {
                        numbers.spawn(l.text(&format!("/{of}"), Size::Words, SOFT));
                    }
                });
        })
        .id()
}

/// What comes out from behind a portrait at this point.
fn beside(spot: Vec2, side: AlignItems) -> impl Bundle {
    (
        Redrawn,
        Pin(at(spot.x, spot.y, 0.0)),
        Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            align_items: side,
            row_gap: px(4),
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// A line of numbers under the credits.
fn line_node(width: f32, side: JustifyContent) -> Node {
    Node {
        min_width: px(width),
        padding: UiRect::axes(px(20), px(4)),
        column_gap: px(20),
        align_items: AlignItems::Center,
        justify_content: side,
        ..default()
    }
}

fn fading_to_the_left() -> BackgroundGradient {
    let stops = [(0.0, 0.0), (0.8, 24.0), (0.88, 100.0)];
    let stops = stops.map(|(dark, along)| ColorStop::percent(PANEL.with_alpha(dark), along));
    BackgroundGradient::from(LinearGradient::to_right(stops.into()))
}
