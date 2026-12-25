//! Says why something can't be done, next to whatever the player tried it with.

use bevy::prelude::*;

use crate::cards::Card;
use crate::drag::Dragging;
use crate::game::{Playback, Table};
use crate::hud::{INK, Letters, PANEL, Pin, Size, WARNING, pinned_at};
use crate::layout::{CARD, Zone};
use crate::table::at;

/// How long a card shakes, in seconds.
const SHAKE: f32 = 0.35;

/// What the player just tried in vain, if anything.
#[derive(Resource, Default)]
pub struct Refused(Option<Refusal>);

struct Refusal {
    with: Tried,
    why: String,
    /// For how many seconds it has been shown.
    age: f32,
}

/// What it was tried with.
#[derive(Clone, PartialEq)]
pub enum Tried {
    Card(String),
    Server(String),
}

impl Refused {
    /// Tells the player why nothing can be done with a card, if that is so.
    pub fn card(&mut self, table: &Table, key: &str) {
        if let Some(why) = table.why_not(key) {
            self.refuse(Tried::Card(key.to_owned()), why);
        }
    }

    /// Tells the player why a server can't be run on, if that is so.
    pub fn server(&mut self, table: &Table, name: &str) {
        if let Some(why) = table.why_no_run(name) {
            self.refuse(Tried::Server(name.to_owned()), why);
        }
    }

    fn refuse(&mut self, with: Tried, why: String) {
        self.0 = Some(Refusal {
            with,
            why,
            age: 0.0,
        });
    }

    /// Why nothing can be done with this card, if that is being told.
    pub fn about(&self, key: &str) -> Option<&str> {
        let refusal = self.0.as_ref()?;
        let about = matches!(&refusal.with, Tried::Card(card) if card == key);
        about.then_some(&*refusal.why)
    }

    /// How far aside a card is while it shakes.
    pub fn shake(&self, key: &str) -> Option<f32> {
        self.about(key)?;
        let age = self.0.as_ref()?.age;
        (age < SHAKE).then(|| 0.16 * (1.0 - age / SHAKE) * (age * 42.0).sin())
    }
}

impl Refusal {
    /// Long enough to read it.
    fn lasts(&self) -> f32 {
        2.0 + 0.05 * self.why.len() as f32
    }
}

/// Stops telling once it has been read, or the game has gone on.
pub fn forget(
    time: Res<Time>,
    table: Res<Table>,
    playback: Res<Playback>,
    dragging: Res<Dragging>,
    mut refused: ResMut<Refused>,
) {
    let Some(refusal) = &mut refused.0 else {
        return;
    };
    refusal.age += time.delta_secs();
    if matches!(&refusal.with, Tried::Card(card) if dragging.holds(card)) {
        refusal.age = refusal.age.min(SHAKE);
    }
    if refusal.age > refusal.lasts() || table.is_changed() || playback.busy() {
        refused.0 = None;
    }
}

/// The words over a card in hand, or at a server.
#[derive(Component)]
pub struct Reason;

/// Writes why over a card in hand, wherever that goes, or at a server. Other
/// cards have what they say beside them, and this along with it.
pub fn tell(
    mut commands: Commands,
    refused: Res<Refused>,
    table: Res<Table>,
    letters: Res<Letters>,
    cards: Query<(&Card, &Transform)>,
    mut old: Query<(Entity, &mut Pin), With<Reason>>,
    mut shown: Local<Option<(Tried, String)>>,
) {
    let refusal = refused.0.as_ref();
    let spot = refusal.and_then(|refusal| match &refusal.with {
        Tried::Card(key) => {
            let in_hand = |card: &Card| card.place.zone == Zone::Hand && card.place.key == *key;
            let (_, place) = cards.iter().find(|(card, _)| in_hand(card))?;
            let up = place.scale.z * CARD / 2.0 + 0.24;
            Some(place.translation - Vec3::Z * up)
        }
        Tried::Server(name) => {
            let layout = table.layout();
            let servers = &table.scene.board.servers;
            let number = servers.iter().position(|server| server.name == *name)?;
            Some(at(layout.lane(number, servers.len()).x, layout.names, 0.0))
        }
    });
    let says = refusal.filter(|_| spot.is_some());
    let says = says.map(|refusal| (refusal.with.clone(), refusal.why.clone()));
    if says == *shown {
        for (_, mut pin) in &mut old {
            pin.0 = spot.unwrap_or(pin.0);
        }
        return;
    }
    shown.clone_from(&says);
    for (entity, _) in &old {
        commands.entity(entity).despawn();
    }
    let (Some((_, why)), Some(spot)) = (says, spot) else {
        return;
    };
    let mut plate = commands.spawn((
        Reason,
        pinned_at(spot),
        BackgroundColor(PANEL.with_alpha(0.97)),
        BorderColor::all(WARNING),
        GlobalZIndex(10),
    ));
    plate.with_child(letters.text(&why, Size::Words, INK));
    plate.entry::<Node>().and_modify(|mut node| {
        node.max_width = px(560);
        node.padding = UiRect::axes(px(16), px(8));
        node.border = UiRect::left(px(4));
        node.border_radius = BorderRadius::ZERO;
    });
}
