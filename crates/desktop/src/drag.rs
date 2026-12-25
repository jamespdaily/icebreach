//! Picking up a card from the grip and dropping it where it goes.
//!
//! Everywhere it can go lights up while it is held. Where that is comes from
//! the rules engine, which is also told where the card was dropped, so nothing
//! has to be asked afterwards.

use std::collections::HashMap;

use bevy::picking::pointer::{PointerId, PointerLocation};
use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::Landing;

use crate::cards::Card;
use crate::game::{Pick, Playback, Table};
use crate::hud::{INK, LIME, Letters, Pin, Size, plate};
use crate::layout::{CARD, Grip, HELD, ICE, Place, Slot, Zone};
use crate::mesh::Shape;
use crate::table::{ACID, HALF_WAY_UP, TEAL, at, ease, fade, glow, shine};

/// How many pixels the pointer has to go before it is no longer a click.
const SLACK: f32 = 8.0;
/// How far beside a card one can be dropped and still count as on it.
const NEAR: f32 = 0.4;

/// The card being dragged, if one is.
#[derive(Resource, Default)]
pub struct Dragging(pub Option<Held>);

pub struct Held {
    pub key: String,
    /// Everywhere it can go.
    pub landings: Vec<Landing>,
    /// Where it would lie for each of those that are at a server.
    slots: Vec<Option<Slot>>,
    /// Where the ice in front of those servers lies meanwhile, to make room.
    aside: HashMap<String, f32>,
    /// Where it would go if it were dropped now.
    pub over: Option<usize>,
    /// Where it hangs above the table.
    pub at: Vec3,
    /// Whether it was dropped, and is waiting for the rules engine.
    dropped: bool,
}

impl Dragging {
    /// Whether this card is held.
    pub fn holds(&self, key: &str) -> bool {
        self.0.as_ref().is_some_and(|held| held.key == key)
    }

    /// How far up the table a piece of ice lies while one more is held.
    pub fn aside(&self, ice: &str) -> Option<f32> {
        self.0.as_ref()?.aside.get(ice).copied()
    }

    /// While a card is held, whether it can go on this one, and whether it is
    /// about to.
    pub fn onto(&self, card: &str) -> Option<(bool, bool)> {
        let held = self.0.as_ref()?;
        let can = !held.dropped
            && held
                .landings
                .iter()
                .any(|to| to.on.as_deref() == Some(card));
        let will = held.landing().and_then(|to| to.on.as_deref()) == Some(card);
        Some((can, can && will))
    }
}

impl Held {
    pub fn landing(&self) -> Option<&Landing> {
        self.landings.get(self.over?)
    }

    /// Where it would lie if it were dropped now and has a place of its own there.
    pub fn slot(&self) -> Option<Slot> {
        *self.slots.get(self.over?)?
    }
}

/// A card was dropped where it can go.
#[derive(Message)]
pub struct Dropped(pub Landing);

/// The card in the grip that is raised to be read.
#[derive(Resource, Default, PartialEq)]
pub struct Raised(pub Option<String>);

/// Where the pointer is on a level this high above the table.
pub fn under(camera: (&Camera, &GlobalTransform), pointer: Vec2, height: f32) -> Option<Vec3> {
    let ray = camera.0.viewport_to_world(camera.1, pointer).ok()?;
    let along = (height - ray.origin.y) / ray.direction.y;
    (along > 0.0).then(|| ray.origin + ray.direction * along)
}

/// Raises the card in the grip that the pointer is at. Which one goes by where
/// the cards lie in the fan, not by the raised card that covers its neighbours,
/// so moving along the grip always finds the next card at once.
pub fn raise(
    pointers: Query<(&PointerId, &PointerLocation)>,
    camera: Single<(&Camera, &GlobalTransform)>,
    table: Res<Table>,
    dragging: Res<Dragging>,
    cards: Query<(&Card, &crate::cards::Hovered)>,
    mut raised: ResMut<Raised>,
) {
    let in_hand = || {
        cards
            .iter()
            .filter(|(card, _)| card.place.zone == Zone::Hand)
    };
    let on_the_fan = in_hand().any(|(_, hovered)| hovered.0);
    let mouse = pointers.iter().find(|(id, _)| id.is_mouse());
    let pointer = mouse.and_then(|(_, place)| Some(place.location()?.position));
    let spot = pointer.and_then(|pointer| under(*camera, pointer, HELD));
    let spot =
        spot.filter(|_| on_the_fan && dragging.0.is_none() && Grip::of(&table.scene) == Grip::Fan);
    let Some(spot) = spot else {
        raised.set_if_neq(Raised(None));
        return;
    };
    let places: Vec<&Place> = in_hand().map(|(card, _)| &card.place).collect();
    let still = |key: &String| places.iter().any(|place| place.key == *key);
    // Above the fan there is only the raised card itself.
    let above = |place: &Place| -spot.z > place.at.y + place.width * CARD / 2.0;
    if raised.0.as_ref().is_some_and(still) && places.iter().all(|place| above(place)) {
        return;
    }
    raised.set_if_neq(Raised(in_fan(&places, spot.x)));
}

