//! The numbers of both sides. What each has comes out from behind its portrait:
//! credits, and under them how close it is to winning and whatever else it has.
//! The clicks that are left are under the player's, and draw a card. Tags, core
//! damage and bad publicity stand apart from the numbers, each in words.

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::show::Scene;
use icebreach_play::text::count;

use crate::choices::{Cut, Line, Look, Pen, column, fading};
use crate::counters::{Control, control_with};
use crate::game::Table;
use crate::hud::{
    CoreDamage, INK, LIME, Letters, PANEL, Pin, RED, Redrawn, SOFT, Size, WARNING, light,
    side_by_side,
};
use crate::layout::{Grip, is_troubled};
use crate::table::{TEAL, at};
use crate::theme::Theme;

/// As far as the clicks reach, and clear of the agendas.
const CREDITS: Vec2 = Vec2::new(214.0, 60.0);
const CLICK: Vec2 = Vec2::new(48.0, 42.0);
/// How many clicks a turn has. Those that were spent are still shown, dark.
const RUNNER_CLICKS: u32 = 4;
const CORP_CLICKS: u32 = 3;

pub fn draw(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    // Before the game begins both sides have the same.
    if Grip::of(&table.scene) == Grip::Laid {
        return;
    }
    for side in [table.you(), table.you().opponent()] {
        console(commands, table, side, busy, pen);
        if is_troubled(&table.scene, side) {
            troubles(commands, table, side, busy, pen);
        }
    }
    clicks(commands, table, pen);
}

/// What a side has. Clicking the player's credits gains another; the opponent's are
/// only there to be read.
fn console(commands: &mut Commands, table: &Table, side: Side, busy: bool, pen: &mut Pen) {
    let yours = side == table.you();
    let usable = yours && !busy && Control::Credits.option(table).is_some();
    let glow = Look::glow_beside(CREDITS.y);
    let look = if usable { Look::Other } else { Look::Dark };
    let edge = light(pen.theme.accent_of(side));
    let scene = &table.scene;
    commands
        .spawn(beside(table.layout().corner(side).console))
        .with_children(|console| {
            pen.shape(
                console,
                yours.then_some(Control::Credits),
                look,
                Cut::ToTheRight,
                CREDITS,
                |blade, l| {
                    // Whose they are, where the blade is as dark as the other one.
                    if !usable {
                        blade.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(glow),
                                width: px(5),
                                height: px(CREDITS.y),
                                ..default()
                            },
                            BackgroundColor(edge),
                            Pickable::IGNORE,
                        ));
                    }
                    blade
                        .spawn((
                            Node {
                                width: percent(100),
                                padding: UiRect::new(px(20), px(34), px(0), px(0)),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::SpaceBetween,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|blade| {
                            blade
                                .spawn(side_by_side(10.0, Node::default()))
                                .with_children(|row| purse(row, scene, side, l));
                            if usable {
                                blade
                                    .spawn(side_by_side(4.0, Node::default()))
                                    .with_children(|row| {
                                        row.spawn(l.symbol(&l.click, 20.0, INK));
                                        row.spawn(l.text("+1", Size::Strong, INK));
                                    });
                            }
                        });
                },
            );

            let l = pen.letters;
            let mut line = console.spawn(side_by_side(
                20.0,
                Node {
                    min_width: px(CREDITS.x),
                    padding: UiRect::new(px(20), px(20), px(4), px(4)),
                    ..default()
                },
            ));
            line.insert(fading(PANEL, 0.86));
            line.with_children(|line| {
                stats(line, table, side, &pen.theme, l);
            });
        });
}

/// The credits of a side, and in lime what the Runner has only for the run.
fn purse(row: &mut ChildSpawnerCommands, scene: &Scene, side: Side, l: &Letters) {
    row.spawn(l.symbol(&l.credit, 36.0, INK));
    row.spawn(l.text(&credits(scene, side).to_string(), Size::Purse, INK));
    if side == Side::Runner && scene.run_credits > 0 {
        let extra = format!("+{}", scene.run_credits);
        row.spawn(l.text(&extra, Size::Figure, LIME));
    }
}

pub fn credits(scene: &Scene, side: Side) -> u32 {
    match side {
        Side::Runner => scene.credits,
        Side::Corp => scene.board.credits,
    }
}

/// How close a side is to winning, and how much memory the Runner uses.
fn stats(line: &mut ChildSpawnerCommands, table: &Table, side: Side, theme: &Theme, l: &Letters) {
    let scene = &table.scene;
    if side == Side::Corp {
        let board = &scene.board;
        let (of, colour) = (board.points_to_win, light(theme.corp.accent));
        let points = stat(line, &l.agenda, board.points, of, colour, l);
        ring(line, points, table, side);
        control_with(line.commands_mut(), points, Control::CorpPoints);
        return;
    }
    let (of, colour) = (scene.points_to_win, light(theme.runner.clicks));
    let points = stat(line, &l.agenda, scene.points, of, colour, l);
    control_with(line.commands_mut(), points, Control::Points);
    ring(line, points, table, side);
    let (used, limit) = scene.memory;
    let memory = stat(line, &l.memory, used, limit, light(TEAL), l);
    control_with(line.commands_mut(), memory, Control::Memory);
}

