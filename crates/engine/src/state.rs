use std::ops::{Index, IndexMut};

use crate::rng::Rng;
use crate::run::Run;
use crate::server::{Installed, Server};
use crate::setup::ResolvedDeck;
use crate::{
    Card, CardDef, CardType, Cards, Constant, DamageKind, Destination, Event, ObjectId, ServerId,
    Side,
};

pub(crate) const STARTING_CREDITS: u32 = 5;
pub(crate) const STARTING_HAND: usize = 5;
const MAXIMUM_HAND_SIZE: i32 = 5;
const MEMORY_LIMIT: u32 = 4;

/// How a finished game ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Who won.
    pub winner: Side,
    /// Why they won.
    pub reason: WinReason,
}

/// The ways to win.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinReason {
    /// They have enough agenda points [1.7.2a].
    AgendaPoints,
    /// The Runner took more damage than they had cards, or ended a turn with a
    /// maximum hand size below 0 [1.7.2b].
    Flatlined,
    /// The Corp had to draw with too few cards in R&D [1.7.2c].
    CorpDeckedOut,
}

#[derive(Clone, Debug)]
pub(crate) struct Player {
    pub identity: Card,
    pub credits: u32,
    pub clicks: u32,
    /// The last card is the top of the deck.
    pub deck: Vec<Card>,
    pub hand: Vec<Card>,
    pub discard: Vec<DiscardedCard>,
    pub score_area: Vec<Card>,
    /// The last turn they took the basic action to draw, or 0.
    pub basic_draw_on: u32,
}

impl Player {
    pub fn points(&self) -> u32 {
        let points = |card: &Card| match card.def.card_type {
            CardType::Agenda { points, .. } => points,
            _ => 0,
        };
        self.score_area.iter().map(points).sum()
    }
}

/// A card partway through being installed [8.5.16].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Installing {
    pub side: Side,
    pub card: Card,
    pub at: Destination,
    /// Whether it goes just inward of the Runner's position, ignoring costs.
    pub inward: bool,
}

/// A card in the play area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayedCard {
    /// The card.
    pub card: Card,
    /// Credits on it.
    pub credits: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DiscardedCard {
    pub card: Card,
    pub faceup: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Players {
    corp: Player,
    runner: Player,
}

impl Index<Side> for Players {
    type Output = Player;

    fn index(&self, side: Side) -> &Player {
        match side {
            Side::Corp => &self.corp,
            Side::Runner => &self.runner,
        }
    }
}

impl IndexMut<Side> for Players {
    fn index_mut(&mut self, side: Side) -> &mut Player {
        match side {
            Side::Corp => &mut self.corp,
            Side::Runner => &mut self.runner,
        }
    }
}

/// The facts of a game, and the basic changes that can be made to them. Every
/// change reports itself as an event.
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub players: Players,
    pub play_area: Vec<PlayedCard>,
    pub installing: Option<Installing>,
    /// The last card the Runner installed.
    pub just_installed: Option<ObjectId>,
    /// Who is looking through their deck.
    pub searching: Option<Side>,
    /// The three central servers, then remotes from oldest to newest.
    pub servers: Vec<Server>,
    /// The Runner's installed cards, oldest first.
    pub rig: Vec<Installed>,
    pub run: Option<Run>,
    /// Servers the Runner has run this turn.
    pub run_this_turn: Vec<ServerId>,
    /// The last turn the Runner trashed a card they were accessing, or 0.
    pub accessed_trashed_on: u32,
    /// The last turn with a successful run, or 0.
    pub successful_run_on: u32,
    /// The last turn the Runner breached HQ, or 0.
    pub hq_breached_on: u32,
    /// What the last damage trashed.
    pub damaged: Vec<Card>,
    /// Tags on the Runner. With any at all they are tagged [10.5.2].
    pub tags: u32,
    /// Core damage the Runner has taken this game.
    pub core_damage: u32,
    points_to_win: u32,
    pub active: Side,
    pub turn: u32,
    pub outcome: Option<Outcome>,
    pub rng: Rng,
    pub next_object: u32,
    next_remote: u32,
    next_activation: u32,
}

