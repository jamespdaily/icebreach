//! What is in the player's deck, beside where decks are picked: by kind of card,
//! with a dot for each point of influence.

use std::sync::Arc;

use bevy::prelude::*;
use icebreach_engine::{CardDef, cards};
use icebreach_play::Decklist;
use icebreach_play::show::Name;

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::decks::{Act, PANEL_LEFT};
use crate::game::{Pick, Screen, Table};
use crate::grid::{Carried, dot, loose};
use crate::helper::Topic;
use crate::hud::{INK, LIME, Letters, PANEL, PIXELS, Pin, SCREEN, SOFT, Size, WARNING};
use crate::layout::{CARD, SEAT, YOUR_SEAT};
use crate::library::Library;
use crate::menu::{Listed, Picked};
use crate::table::at;
use crate::theme::accent;

/// How wide the list is, and how high it can be under its heading.
const WIDE: f32 = 556.0;
const TALL: f32 = 368.0;
/// How high a line is, unless there are too many of them.
const LINE: f32 = 25.0;
/// How high it has to be to be read.
const READABLE: f32 = 18.0;
/// How wide a card is while its name is pointed at.
const SHOWN: f32 = 316.0;

/// The list.
#[derive(Component)]
pub struct List;

/// A card's name in it.
#[derive(Component)]
pub struct Printed(Name);

/// The name itself, on its line.
#[derive(Component)]
pub struct Title(Name);

/// Asks what goes with a card, and is there while its line is pointed at.
#[derive(Component)]
pub struct GoesWith(Name);

/// The card whose name is being pointed at.
#[derive(Component)]
pub struct Front;

/// Lists the deck that is picked, or another one while that is pointed at.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    letters: Res<Letters>,
    library: Res<Library>,
    picked: Res<Picked>,
    decks: Query<(&Listed, &Hovered)>,
    old: Query<Entity, With<List>>,
    mut listed: Local<Option<Arc<Decklist>>>,
) {
    let pointed = decks.iter().find(|(_, hovered)| hovered.0);
    let id = pointed.map_or(picked.of(picked.you), |(Listed(id), _)| *id);
    let deck = library.find(id).filter(|_| table.on == Screen::Matchup);
    if listed.as_ref() == deck {
        return;
    }
    *listed = deck.cloned();
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if let Some(deck) = deck {
        list(&mut commands, deck, &letters);
    }
}

/// How many lines each group needs, with one for what it is called.
fn lengths<T>(groups: &[(&str, Vec<T>)]) -> Vec<usize> {
    groups.iter().map(|(_, cards)| cards.len() + 1).collect()
}

/// Splits groups over two columns so that the longer one is as short as it can
/// be. Returns how many go in the first, and how many lines the longer one has.
fn halves(lengths: &[usize]) -> (usize, usize) {
    let longer = |first: usize| {
        let (one, other) = lengths.split_at(first);
        one.iter().sum::<usize>().max(other.iter().sum())
    };
    // The left one is filled first.
    let first = (0..=lengths.len()).rev().min_by_key(|first| longer(*first));
    let first = first.unwrap_or(0);
    (first, longer(first))
}

/// Whether the lines of a deck can be read in columns this high.
pub fn can_be_read(deck: &Decklist, high: f32) -> bool {
    halves(&lengths(&deck.groups())).1 as f32 * READABLE <= high
}

fn list(commands: &mut Commands, deck: &Decklist, l: &Letters) {
    let top = YOUR_SEAT.y + SEAT * CARD / 2.0;
    commands
        .spawn((
            List,
            Pin(at(6.98, top, 0.0)),
            Node {
                position_type: PositionType::Absolute,
                width: px(WIDE),
                height: px(SEAT * CARD * PIXELS),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(18), px(12)),
                row_gap: px(8),
                ..default()
            },
            UiTransform::from_translation(Val2::percent(-100.0, 0.0)),
            BackgroundColor(PANEL.with_alpha(1.0)),
            GlobalZIndex(7),
            Pickable::IGNORE,
        ))
        .with_children(|panel| {
            let size = deck.size();
            let (spent, limit) = deck.influence();
            let influence = match limit {
                Some(limit) => format!("{spent} of {limit} influence"),
                None => format!("{spent} influence"),
            };
            panel.spawn(l.text(&format!("{size} cards, {influence}"), Size::Words, SOFT));
            let room = Vec2::new(WIDE - 36.0, TALL);
            columns(panel, deck, room, Beside::default(), l);
        });
}

