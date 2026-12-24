//! The numbers of both sides, each in a console beside its portrait. Both read
//! the same way: credits first, then how close that side is to winning, then
//! whatever else it has. A number in a key can be clicked. Any other can't.

use bevy::prelude::*;

use crate::choices::{Look, Pen};
use crate::counters::{Control, control_with};
use crate::game::Table;
use crate::hud::{
    CoreDamage, INK, LIME, Letters, PANEL, Pin, RED, Redrawn, SOFT, SPENT, Size, WARNING, light,
};
use crate::layout::{CONSOLE, CORP_CONSOLE};
use crate::table::{TEAL, at};

const WIDTH: f32 = 304.0;
const CORP_WIDTH: f32 = 152.0;

pub fn draw(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    corp(commands, table, pen);
    runner(commands, table, busy, pen);
}

/// Something counted, under its name.
struct Stat<'a> {
    name: &'a str,
    symbol: &'a Handle<Image>,
    count: u32,
    /// How many there can be, or are needed.
    of: Option<u32>,
    colour: Color,
}

impl Stat<'_> {
    fn show(&self, parent: &mut ChildSpawnerCommands, l: &Letters) -> Entity {
        let node = Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            row_gap: px(3),
            ..default()
        };
        let mut stat = parent.spawn((node, UiTransform::default(), Pickable::IGNORE));
        stat.with_children(|stat| {
            stat.spawn((l.text(self.name, Size::Small, SOFT), TextLayout::no_wrap()));
            stat.spawn(row(6.0)).with_children(|row| {
                row.spawn(l.symbol(self.symbol, 22.0, self.colour));
                row.spawn(l.text(&self.count.to_string(), Size::Figure, INK));
                if let Some(of) = self.of {
                    row.spawn(l.text(&format!("/ {of}"), Size::Words, SOFT));
                }
            });
            // One light for each, so that it can be read without the number.
            stat.spawn(row(3.0)).with_children(|lights| {
                for i in 0..self.of.unwrap_or_default() {
                    let on = i < self.count;
                    lights.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: px(5),
                            ..default()
                        },
                        BackgroundColor(if on { self.colour } else { SPENT }),
                        Pickable::IGNORE,
                    ));
                }
            });
        });
        stat.id()
    }
}

fn corp(commands: &mut Commands, table: &Table, pen: &Pen) {
    let board = &table.scene.board;
    let colour = light(pen.theme.corp.accent);
    let l = pen.letters;
    commands
        .spawn(panel(CORP_CONSOLE, CORP_WIDTH, colour))
        .with_children(|console| {
            console.spawn(row(9.0)).with_children(|row| {
                row.spawn(l.symbol(&l.credit, 30.0, INK));
                row.spawn(l.text(&board.credits.to_string(), Size::Purse, INK));
            });
            let points = Stat {
                name: "Points",
                symbol: &l.agenda,
                count: board.points,
                of: Some(board.points_to_win),
                colour,
            };
            points.show(console, l);
            // The game has no symbol for this.
            if board.bad_publicity > 0 {
                let publicity = format!("{} bad publicity", board.bad_publicity);
                console.spawn(l.text(&publicity, Size::Small, WARNING));
            }
        });
}

fn runner(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    let scene = &table.scene;
    let colour = light(pen.theme.runner.clicks);
    let costs = |control: Control| {
        let number = control.option(table).filter(|_| !busy)?;
        Some(table.options()[number].costs.as_slice())
    };
    commands
        .spawn(panel(CONSOLE, WIDTH, colour))
        .with_children(|console| {
            let gain = costs(Control::Credits);
            let look = if gain.is_some() {
                Look::Other
            } else {
                Look::Dark
            };
            pen.counter(console, Control::Credits, look, 54.0, |key, l| {
                key.spawn(row(9.0)).with_children(|row| {
                    row.spawn(l.symbol(&l.credit, 30.0, INK));
                    row.spawn(l.text(&scene.credits.to_string(), Size::Purse, INK));
                    if scene.run_credits > 0 {
                        let more = format!("+{}", scene.run_credits);
                        row.spawn(l.text(&more, Size::Figure, LIME));
                    }
                });
                offer(key, "+1 for", gain, l);
            });

            let l = pen.letters;
            let side_by_side = Node {
                column_gap: px(12),
                ..default()
            };
            let mut stats = console.spawn((side_by_side, Pickable::IGNORE));
            stats.with_children(|stats| {
                let points = Stat {
                    name: "Points",
                    symbol: &l.agenda,
                    count: scene.points,
                    of: Some(scene.points_to_win),
                    colour,
                };
                points.show(stats, l);
                let (used, limit) = scene.memory;
                let memory = Stat {
                    name: "Memory",
                    symbol: &l.memory,
                    count: used,
                    of: Some(limit),
                    colour: light(TEAL),
                };
                let memory = memory.show(stats, l);
                control_with(stats.commands_mut(), memory, Control::Memory);
                if scene.core_damage > 0 {
                    let core = Stat {
                        name: "Core damage",
                        symbol: &l.core,
                        count: scene.core_damage,
                        of: None,
                        colour: RED,
                    };
                    let core = core.show(stats, l);
                    stats.commands_mut().entity(core).insert(CoreDamage);
                    control_with(stats.commands_mut(), core, Control::CoreDamage);
                }
            });

            if scene.tags > 0 {
                let remove = costs(Control::Tag);
                let (look, colour) = match remove {
                    Some(_) => (Look::Warning, INK),
                    None => (Look::Dark, WARNING),
                };
                pen.counter(console, Control::Tag, look, 36.0, |key, l| {
                    let tags = match scene.tags {
                        1 => "1 tag".to_owned(),
                        tags => format!("{tags} tags"),
                    };
                    key.spawn(l.text(&tags, Size::Strong, colour));
                    offer(key, "\u{2212}1 for", remove, l);
                });
            }
        });
}

/// What pressing a key does to its number, and for what.
fn offer(key: &mut ChildSpawnerCommands, does: &str, costs: Option<&[(u32, &str)]>, l: &Letters) {
    let Some(costs) = costs else { return };
    key.spawn(row(5.0)).with_children(|row| {
        row.spawn(l.text(does, Size::Small, INK));
        l.costs(row, costs, Size::Words, INK);
    });
}

/// Dark, with a bar of light at its left, like every line that can be picked.
fn panel(corner: Vec2, width: f32, colour: Color) -> impl Bundle {
    (
        Redrawn,
        Pin(at(corner.x, corner.y, 0.0)),
        Node {
            position_type: PositionType::Absolute,
            width: px(width),
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(11), px(8)),
            border: UiRect::left(px(4)),
            row_gap: px(6),
            ..default()
        },
        BackgroundColor(PANEL.with_alpha(0.93)),
        BorderColor::all(colour),
        Pickable::IGNORE,
    )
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
