//! Installing cards: where they can go, what has to make room for them, and what
//! that costs.

use super::{Frame, Pending, Position};
use crate::ability::{Constant, Price};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::refusal::{Refusal, ensure};
use crate::run::Promise;
use crate::state::{Installing, State};
use crate::{
    Card, CardDef, CardType, Choice, DecisionKind, Destination, Event, ObjectId, ServerId, Side,
    Subtype,
};

impl Position {
    /// Whether a card can be installed now, wherever it goes and whatever it
    /// costs.
    pub(super) fn check_installable(&self, card: Card) -> Result<(), Refusal> {
        card.def
            .constants()
            .try_for_each(|constant| match constant {
                Constant::InstallOnlyIf(condition) => {
                    let holds = self.state.holds(condition, card.id);
                    ensure(holds, Refusal::Only(condition))
                }
                _ => Ok(()),
            })
    }

    /// Every way to install a card at this price.
    pub(super) fn ways_to_install(&self, card: Card, price: Price) -> Vec<Choice> {
        if self.check_installable(card).is_err() {
            return Vec::new();
        }
        let identity = self.state.players[card.def.side].identity;
        let mut identity = self.state.constants_of(identity);
        let faceup =
            card.def.is_agenda() && identity.any(|constant| *constant == Constant::FaceupAgendas);
        let always = card.def.installs_faceup();
        let at = self.destinations(card, price);
        let card = card.id;
        let openly = at.iter().filter(|_| faceup || always);
        let openly = openly.map(|&at| Choice::InstallFaceup { card, at });
        let normally = at.iter().filter(|_| !always);
        let normally = normally.map(|&at| Choice::Install { card, at });
        normally.chain(openly).collect()
    }

    /// Where a card could be installed at this price, if anywhere [8.5.2].
    fn destinations(&self, card: Card, price: Price) -> Vec<Destination> {
        let state = &self.state;
        match card.def.card_type {
            CardType::Identity { .. } | CardType::Event | CardType::Operation { .. } => Vec::new(),
            CardType::Hardware { .. } | CardType::Program { .. } | CardType::Resource => {
                let funds = state.funds(Side::Runner, Spending::Installing(card));
                if card.def.memory() > state.memory_limit() {
                    return Vec::new();
                }
                let mut at: Vec<Destination> = if card.def.is(Subtype::Trojan) {
                    let ice = state.servers.iter().flat_map(|server| &server.ice);
                    ice.map(|ice| Destination::On(ice.card.id)).collect()
                } else {
                    vec![Destination::Rig]
                };
                let hosts = state.rig.iter().map(|installed| installed.card);
                let hosts = hosts.filter(|host| hosting(*host, card, state.turn).is_some());
                at.extend(hosts.map(|host| Destination::On(host.id)));
                at.retain(|at| {
                    self.rig_price(state, card, price, *at) <= funds
                        && self.can_make_room(card, price, *at, None)
                });
                at
            }
            // Ice costs credits, but trashing the ice already there brings the
            // cost down to 0, so it can go anywhere [8.5.6b].
            CardType::Agenda { .. }
            | CardType::Asset { .. }
            | CardType::Upgrade { .. }
            | CardType::Ice { .. } => state
                .servers
                .iter()
                .filter(|server| server.is_remote() || !card.def.fills_a_remote())
                .map(|server| Destination::Server(server.id))
                .chain(
                    state
                        .has_room_for_remote()
                        .then_some(Destination::NewRemote),
                )
                .filter(|at| {
                    card.def.can_be_in(match at {
                        Destination::Server(id) => *id,
                        _ => ServerId::Remote(0),
                    })
                })
                .collect(),
        }
    }

    pub(super) fn install_step(&mut self) {
        let installing = self.state.installing.expect("a card is on its way");
        let Installing {
            card, price, at, ..
        } = installing;
        let mut options: Vec<Choice> = self
            .replaceable(installing)
            .into_iter()
            .filter(|old| self.can_make_room(card, price, at, Some(old.id)))
            .map(|old| Choice::Trash(old.id))
            .collect();
        if options.is_empty() {
            self.pay_to_install();
            return;
        }
        if self.has_room(installing) {
            options.insert(0, Choice::Done);
        }
        self.frames.push(Frame::Install);
        self.ask(installing.side, DecisionKind::MakeRoom, options);
    }