/// The card of the fan that shows at this distance along it. Each lies on the
/// one to its left.
fn in_fan(places: &[&Place], x: f32) -> Option<String> {
    let left = |place: &Place| place.at.x - place.width / 2.0;
    let mut cards = places.to_vec();
    cards.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
    let begun = cards.iter().rev().find(|place| left(place) <= x);
    begun.or(cards.first()).map(|place| place.key.clone())
}

pub fn pick_up(
    drag: On<PointerDrag>,
    cards: Query<&Card>,
    table: Res<Table>,
    playback: Res<Playback>,
    camera: Single<(&Camera, &GlobalTransform)>,
    mut dragging: ResMut<Dragging>,
) {
    if drag.button != PointerButton::Primary || playback.busy() {
        return;
    }
    let Ok(card) = cards.get(drag.entity) else {
        return;
    };
    let pointer = drag.pointer.position;
    if dragging.0.is_none() {
        // Only the pointer going past this mark picks it up, so that a card
        // that was put back stays there.
        let before = (drag.distance - drag.delta).length();
        let begins = before < SLACK && drag.distance.length() >= SLACK;
        let Some(from) = under(*camera, pointer, HALF_WAY_UP).filter(|_| begins) else {
            return;
        };
        if card.place.zone != Zone::Hand {
            return;
        }
        let landings = table.landings(&card.place.key);
        let board = &table.scene.board;
        let slots = landings.iter().map(|landing| {
            let spot = landing.at.as_ref()?;
            Some(table.layout().slot(board, spot))
        });
        dragging.0 = Some(Held {
            key: card.place.key.clone(),
            slots: slots.collect(),
            aside: table.layout().aside(board, &landings),
            landings,
            over: None,
            at: from,
            dropped: false,
        });
    }
    let Some(held) = dragging
        .0
        .as_mut()
        .filter(|held| held.key == card.place.key)
    else {
        return;
    };
    if let Some(at) = under(*camera, pointer, HALF_WAY_UP) {
        held.at = at;
    }
    if let Some(spot) = under(*camera, pointer, 0.0) {
        let spot = Vec2::new(spot.x, -spot.z);
        let places: Vec<&Place> = cards.iter().map(|card| &card.place).collect();
        // Nearer to the player than this, it goes back to their hand.
        let back = spot.y < table.layout().edge;
        let over = || landing_at(&held.landings, &held.slots, spot, &places);
        held.over = if back { None } else { over() };
    }
}

/// Where a card dropped here would go: the nearest thing it can go on, the server
/// it is over, or else the table itself.
fn landing_at(
    landings: &[Landing],
    slots: &[Option<Slot>],
    spot: Vec2,
    places: &[&Place],
) -> Option<usize> {
    let here = slots.iter().position(|slot| {
        slot.is_some_and(|slot| (spot.x - slot.lane.x).abs() <= slot.lane.width / 2.0)
    });
    if here.is_some() {
        return here;
    }
    let away = |on: &String| {
        let place = places.iter().find(|place| place.key == *on)?;
        Some(beside(place, spot))
    };
    let nearest = landings.iter().enumerate().filter_map(|(number, landing)| {
        let away = away(landing.on.as_ref()?)?;
        (away <= NEAR).then_some((number, away))
    });
    let nearest = nearest.min_by(|a, b| a.1.total_cmp(&b.1));
    let anywhere = || landings.iter().position(is_anywhere);
    nearest.map(|(number, _)| number).or_else(anywhere)
}

/// Whether a card goes on the table, but to no one place there.
fn is_anywhere(landing: &Landing) -> bool {
    landing.on.is_none() && landing.at.is_none()
}

/// How far a point is from the edge of a card, or 0 if it is on it.
fn beside(place: &Place, spot: Vec2) -> f32 {
    let tall = if place.zone == Zone::Ice { ICE } else { CARD };
    let half = Vec2::new(place.width, place.width * tall) / 2.0;
    ((spot - place.at).abs() - half).max(Vec2::ZERO).length()
}

