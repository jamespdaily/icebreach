//! Where every card is. Whatever needs to find or move a card goes through
//! here, so no pile can be forgotten.

use crate::ability::Constant;
use crate::server::{Counters, Installed};
use crate::state::{State, new_object, take};
use crate::{Card, Cards, Event, ObjectId, Origin, Pile, ServerId, Side};

/// Somewhere a card can be. A hand, deck or discard pile is always its owner's
/// [1.12.2].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Identity,
    Hand,
    Deck,
    Discard,
    /// Out of the game.
    Removed,
    /// This player's score area, whoever the card belongs to.
    ScoreArea(Side),
    Rig,
    /// In or protecting this server.
    Server(ServerId),
    /// On this card, without being installed.
    On(ObjectId),
    /// Played, and not yet done with.
    PlayArea,
    /// Partway through being installed.
    Installing,
}

/// A card, and where it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Found {
    pub card: Card,
    pub place: Place,
    /// Whether both players can see what it is there.
    pub faceup: bool,
}

impl Found {
    pub const fn is_installed(self) -> bool {
        matches!(self.place, Place::Rig | Place::Server(_))
    }
}

impl State {
    /// Every card there is, once each.
    pub fn everywhere(&self) -> impl Iterator<Item = Found> {
        let found = |place, faceup| {
            move |card: &Card| Found {
                card: *card,
                place,
                faceup,
            }
        };
        let installed = |place| {
            move |installed: &Installed| Found {
                card: installed.card,
                place,
                faceup: installed.is_faceup(),
            }
        };
        let servers = self.servers.iter().flat_map(move |server| {
            let place = Place::Server(server.id);
            server.cards().map(installed(place))
        });
        let table = servers.chain(self.rig.iter().map(installed(Place::Rig)));
        let piles = [Side::Corp, Side::Runner]
            .into_iter()
            .flat_map(move |side| {
                let player = &self.players[side];
                let discard = player.discard.iter().map(|discarded| Found {
                    card: discarded.card,
                    place: Place::Discard,
                    faceup: discarded.faceup,
                });
                [&player.identity]
                    .into_iter()
                    .map(found(Place::Identity, true))
                    .chain(player.hand.iter().map(found(Place::Hand, false)))
                    .chain(discard)
                    .chain(player.deck.iter().map(found(Place::Deck, false)))
                    .chain(
                        player
                            .score_area
                            .iter()
                            .map(found(Place::ScoreArea(side), true)),
                    )
                    .chain(player.removed.iter().map(found(Place::Removed, true)))
            });
        let hosted = self.hosted.iter().map(|hosted| Found {
            card: hosted.card,
            place: Place::On(hosted.on),
            faceup: hosted.faceup,
        });
        let played = self.play_area.iter().map(|played| &played.card);
        let installing = self.installing.iter().map(|installing| Found {
            card: installing.card,
            place: Place::Installing,
            faceup: installing.faceup,
        });
        table
            .chain(hosted)
            .chain(played.map(found(Place::PlayArea, true)))
            .chain(installing)
            .chain(piles)
    }

    /// The card with this id, unless it has become another object since.
    pub fn locate(&self, id: ObjectId) -> Option<Found> {
        self.everywhere().find(|found| found.card.id == id)
    }

    /// A card in its owner's hand or discard pile.
    pub fn in_hand_or_discard(&self, id: ObjectId) -> Option<Card> {
        let found = self.locate(id)?;
        matches!(found.place, Place::Hand | Place::Discard).then_some(found.card)
    }

    /// Takes a card out of wherever it is.
    pub fn leave(&mut self, id: ObjectId) -> Found {
        let found = self
            .locate(id)
            .expect("only cards that are still there are moved");
        let owner = found.card.def.side;
        match found.place {
            Place::Rig | Place::Server(_) => {
                self.uninstall(id);
            }
            Place::On(_) => self.hosted.retain(|hosted| hosted.card.id != id),
            Place::PlayArea => self.play_area.retain(|played| played.card.id != id),
            Place::Hand => {
                take(&mut self.players[owner].hand, id);
            }
            Place::Discard => {
                let discard = &mut self.players[owner].discard;
                discard.retain(|discarded| discarded.card.id != id);
            }
            Place::Deck => self.leave_deck(owner, id),
            Place::ScoreArea(side) => {
                take(&mut self.players[side].score_area, id);
                self.on_others.retain(|(card, _)| *card != id);
                self.made_agendas.retain(|made| made.card != id);
            }
            Place::Identity | Place::Removed | Place::Installing => {
                unreachable!("nothing moves a card from {:?}", found.place)
            }
        }
        found
    }

