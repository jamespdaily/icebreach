//! The numbers of both sides. What each has comes out from behind its portrait:
//! credits, and under them how close it is to winning and whatever else it has.
//! The clicks that are left are over the key that ends the turn.

use bevy::prelude::*;

use crate::choices::{Cut, Look, Pen, fading};
use crate::counters::{Control, control_with};
use crate::game::Table;
use crate::hud::{
    CoreDamage, INK, LIME, Letters, PANEL, Pin, RED, Redrawn, SOFT, Size, WARNING, light,
};
use crate::layout::{CLICKS, CONSOLE, CORP_CONSOLE, Grip, TAGGED};
use crate::table::{TEAL, at};

const CREDITS: Vec2 = Vec2::new(272.0, 60.0);
const CORP_CREDITS: Vec2 = Vec2::new(172.0, 54.0);
const TAGS: Vec2 = Vec2::new(188.0, 40.0);
const CLICK: Vec2 = Vec2::new(48.0, 42.0);
/// How many clicks a turn has. Those that were spent are still shown, dark.
const RUNNER_CLICKS: u32 = 4;
const CORP_CLICKS: u32 = 3;

pub fn draw(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    corp(commands, table, pen);
    runner(commands, table, busy, pen);
    if table.scene.tags > 0 {
        tagged(commands, table, busy, pen);
    }
    if Grip::of(&table.scene) != Grip::Laid {
        clicks(commands, table, pen);
    }
}

fn corp(commands: &mut Commands, table: &Table, pen: &mut Pen) {
    let board = &table.scene.board;
    let accent = pen.theme.corp.accent;
    commands
        .spawn(beside(CORP_CONSOLE, AlignItems::End))
        .insert(UiTransform::from_translation(Val2::percent(-100.0, 0.0)))
        .with_children(|console| {
            // Dark enough for white to be read on any faction's colour.
            let look = Look::Plain(accent * 0.45);
            pen.shape(
                console,
                None,
                look,
                Cut::ToTheLeft,
                CORP_CREDITS,
                |blade, l| {
                    blade.spawn(row(9.0)).with_children(|row| {
                        row.spawn(l.symbol(&l.credit, 32.0, INK));
                        row.spawn(l.text(&board.credits.to_string(), Size::Purse, INK));
                    });
                },
            );
            let l = pen.letters;
            let mut line = console.spawn(row(0.0));
            line.insert(line_node(CORP_CREDITS.x, JustifyContent::End));
            line.insert(fading_to_the_left());
            line.with_children(|line| {
                let of = Some(board.points_to_win);
                let points = stat(line, &l.agenda, board.points, of, light(accent), l);
                control_with(line.commands_mut(), points, Control::CorpPoints);
            });
            // The game has no symbol for this.
            if board.bad_publicity > 0 {
                let mut line = console.spawn(row(0.0));
                line.insert(line_node(CORP_CREDITS.x, JustifyContent::End));
                line.insert(fading_to_the_left());
                line.with_children(|line| {
                    let publicity = format!("{} bad publicity", board.bad_publicity);
                    line.spawn((
                        l.text(&publicity, Size::Small, WARNING),
                        TextLayout::no_wrap(),
                    ));
                });
            }
        });
}

fn runner(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    let scene = &table.scene;
    let usable = !busy && Control::Credits.option(table).is_some();
    commands
        .spawn(beside(CONSOLE, AlignItems::Start))
        .with_children(|console| {
            let look = if usable { Look::Other } else { Look::Dark };
            let control = Some(Control::Credits);
            pen.shape(
                console,
                control,
                look,
                Cut::ToTheRight,
                CREDITS,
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
                            blade.spawn(row(10.0)).with_children(|row| {
                                row.spawn(l.symbol(&l.credit, 36.0, INK));
                                row.spawn(l.text(&scene.credits.to_string(), Size::Purse, INK));
                                if scene.run_credits > 0 {
                                    let more = format!("+{}", scene.run_credits);
                                    row.spawn(l.text(&more, Size::Figure, LIME));
                                }
                            });
                            if usable {
                                blade.spawn(l.text("+1", Size::Figure, INK));
                            }
                        });
                },
            );

            let l = pen.letters;
            let mut line = console.spawn(row(20.0));
            line.insert(line_node(CREDITS.x + 60.0, JustifyContent::Start));
            line.insert(fading(PANEL, 0.86));
            line.with_children(|line| {
                let colour = light(pen.theme.runner.clicks);
                let of = Some(scene.points_to_win);
                let points = stat(line, &l.agenda, scene.points, of, colour, l);
                control_with(line.commands_mut(), points, Control::Points);
                let (used, limit) = scene.memory;
                let memory = stat(line, &l.memory, used, Some(limit), light(TEAL), l);
                control_with(line.commands_mut(), memory, Control::Memory);
                if scene.core_damage > 0 {
                    let core = stat(line, &l.core, scene.core_damage, None, RED, l);
                    line.commands_mut().entity(core).insert(CoreDamage);
                    control_with(line.commands_mut(), core, Control::CoreDamage);
                }
            });
        });
}

/// A strip across the Runner's portrait: the Corp knows who they are.
fn tagged(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    let usable = !busy && Control::Tag.option(table).is_some();
    let look = if usable { Look::Warning } else { Look::Warned };
    commands
        .spawn((
            Redrawn,
            Pin(at(TAGGED.x, TAGGED.y, 0.0)),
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
    let (left, usual, colour) = if scene.runners_turn {
        (scene.clicks, RUNNER_CLICKS, pen.theme.runner.clicks)
    } else {
        (scene.board.clicks, CORP_CLICKS, pen.theme.corp.accent)
    };
    commands
        .spawn((
            Redrawn,
            Pin(at(CLICKS.x, CLICKS.y, 0.0)),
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
                let (look, ink) = if i < left {
                    (Look::Plain(colour * 0.8), INK)
                } else {
                    (Look::Dark, SOFT.with_alpha(0.35))
                };
                pen.shape(clicks, None, look, Cut::Pointed, CLICK, |click, l| {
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
    line.spawn((row(6.0), UiTransform::default()))
        .with_children(|stat| {
            stat.spawn(l.symbol(symbol, 26.0, colour));
            stat.spawn(row(1.0)).with_children(|numbers| {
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

fn row(gap: f32) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(gap),
            ..default()
        },
        Pickable::IGNORE,
    )
}