pub fn let_go(
    end: On<PointerDragEnd>,
    mut dragging: ResMut<Dragging>,
    mut dropped: MessageWriter<Dropped>,
    mut picks: MessageWriter<Pick>,
) {
    if end.button != PointerButton::Primary {
        return;
    }
    let Some(held) = dragging.0.as_mut().filter(|held| !held.dropped) else {
        return;
    };
    let Some(landing) = held.landing().cloned() else {
        dragging.0 = None;
        return;
    };
    let same_spot = held
        .landings
        .iter()
        .filter(|other| other.on == landing.on && other.at == landing.at);
    if same_spot.count() > 1 {
        // It can be used in several ways there.
        picks.write(Pick::Menu(landing.option));
        dragging.0 = None;
    } else {
        held.dropped = true;
        dropped.write(Dropped(landing));
    }
}

/// Puts the card back, on Escape or a click of the right button, and forgets a
/// dropped one once the table shows where it went.
pub fn forget(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    table: Res<Table>,
    playback: Res<Playback>,
    mut dragging: ResMut<Dragging>,
) {
    let Some(held) = &dragging.0 else { return };
    let given_up = keys.just_pressed(KeyCode::Escape) || buttons.just_pressed(MouseButton::Right);
    // Where it can go was worked out for the table as it was, so any change,
    // such as taking back a step, puts it back as well.
    let over = table.is_changed() || held.dropped && !playback.busy();
    if over || !held.dropped && given_up {
        dragging.0 = None;
    }
}

/// A frame of light around where a card can be dropped, if that is no one
/// thing.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Area {
    Table,
    Discards,
}

