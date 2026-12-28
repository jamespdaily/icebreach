//! Everything in the heap or in Archives, laid out over the table to look through.

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::show::{Name, Scene};
use icebreach_play::text::count;

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::choices::column;
use crate::game::{Screen, Table};
use crate::hud::{INK, Letters, PANEL, SCREEN, SOFT, Size, plate, say_card, side_by_side};
use crate::layout::{CARD, Zone};
use crate::menu::{page, spot};

/// The most width a card gets.
const WIDE: f32 = 220.0;
const GAP: f32 = 18.0;
/// Where the cards may go, in pixels from the upper left corner of the screen.
const LEFT: f32 = 110.0;
const TOP: f32 = 210.0;
const BOTTOM: f32 = 960.0;

/// Cards that both players can look through at any time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pile {
    Heap,
    Archives,
}

impl Pile {
    /// The pile a card is in that lies there.
    pub fn at(zone: Zone) -> Option<Self> {
        match zone {
            Zone::Heap => Some(Self::Heap),
            Zone::Archives => Some(Self::Archives),
            _ => None,
        }
    }

    /// Every card in it, the last one put there first, and those that lie face down
    /// before the others.
    fn cards(self, scene: &Scene) -> Vec<Lying> {
        let up = |&name: &Name| Lying {
            name: Some(name),
            facedown: false,
        };
        match self {
            Self::Heap => scene.heap.iter().rev().map(up).collect(),
            Self::Archives => {
                let board = &scene.board;
                let (known, hidden) = &board.archives;
                let down = (0..*hidden).rev().map(|i| Lying {
                    name: board.facedown.get(i).copied(),
                    facedown: true,
                });
                down.chain(known.iter().rev().map(up)).collect()
            }
        }
    }

    fn title(self, you: Side) -> &'static str {
        match (self, you) {
            (Self::Heap, Side::Runner) => "Your heap",
            (Self::Heap, Side::Corp) => "The Runner\u{2019}s heap",
            (Self::Archives, _) => "Archives",
        }
    }
}

/// One card in a pile, and which it is if the player may know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lying {
    name: Option<Name>,
    facedown: bool,
}

/// The pile being looked through.
#[derive(Resource, Default)]
pub struct Looking(pub Option<Pile>);

#[derive(Component)]
pub struct Drawn;

/// A card in the pile that the player may know.
#[derive(Component)]
pub struct Laid(Name);

/// What the card being pointed at says.
#[derive(Component)]
pub struct Says;

/// How wide this many cards are, and the upper left corner of each: as large as they
/// can be, in as few rows as that takes.
fn lay(count: usize) -> (f32, Vec<Vec2>) {
    let across = SCREEN.x - 2.0 * LEFT + GAP;
    let in_row = |wide: f32| (across / (wide + GAP)) as usize;
    let rows = |wide: f32| count.div_ceil(in_row(wide)).max(1);
    let fits = |wide: &f32| rows(*wide) as f32 * (wide * CARD + GAP) - GAP <= BOTTOM - TOP;
    let mut widths = (0..).map(|step| WIDE - 4.0 * step as f32);
    let wide = widths.find(fits).expect("small enough cards always fit");
    let each = Vec2::new(wide + GAP, wide * CARD + GAP);
    let tall = rows(wide) as f32 * each.y - GAP;
    let top = TOP + (BOTTOM - TOP - tall) / 2.0;
    let spots = (0..count).map(|i| {
        let row = i / in_row(wide);
        let here = (count - row * in_row(wide)).min(in_row(wide)) as f32;
        let left = (SCREEN.x - here * each.x + GAP) / 2.0;
        Vec2::new(
            left + (i % in_row(wide)) as f32 * each.x,
            top + row as f32 * each.y,
        )
    });
    (wide, spots.collect())
}