impl State {
    pub fn new(seed: u64, points_to_win: u32, corp: ResolvedDeck, runner: ResolvedDeck) -> Self {
        let mut next_object = 0;
        let mut player = |deck: ResolvedDeck| Player {
            identity: new_object(&mut next_object, deck.identity),
            credits: STARTING_CREDITS,
            clicks: 0,
            deck: deck
                .cards
                .into_iter()
                .map(|def| new_object(&mut next_object, def))
                .collect(),
            hand: Vec::new(),
            discard: Vec::new(),
            score_area: Vec::new(),
            basic_draw_on: 0,
        };
        let players = Players {
            corp: player(corp),
            runner: player(runner),
        };
        Self {
            players,
            play_area: Vec::new(),
            installing: None,
            just_installed: None,
            searching: None,
            servers: [ServerId::Hq, ServerId::Rd, ServerId::Archives]
                .map(Server::new)
                .into(),
            rig: Vec::new(),
            run: None,
            run_this_turn: Vec::new(),
            accessed_trashed_on: 0,
            successful_run_on: 0,
            hq_breached_on: 0,
            damaged: Vec::new(),
            tags: 0,
            core_damage: 0,
            points_to_win,
            active: Side::Corp,
            turn: 0,
            outcome: None,
            rng: Rng::new(seed),
            next_object,
            next_remote: 1,
            next_activation: 0,
        }
    }

    pub fn shuffle(&mut self, side: Side, events: &mut Vec<Event>) {
        let deck = &mut self.players[side].deck;
        self.rng.shuffle(deck);
        // Nobody can tell which card is which any more [1.12.3].
        for card in deck {
            *card = new_object(&mut self.next_object, card.def);
        }
        events.push(Event::Shuffled { side });
    }

    pub fn return_hand_to_deck(&mut self, side: Side, events: &mut Vec<Event>) {
        let player = &mut self.players[side];
        let cards = player.hand.len();
        player.deck.append(&mut player.hand);
        events.push(Event::Mulliganed { side, cards });
        self.shuffle(side, events);
    }

    /// Draws as many of `count` cards as the deck holds. The Corp loses if that
    /// is not all of them.
    pub fn draw(&mut self, side: Side, count: usize, events: &mut Vec<Event>) {
        let player = &mut self.players[side];
        let available = count.min(player.deck.len());
        let from = player.deck.len() - available;
        let drawn: Vec<Card> = player
            .deck
            .drain(from..)
            .rev()
            .map(|card| new_object(&mut self.next_object, card.def))
            .collect();
        player.hand.extend(&drawn);
        if !drawn.is_empty() {
            events.push(Event::Drew {
                side,
                cards: Cards::Known(drawn),
            });
        }
        if side == Side::Corp && available < count {
            self.end(Side::Runner, WinReason::CorpDeckedOut, events);
        }
    }

    pub fn end(&mut self, winner: Side, reason: WinReason, events: &mut Vec<Event>) {
        let outcome = Outcome { winner, reason };
        self.outcome = Some(outcome);
        events.push(Event::GameEnded(outcome));
    }

    pub fn gain_credits(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        self.players[side].credits += amount;
        events.push(Event::CreditsGained { side, amount });
    }

    pub fn spend_credits(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        let credits = &mut self.players[side].credits;
        *credits = credits
            .checked_sub(amount)
            .expect("only affordable choices are offered");
        if amount > 0 {
            events.push(Event::CreditsSpent { side, amount });
        }
    }

    pub fn gain_clicks(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        self.players[side].clicks += amount;
        events.push(Event::ClicksGained { side, amount });
    }

    pub fn spend_click(&mut self, side: Side, events: &mut Vec<Event>) {
        let clicks = &mut self.players[side].clicks;
        *clicks = clicks
            .checked_sub(1)
            .expect("actions are offered only while clicks remain");
        events.push(Event::ClicksSpent { side, amount: 1 });
    }

