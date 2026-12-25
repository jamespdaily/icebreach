//! The log: everything both players did, in a panel during a game and round by
//! round once it is over.

use std::sync::Arc;

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::text::{Underline, UnderlineColor};
use bevy::window::PrimaryWindow;
use icebreach_engine::{DecisionKind, Side};
use icebreach_play::show::{Name, Scene};
use icebreach_play::text::count;
use icebreach_play::{Line, LogTurn, Story, Word};

use crate::choices::fading;
use crate::game::{Screen, Table};
use crate::hud::{INK, LIME, Letters, More, PANEL, PINK, SOFT, Size, light, say_card};
use crate::menu::spot;
use crate::table::{TEAL, seen};
use crate::theme::Theme;

/// A card the player could not see at the time.
const SECRET: Color = Color::srgb(1.0, 0.87, 0.50);
/// How far one notch of the wheel goes.
const NOTCH: f32 = 100.0;

/// How far across the table the panel reaches.
pub const EDGE: f32 = -4.07;

/// Whether the panel is open.
#[derive(Resource, Default)]
pub struct Opened(pub bool);

/// The card pointed at in the log, and the words that name it.
#[derive(Resource, Default)]
pub struct Pointed(Option<(Name, Entity)>);

impl Pointed {
    /// Whether it is this card.
    pub fn names(&self, card: Name) -> bool {
        self.0.is_some_and(|(name, _)| name == card)
    }
}

/// The panel, and the button that opens it.
#[derive(Component)]
pub struct Panel;

#[derive(Component)]
pub struct Button;

/// Everything there is to scroll through.
#[derive(Component)]
pub struct Scroll {
    at: f32,
    to: f32,
    /// Whether it stays at the end as more is added.
    follows: bool,
    /// The mark at the right that shows how far down it is, and what the lines go
    /// under at the top.
    marks: [Entity; 2],
}

/// What a finished game is opened at.
#[derive(Component)]
pub struct StartsHere;

/// The text of the card pointed at.
#[derive(Component)]
pub struct Told;

/// The turns as they were drawn last, with whether each was the last then.
type Drawn = Vec<(Entity, Arc<LogTurn>, bool)>;

/// Keeps the panel up to date. Only turns that have changed are drawn again.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    opened: Res<Opened>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    old: Query<Entity, Or<(With<Panel>, With<Button>)>>,
    mut list: Local<Option<Entity>>,
    mut drawn: Local<Drawn>,
    mut was_playing: Local<bool>,
) {
    let turns = table.log.turns.iter();
    let turns = turns.filter(|turn| turn.round > 0 || !turn.lines.is_empty());
    let turns: Vec<_> = turns.enumerate().collect();
    // The opening hand is laid out where the panel would be.
    let laid = table.asking() == Some(DecisionKind::Mulligan);
    let playing = table.on == Screen::Game && !laid && !turns.is_empty();
    let l = &*letters;
    if opened.is_changed() || theme.is_changed() || *was_playing != playing {
        *was_playing = playing;
        *list = None;
        drawn.clear();
        for entity in &old {
            commands.entity(entity).despawn();
        }
        if playing {
            button(&mut commands, opened.0);
        }
        if playing && opened.0 {
            *list = Some(panel(&mut commands, l));
        }
    } else if !table.is_changed() {
        return;
    }
    let Some(list) = *list else { return };
    let last = turns.len().saturating_sub(1);
    let same =
        |((_, turn, was_last), (number, now)): &(
            &(Entity, Arc<LogTurn>, bool),
            &(usize, &Arc<LogTurn>),
        )| { *was_last == (*number == last) && (Arc::ptr_eq(turn, now) || turn == *now) };
    let kept = drawn.iter().zip(&turns).take_while(same).count();
    for (entity, ..) in drawn.drain(kept..) {
        commands.entity(entity).despawn();
    }
    commands.entity(list).with_children(|list| {
        for (number, turn) in &turns[kept..] {
            let entity = one_turn(list, turn, *number == last, l, *theme);
            drawn.push((entity, Arc::clone(turn), *number == last));
        }
    });
}