/// Marks the points that the goal of a lesson was about.
fn ring(line: &mut ChildSpawnerCommands, points: Entity, table: &Table, side: Side) {
    if side == table.you() && table.outcome().is_some_and(|outcome| outcome.learned) {
        let ring = Outline::new(px(2), px(6), LIME);
        line.commands_mut().entity(points).insert(ring);
    }
}

/// What is wrong with a side, a plate for each. The player's are under their
/// clicks, and the opponent's over their credits.
fn troubles(commands: &mut Commands, table: &Table, side: Side, busy: bool, pen: &Pen) {
    let (scene, layout, l) = (&table.scene, table.layout(), pen.letters);
    let (spot, by) = if side == table.you() {
        (layout.troubles(), Val2::percent(0.0, -50.0))
    } else {
        let console = layout.corner(side).console;
        (console + Vec2::Y * 0.06, Val2::percent(0.0, -100.0))
    };
    commands
        .spawn((
            Redrawn,
            Pin(at(spot.x, spot.y, 0.0)),
            side_by_side(
                8.0,
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
            ),
            UiTransform::from_translation(by),
        ))
        .with_children(|plates| {
            if side == Side::Corp {
                // Nothing can be done about it, and nothing more is there to say.
                let publicity = format!("{} bad publicity", scene.board.bad_publicity);
                trouble(plates, &publicity, WARNING, l);
                return;
            }
            if scene.tags > 0 {
                let tags = trouble(plates, &count(scene.tags as usize, "tag"), WARNING, l);
                control_with(plates.commands_mut(), tags, Control::Tag);
                let remove = Control::Tag.option(table).filter(|_| !busy);
                if let Some(number) = remove {
                    let costs = &table.options()[number].costs;
                    let behind = (WARNING.mix(&PANEL, 0.62), 1.0);
                    let mut plate = plates.commands_mut().entity(tags);
                    plate
                        .insert((
                            Line::new(WARNING, behind),
                            fading(behind.0, behind.1),
                            Outline::new(px(1), px(0), WARNING.with_alpha(0.7)),
                        ))
                        .with_children(|plate| {
                            plate.spawn((
                                Node {
                                    width: px(1),
                                    height: px(18),
                                    margin: UiRect::horizontal(px(4)),
                                    ..default()
                                },
                                BackgroundColor(INK.with_alpha(0.4)),
                                Pickable::IGNORE,
                            ));
                            plate.spawn(l.text("Remove", Size::Small, INK));
                            l.costs(plate, costs, Size::Small, INK);
                        });
                }
            }
            if scene.core_damage > 0 {
                let core = format!("{} core damage", scene.core_damage);
                let core = trouble(plates, &core, RED, l);
                plates.commands_mut().entity(core).insert(CoreDamage);
                control_with(plates.commands_mut(), core, Control::CoreDamage);
            }
        });
}

/// One thing that is wrong, in words.
fn trouble(plates: &mut ChildSpawnerCommands, says: &str, colour: Color, l: &Letters) -> Entity {
    let node = Node {
        height: px(36),
        padding: UiRect::horizontal(px(12)),
        border: UiRect::left(px(5)),
        flex_shrink: 0.0,
        ..default()
    };
    plates
        .spawn((
            side_by_side(6.0, node),
            BorderColor::all(colour),
            BackgroundColor(PANEL),
            UiTransform::default(),
        ))
        .with_children(|plate| {
            plate.spawn((l.text(says, Size::Words, INK), TextLayout::no_wrap()));
        })
        .id()
}

/// The clicks of whoever's turn it is.
fn clicks(commands: &mut Commands, table: &Table, pen: &mut Pen) {
    let scene = &table.scene;
    let spot = table.layout().clicks();
    let left = scene.clicks_left();
    let (usual, colour) = if scene.runners_turn {
        (RUNNER_CLICKS, pen.theme.runner.clicks)
    } else {
        (CORP_CLICKS, pen.theme.corp.accent)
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
            UiTransform::from_translation(Val2::percent(0.0, -50.0)),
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

/// Something counted, of how many there can be or are needed.
fn stat(
    line: &mut ChildSpawnerCommands,
    symbol: &Handle<Image>,
    count: u32,
    of: u32,
    colour: Color,
    l: &Letters,
) -> Entity {
    line.spawn((side_by_side(6.0, Node::default()), UiTransform::default()))
        .with_children(|stat| {
            stat.spawn(l.symbol(symbol, 26.0, colour));
            stat.spawn(side_by_side(1.0, Node::default()))
                .with_children(|numbers| {
                    numbers.spawn(l.text(&count.to_string(), Size::Figure, INK));
                    numbers.spawn(l.text(&format!("/{of}"), Size::Words, SOFT));
                });
        })
        .id()
}

/// What comes out from behind a portrait at this point.
fn beside(spot: Vec2) -> impl Bundle {
    (
        Redrawn,
        Pin(at(spot.x, spot.y, 0.0)),
        Node {
            position_type: PositionType::Absolute,
            ..column(AlignItems::Start, 4.0)
        },
        Pickable::IGNORE,
    )
}