    /// Cards that may be trashed to make way for the new one [8.5.6].
    fn replaceable(&self, installing: Installing) -> Vec<Card> {
        let cards = match installing.at {
            Destination::NewRemote => &[],
            Destination::Rig | Destination::On(_) => self.state.rig.as_slice(),
            Destination::Server(id) => {
                let server = self.state.server(id);
                if installing.card.def.is_ice() {
                    server.ice.as_slice()
                } else {
                    server.root.as_slice()
                }
            }
        };
        cards
            .iter()
            .map(|installed| installed.card)
            .filter(|card| {
                installing.side == Side::Corp || (is_program(installing.card) && is_program(*card))
            })
            .collect()
    }

    /// Whether the card can go in without trashing anything more.
    fn has_room(&self, installing: Installing) -> bool {
        let def = installing.card.def;
        let there = self.replaceable(installing);
        let slot_free =
            !def.fills_a_remote() || !there.iter().any(|card| card.def.fills_a_remote());
        // A server has room for one region [3.6.5d].
        let region = |card: &CardDef| card.is(Subtype::Region);
        let region_free = !region(def) || !there.iter().any(|card| region(card.def));
        let spending = Spending::Installing(installing.card);
        slot_free
            && region_free
            && self.install_cost(installing) <= self.state.funds(installing.side, spending)
            && self.state.memory_used() + def.memory() <= self.state.memory_limit()
    }

    /// What a card of the Runner's costs to install there at this price.
    #[allow(clippy::unused_self, reason = "reads better with the others")]
    fn rig_price(&self, state: &State, card: Card, price: Price, at: Destination) -> u32 {
        let host = match at {
            Destination::On(host) => state.find_installed(host),
            _ => None,
        };
        let spared = host.and_then(|host| hosting(host.card, card, state.turn));
        let cost = state.rig_cost(card).saturating_sub(spared.unwrap_or(0));
        match price {
            Price::Full => cost,
            Price::Less(less) => cost.saturating_sub(less),
            Price::More(more) => cost + more,
            Price::LessEach(_) => unreachable!("what it comes to is settled first"),
            Price::Free | Price::NoCredits => 0,
        }
    }

    /// Whether the Runner can still pay for a card once they have trashed this
    /// one and whatever else has to go to make room. What goes may be what made
    /// the card cheaper, or have the credits for it. The Corp always can.
    fn can_make_room(
        &self,
        card: Card,
        price: Price,
        at: Destination,
        trashed: Option<ObjectId>,
    ) -> bool {
        if card.def.side == Side::Corp {
            return true;
        }
        let Some(trashed) = trashed else {
            return self.some_way_fits(&self.state, card, price, at);
        };
        let mut state = self.state.clone();
        state.leave_out(trashed);
        self.some_way_fits(&state, card, price, at)
    }

    /// Whether trashing some of the programs there, or none, leaves enough
    /// memory and credits for this card.
    fn some_way_fits(&self, state: &State, card: Card, price: Price, at: Destination) -> bool {
        let programs = state.rig.iter().map(|installed| installed.card);
        let in_the_way = programs.filter(|program| program.def.memory() > 0);
        let in_the_way: Vec<_> = in_the_way.map(|program| program.id).collect();
        self.fits_without(state, card, price, at, &in_the_way)
    }

    /// The same for trashing only some of these. It does not matter in which
    /// order they go, so each combination is tried once.
    fn fits_without(
        &self,
        state: &State,
        card: Card,
        price: Price,
        at: Destination,
        programs: &[ObjectId],
    ) -> bool {
        if state.memory_used() + card.def.memory() <= state.memory_limit() {
            let funds = state.funds(Side::Runner, Spending::Installing(card));
            return self.rig_price(state, card, price, at) <= funds;
        }
        programs.iter().enumerate().any(|(index, program)| {
            let mut without = state.clone();
            without.leave_out(*program);
            self.fits_without(&without, card, price, at, &programs[index + 1..])
        })
    }

    /// Ice costs 1 credit for each piece already there. Other Corp cards are
    /// free to install [8.5.11a].
    fn install_cost(&self, installing: Installing) -> u32 {
        let Installing {
            card, price, at, ..
        } = installing;
        match (installing.side, at) {
            _ if matches!(price, Price::Free | Price::NoCredits) => 0,
            (Side::Runner, _) => self.rig_price(&self.state, card, price, at),
            (Side::Corp, Destination::Server(id)) if installing.card.def.is_ice() => {
                let ice = self.state.server(id).ice.len();
                let cost = u32::try_from(ice).expect("a server never has that much ice");
                match installing.price {
                    Price::Less(less) => cost.saturating_sub(less),
                    _ => cost,
                }
            }
            (Side::Corp, _) => 0,
        }
    }