/// Opens and closes the log, beside the button for the settings.
fn button(commands: &mut Commands, opened: bool) {
    let (back, colour) = if opened {
        (light(TEAL), Color::srgb(0.02, 0.05, 0.08))
    } else {
        (PANEL.with_alpha(0.62), INK)
    };
    let bar = |wide: f32| {
        (
            Node {
                width: px(wide),
                height: px(3),
                ..default()
            },
            BackgroundColor(colour),
            Pickable::IGNORE,
        )
    };
    commands
        .spawn((
            Button,
            Node {
                width: px(46),
                height: px(46),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(5),
                border_radius: BorderRadius::all(px(8)),
                ..spot(74.0, 18.0)
            },
            BackgroundColor(back),
            GlobalZIndex(12),
        ))
        .with_children(|button| {
            for _ in 0..3 {
                button.spawn((
                    Node {
                        column_gap: px(4),
                        ..default()
                    },
                    Pickable::IGNORE,
                    children![bar(4.0), bar(16.0)],
                ));
            }
        })
        .observe(|click: On<PointerClick>, mut opened: ResMut<Opened>| {
            if click.button == PointerButton::Primary {
                opened.0 = !opened.0;
            }
        });
}

/// The empty panel. Returns what the turns go into.
fn panel(commands: &mut Commands, l: &Letters) -> Entity {
    const SIZE: Vec2 = Vec2::new(392.0, 760.0);
    const TOP: f32 = 54.0;
    let mut list = Entity::PLACEHOLDER;
    commands
        .spawn((
            Panel,
            Node {
                width: px(SIZE.x),
                height: px(SIZE.y),
                border: UiRect::left(px(4)),
                ..spot(18.0, 76.0)
            },
            BackgroundColor(PANEL.with_alpha(0.985)),
            BorderColor::all(light(TEAL)),
            GlobalZIndex(10),
        ))
        .with_children(|panel| {
            panel
                .spawn((
                    Node {
                        width: percent(100),
                        height: px(TOP),
                        padding: UiRect::axes(px(16), px(0)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        ..spot(0.0, 0.0)
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|top| {
                    top.spawn(l.text("Log", Size::Figure, INK));
                    top.spawn(l.text("L to close", Size::Small, SOFT));
                });
            let size = Vec2::new(SIZE.x - 4.0, SIZE.y - TOP);
            list = scrolled(panel, Vec2::new(0.0, TOP), size, true);
        });
    list
}

/// A part of `parent` that scrolls, with a mark for how far down it is.
fn scrolled(parent: &mut ChildSpawnerCommands, at: Vec2, size: Vec2, follows: bool) -> Entity {
    let list = parent
        .spawn((
            Node {
                width: px(size.x),
                height: px(size.y),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..spot(at.x, at.y)
            },
            ScrollPosition::default(),
            Pickable::IGNORE,
        ))
        .id();
    let fade = LinearGradient::to_bottom(vec![
        ColorStop::percent(PANEL.with_alpha(1.0), 0.0),
        ColorStop::percent(PANEL.with_alpha(0.0), 100.0),
    ]);
    let fade = parent.spawn((
        Node {
            width: px(size.x),
            height: px(36),
            ..spot(at.x, at.y)
        },
        BackgroundGradient::from(fade),
        Pickable::IGNORE,
    ));
    let fade = fade.id();
    let bar = parent.spawn((
        Node {
            width: px(4),
            ..spot(at.x + size.x - 5.0, at.y)
        },
        BackgroundColor(light(TEAL)),
        Pickable::IGNORE,
    ));
    let marks = [bar.id(), fade];
    parent.commands_mut().entity(list).insert(Scroll {
        at: 0.0,
        to: 0.0,
        follows,
        marks,
    });
    list
}

/// What a player is called in the log.
fn called(side: Side, you: Side) -> &'static str {
    match side {
        side if side == you => "You",
        Side::Corp => "Corp",
        Side::Runner => "Runner",
    }
}

fn one_turn(
    list: &mut ChildSpawnerCommands,
    turn: &LogTurn,
    now: bool,
    l: &Letters,
    theme: Theme,
) -> Entity {
    let colour = theme.accent_of(turn.side);
    let who = called(turn.side, theme.you);
    let heading = match turn.round {
        0 => "Before the first turn".to_owned(),
        round => format!("{who} \u{b7} turn {round}"),
    };
    let column = Node {
        width: percent(100),
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        padding: UiRect::bottom(px(8)),
        ..default()
    };
    let mut whole = list.spawn((column, Pickable::IGNORE));
    whole.with_children(|whole| {
        let heading_node = Node {
            height: px(34),
            margin: UiRect::bottom(px(5)),
            padding: UiRect::axes(px(12), px(0)),
            border: UiRect::left(px(4)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        };
        whole
            .spawn((
                heading_node,
                BorderColor::all(light(colour)),
                fading(colour.into(), 0.36),
                Pickable::IGNORE,
            ))
            .with_children(|row| {
                row.spawn(l.text(&heading, Size::Words, light(colour)));
                if now {
                    row.spawn(l.text("now", Size::Small, INK));
                }
            });
        lines(whole, turn, l, theme);
    });
    whole.id()
}

/// Everything that happened in a turn, with what belongs to a run set apart.
fn lines(parent: &mut ChildSpawnerCommands, turn: &LogTurn, l: &Letters, theme: Theme) {
    for lines in turn.lines.chunk_by(|a, b| a.in_run == b.in_run) {
        let run = lines[0].in_run;
        let block = Node {
            flex_direction: FlexDirection::Column,
            margin: if run {
                UiRect::new(px(46), px(0), px(2), px(6))
            } else {
                UiRect::ZERO
            },
            padding: UiRect::left(px(if run { 10 } else { 0 })),
            border: UiRect::left(px(if run { 3 } else { 0 })),
            ..default()
        };
        parent
            .spawn((
                block,
                BorderColor::all(light(theme.accent_of(Side::Runner))),
                Pickable::IGNORE,
            ))
            .with_children(|block| {
                for line in lines {
                    one_line(block, line, l, theme);
                }
            });
    }
}

fn one_line(parent: &mut ChildSpawnerCommands, line: &Line, l: &Letters, theme: Theme) {
    let clicks = light(theme.clicks());
    let size = if line.in_run {
        Size::Small
    } else {
        Size::Words
    };
    let row = Node {
        column_gap: px(6),
        padding: UiRect::new(px(0), px(10), px(3), px(3)),
        ..default()
    };
    parent.spawn((row, Pickable::IGNORE)).with_children(|row| {
        if !line.in_run || line.clicks > 0 {
            row.spawn((
                Node {
                    width: px(if line.in_run { 32 } else { 38 }),
                    height: px(24),
                    flex_shrink: 0.0,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::End,
                    column_gap: px(2),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|cost| {
                if line.clicks > 1 {
                    cost.spawn(l.text(&line.clicks.to_string(), Size::Small, clicks));
                }
                if line.clicks > 0 {
                    cost.spawn(l.symbol(&l.click, 18.0, clicks));
                }
            });
        }
        row.spawn((
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                min_width: px(0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|said| {
            said.spawn(l.text("", size, INK)).with_children(|said| {
                for word in &line.words {
                    one_word(said, word, size, line.in_run, l);
                }
            });
        });
        if line.credits != 0 {
            let colour = if line.credits > 0 {
                INK
            } else {
                SOFT.with_alpha(0.8)
            };
            // A real minus sign is as wide as a plus.
            let credits = format!("{:+}", line.credits).replace('-', "\u{2212}");
            row.spawn((
                Node {
                    height: px(24),
                    flex_shrink: 0.0,
                    align_items: AlignItems::Center,
                    column_gap: px(3),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|money| {
                money.spawn(l.text(&credits, size, colour));
                money.spawn(l.symbol(&l.credit, 16.0, colour));
            });
        }
    });
}

fn one_word(line: &mut ChildSpawnerCommands, word: &Word, size: Size, soft: bool, l: &Letters) {
    let font = TextFont {
        font: l.normal.clone().into(),
        font_size: FontSize::Px(size.px()),
        ..default()
    };
    let span = |words: &str, colour: Color| {
        let words = TextSpan::new(words);
        (words, font.clone(), TextColor(colour), Pickable::IGNORE)
    };
    match word {
        Word::Plain(words) => {
            // The number of a server stays on its line.
            let words = words.replace("Server ", "Server\u{a0}");
            line.spawn(span(&words, if soft { SOFT } else { INK }));
        }
        Word::Outcome { words, good } => {
            let words = words.replace(' ', "\u{a0}");
            line.spawn(span(&words, if *good { LIME } else { PINK }));
        }
        Word::Card { name, hidden } => {
            let (name, colour) = (*name, if *hidden { SECRET } else { INK });
            let words = icebreach_play::show::title(name);
            line.spawn((
                span(words, colour),
                Underline,
                UnderlineColor(colour.with_alpha(0.5)),
            ))
            .insert(Pickable::default())
            .observe(
                move |over: On<PointerOver>,
                      mut pointed: ResMut<Pointed>,
                      mut words: Query<&mut TextColor>| {
                    pointed.0 = Some((name, over.entity));
                    if let Ok(mut words) = words.get_mut(over.entity) {
                        words.0 = light(TEAL);
                    }
                },
            )
            .observe(
                move |out: On<PointerOut>,
                      mut pointed: ResMut<Pointed>,
                      mut words: Query<&mut TextColor>| {
                    if pointed.0.is_some_and(|(_, entity)| entity == out.entity) {
                        pointed.0 = None;
                    }
                    if let Ok(mut words) = words.get_mut(out.entity) {
                        words.0 = colour;
                    }
                },
            );
        }
    }
}

/// Turns the wheel, and keeps up with what is added.
pub fn scroll(
    time: Res<Time>,
    mut wheel: MessageReader<MouseWheel>,
    mut lists: Query<(
        &mut Scroll,
        &mut ScrollPosition,
        &ComputedNode,
        &UiGlobalTransform,
    )>,
    start: Query<&UiGlobalTransform, Added<StartsHere>>,
    starts: Query<(Entity, &ComputedNode, &UiGlobalTransform), With<StartsHere>>,
    mut marks: Query<(&mut Node, &mut Visibility)>,
    mut commands: Commands,
) {
    let turned = wheel.read().map(|turn| match turn.unit {
        MouseScrollUnit::Line => turn.y * NOTCH,
        MouseScrollUnit::Pixel => turn.y,
    });
    let turned: f32 = turned.sum();
    for (mut scroll, mut position, node, place) in &mut lists {
        let scale = node.inverse_scale_factor;
        let (high, all) = (node.size.y * scale, node.content_size.y * scale);
        if high <= 0.0 {
            continue;
        }
        let furthest = (all - high).max(0.0);
        // It has only just been laid out.
        for (entity, there, middle) in starts.iter().filter(|_| start.is_empty()) {
            let top = |node: &ComputedNode, at: &UiGlobalTransform| {
                at.transform_point2(Vec2::ZERO).y - node.size.y / 2.0
            };
            let down = (top(there, middle) - top(node, place)) * scale + scroll.at;
            scroll.to = down.clamp(0.0, furthest);
            scroll.at = scroll.to;
            commands.entity(entity).remove::<StartsHere>();
        }
        if turned != 0.0 {
            scroll.to = (scroll.to - turned).clamp(0.0, furthest);
            scroll.follows = scroll.follows && turned < 0.0 || scroll.to >= furthest - 1.0;
        } else if scroll.follows {
            scroll.to = furthest;
        }
        let left = scroll.to.min(furthest) - scroll.at;
        scroll.at = if left.abs() > 0.5 {
            scroll.at + left * (1.0 - (-18.0 * time.delta_secs()).exp())
        } else {
            scroll.at + left
        };
        if position.y != scroll.at {
            position.y = scroll.at;
        }
        let [bar, fade] = scroll.marks;
        if let Ok((mut bar, mut visible)) = marks.get_mut(bar) {
            let share = high / all.max(1.0);
            visible.set_if_neq(seen(furthest > 1.0));
            let (top, height) = (scroll.at * share, (high * share).max(30.0));
            let margin = UiRect::top(px(top.min(high - height)));
            if bar.height != px(height) || bar.margin != margin {
                (bar.height, bar.margin) = (px(height), margin);
            }
        }
        if let Ok((_, mut visible)) = marks.get_mut(fade) {
            visible.set_if_neq(seen(scroll.at > 1.0));
        }
    }
}

/// Shows what the card pointed at says, beside the log.
pub fn tell(
    mut commands: Commands,
    mut pointed: ResMut<Pointed>,
    names: Query<(), With<TextSpan>>,
    lists: Query<(&ComputedNode, &UiGlobalTransform), With<Scroll>>,
    window: Single<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    table: Res<Table>,
    letters: Res<Letters>,
    old: Query<Entity, With<Told>>,
) {
    // The words may have been drawn again since.
    if pointed.0.is_some_and(|(_, words)| !names.contains(words)) {
        pointed.0 = None;
    }
    if !pointed.is_changed() {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let (Some((name, _)), Some((list, place))) = (pointed.0, lists.iter().next()) else {
        return;
    };
    let half = list.size / 2.0;
    let corner = |way: Vec2| place.transform_point2(half * way) * list.inverse_scale_factor;
    let screen = window.size() / scale.0;
    let line = window.cursor_position().unwrap_or_default().y / scale.0;
    let beside = (
        Vec2::new(corner(Vec2::NEG_ONE).x, line - 24.0),
        Vec2::new(corner(Vec2::ONE).x, line + 24.0),
    );
    let more: Vec<More> = on_it(&table.scene, name)
        .map(More::note)
        .into_iter()
        .collect();
    // The log is always on the left.
    let room = screen.x * 2.0;
    say_card(
        &mut commands,
        Told,
        name,
        beside,
        screen,
        room,
        &more,
        &letters,
    );
}

/// What is on this card now, if it is on the table.
fn on_it(scene: &Scene, name: Name) -> Option<String> {
    let mut roots = scene.board.servers.iter().flat_map(|server| &server.root);
    let root = roots.find(|root| root.faceup && root.name == Some(name));
    let rig = scene.rig.iter().find(|card| card.name == name);
    let counters = root
        .map(|root| (root.credits, root.virus, root.power))
        .or(rig.map(|card| (card.credits, card.virus, card.power)));
    let (credits, virus, power) = counters?;
    let on = [
        (credits, "credit"),
        (virus, "virus counter"),
        (power, "power counter"),
    ];
    let on = on.iter().filter(|(amount, _)| *amount > 0);
    let on: Vec<String> = on
        .map(|(amount, one)| count(*amount as usize, one))
        .collect();
    (!on.is_empty()).then(|| format!("{} on it now", on.join(", ")))
}

/// A whole game, round by round, with every card named.
pub fn rounds(page: &mut ChildSpawnerCommands, story: &Story, l: &Letters, theme: Theme) {
    const AT: Vec2 = Vec2::new(100.0, 312.0);
    const SIZE: Vec2 = Vec2::new(1090.0, 470.0);
    const TOP: f32 = 42.0;
    /// How wide the number of a round is, and what a player did in it.
    const NUMBER: f32 = 56.0;
    const COLUMN: f32 = 505.0;
    let sides = [Side::Corp, Side::Runner];
    let cell = |wide: f32| Node {
        width: px(wide),
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        ..default()
    };
    let mut list = None;
    page.spawn((
        Node {
            width: px(SIZE.x),
            height: px(SIZE.y),
            ..spot(AT.x, AT.y)
        },
        BackgroundColor(PANEL.with_alpha(0.95)),
    ))
    .with_children(|panel| {
        for (number, side) in sides.into_iter().enumerate() {
            let left = NUMBER + 46.0 + number as f32 * COLUMN;
            let words = called(side, theme.you);
            panel
                .spawn((spot(left, 9.0), Pickable::IGNORE))
                .with_child(l.text(words, Size::Words, light(theme.accent_of(side))));
        }
        let size = Vec2::new(SIZE.x, SIZE.y - TOP);
        list = Some(scrolled(panel, Vec2::new(0.0, TOP), size, false));
    });
    let Some(list) = list else { return };
    let last = story.log.turns.last().map_or(0, |turn| turn.round);
    let first = u32::from(
        story
            .log
            .turns
            .iter()
            .all(|it| it.round > 0 || it.lines.is_empty()),
    );
    page.commands_mut().entity(list).with_children(|list| {
        for round in first..=last {
            let decided = round as usize == story.decided + 1;
            let shade = if decided { 0.012 } else { 0.0 };
            let mut row = list.spawn((
                Node {
                    flex_shrink: 0.0,
                    padding: UiRect::axes(px(0), px(9)),
                    border: UiRect::top(px(1)),
                    ..default()
                },
                BorderColor::all(Color::WHITE.with_alpha(0.13)),
                BackgroundColor(Color::WHITE.with_alpha(shade)),
                Pickable::IGNORE,
            ));
            if decided {
                row.insert(StartsHere);
            }
            row.with_children(|row| {
                row.spawn((cell(NUMBER), Pickable::IGNORE))
                    .with_children(|number| {
                        if round > 0 {
                            let words = l.text(&round.to_string(), Size::Strong, INK);
                            number.spawn((words, TextLayout::justify(Justify::Center)));
                        }
                    });
                for side in sides {
                    row.spawn((cell(COLUMN), Pickable::IGNORE))
                        .with_children(|column| {
                            let turns = story.log.turns.iter();
                            for turn in turns.filter(|it| it.round == round && it.side == side) {
                                lines(column, turn, l, theme);
                            }
                        });
                }
            });
        }
    });
    if story.log.had_secrets() {
        page.spawn((spot(112.0, 794.0), Pickable::IGNORE))
            .with_children(|note| {
                note.spawn(l.text("", Size::Small, SOFT))
                    .with_children(|note| {
                        let font = TextFont {
                            font: l.normal.clone().into(),
                            font_size: FontSize::Px(Size::Small.px()),
                            ..default()
                        };
                        for (words, colour) in [
                            ("Yellow", SECRET),
                            (" cards were hidden from you at the time.", SOFT),
                        ] {
                            note.spawn((TextSpan::new(words), font.clone(), TextColor(colour)));
                        }
                    });
            });
    }
}