/// What else there is to a list than its cards.
#[derive(Clone, Copy, Default)]
pub struct Beside<'a> {
    /// One more copy of this card, shown where it would go.
    pub adding: Option<Name>,
    /// A card can be taken out by clicking or dragging its name.
    pub loose: bool,
    /// Cards that are not in the game, and how many there are of each.
    pub missing: &'a [(String, usize)],
}

/// The cards of a deck in two columns, in a space of this size.
pub fn columns(
    parent: &mut ChildSpawnerCommands,
    deck: &Decklist,
    room: Vec2,
    beside: Beside,
    l: &Letters,
) {
    const APART: f32 = 20.0;
    let mut deck = deck.clone();
    if let Some(card) = beside.adding {
        deck.set_copies(card, deck.copies_of(card) + 1);
    }
    let groups = deck.groups();
    let mut lengths = lengths(&groups);
    if !beside.missing.is_empty() {
        lengths.push(beside.missing.len() + 1);
    }
    let (first, lines) = halves(&lengths);
    let high = (room.y / lines.max(1) as f32).min(LINE);
    let (one, other) = groups.split_at(first.min(groups.len()));
    // Those come last, wherever that is.
    let last = usize::from(first < lengths.len());
    parent
        .spawn((
            Node {
                column_gap: px(APART),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|columns| {
            for (number, groups) in [one, other].into_iter().enumerate() {
                columns
                    .spawn((
                        Node {
                            width: px((room.x - APART) / 2.0),
                            flex_direction: FlexDirection::Column,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|column| {
                        for (kind, cards) in groups {
                            group(column, &deck, kind, cards, high, beside, l);
                        }
                        if number == last && !beside.missing.is_empty() {
                            absent(column, beside.missing, high, l);
                        }
                    });
            }
        });
}

/// A line of the list.
fn line(high: f32) -> Node {
    Node {
        height: px(high),
        align_items: AlignItems::Center,
        column_gap: px(7),
        overflow: Overflow::clip(),
        ..default()
    }
}

/// Names the cards that are not in the game.
fn absent(column: &mut ChildSpawnerCommands, missing: &[(String, usize)], high: f32, l: &Letters) {
    let count: usize = missing.iter().map(|(_, copies)| copies).sum();
    let heading = [("Not in Icebreach", count.to_string())];
    let names = missing.iter().map(|(card, copies)| (copies, card));
    for (kind, count) in heading {
        column
            .spawn((line(high), Pickable::IGNORE))
            .with_children(|line| {
                line.spawn(l.text(kind, Size::Small, WARNING));
                line.spawn(l.text(&count, Size::Small, SOFT));
            });
    }
    for (copies, card) in names {
        column
            .spawn((line(high), Pickable::IGNORE))
            .with_children(|line| {
                line.spawn(l.text(&copies.to_string(), Size::Small, SOFT));
                let name = l.text(card, Size::Small, SOFT);
                line.spawn((name, TextLayout::no_wrap()));
            });
    }
}

fn group(
    column: &mut ChildSpawnerCommands,
    deck: &Decklist,
    kind: &str,
    cards: &[(usize, &'static CardDef)],
    high: f32,
    beside: Beside,
    l: &Letters,
) {
    let count: usize = cards.iter().map(|(copies, _)| copies).sum();
    column
        .spawn((line(high), Pickable::IGNORE))
        .with_children(|line| {
            line.spawn(l.text(kind, Size::Small, LIME));
            line.spawn(l.text(&count.to_string(), Size::Small, SOFT));
        });
    for (copies, card) in cards {
        let more = beside.adding == Some(card.id);
        let name = card.id;
        let mut row = column.spawn((
            line(high),
            Printed(name),
            Hovered(false),
            BackgroundColor(LIME.with_alpha(if more { 0.16 } else { 0.0 })),
        ));
        row.with_children(|line| {
            let colour = if more { LIME } else { SOFT };
            let number = if more {
                "+1".to_owned()
            } else {
                copies.to_string()
            };
            line.spawn(l.text(&number, Size::Small, colour));
            // Only as much of a long name as there is room for.
            line.spawn((
                Node {
                    flex_shrink: 1.0,
                    flex_grow: 1.0,
                    min_width: px(0),
                    overflow: Overflow::clip(),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child((
                Title(name),
                l.text(card.title, Size::Small, if more { LIME } else { INK }),
                TextLayout::no_wrap(),
            ));
            let dots = deck.influence_of(card) as usize * copies;
            for _ in 0..dots {
                line.spawn(dot(6.0, accent(name).into()));
            }
        })
        .observe(pointed_at)
        .observe(left_alone);
        if beside.loose {
            row.with_children(|line| goes_with(line, name, l));
            row.observe(
                move |_: On<PointerClick>,
                      carried: Res<Carried>,
                      mut picks: MessageWriter<Pick>| {
                    if carried.0.is_none() {
                        picks.write(Pick::Deck(Act::Remove(name)));
                    }
                },
            );
            let row = row.id();
            loose(column.commands_mut(), row, name, true);
        }
    }
}

fn goes_with(line: &mut ChildSpawnerCommands, name: Name, l: &Letters) {
    let topic = Topic::With {
        card: name,
        rarely: false,
    };
    line.spawn((
        GoesWith(name),
        Node {
            position_type: PositionType::Absolute,
            right: px(0),
            height: percent(100),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(9)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(4)),
            ..default()
        },
        BackgroundColor(LIME.mix(&PANEL, 0.82).with_alpha(1.0)),
        BorderColor::all(LIME.with_alpha(0.6)),
        Visibility::Hidden,
    ))
    .with_child((
        l.text("Goes with", Size::Small, LIME),
        TextLayout::no_wrap(),
    ))
    .observe(
        move |mut click: On<PointerClick>,
              carried: Res<Carried>,
              mut picks: MessageWriter<Pick>| {
            // Clicking the line itself takes the card out.
            click.propagate(false);
            if click.button == PointerButton::Primary && carried.0.is_none() {
                picks.write(Pick::Deck(Act::Suggest(topic)));
            }
        },
    );
}

/// Shows the card whose name is being pointed at, beside the list.
pub fn show_front(
    mut commands: Commands,
    assets: Res<AssetServer>,
    table: Res<Table>,
    carried: Res<Carried>,
    names: Query<(&Printed, &Hovered)>,
    mut titles: Query<(&Title, &mut TextColor)>,
    mut keys: Query<(&GoesWith, &mut Visibility)>,
    old: Query<Entity, With<Front>>,
    mut shown: Local<Option<Name>>,
) {
    let pointed = names.iter().find(|(_, hovered)| hovered.0);
    let pointed = pointed.filter(|_| carried.0.is_none());
    let pointed = pointed.map(|(Printed(name), _)| *name);
    if *shown == pointed {
        return;
    }
    *shown = pointed;
    for (Title(name), mut colour) in &mut titles {
        let lit = Some(*name) == pointed;
        colour.set_if_neq(TextColor(if lit { LIME } else { INK }));
    }
    for (GoesWith(name), mut shown) in &mut keys {
        shown.set_if_neq(if Some(*name) == pointed {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some(card) = pointed.and_then(cards::find) else {
        return;
    };
    let beside = if table.on == Screen::Matchup {
        6.98 - (WIDE + 14.0) / PIXELS
    } else {
        (PANEL_LEFT - SCREEN.x / 2.0 - 14.0) / PIXELS
    };
    commands.spawn((
        Front,
        Pin(at(beside, -3.76, 0.0)),
        Node {
            position_type: PositionType::Absolute,
            width: px(SHOWN),
            height: px(SHOWN * CARD),
            border_radius: BorderRadius::all(px(14)),
            ..default()
        },
        UiTransform::from_translation(Val2::percent(-100.0, -100.0)),
        ImageNode::new(assets.load(format!("fronts/{}.jpg", card.id))),
        BoxShadow::new(
            Color::srgba(0.0, 0.0, 0.03, 0.7),
            px(0),
            px(6),
            px(4),
            px(18),
        ),
        GlobalZIndex(9),
        Pickable::IGNORE,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_deck_fits_beside_the_others() {
        for (file, deck) in icebreach_play::all_decks(icebreach_engine::Side::Runner) {
            let lengths = lengths(&deck.groups());
            let (first, lines) = halves(&lengths);
            assert!(first <= lengths.len());
            let high = TALL / lines as f32;
            assert!(
                high >= Size::Small.px(),
                "{file}: a line is only {high} high"
            );
        }
    }

    #[test]
    fn columns_are_as_even_as_they_can_be() {
        assert_eq!(halves(&[10, 2, 3, 4]), (1, 10));
        assert_eq!(halves(&[2, 3, 9]), (2, 9));
        assert_eq!(halves(&[3]), (1, 3));
        assert_eq!(halves(&[]), (0, 0));
    }
}