    /// Takes a card out of a deck. Whoever was looking at it on top of there now
    /// looks at one card fewer.
    fn leave_deck(&mut self, owner: Side, id: ObjectId) {
        let deck = &mut self.players[owner].deck;
        if let Some(looking) = &mut self.looking
            && looking.deck == owner
            && deck
                .iter()
                .rev()
                .take(looking.cards)
                .any(|card| card.id == id)
        {
            looking.cards -= 1;
        }
        take(deck, id);
    }

    /// Moves a card to its owner's hand, or on top of their deck, which may
    /// still need shuffling after.
    pub fn give_back(&mut self, id: ObjectId, to: Pile, events: &mut Vec<Event>) {
        if self.find_installed(id).is_some() && self.goes_for_good(id) {
            self.remove_from_game(id, events);
            return;
        }
        let found = self.leave(id);
        let side = found.card.def.side;
        let card = new_object(&mut self.next_object, found.card.def);
        let player = &mut self.players[side];
        match to {
            Pile::Hand => player.hand.push(card),
            Pile::Deck => player.deck.push(card),
        }
        let (card, faceup) = (card.into(), found.faceup);
        events.push(if found.is_installed() {
            Event::TakenBack {
                side,
                was: id,
                card,
                faceup,
                to,
            }
        } else {
            Event::Returned {
                side,
                card,
                faceup,
                to_deck: to == Pile::Deck,
            }
        });
    }

    /// Takes a card out of the game for good.
    pub fn remove_from_game(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        if self.is_accessing(id) {
            self.accessing = None;
        }
        let def = self.leave(id).card.def;
        let side = def.side;
        let card = new_object(&mut self.next_object, def);
        self.players[side].removed.push(card);
        events.push(Event::Removed { side, card });
    }

    /// Puts a card on the bottom of its owner's deck.
    pub fn put_on_bottom(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let found = self.leave(id);
        let side = found.card.def.side;
        let card = new_object(&mut self.next_object, found.card.def);
        self.players[side].deck.insert(0, card);
        events.push(Event::PutOnBottom {
            side,
            card: card.into(),
            seen: found.faceup,
        });
    }

    /// Puts a card on top of its owner's deck.
    pub fn put_on_top(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        if self.find_installed(id).is_some() {
            self.give_back(id, Pile::Deck, events);
            return;
        }
        let def = self.leave(id).card.def;
        let side = def.side;
        let card = new_object(&mut self.next_object, def);
        self.players[side].deck.push(card);
        let card = card.into();
        events.push(Event::PutOnTop { side, card });
    }

    /// Reveals a card that its owner is looking at in their deck, and adds it to
    /// their hand.
    pub fn take_from_top(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let def = self.leave(id).card.def;
        let side = def.side;
        let card = new_object(&mut self.next_object, def);
        self.players[side].hand.push(card);
        self.showed.push(side);
        events.push(Event::Found { side, card });
    }

    /// Puts a card in a score area, whether it is an agenda or not.
    pub fn claim(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let def = self.leave(id).card.def;
        let card = new_object(&mut self.next_object, def);
        self.players[side].score_area.push(card);
        self.on_others.push((card.id, Counters::default()));
        let points = self.worth(card);
        events.push(Event::MadeAgenda {
            side,
            card,
            was: id,
            points,
        });
    }

    /// Puts a card on another, where it is not installed.
    pub fn put_onto(&mut self, id: ObjectId, on: ObjectId, faceup: bool, events: &mut Vec<Event>) {
        let found = self.leave(id);
        let from = match found.place {
            Place::Hand => Origin::Hand,
            Place::Deck => Origin::Deck,
            Place::Discard => Origin::Discard,
            _ => Origin::Play(id),
        };
        self.host(found.card.def, on, from, faceup, events);
    }

    /// Trashes a card that someone is looking at in a deck. The Runner's
    /// trashing one leaves it face up, since they know it [4.4.6b].
    pub fn trash_looked_at(&mut self, by: Side, id: ObjectId, events: &mut Vec<Event>) {
        let def = self.leave(id).card.def;
        let side = def.side;
        let card = new_object(&mut self.next_object, def);
        self.players[side].bury(card, Side::Runner == by || Side::Runner == side);
        events.push(Event::TrashedFromDeck {
            side,
            cards: Cards::Known(vec![card]),
        });
    }

    /// Whether an installed card leaves the game when it leaves play.
    pub fn goes_for_good(&self, id: ObjectId) -> bool {
        self.find_installed(id).is_some_and(|installed| {
            let mut constants = self.constants_of(installed.card);
            constants.any(|constant| *constant == Constant::RemovedWhenUninstalled)
        })
    }
}