    pub fn lose_clicks(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        let clicks = &mut self.players[side].clicks;
        let amount = amount.min(*clicks);
        *clicks -= amount;
        if amount > 0 {
            events.push(Event::ClicksLost { side, amount });
        }
    }

    /// Moves a card from hand to the play area as a new object.
    pub fn put_into_play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) -> Card {
        let from_hand = take(&mut self.players[side].hand, id);
        let card = new_object(&mut self.next_object, from_hand.def);
        self.play_area.push(PlayedCard { card, credits: 0 });
        events.push(Event::Played { side, card });
        card
    }

    /// Trashes a card from the play area.
    pub fn trash_from_play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let index = self.play_area.iter().position(|p| p.card.id == id);
        let in_play = self
            .play_area
            .remove(index.expect("a card stays in play until it is trashed"));
        let card = new_object(&mut self.next_object, in_play.card.def);
        self.players[side]
            .discard
            .push(DiscardedCard { card, faceup: true });
        events.push(Event::Trashed {
            side,
            card: card.into(),
            faceup: true,
        });
    }

    /// Every installed card on one side.
    pub fn installed(&self, side: Side) -> impl Iterator<Item = &Installed> {
        let servers = match side {
            Side::Corp => self.servers.as_slice(),
            Side::Runner => &[],
        };
        let rig = match side {
            Side::Corp => &[],
            Side::Runner => self.rig.as_slice(),
        };
        servers.iter().flat_map(Server::cards).chain(rig)
    }

    pub fn find_installed(&self, id: ObjectId) -> Option<&Installed> {
        [Side::Corp, Side::Runner]
            .into_iter()
            .flat_map(|side| self.installed(side))
            .find(|installed| installed.card.id == id)
    }

    pub fn find_installed_mut(&mut self, id: ObjectId) -> Option<&mut Installed> {
        self.servers
            .iter_mut()
            .flat_map(|server| server.ice.iter_mut().chain(&mut server.root))
            .chain(&mut self.rig)
            .find(|installed| installed.card.id == id)
    }

    /// Every card on one side whose abilities work now. Agendas work only in
    /// the Corp's score area [3.2.3].
    pub fn active_cards(&self, side: Side) -> impl Iterator<Item = Card> {
        let scored = match side {
            Side::Corp => self.players[side].score_area.as_slice(),
            Side::Runner => &[],
        };
        self.installed(side)
            .filter(|installed| installed.is_faceup())
            .map(|installed| installed.card)
            .chain(scored.iter().copied())
            .chain([self.players[side].identity])
    }

    pub fn constants(&self, side: Side) -> impl Iterator<Item = Constant> {
        self.active_cards(side)
            .flat_map(|card| card.def.constants())
    }

    /// Core damage can take this below 0 [5.5.3b].
    pub fn maximum_hand_size(&self, side: Side) -> i32 {
        let bonus = |constant| match constant {
            Constant::HandSize(cards) => cards,
            _ => 0,
        };
        let lost = match side {
            Side::Corp => 0,
            Side::Runner => self.core_damage.cast_signed(),
        };
        MAXIMUM_HAND_SIZE + self.constants(side).map(bonus).sum::<i32>() - lost
    }

    pub fn memory_limit(&self) -> u32 {
        let bonus = |constant| match constant {
            Constant::Memory(units) => units,
            _ => 0,
        };
        MEMORY_LIMIT + self.constants(Side::Runner).map(bonus).sum::<u32>()
    }

    pub fn memory_used(&self) -> u32 {
        self.rig
            .iter()
            .map(|program| program.card.def.memory())
            .sum()
    }

    pub fn give_tags(&mut self, amount: u32, events: &mut Vec<Event>) {
        self.tags += amount;
        events.push(Event::TagsTaken { amount });
    }

    pub fn remove_tag(&mut self, events: &mut Vec<Event>) {
        self.tags = self
            .tags
            .checked_sub(1)
            .expect("only a tagged Runner is offered this");
        events.push(Event::TagsRemoved { amount: 1 });
    }

    /// Trashes cards at random from the grip, all at once. More damage than
    /// there are cards wins the game for the Corp [1.7.2b].
    pub fn damage(&mut self, kind: DamageKind, amount: u32, events: &mut Vec<Event>) {
        self.damaged.clear();
        for _ in 0..amount {
            let grip = &mut self.players[Side::Runner].hand;
            if grip.is_empty() {
                break;
            }
            let trashed = grip.remove(self.rng.index(grip.len()));
            let card = new_object(&mut self.next_object, trashed.def);
            self.players[Side::Runner]
                .discard
                .push(DiscardedCard { card, faceup: true });
            self.damaged.push(card);
        }
        if kind == DamageKind::Core {
            self.core_damage += amount;
        }
        let cards = self.damaged.clone();
        let flatlined = cards.len() < usize::try_from(amount).expect("damage is small");
        events.push(Event::Damaged {
            kind,
            amount,
            cards,
        });
        if flatlined {
            self.end(Side::Corp, WinReason::Flatlined, events);
        }
    }

    /// Takes the basic action's draw, which some cards make larger.
    pub fn basic_draw(&mut self, side: Side, events: &mut Vec<Event>) {
        let first = self.players[side].basic_draw_on != self.turn;
        self.players[side].basic_draw_on = self.turn;
        let larger = self.constants(side).find_map(|constant| match constant {
            Constant::FirstBasicDraw(cards) if first => Some(cards),
            _ => None,
        });
        self.draw(side, larger.unwrap_or(1), events);
    }

    pub fn server(&self, id: ServerId) -> &Server {
        self.servers
            .iter()
            .find(|server| server.id == id)
            .expect("cards are installed only in servers that exist")
    }

    /// Takes a card out of hand to be installed.
    pub fn begin_install(&mut self, side: Side, id: ObjectId, at: Destination) {
        let from_hand = take(&mut self.players[side].hand, id);
        let card = new_object(&mut self.next_object, from_hand.def);
        self.installing = Some(Installing {
            side,
            card,
            at,
            inward: false,
        });
    }

    /// Takes ice out of HQ or Archives to be installed just inward of the
    /// Runner's position.
    pub fn begin_inward_install(&mut self, id: ObjectId) {
        let corp = &mut self.players[Side::Corp];
        let discarded = corp.discard.iter().position(|d| d.card.id == id);
        let from = match discarded {
            Some(index) => corp.discard.remove(index).card,
            None => take(&mut corp.hand, id),
        };
        let card = new_object(&mut self.next_object, from.def);
        let server = self.run_mut().server;
        self.installing = Some(Installing {
            side: Side::Corp,
            card,
            at: Destination::Server(server),
            inward: true,
        });
    }

    /// Puts the card being installed in its place, creating a server if needed.
    pub fn finish_install(&mut self, events: &mut Vec<Event>) -> Card {
        let Installing {
            side,
            card,
            at,
            inward,
        } = self.installing.take().expect("a card is on its way");
        let host = match at {
            Destination::On(ice) => Some(ice),
            _ => None,
        };
        let server = match at {
            Destination::Rig | Destination::On(_) => None,
            Destination::Server(id) => Some(id),
            Destination::NewRemote => {
                let id = ServerId::Remote(self.next_remote);
                self.next_remote += 1;
                self.servers.push(Server::new(id));
                events.push(Event::ServerCreated { server: id });
                Some(id)
            }
        };
        let ice = card.def.is_ice();
        let active_since = (side == Side::Runner).then(|| self.activation());
        let installed = Installed {
            card,
            installed_on: self.turn,
            active_since,
            advancement: 0,
            credits: 0,
            virus: 0,
            host,
            used_on: 0,
            boost: 0,
        };
        let place = match server {
            None => &mut self.rig,
            Some(id) => {
                let server = self
                    .servers
                    .iter_mut()
                    .find(|server| server.id == id)
                    .expect("a server stays while a card is being installed there [8.5.9]");
                if ice {
                    &mut server.ice
                } else {
                    &mut server.root
                }
            }
        };
        if inward {
            let run = self.run.as_mut().expect("a run is in progress");
            place.insert(run.inward, installed);
            run.inward += 1;
        } else {
            place.push(installed);
        }
        if side == Side::Runner {
            self.just_installed = Some(card.id);
        }
        events.push(Event::Installed {
            side,
            card: card.into(),
            server,
            ice,
        });
        card
    }

    const fn activation(&mut self) -> u32 {
        self.next_activation += 1;
        self.next_activation
    }

    /// Turns an installed Corp card face up.
    pub fn rez(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let now = self.activation();
        let installed = self
            .find_installed_mut(id)
            .expect("only installed cards are rezzed");
        installed.active_since = Some(now);
        let card = installed.card;
        events.push(Event::Rezzed { card });
    }

    /// Moves an installed agenda to the Corp's score area as a new object.
    pub fn score(&mut self, id: ObjectId, events: &mut Vec<Event>) -> Card {
        let agenda = self.uninstall(id);
        let card = new_object(&mut self.next_object, agenda.card.def);
        let CardType::Agenda { points, .. } = card.def.card_type else {
            unreachable!("only agendas are scored");
        };
        self.players[Side::Corp].score_area.push(card);
        events.push(Event::Scored { card, points });
        card
    }

    pub fn trash_installed(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let trashed = self.uninstall(id);
        let side = trashed.card.def.side;
        let faceup = trashed.is_faceup();
        let card = new_object(&mut self.next_object, trashed.card.def);
        self.players[side]
            .discard
            .push(DiscardedCard { card, faceup });
        events.push(Event::Trashed {
            side,
            card: card.into(),
            faceup,
        });
    }

    pub fn uninstall(&mut self, id: ObjectId) -> Installed {
        if let Some(run) = &mut self.run {
            let attacked = self.servers.iter().find(|server| server.id == run.server);
            let position =
                attacked.and_then(|server| server.ice.iter().position(|ice| ice.card.id == id));
            if run.ice == Some(id) {
                run.ice = None;
            } else if position.is_some_and(|position| position < run.inward) {
                run.inward -= 1;
            }
        }
        self.servers
            .iter_mut()
            .flat_map(|server| [&mut server.ice, &mut server.root])
            .chain([&mut self.rig])
            .find_map(|place| {
                let index = place.iter().position(|i| i.card.id == id)?;
                Some(place.remove(index))
            })
            .expect("only installed cards leave play this way")
    }

    /// Puts right anything the rules do not allow to stand, and ends the game
    /// if someone has won [10.3.1].
    ///
    /// Programs that no longer fit in the Runner's memory go here too, but the
    /// Runner picks which, so the caller asks them.
    pub fn checkpoint(&mut self, events: &mut Vec<Event>) {
        for side in [Side::Corp, Side::Runner] {
            if self.players[side].points() >= self.points_to_win {
                self.end(side, WinReason::AgendaPoints, events);
                return;
            }
        }
        while let Some(replaced) = self.replaced_card() {
            self.trash_installed(replaced, events);
        }
        while let Some(stranded) = self.stranded_card() {
            self.trash_installed(stranded, events);
        }
        let destination = self.installing.map(|installing| installing.at);
        self.servers.retain(|server| {
            let id = server.id;
            let stays = !server.is_remote()
                || !server.is_empty()
                || destination == Some(Destination::Server(id));
            if !stays {
                events.push(Event::ServerRemoved { server: id });
            }
            stays
        });
    }

    /// A trojan whose ice is gone [1.13.13].
    fn stranded_card(&self) -> Option<ObjectId> {
        let gone = |host| self.find_installed(host).is_none();
        let stranded = |card: &&Installed| card.host.is_some_and(gone);
        self.rig.iter().find(stranded).map(|card| card.card.id)
    }

    /// A unique card or console that a newer one has taken over from.
    fn replaced_card(&self) -> Option<ObjectId> {
        let console = CardType::Hardware { console: true };
        [Side::Corp, Side::Runner].into_iter().find_map(|side| {
            let replaceable = |card: &&Installed| {
                card.is_faceup() && (card.card.def.unique || card.card.def.card_type == console)
            };
            let active = || self.installed(side).filter(replaceable);
            active()
                .find(|old| {
                    active().any(|new| {
                        let (a, b) = (old.card.def, new.card.def);
                        new.active_since > old.active_since
                            && ((a.unique && a.id == b.id)
                                || (a.card_type == console && b.card_type == console))
                    })
                })
                .map(|old| old.card.id)
        })
    }

    /// Puts virus counters on an installed card, if it is still there.
    pub fn place_virus(&mut self, id: ObjectId, amount: u32, events: &mut Vec<Event>) {
        if let Some(installed) = self.find_installed_mut(id) {
            installed.virus += amount;
            events.push(Event::VirusPlaced { card: id, amount });
        }
    }

    pub fn spend_virus(&mut self, id: ObjectId, amount: u32, events: &mut Vec<Event>) {
        let installed = self.find_installed_mut(id);
        let virus = &mut installed.expect("only installed cards are used").virus;
        *virus = virus
            .checked_sub(amount)
            .expect("only affordable abilities are offered");
        events.push(Event::VirusSpent { card: id, amount });
    }

    /// Removes every virus counter [10.1.2]. Only the Runner's cards get any.
    pub fn purge(&mut self, events: &mut Vec<Event>) {
        let counters = self
            .rig
            .iter_mut()
            .map(|card| std::mem::take(&mut card.virus));
        let amount = counters.sum();
        events.push(Event::Purged { amount });
    }

    /// Finishes searching a deck. The card found, if any, is revealed and
    /// added to hand once the rest is shuffled [8.7.3].
    pub fn finish_search(&mut self, side: Side, id: Option<ObjectId>, events: &mut Vec<Event>) {
        self.searching = None;
        let found = id.map(|id| take(&mut self.players[side].deck, id));
        self.shuffle(side, events);
        if let Some(found) = found {
            let card = new_object(&mut self.next_object, found.def);
            self.players[side].hand.push(card);
            events.push(Event::Found { side, card });
        }
    }

    /// Trashes cards from the Runner's grip.
    pub fn trash_from_grip(&mut self, ids: &[ObjectId], events: &mut Vec<Event>) {
        let runner = &mut self.players[Side::Runner];
        let mut cards = Vec::with_capacity(ids.len());
        for &id in ids {
            let from_grip = take(&mut runner.hand, id);
            let card = new_object(&mut self.next_object, from_grip.def);
            runner.discard.push(DiscardedCard { card, faceup: true });
            cards.push(card);
        }
        events.push(Event::TrashedFromGrip { cards });
    }

    /// Discards cards from hand, all at once [5.5.4c].
    pub fn discard(&mut self, side: Side, ids: &[ObjectId], events: &mut Vec<Event>) {
        let mut cards = Vec::with_capacity(ids.len());
        for &id in ids {
            let from_hand = take(&mut self.players[side].hand, id);
            let card = new_object(&mut self.next_object, from_hand.def);
            self.players[side].discard.push(DiscardedCard {
                card,
                faceup: side == Side::Runner,
            });
            cards.push(card);
        }
        events.push(Event::Discarded {
            side,
            cards: Cards::Known(cards),
        });
    }
}

pub(crate) fn new_object(next: &mut u32, def: &'static CardDef) -> Card {
    let id = ObjectId(*next);
    *next += 1;
    Card { id, def }
}

pub(crate) fn take(zone: &mut Vec<Card>, id: ObjectId) -> Card {
    let position = zone
        .iter()
        .position(|card| card.id == id)
        .expect("choices name only cards in the zone they were offered from");
    zone.remove(position)
}
