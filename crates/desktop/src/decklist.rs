//! What is in the Runner's deck, beside where decks are picked: by kind of card,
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
use crate::hud::{INK, LIME, Letters, PANEL, Pin, SOFT, Size};
use crate::layout::{CARD, RUNNER_SEAT, SEAT};
use crate::library::Library;
use crate::menu::{Listed, Picked};
use crate::table::at;
use crate::theme::accent;

/// How wide the list is, and how high it can be under its heading.
const WIDE: f32 = 556.0;
const TALL: f32 = 368.0;
/// How high a line is, unless there are too many of them.
const LINE: f32 = 25.0;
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
    let id = pointed.map_or(picked.runner, |(Listed(id), _)| *id);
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

fn list(commands: &mut Commands, deck: &Decklist, l: &Letters) {
    let top = RUNNER_SEAT.y + SEAT * CARD / 2.0;
    commands
        .spawn((
            List,
            Pin(at(6.98, top, 0.0)),
            Node {
                position_type: PositionType::Absolute,
                width: px(WIDE),
                height: px(SEAT * CARD * 135.0),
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
            columns(panel, deck, WIDE - 36.0, TALL, None, false, l);
        });
}

/// The cards of a deck in two columns, in a space of this size. One more copy of
/// a card can be shown where it would go, and with `loose` a card can be taken
/// out by clicking or dragging its name.
pub fn columns(
    parent: &mut ChildSpawnerCommands,
    deck: &Decklist,
    wide: f32,
    tall: f32,
    adding: Option<Name>,
    loose: bool,
    l: &Letters,
) {
    const APART: f32 = 20.0;
    let mut deck = deck.clone();
    if let Some(card) = adding {
        deck.set_copies(card, deck.copies_of(card) + 1);
    }
    let groups = deck.groups();
    // Each has a line more for what it is called.
    let lengths: Vec<_> = groups.iter().map(|(_, cards)| cards.len() + 1).collect();
    let (first, lines) = halves(&lengths);
    let high = (tall / lines.max(1) as f32).min(LINE);
    let (one, other) = groups.split_at(first);
    parent
        .spawn((
            Node {
                column_gap: px(APART),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|columns| {
            for groups in [one, other] {
                columns
                    .spawn((
                        Node {
                            width: px((wide - APART) / 2.0),
                            flex_direction: FlexDirection::Column,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|column| {
                        for (kind, cards) in groups {
                            group(column, &deck, kind, cards, high, (adding, loose), l);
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

fn group(
    column: &mut ChildSpawnerCommands,
    deck: &Decklist,
    kind: &str,
    cards: &[(usize, &'static CardDef)],
    high: f32,
    (adding, out): (Option<Name>, bool),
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
        let more = adding == Some(card.id);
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
        if out {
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

/// Shows the card whose name is being pointed at, beside the list.
pub fn show_front(
    mut commands: Commands,
    assets: Res<AssetServer>,
    table: Res<Table>,
    carried: Res<Carried>,
    names: Query<(&Printed, &Hovered)>,
    mut titles: Query<(&Title, &mut TextColor)>,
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
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some(card) = pointed.and_then(cards::find) else {
        return;
    };
    let beside = if table.on == Screen::Matchup {
        6.98 - (WIDE + 14.0) / 135.0
    } else {
        (PANEL_LEFT - 960.0 - 14.0) / 135.0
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
            let lengths: Vec<_> = deck.groups().iter().map(|(_, c)| c.len() + 1).collect();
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
