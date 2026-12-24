//! What is in the Runner's deck, beside where decks are picked: by kind of card,
//! with a dot for each point of influence.

use bevy::prelude::*;
use icebreach_engine::{CardDef, Side, cards};
use icebreach_play::show::Name;
use icebreach_play::{Decklist, all_decks};

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::game::{Screen, Table};
use crate::hud::{INK, LIME, Letters, PANEL, Pin, SOFT, Size};
use crate::layout::{CARD, RUNNER_SEAT, SEAT};
use crate::menu::Listed;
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

/// The card whose name is being pointed at.
#[derive(Component)]
pub struct Front;

/// Lists the deck that is picked, or another one while that is pointed at.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    letters: Res<Letters>,
    decks: Query<(&Listed, &Hovered)>,
    old: Query<Entity, With<List>>,
    mut listed: Local<Option<&'static str>>,
) {
    let pointed = decks.iter().find(|(_, hovered)| hovered.0);
    let mut all = all_decks(Side::Runner);
    let deck = match pointed {
        Some((Listed(file), _)) => all.find(|(other, _)| other == file),
        None => all.find(|(file, _)| table.matchup.has(file)),
    };
    let deck = deck.filter(|_| table.on == Screen::Matchup);
    let file = deck.map(|(file, _)| file);
    if *listed == file {
        return;
    }
    *listed = file;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if let Some((_, deck)) = deck {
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
    let first = (0..=lengths.len()).min_by_key(|first| longer(*first));
    let first = first.unwrap_or(0);
    (first, longer(first))
}

fn list(commands: &mut Commands, deck: &'static Decklist, l: &Letters) {
    let groups = deck.groups();
    // Each has a line more for what it is called.
    let lengths: Vec<_> = groups.iter().map(|(_, cards)| cards.len() + 1).collect();
    let (first, lines) = halves(&lengths);
    let high = (TALL / lines as f32).min(LINE);
    let top = RUNNER_SEAT.y + SEAT * CARD / 2.0;
    let (one, other) = groups.split_at(first);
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
            let size: usize = deck.deck.cards.iter().map(|(_, copies)| copies).sum();
            let (spent, limit) = deck.influence();
            let influence = match limit {
                Some(limit) => format!("{spent} of {limit} influence"),
                None => format!("{spent} influence"),
            };
            panel.spawn(l.text(&format!("{size} cards, {influence}"), Size::Words, SOFT));
            panel
                .spawn((
                    Node {
                        column_gap: px(20),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|columns| {
                    for groups in [one, other] {
                        columns
                            .spawn((
                                Node {
                                    width: px((WIDE - 56.0) / 2.0),
                                    flex_direction: FlexDirection::Column,
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ))
                            .with_children(|column| {
                                for (kind, cards) in groups {
                                    group(column, deck, kind, cards, high, l);
                                }
                            });
                    }
                });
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
        column
            .spawn((line(high), Printed(card.id), Hovered(false)))
            .with_children(|line| {
                line.spawn(l.text(&copies.to_string(), Size::Small, SOFT));
                line.spawn((l.text(card.title, Size::Small, INK), TextLayout::no_wrap()));
                let dots = deck.influence_of(card) as usize * copies;
                line.spawn((
                    Node {
                        column_gap: px(2),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    for _ in 0..dots {
                        row.spawn((
                            Node {
                                width: px(6),
                                height: px(6),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(accent(card.id).into()),
                            Pickable::IGNORE,
                        ));
                    }
                });
            })
            .observe(pointed_at)
            .observe(left_alone);
    }
}

/// Shows the card whose name is being pointed at, beside the list.
pub fn show_front(
    mut commands: Commands,
    assets: Res<AssetServer>,
    names: Query<(&Printed, &Hovered, &Children)>,
    mut colours: Query<&mut TextColor>,
    old: Query<Entity, With<Front>>,
    mut shown: Local<Option<Name>>,
) {
    let pointed = names.iter().find(|(_, hovered, _)| hovered.0);
    let pointed = pointed.map(|(Printed(name), ..)| *name);
    if *shown == pointed {
        return;
    }
    *shown = pointed;
    for (Printed(name), _, children) in &names {
        // The second is the name, after how many there are.
        if let Some(name_on_it) = children.get(1)
            && let Ok(mut colour) = colours.get_mut(*name_on_it)
        {
            let lit = Some(*name) == pointed;
            colour.set_if_neq(TextColor(if lit { LIME } else { INK }));
        }
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some(card) = pointed.and_then(cards::find) else {
        return;
    };
    commands.spawn((
        Front,
        Pin(at(6.98 - (WIDE + 14.0) / 135.0, -3.76, 0.0)),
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
        for (file, deck) in all_decks(Side::Runner) {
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
        assert_eq!(halves(&[]), (0, 0));
    }
}