    pub(super) fn pay_to_install(&mut self) {
        let installing = self.state.installing.expect("a card is on its way");
        let cost = self.install_cost(installing);
        if let Price::Less(less) = installing.price {
            let full = self.install_cost(Installing {
                price: Price::Full,
                ..installing
            });
            self.state.spare = less.saturating_sub(full);
        }
        if installing.price == Price::NoCredits {
            self.state.spare = u32::MAX;
        }
        self.state.installing = Some(Installing {
            for_nothing: cost == 0,
            ..installing
        });
        self.frames.push(Frame::Installed);
        self.owe(installing.side, cost, Spending::Installing(installing.card));
    }

    pub(super) fn finish_install(&mut self, events: &mut Vec<Event>) {
        let Installing {
            card,
            for_nothing,
            then,
            was,
            from_hand: from_hq,
            from_host,
            ..
        } = self.state.finish_install(events);
        // What a card goes on to say about the one it had installed.
        for frame in &mut self.frames {
            if let Frame::Resolve { context, .. } | Frame::InstallFrom { context, .. } = frame
                && context.it == Some(was)
            {
                context.it = Some(card.id);
            }
        }
        let mut pending = if card.def.side == Side::Runner {
            self.state.refill(card, events);
            self.hear(Happening::Installed {
                card,
                for_nothing,
                from_host,
            })
        } else {
            let server = self.state.whereabouts(card.id);
            self.hear(Happening::CorpInstalled {
                card: card.id,
                from_hq,
                in_root: !card.def.is_ice(),
                in_remote: server.is_some_and(ServerId::is_remote),
            })
        };
        if let Some((source, install)) = then {
            let promise = Pending::promised(Promise {
                source,
                it: Some(card.id),
                server: None,
                effects: &install.then,
            });
            if install.at_once {
                pending.push(promise);
            } else {
                self.frames.push(Frame::Reaction(vec![promise]));
            }
        }
        self.frames.push(Frame::Reaction(pending));
    }

    /// Begins to install a card, as an action or because a card says so.
    pub(super) fn install(
        &mut self,
        side: Side,
        card: ObjectId,
        at: Destination,
        faceup: bool,
        events: &mut Vec<Event>,
    ) {
        let mut price = Price::Full;
        let mut then = None;
        let mut revealed = false;
        let mut searched = None;
        if let Some(Frame::InstallFrom {
            context,
            install,
            left,
            ..
        }) = self.frames.last_mut()
        {
            *left -= 1;
            price = self.state.settled(install.price, context.source.id);
            revealed = install.revealed;
            searched = Some(*install);
            if !install.then.is_empty() {
                then = Some((context.source, *install));
            }
        } else {
            self.state.spend_click(side, events);
        }
        if revealed {
            let found = self.state.locate(card).map(|found| found.card);
            self.state.reveal(side, found.into_iter().collect(), events);
        }
        let installing = self.state.begin_install(side, card, at, price);
        installing.faceup = faceup;
        installing.then = then;
        if let Some(install) = searched {
            self.note_found(install, card);
            self.stop_searching(install, side, events);
        }
        self.frames.push(Frame::Install);
    }

    pub(super) fn move_to_root(&mut self, id: ObjectId, server: ServerId, events: &mut Vec<Event>) {
        if let Some(installed) = self.state.find_installed(id) {
            let card = installed.card;
            self.state.move_to_root(id, server, events);
            self.announce(Happening::Moved(card));
        }
    }

    /// Asks where a card goes that is moving to another root.
    pub(super) fn move_to_root_step(&mut self, id: ObjectId) {
        let Some(installed) = self.state.find_installed(id) else {
            return;
        };
        let card = installed.card;
        let servers = self.state.other_roots(card).into_iter();
        let options: Vec<Choice> = servers.map(Choice::Server).collect();
        if !options.is_empty() {
            self.frames.push(Frame::MoveToRoot(id));
            self.ask(card.def.side, DecisionKind::Root, options);
        }
    }
}

/// How many credits less `card` costs to install on `host`, if it can be
/// installed there at all because `host` says so.
fn hosting(host: Card, card: Card, turn: u32) -> Option<u32> {
    host.def.constants().find_map(|constant| match constant {
        Constant::HostsInstalls(like, less) if like.fits(card, None, turn) => Some(*less),
        _ => None,
    })
}

const fn is_program(card: Card) -> bool {
    matches!(card.def.card_type, CardType::Program { .. })
}