/// Lays the pile out for as long as it is looked through. A click anywhere puts it
/// away.
pub fn draw(
    mut commands: Commands,
    mut looking: ResMut<Looking>,
    table: Res<Table>,
    assets: Res<AssetServer>,
    letters: Res<Letters>,
    old: Query<Entity, With<Drawn>>,
    mut drawn: Local<Option<(Pile, Vec<Lying>)>>,
) {
    if !looking.is_changed() && !(looking.0.is_some() && table.is_changed()) {
        return;
    }
    let pile = looking.0.filter(|_| table.on == Screen::Game);
    let now = pile.map(|pile| (pile, pile.cards(&table.scene)));
    let now = now.filter(|(_, cards)| !cards.is_empty());
    if now.is_none() && looking.0.is_some() {
        looking.0 = None;
    }
    if *drawn == now {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    *drawn = now;
    let Some((pile, cards)) = &*drawn else { return };
    let l = &*letters;
    let (wide, spots) = lay(cards.len());
    let line = |top: f32| Node {
        position_type: PositionType::Absolute,
        top: px(top),
        width: percent(100),
        ..column(AlignItems::Center, 4.0)
    };
    commands
        .spawn((
            Drawn,
            Node {
                width: percent(100),
                height: percent(100),
                ..spot(0.0, 0.0)
            },
            BackgroundColor(PANEL.with_alpha(0.95)),
            GlobalZIndex(9),
            Pickable::default(),
        ))
        .observe(|_: On<PointerClick>, mut looking: ResMut<Looking>| looking.0 = None)
        .with_children(|over| {
            over.spawn(page(SCREEN, 9)).with_children(|over| {
                over.spawn((line(TOP - 110.0), Pickable::IGNORE))
                    .with_children(|top| {
                        top.spawn(l.text(pile.title(table.you()), Size::Title, INK));
                        let order = format!("{}, newest first", count(cards.len(), "card"));
                        top.spawn(l.text(&order, Size::Words, SOFT));
                    });
                for (card, at) in cards.iter().zip(spots) {
                    let file = match (card.name, *pile) {
                        (Some(name), _) => format!("fronts/{name}.jpg"),
                        (None, Pile::Heap) => "backs/runner.jpg".to_owned(),
                        (None, Pile::Archives) => "backs/corp.jpg".to_owned(),
                    };
                    let mut shown = over.spawn((
                        Node {
                            width: px(wide),
                            height: px(wide * CARD),
                            border_radius: BorderRadius::all(px(wide * 0.045)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::End,
                            padding: UiRect::bottom(px(8)),
                            ..spot(at.x, at.y)
                        },
                        ImageNode::new(assets.load(file)),
                    ));
                    // The Corp knows what these are, and the Runner does not.
                    if card.facedown && card.name.is_some() {
                        shown.with_children(|card| {
                            let node = Node {
                                padding: UiRect::axes(px(9), px(3)),
                                border_radius: BorderRadius::all(px(7)),
                                ..default()
                            };
                            card.spawn((side_by_side(0.0, node), plate()))
                                .with_child(l.text("Facedown", Size::Small, INK));
                        });
                    }
                    if let Some(name) = card.name {
                        shown
                            .insert((Laid(name), Hovered(false)))
                            .observe(pointed_at)
                            .observe(left_alone);
                    }
                }
                over.spawn((line(BOTTOM + 44.0), Pickable::IGNORE))
                    .with_child(l.text("Click anywhere to close", Size::Words, SOFT));
            });
        });
}

/// Writes what the card being pointed at says beside it.
pub fn say(
    mut commands: Commands,
    letters: Res<Letters>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    cards: Query<(Entity, &Laid, &Hovered, &ComputedNode, &UiGlobalTransform)>,
    old: Query<Entity, With<Says>>,
    mut shown: Local<Option<Entity>>,
) {
    let pointed = cards.iter().find(|(_, _, hovered, ..)| hovered.0);
    let now = pointed.map(|(entity, ..)| entity);
    if now == *shown {
        return;
    }
    *shown = now;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some((_, card, _, node, place)) = pointed else {
        return;
    };
    let half = node.size() / 2.0 * node.inverse_scale_factor();
    let middle = place.translation * node.inverse_scale_factor();
    let screen = window.size() / scale.0;
    say_card(
        &mut commands,
        Says,
        card.0,
        None,
        (middle - half, middle + half),
        screen,
        middle.x > screen.x / 2.0,
        &[],
        &letters,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_number_of_cards_fit_without_covering_each_other() {
        for count in 1..=60 {
            let (wide, spots) = lay(count);
            assert_eq!(spots.len(), count);
            assert!(wide > 80.0, "{count}: {wide}");
            for (i, spot) in spots.iter().enumerate() {
                assert!(spot.x >= LEFT - 0.1 && spot.x + wide <= SCREEN.x - LEFT + 0.1);
                assert!(spot.y >= TOP - 0.1 && spot.y + wide * CARD <= BOTTOM + 0.1);
                let apart = |other: &Vec2| {
                    let off = (*other - *spot).abs();
                    off.x >= wide || off.y >= wide * CARD
                };
                assert!(spots[i + 1..].iter().all(apart), "{count}");
            }
        }
    }

    #[test]
    fn facedown_cards_are_only_named_to_the_corp() {
        let mut scene = Scene::empty(Side::Corp, None, None);
        scene.board.archives = (vec!["hedge_fund", "tithe"], 2);
        scene.board.facedown = vec!["palisade", "whitespace"];
        let names = |scene: &Scene| {
            let cards = Pile::Archives.cards(scene);
            let names = cards.iter().map(|card| (card.name, card.facedown));
            names.collect::<Vec<_>>()
        };
        let up = [(Some("tithe"), false), (Some("hedge_fund"), false)];
        let known = [(Some("whitespace"), true), (Some("palisade"), true)];
        assert_eq!(names(&scene), [known, up].concat());
        scene.board.facedown.clear();
        assert_eq!(names(&scene), [[(None, true); 2], up].concat());
    }
}
