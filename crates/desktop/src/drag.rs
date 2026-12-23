//! Picking up a card from the grip and dropping it where it goes.
//!
//! Everywhere it can go lights up while it is held. Where that is comes from
//! the rules engine, which is also told where the card was dropped, so nothing
//! has to be asked afterwards.

use bevy::picking::pointer::{PointerId, PointerLocation};
use bevy::prelude::*;
use icebreach_play::{Landing, Spot};

use crate::cards::Card;
use crate::depths::fade;
use crate::game::{Pick, Playback, Table};
use crate::layout::{CARD, HEAP, ICE, PILE, Place, Zone, hand_is_low, lanes};
use crate::mesh::Shape;
use crate::table::{ACID, HALF_WAY_UP, TEAL, Unreflected, at, glow};

/// How many pixels the pointer has to go before it is no longer a click.
const SLACK: f32 = 8.0;
/// How far beside a card one can be dropped and still count as on it.
const NEAR: f32 = 0.4;
/// Cards dropped nearer to the player than this go back to the grip.
const EDGE: f32 = -2.25;
/// The part of the table where the Runner's cards go.
const PLAY_AREA: (Vec2, Vec2) = (Vec2::new(-0.93, -1.27), Vec2::new(9.3, 2.0));

/// The card being dragged, if one is.
#[derive(Resource, Default)]
pub struct Dragging(pub Option<Held>);

pub struct Held {
    pub key: String,
    /// Everywhere it can go.
    pub landings: Vec<Landing>,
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

    /// While a card is held, whether it can go here, and whether it is about
    /// to.
    pub fn onto(&self, spot: &Spot) -> Option<(bool, bool)> {
        let held = self.0.as_ref()?;
        let can = !held.dropped && held.landings.iter().any(|to| to.on.as_ref() == Some(spot));
        let will = held.landing().and_then(|to| to.on.as_ref()) == Some(spot);
        Some((can, can && will))
    }
}

impl Held {
    pub fn landing(&self) -> Option<&Landing> {
        self.landings.get(self.over?)
    }
}

/// A card was dropped where it can go.
#[derive(Message)]
pub struct Dropped(pub Landing);

/// The card in the grip that is raised to be read.
#[derive(Resource, Default, PartialEq)]
pub struct Raised(pub Option<String>);

/// Where the pointer is on a level this high above the table.
fn under(camera: (&Camera, &GlobalTransform), pointer: Vec2, height: f32) -> Option<Vec3> {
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
    let spot = pointer.and_then(|pointer| under(*camera, pointer, 1.0));
    let spot = spot.filter(|_| on_the_fan && dragging.0.is_none() && !hand_is_low(&table.scene));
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
        dragging.0 = Some(Held {
            key: card.place.key.clone(),
            landings: table.landings(&card.place.key),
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
        held.over = landing_at(&held.landings, spot, &places, &table);
    }
}

/// Where a card dropped here would go: the nearest thing it can go on, or else
/// the table itself.
fn landing_at(landings: &[Landing], spot: Vec2, places: &[&Place], table: &Table) -> Option<usize> {
    if spot.y < EDGE {
        return None;
    }
    let servers = &table.scene.board.servers;
    let away = |on: &Spot| match on {
        Spot::Card(id) => {
            let place = places.iter().find(|place| place.key == *id)?;
            Some(beside(place, spot))
        }
        Spot::Server(name) => {
            let number = servers.iter().position(|server| server.name == *name)?;
            let lane = lanes(servers.len())[number];
            let inside = (spot.x - lane.x).abs() <= lane.width / 2.0 && spot.y > -0.3;
            inside.then_some(0.0)
        }
    };
    let nearest = landings.iter().enumerate().filter_map(|(number, landing)| {
        let away = away(landing.on.as_ref()?)?;
        (away <= NEAR).then_some((number, away))
    });
    let nearest = nearest.min_by(|a, b| a.1.total_cmp(&b.1));
    let anywhere = || landings.iter().position(|landing| landing.on.is_none());
    nearest.map(|(number, _)| number).or_else(anywhere)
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
    let same_spot = held.landings.iter().filter(|other| other.on == landing.on);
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
    Rig,
    Heap,
}

/// Lights the part of the table that the held card goes to.
pub fn light_area(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    dragging: Res<Dragging>,
    areas: Query<(&Area, &MeshMaterial3d<StandardMaterial>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if areas.is_empty() {
        let heap = Vec2::new(PILE, PILE * CARD) + 0.16;
        for (area, middle, size) in [
            (Area::Rig, PLAY_AREA.0, PLAY_AREA.1),
            (Area::Heap, HEAP, heap),
        ] {
            let light = StandardMaterial {
                alpha_mode: AlphaMode::Add,
                reflectance: 0.0,
                ..glow(TEAL, 0.0)
            };
            commands.spawn((
                area,
                Unreflected,
                Mesh3d(meshes.add(Shape::default().band(size, 0.08, 0.03).build())),
                MeshMaterial3d(materials.add(light)),
                Transform::from_translation(at(middle.x, middle.y, 0.02)),
            ));
        }
        return;
    }
    let held = dragging.0.as_ref().filter(|held| !held.dropped);
    let can = held.is_some_and(|held| held.landings.iter().any(|to| to.on.is_none()));
    let will = held
        .and_then(Held::landing)
        .is_some_and(|to| to.on.is_none());
    let discarding = matches!(table.asking(), "Discard" | "TrashFromHand");
    let wanted = if discarding { Area::Heap } else { Area::Rig };
    let ease = 1.0 - (-time.delta_secs() * 14.0).exp();
    for (area, material) in &areas {
        let to = match () {
            () if *area != wanted || !can => TEAL * 0.0,
            () if will => ACID * 2.2,
            () => TEAL * 1.4,
        };
        fade(&mut materials, material, to, ease);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_card_goes_back_once_the_table_changes() {
        let mut app = App::new();
        let table = Table::new(icebreach_play::Matchup::STARTER, 1);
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
            on: Some(Spot::Card(id.to_owned())),
            does: String::new(),
        };
        let landings = [landing("a", 0), landing("b", 1)];
        let session = icebreach_play::Session::new(1);
        let table = Table::playing(icebreach_play::Matchup::STARTER, session);
        let over = |x, y| landing_at(&landings, Vec2::new(x, y), &ice, &table);
        assert_eq!(over(0.0, 2.1), Some(0));
        assert_eq!(over(0.5, 1.3), Some(1));
        assert_eq!(over(0.8, 1.0), Some(1));
        assert_eq!(over(3.0, 1.0), None);
        assert_eq!(over(0.0, -3.3), None);
    }
}