/// Lights the part of the table that the held card goes to.
pub fn light_area(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    dragging: Res<Dragging>,
    mut areas: Query<(
        Entity,
        &Area,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut made_for: Local<Option<Side>>,
) {
    let layout = table.layout();
    let (discards, size) = layout.discards(&table.scene.board);
    if made_for.replace(table.you()) != Some(table.you()) {
        for (area, ..) in &areas {
            commands.entity(area).despawn();
        }
        for (area, middle, size) in [
            (Area::Table, layout.open.0, layout.open.1),
            (Area::Discards, discards, size + 0.16),
        ] {
            commands.spawn((
                area,
                Mesh3d(meshes.add(Shape::default().band(size, 0.08, 0.03).build())),
                MeshMaterial3d(materials.add(shine(TEAL, 0.0))),
                Transform::from_translation(at(middle.x, middle.y, 0.02)),
            ));
        }
        return;
    }
    let held = dragging.0.as_ref().filter(|held| !held.dropped);
    let can = held.is_some_and(|held| held.landings.iter().any(is_anywhere));
    let will = held.and_then(Held::landing).is_some_and(is_anywhere);
    let discarding = matches!(table.asking(), "Discard" | "TrashFromHand");
    let wanted = if discarding {
        Area::Discards
    } else {
        Area::Table
    };
    let part = ease(&time, 14.0);
    for (_, area, mut place, material) in &mut areas {
        if *area == Area::Discards {
            // Archives move when there are many servers.
            place.set_if_neq(Transform::from_translation(at(
                discards.x, discards.y, 0.02,
            )));
        }
        let to = match () {
            () if *area != wanted || !can => TEAL * 0.0,
            () if will => ACID * 1.2,
            () => TEAL * 0.9,
        };
        fade(&mut materials, material, to, part);
    }
}

/// Part of a place that the held card can go to.
#[derive(Component)]
pub struct Free;

/// Draws a place for the held card at every server it can go to, with what it
/// costs to install it there.
pub fn draw_slots(
    mut commands: Commands,
    table: Res<Table>,
    dragging: Res<Dragging>,
    letters: Res<Letters>,
    old: Query<Entity, With<Free>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut drawn: Local<Option<(String, Option<usize>)>>,
) {
    let held = dragging.0.as_ref().filter(|held| !held.dropped);
    let now = held.map(|held| (held.key.clone(), held.over));
    if now == *drawn {
        return;
    }
    *drawn = now;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some(held) = held else { return };
    let l = &*letters;
    let layout = table.layout();
    let mut done: Vec<&Landing> = Vec::new();
    for (number, (landing, slot)) in held.landings.iter().zip(&held.slots).enumerate() {
        let (Some(slot), Some(spot)) = (slot, &landing.at) else {
            continue;
        };
        if done.iter().any(|other| other.at == landing.at) {
            continue;
        }
        done.push(landing);
        let will = held.over == Some(number);
        let colour = if will { ACID * 1.2 } else { TEAL * 1.1 };
        let dashes = Shape::default().dashes(slot.size, 0.05, 0.03, 0.1);
        commands.spawn((
            Free,
            Mesh3d(meshes.add(dashes.build())),
            MeshMaterial3d(materials.add(glow(colour, 1.0))),
            Transform::from_translation(at(slot.at.x, slot.at.y, 0.16)),
        ));
        let costs = &table.options()[landing.option].costs;
        let credits = costs.iter().find(|(_, unit)| *unit == "credit");
        // While the card is there, it goes under it.
        let below = if will { slot.size.y / 2.0 + 0.2 } else { 0.0 };
        label(&mut commands, slot.at - Vec2::Y * below).with_children(|row| {
            let ink = if will { LIME } else { INK };
            match credits.filter(|(credits, _)| *credits > 0) {
                Some((credits, unit)) => l.costs(row, &[(*credits, unit)], Size::Strong, ink),
                None => drop(row.spawn(l.text("Free", Size::Words, ink))),
            }
        });
        if spot.server.is_none() {
            label(&mut commands, Vec2::new(slot.lane.x, layout.names)).with_child(l.text(
                "New server",
                Size::Words,
                INK,
            ));
        }
    }
}

/// Words that lie on a point of the table for as long as a card is held.
fn label<'a>(commands: &'a mut Commands, spot: Vec2) -> EntityCommands<'a> {
    commands.spawn((
        Free,
        Pin(at(spot.x, spot.y, 0.0)),
        Node {
            position_type: PositionType::Absolute,
            align_items: AlignItems::Center,
            column_gap: px(5),
            padding: UiRect::axes(px(9), px(3)),
            border_radius: BorderRadius::all(px(7)),
            ..default()
        },
        plate(),
        UiTransform::from_translation(Val2::percent(-50.0, -50.0)),
        GlobalZIndex(6),
        Pickable::IGNORE,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_card_goes_back_once_the_table_changes() {
        let mut app = App::new();
        let table = Table::new(Side::Runner, icebreach_play::Matchup::STARTER.players(), 1);
        app.insert_resource(table)
            .init_resource::<Playback>()
            .init_resource::<Dragging>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, forget);
        app.update();
        app.world_mut().resource_mut::<Dragging>().0 = Some(Held {
            key: "card".to_owned(),
            landings: Vec::new(),
            slots: Vec::new(),
            aside: HashMap::new(),
            over: None,
            at: Vec3::ZERO,
            dropped: false,
        });
        app.update();
        assert!(app.world().resource::<Dragging>().holds("card"));
        app.world_mut().resource_mut::<Table>().set_changed();
        app.update();
        assert!(app.world().resource::<Dragging>().0.is_none());
    }

    fn place(key: &str, zone: Zone, at: Vec2, width: f32) -> Place {
        Place {
            key: key.to_owned(),
            name: None,
            hidden: false,
            side: Side::Corp,
            zone,
            at,
            height: 0.0,
            width,
            turn: 0.0,
        }
    }

    #[test]
    fn the_next_card_of_the_fan_is_found_as_soon_as_it_shows() {
        let fan: Vec<Place> = (0..5)
            .map(|i| {
                let at = Vec2::new(i as f32 * 0.6, -3.3);
                place(&i.to_string(), Zone::Hand, at, 1.0)
            })
            .collect();
        let fan: Vec<&Place> = fan.iter().collect();
        let found = |x| in_fan(&fan, x).expect("there are cards");
        assert_eq!(found(-0.4), "0");
        assert_eq!(found(0.09), "0");
        assert_eq!(found(0.11), "1");
        assert_eq!(found(2.8), "4");
        assert_eq!(found(-3.0), "0");
    }

    #[test]
    fn a_card_lands_on_the_nearest_ice_it_can_go_on() {
        let ice = [
            place("a", Zone::Ice, Vec2::new(0.0, 2.0), 1.2),
            place("b", Zone::Ice, Vec2::new(0.0, 1.0), 1.2),
        ];
        let ice: Vec<&Place> = ice.iter().collect();
        let landing = |id: &str, option| Landing {
            option,
            on: Some(id.to_owned()),
            at: None,
            does: String::new(),
        };
        let landings = [landing("a", 0), landing("b", 1)];
        let over = |x, y| landing_at(&landings, &[], Vec2::new(x, y), &ice);
        assert_eq!(over(0.0, 2.1), Some(0));
        assert_eq!(over(0.5, 1.3), Some(1));
        assert_eq!(over(0.8, 1.0), Some(1));
        assert_eq!(over(3.0, 1.0), None);
    }
}
