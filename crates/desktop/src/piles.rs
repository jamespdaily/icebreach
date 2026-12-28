//! Everything in the heap or in Archives, laid out over the table to look through.

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::show::{Name, Scene};
use icebreach_play::text::count;

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::choices::column;
use crate::game::{Screen, Table};
use crate::hud::{HEIGHT, INK, Letters, PANEL, SOFT, Size, plate, say_card, side_by_side};
use crate::layout::{CARD, Zone};
use crate::table::VIEW;

/// The most width a card gets.
const WIDE: f32 = 220.0;
const GAP: f32 = 18.0;
/// Where the cards may go, in pixels from the upper left corner of the screen.
const LEFT: f32 = 110.0;
const TOP: f32 = 210.0;
const BOTTOM: f32 = 960.0;
const SCREEN: Vec2 = Vec2::new(HEIGHT * VIEW.x / VIEW.y, HEIGHT);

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
struct Lying {
    name: Option<Name>,
    facedown: bool,
}

/// The pile being looked through.
#[derive(Resource, Default)]
pub struct Looking(pub Option<Pile>);

#[derive(Component)]
pub struct Drawn;

/// A card in the pile, and where its upper left corner and its lower right are.
#[derive(Component)]
pub struct Laid {
    name: Name,
    corners: (Vec2, Vec2),
}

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
) {
    if !looking.is_changed() && !(looking.0.is_some() && table.is_changed()) {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some(pile) = looking.0 else { return };
    let cards = pile.cards(&table.scene);
    if table.on != Screen::Game || cards.is_empty() {
        looking.0 = None;
        return;
    }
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
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(0.95)),
            GlobalZIndex(9),
            Pickable::default(),
        ))
        .observe(|_: On<PointerClick>, mut looking: ResMut<Looking>| looking.0 = None)
        .with_children(|over| {
            over.spawn((line(TOP - 110.0), Pickable::IGNORE))
                .with_children(|top| {
                    top.spawn(l.text(pile.title(table.you()), Size::Title, INK));
                    let order = format!("{}, newest first", count(cards.len(), "card"));
                    top.spawn(l.text(&order, Size::Words, SOFT));
                });
            for (card, spot) in cards.iter().zip(spots) {
                let file = match (card.name, pile) {
                    (Some(name), _) => format!("fronts/{name}.jpg"),
                    (None, Pile::Heap) => "backs/runner.jpg".to_owned(),
                    (None, Pile::Archives) => "backs/corp.jpg".to_owned(),
                };
                let size = Vec2::new(wide, wide * CARD);
                let mut shown = over.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(spot.x),
                        top: px(spot.y),
                        width: px(size.x),
                        height: px(size.y),
                        border_radius: BorderRadius::all(px(wide * 0.045)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::End,
                        padding: UiRect::bottom(px(8)),
                        ..default()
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
                    let corners = (spot, spot + size);
                    shown
                        .insert((Laid { name, corners }, Hovered(false)))
                        .observe(pointed_at)
                        .observe(left_alone);
                }
            }
            over.spawn((line(BOTTOM + 44.0), Pickable::IGNORE))
                .with_child(l.text("Click anywhere to close", Size::Words, SOFT));
        });
}

/// Writes what the card being pointed at says beside it.
pub fn say(
    mut commands: Commands,
    letters: Res<Letters>,
    cards: Query<(&Laid, &Hovered)>,
    old: Query<Entity, With<Says>>,
    mut shown: Local<Option<Vec2>>,
) {
    let pointed = cards.iter().find(|(_, hovered)| hovered.0);
    let spot = pointed.map(|(card, _)| card.corners.0);
    if spot == *shown {
        return;
    }
    *shown = spot;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some((card, _)) = pointed else { return };
    let (from, to) = card.corners;
    let on_left = from.x + to.x > SCREEN.x;
    say_card(
        &mut commands,
        Says,
        card.name,
        None,
        card.corners,
        SCREEN,
        on_left,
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
