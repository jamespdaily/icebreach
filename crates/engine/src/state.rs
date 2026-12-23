use std::ops::{Index, IndexMut};

use crate::ability::{Constant, Duration, Forbidden, Price};
use crate::happening::Happening;
use crate::ongoing::Lasting;
use crate::rng::Rng;
use crate::run::{Accessed, LastRun, Run};
use crate::server::{Counters, Installed, Server};
use crate::setup::ResolvedDeck;
use crate::{
    Card, CardDef, CardType, Cards, Counter, DamageKind, Destination, Effect, Event, ObjectId,
    Origin, ServerId, Side, cards,
};

pub(crate) const STARTING_CREDITS: u32 = 5;
pub(crate) const STARTING_HAND: usize = 5;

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
    /// Cards of theirs that are out of the game.
    pub removed: Vec<Card>,
}

impl Player {
    pub fn points(&self) -> u32 {
        self.score_area.iter().map(|card| card.def.points()).sum()
    }
}

/// A card partway through being installed [8.5.16].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Installing {
    pub side: Side,
    pub card: Card,
    pub at: Destination,
    /// Whether it goes just inward of the Runner's position.
    pub inward: bool,
    pub price: Price,
    /// Whether the Corp installs it face up, as only agendas can be.
    pub faceup: bool,
    /// Whether it cost no credits.
    pub for_nothing: bool,
    /// The card that had it installed, and what that said would happen then.
    pub then: Option<(Card, &'static [Effect])>,
}

/// A card in the play area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayedCard {
    /// The card.
    pub card: Card,
    /// Credits on it.
    pub credits: u32,
    /// Whether it was played from the discard pile, which removes it from the
    /// game afterwards.
    pub from_discard: bool,
}

/// A card that sits on another without being installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostedCard {
    /// The card.
    pub card: Card,
    /// The installed card it is on.
    pub on: ObjectId,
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
    /// Cards from a hand that both players can see until the operation that
    /// revealed them is done [1.21.6].
    pub revealed: Vec<Card>,
    /// Who is looking at the top of their deck, and at how many cards.
    pub looking: Option<(Side, usize)>,
    /// The three central servers, then remotes from oldest to newest.
    pub servers: Vec<Server>,
    /// The Runner's installed cards, oldest first.
    pub rig: Vec<Installed>,
    /// Cards on other cards that are not installed themselves.
    pub hosted: Vec<HostedCard>,
    /// Counters on cards that are not installed: agendas in score areas and
    /// the Corp's identity.
    pub on_others: Vec<(ObjectId, Counters)>,
    pub run: Option<Run>,
    /// The card being accessed.
    pub accessing: Option<Accessed>,
    /// What has come of the run in progress, or of the last one.
    pub last_run: LastRun,
    /// The cards accessed in Archives during that run.
    pub accessed_in_archives: Vec<&'static str>,
    /// What has happened this turn that abilities may ask about.
    pub history: Vec<Happening>,
    /// Abilities that have had their one use this turn, by card and place on
    /// the card.
    pub used: Vec<(ObjectId, usize)>,
    /// Whether the active player has finished an action this turn.
    pub finished_action: bool,
    /// How many credits the last loss of credits came to.
    pub just_lost: u32,
    /// How many tags were last removed to pay for something.
    pub just_removed_tags: u32,
    /// Clicks the Corp is allotted for its next turn on top of the usual.
    pub more_clicks: u32,
    /// Whether the Runner made a successful run during their last turn.
    pub successful_last_turn: bool,
    /// Counters that were on cards when they left play this turn. Abilities
    /// may still count them.
    pub departed: Vec<(ObjectId, Counters)>,
    /// Cards trashed in this run whose persistent abilities still work, and
    /// the servers they were in [9.12.5].
    pub outlasting: Vec<(Card, ServerId)>,
    /// Numbers that are different for a while.
    pub lasting: Vec<Lasting>,
    /// What nobody can do for a while.
    pub forbidden: Vec<(Duration, Forbidden)>,
    /// What the last damage trashed.
    pub damaged: Vec<Card>,
    /// What was last discarded for being over a maximum hand size.
    pub just_discarded: Vec<Card>,
    /// What the card last trashed as a [`Cost::TrashAnother`] cost.
    ///
    /// [`Cost::TrashAnother`]: crate::Cost::TrashAnother
    pub cost_of_trashed: u32,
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
            removed: Vec::new(),
        };
        let players = Players {
            corp: player(corp),
            runner: player(runner),
        };
        let on_identity = (players[Side::Corp].identity.id, Counters::default());
        Self {
            players,
            play_area: Vec::new(),
            installing: None,
            revealed: Vec::new(),
            looking: None,
            servers: [ServerId::Hq, ServerId::Rd, ServerId::Archives]
                .map(Server::new)
                .into(),
            rig: Vec::new(),
            hosted: Vec::new(),
            on_others: vec![on_identity],
            run: None,
            accessing: None,
            last_run: LastRun::default(),
            accessed_in_archives: Vec::new(),
            history: Vec::new(),
            used: Vec::new(),
            finished_action: false,
            just_lost: 0,
            just_removed_tags: 0,
            more_clicks: 0,
            successful_last_turn: false,
            departed: Vec::new(),
            outlasting: Vec::new(),
            lasting: Vec::new(),
            forbidden: Vec::new(),
            damaged: Vec::new(),
            just_discarded: Vec::new(),
            cost_of_trashed: 0,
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

    /// Forgets whatever only mattered during the turn that just ended.
    pub fn begin_turn(&mut self, side: Side) {
        if self.active == Side::Runner && self.turn > 0 {
            self.successful_last_turn = self.has_run_successfully();
        }
        self.active = side;
        self.turn += 1;
        self.history.clear();
        self.used.clear();
        self.departed.clear();
        self.finished_action = false;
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
        if amount > 0 {
            self.players[side].credits += amount;
            events.push(Event::CreditsGained { side, amount });
        }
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

    /// Moves a card from hand or the discard pile to the play area as a new
    /// object.
    pub fn put_into_play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) -> Card {
        let from_discard = self.players[side].discard.iter().any(|d| d.card.id == id);
        let (def, _) = self.take_out(side, id);
        let card = new_object(&mut self.next_object, def);
        self.revealed.clear();
        self.play_area.push(PlayedCard {
            card,
            credits: 0,
            from_discard,
        });
        events.push(Event::Played { side, card });
        card
    }

    /// Trashes a card from the play area. Every card that lets one be played
    /// from the discard pile has it removed from the game instead.
    pub fn trash_from_play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        self.revealed.clear();
        let index = self.play_area.iter().position(|p| p.card.id == id);
        let in_play = self
            .play_area
            .remove(index.expect("a card stays in play until it is trashed"));
        let card = new_object(&mut self.next_object, in_play.card.def);
        if in_play.from_discard {
            self.players[side].removed.push(card);
            events.push(Event::Removed { side, card });
            return;
        }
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
    /// the Corp's score area [3.2.3], even if they are installed face up. One
    /// or two say they work in the Runner's as well.
    pub fn active_cards(&self, side: Side) -> impl Iterator<Item = Card> {
        let (scored, stolen) = match side {
            Side::Corp => (
                self.players[Side::Corp].score_area.as_slice(),
                self.players[Side::Runner].score_area.as_slice(),
            ),
            Side::Runner => (&[][..], &[][..]),
        };
        let still_works = |card: &Card| {
            let mut constants = card.def.constants();
            constants.any(|constant| *constant == Constant::WorksWhenStolen)
        };
        let stolen = stolen.iter().copied().filter(still_works);
        self.installed(side)
            .filter(|installed| installed.is_faceup())
            .map(|installed| installed.card)
            .filter(|card| !matches!(card.def.card_type, CardType::Agenda { .. }))
            .chain(scored.iter().copied())
            .chain(stolen)
            .chain([self.players[side].identity])
    }

    pub fn give_tags(&mut self, amount: u32, events: &mut Vec<Event>) {
        self.tags += amount;
        events.push(Event::TagsTaken { amount });
    }

    /// Removes this many tags, or as many as there are.
    pub fn remove_tags(&mut self, amount: u32, events: &mut Vec<Event>) {
        let amount = amount.min(self.tags);
        self.tags -= amount;
        if amount > 0 {
            events.push(Event::TagsRemoved { amount });
        }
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
        let drew = |happening: &Happening| matches!(happening, Happening::BasicDraw);
        let first = !self.history.iter().any(drew);
        self.history.push(Happening::BasicDraw);
        let larger = self.first_basic_draw(side).filter(|_| first);
        self.draw(side, larger.unwrap_or(1), events);
    }

    pub fn server(&self, id: ServerId) -> &Server {
        self.servers
            .iter()
            .find(|server| server.id == id)
            .expect("cards are installed only in servers that exist")
    }

    /// Takes a card out of a hand, discard pile or the top of a deck, off the
    /// card it is on, or back from the Runner's score area. Returns whether
    /// both players could see it there.
    fn take_out(&mut self, side: Side, id: ObjectId) -> (&'static CardDef, bool) {
        if let Some(index) = self.hosted.iter().position(|h| h.card.id == id) {
            return (self.hosted.remove(index).card.def, true);
        }
        if let Some(card) = self.take_looked_at(side, id) {
            return (card.def, false);
        }
        let stolen = &mut self.players[Side::Runner].score_area;
        if let Some(index) = stolen.iter().position(|agenda| agenda.id == id) {
            let agenda = stolen.remove(index);
            self.on_others.retain(|(card, _)| *card != id);
            return (agenda.def, true);
        }
        let player = &mut self.players[side];
        match player.discard.iter().position(|d| d.card.id == id) {
            Some(index) => {
                let discarded = player.discard.remove(index);
                (discarded.card.def, discarded.faceup)
            }
            None => (take(&mut player.hand, id).def, false),
        }
    }

    /// Cards a player is looking at from the top of their deck, topmost first.
    pub fn looked_at(&self, side: Side) -> impl Iterator<Item = Card> {
        let cards = match self.looking {
            Some((looking, cards)) if looking == side => cards,
            _ => 0,
        };
        self.players[side].deck.iter().rev().take(cards).copied()
    }

    /// Takes one of the cards a player is looking at, if this is one.
    fn take_looked_at(&mut self, side: Side, id: ObjectId) -> Option<Card> {
        self.looked_at(side).find(|card| card.id == id)?;
        if let Some((_, cards)) = &mut self.looking {
            *cards -= 1;
        }
        Some(take(&mut self.players[side].deck, id))
    }

    /// Trashes a card the Corp is looking at in R&D.
    pub fn trash_looked_at(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        if let Some(taken) = self.take_looked_at(Side::Corp, id) {
            let card = new_object(&mut self.next_object, taken.def);
            let discarded = DiscardedCard {
                card,
                faceup: false,
            };
            self.players[Side::Corp].discard.push(discarded);
            events.push(Event::TrashedFromDeck {
                side: Side::Corp,
                cards: Cards::Known(vec![card]),
            });
        }
    }

    /// Adds the cards a player is looking at to their hand. They are not drawn.
    pub fn take_all_looked_at(&mut self, side: Side, events: &mut Vec<Event>) {
        let ids: Vec<ObjectId> = self.looked_at(side).map(|card| card.id).collect();
        for id in ids {
            self.put_back(side, id, false, events);
        }
    }

    /// Reveals cards that stay where they are.
    pub fn reveal(&mut self, side: Side, cards: Vec<Card>, events: &mut Vec<Event>) {
        if !cards.is_empty() {
            self.revealed.extend(&cards);
            events.push(Event::Revealed { side, cards });
        }
    }

    /// Whose hand or discard pile a card is in, if it is one of the Runner's.
    pub fn owner(&self, id: ObjectId) -> Side {
        let runner = &self.players[Side::Runner];
        let mut hand = runner.hand.iter();
        let mut heap = runner.discard.iter();
        if hand.any(|card| card.id == id) || heap.any(|discarded| discarded.card.id == id) {
            Side::Runner
        } else {
            Side::Corp
        }
    }

    /// Takes a card from wherever it is to be installed.
    pub fn begin_install(
        &mut self,
        side: Side,
        id: ObjectId,
        at: Destination,
        price: Price,
    ) -> &mut Installing {
        let (def, _) = self.take_out(side, id);
        let card = new_object(&mut self.next_object, def);
        self.installing.insert(Installing {
            side,
            card,
            at,
            inward: false,
            price,
            faceup: false,
            for_nothing: false,
            then: None,
        })
    }

    /// Moves a card from a hand or discard pile to its owner's hand or deck. A
    /// deck still needs shuffling after.
    pub fn put_back(&mut self, side: Side, id: ObjectId, to_deck: bool, events: &mut Vec<Event>) {
        let (def, faceup) = self.take_out(side, id);
        let card = new_object(&mut self.next_object, def);
        let player = &mut self.players[side];
        if to_deck {
            player.deck.push(card);
        } else {
            player.hand.push(card);
        }
        events.push(Event::Returned {
            side,
            card: card.into(),
            faceup,
            to_deck,
        });
    }

    /// Puts a card from the discard pile on the bottom of its owner's deck.
    pub fn put_on_bottom(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let (def, _) = self.take_out(side, id);
        let card = new_object(&mut self.next_object, def);
        self.players[side].deck.insert(0, card);
        events.push(Event::PutOnBottom { side, card });
    }

    /// Puts a card from hand on top of its owner's deck.
    pub fn put_on_top(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let (def, _) = self.take_out(side, id);
        let card = new_object(&mut self.next_object, def);
        self.players[side].deck.push(card);
        events.push(Event::PutOnTop {
            side,
            card: card.into(),
        });
    }

    /// Moves an installed upgrade to the root of another server. It is still
    /// the same object [1.12.4].
    pub fn move_to_root(&mut self, id: ObjectId, to: ServerId, events: &mut Vec<Event>) {
        let mut places = self.servers.iter_mut().map(|server| &mut server.root);
        let moved = places.find_map(|root| {
            let index = root.iter().position(|installed| installed.card.id == id)?;
            Some(root.remove(index))
        });
        let mut servers = self.servers.iter_mut();
        if let Some(moved) = moved
            && let Some(server) = servers.find(|server| server.id == to)
        {
            server.root.push(moved);
            events.push(Event::Moved {
                card: moved.card,
                server: to,
            });
        }
    }

    /// Swaps an installed piece of ice with one from HQ or Archives, which
    /// goes in unrezzed exactly where the other was [8.8.4].
    pub fn swap_in(&mut self, old: ObjectId, new: ObjectId, events: &mut Vec<Event>) {
        let corp = &self.players[Side::Corp];
        let to_archives = corp.discard.iter().any(|d| d.card.id == new);
        let (def, seen) = self.take_out(Side::Corp, new);
        let card = new_object(&mut self.next_object, def);
        let turn = self.turn;
        let mut ice = self.servers.iter_mut().flat_map(|server| &mut server.ice);
        let place = ice.find(|ice| ice.card.id == old);
        let place = place.expect("the ice being approached is installed");
        let replaced = std::mem::replace(
            place,
            Installed {
                card,
                installed_on: turn,
                active_since: None,
                counters: Counters::default(),
                host: None,
            },
        );
        self.departed.push((old, replaced.counters));
        if let Some(run) = &mut self.run
            && run.ice == Some(old)
        {
            run.ice = Some(card.id);
        }
        let faceup = replaced.is_faceup();
        let back = new_object(&mut self.next_object, replaced.card.def);
        let corp = &mut self.players[Side::Corp];
        if to_archives {
            corp.discard.push(DiscardedCard { card: back, faceup });
        } else {
            corp.hand.push(back);
        }
        events.push(Event::SwappedIn {
            card: card.into(),
            seen,
            old,
            back: back.into(),
            faceup,
            to_archives,
        });
    }

    /// Moves an installed card onto another.
    pub fn attach(&mut self, id: ObjectId, on: ObjectId, events: &mut Vec<Event>) {
        if self.find_installed(on).is_some()
            && let Some(installed) = self.find_installed_mut(id)
        {
            installed.host = Some(on);
            events.push(Event::Attached { card: id, on });
        }
    }

    /// Turns an identity over.
    pub fn flip(&mut self, side: Side, events: &mut Vec<Event>) {
        let identity = &mut self.players[side].identity;
        if let Some(other) = identity.def.other_side.and_then(cards::find) {
            identity.def = other;
            events.push(Event::Flipped {
                side,
                card: *identity,
            });
        }
    }

    /// Exchanges two installed pieces of ice [8.8.3].
    pub fn swap_ice(&mut self, ice: [ObjectId; 2], events: &mut Vec<Event>) {
        let [Some(a), Some(b)] = ice.map(|id| self.find_installed(id).copied()) else {
            return;
        };
        for server in &mut self.servers {
            for place in &mut server.ice {
                if place.card.id == ice[0] {
                    *place = b;
                } else if place.card.id == ice[1] {
                    *place = a;
                }
            }
        }
        events.push(Event::Swapped { ice });
    }

    /// Puts the card being installed in its place, creating a server if needed.
    pub fn finish_install(&mut self, events: &mut Vec<Event>) -> Installing {
        let installing = self.installing.take().expect("a card is on its way");
        let Installing {
            side,
            card,
            at,
            inward,
            faceup,
            ..
        } = installing;
        let host = match at {
            Destination::On(host) => Some(host),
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
        let faceup = faceup || side == Side::Runner;
        let active_since = faceup.then(|| self.activation());
        let installed = Installed {
            card,
            installed_on: self.turn,
            active_since,
            counters: Counters::default(),
            host,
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
        events.push(Event::Installed {
            side,
            card: card.into(),
            server,
            ice,
            faceup,
        });
        installing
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
        self.refill(card, events);
    }

    /// Fills a card up to its recurring credits, if it has any [1.10.5].
    pub fn refill(&mut self, card: Card, events: &mut Vec<Event>) {
        let recurring = card.def.constants().find_map(|constant| match constant {
            Constant::Recurring(credits) => Some(*credits),
            _ => None,
        });
        if let (Some(full), Some(counters)) = (recurring, self.counters(card.id)) {
            let missing = full.saturating_sub(counters[Counter::Credit]);
            self.place(card.id, Counter::Credit, missing, events);
        }
    }

    /// Turns an installed Corp card face down again.
    pub fn derez(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        if let Some(installed) = self.find_installed_mut(id)
            && installed.active_since.take().is_some()
        {
            let card = installed.card;
            events.push(Event::Derezzed { card });
        }
    }

    /// Moves an installed agenda to the Corp's score area as a new object.
    /// Returns it, and how many advancement counters it had to spare.
    pub fn score(&mut self, id: ObjectId, events: &mut Vec<Event>) -> (Card, u32) {
        let agenda = self.uninstall(id);
        let card = new_object(&mut self.next_object, agenda.card.def);
        let excess = match card.def.card_type {
            CardType::Agenda { requirement, .. } => {
                agenda.counters[Counter::Advancement].saturating_sub(requirement)
            }
            _ => 0,
        };
        self.players[Side::Corp].score_area.push(card);
        self.on_others.push((card.id, Counters::default()));
        events.push(Event::Scored {
            card,
            points: card.def.points(),
        });
        (card, excess)
    }

    /// Takes an agenda out of a score area and the game [8.2.5].
    pub fn forfeit(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) -> Card {
        let agenda = take(&mut self.players[side].score_area, id);
        self.on_others.retain(|(card, _)| *card != id);
        let card = new_object(&mut self.next_object, agenda.def);
        self.players[card.def.side].removed.push(card);
        events.push(Event::Forfeited { side, card });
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

    /// Takes an installed card out of the game for good.
    pub fn remove_from_game(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let def = self.uninstall(id).card.def;
        let card = new_object(&mut self.next_object, def);
        self.players[def.side].removed.push(card);
        events.push(Event::Removed {
            side: def.side,
            card,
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
        let uninstalled = self
            .servers
            .iter_mut()
            .flat_map(|server| [&mut server.ice, &mut server.root])
            .chain([&mut self.rig])
            .find_map(|place| {
                let index = place.iter().position(|i| i.card.id == id)?;
                Some(place.remove(index))
            })
            .expect("only installed cards leave play this way");
        self.departed.push((id, uninstalled.counters));
        uninstalled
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
        let gone = |hosted: &HostedCard| self.find_installed(hosted.on).is_none();
        let abandoned: Vec<ObjectId> = self
            .hosted
            .iter()
            .filter(|h| gone(h))
            .map(|h| h.on)
            .collect();
        for host in abandoned {
            self.trash_hosted(host, events);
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

    /// Trashes every card on this one that is not installed itself.
    pub fn trash_hosted(&mut self, on: ObjectId, events: &mut Vec<Event>) {
        let hosted: Vec<Card> = self.hosted_on(on).collect();
        self.hosted.retain(|hosted| hosted.on != on);
        for hosted in hosted {
            let card = new_object(&mut self.next_object, hosted.def);
            let side = card.def.side;
            self.players[side]
                .discard
                .push(DiscardedCard { card, faceup: true });
            events.push(Event::Trashed {
                side,
                card: card.into(),
                faceup: true,
            });
        }
    }

    /// An installed card whose host is gone [1.13.13].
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

    /// Removes counters from a card to pay for something.
    pub fn spend_counters(
        &mut self,
        id: ObjectId,
        counter: Counter,
        amount: u32,
        events: &mut Vec<Event>,
    ) {
        let counters = self.counters_mut(id);
        let counters = counters.expect("only cards with counters are used like this");
        counters[counter] = counters[counter]
            .checked_sub(amount)
            .expect("only affordable abilities are offered");
        events.push(Event::CountersSpent {
            card: id,
            counter,
            amount,
        });
    }

    /// Removes every virus counter [10.1.2]. Only the Runner's cards get any.
    pub fn purge(&mut self, events: &mut Vec<Event>) {
        let counters = self
            .rig
            .iter_mut()
            .map(|card| std::mem::take(&mut card.counters[Counter::Virus]));
        let amount = counters.sum();
        events.push(Event::Purged { amount });
    }

    /// Finishes searching a deck. The card found, if any, is revealed once the
    /// rest is shuffled [8.7.3], and added to hand or put back on top.
    pub fn finish_search(
        &mut self,
        side: Side,
        id: Option<ObjectId>,
        to_top: bool,
        events: &mut Vec<Event>,
    ) -> Option<Card> {
        self.looking = None;
        let found = id.map(|id| take(&mut self.players[side].deck, id));
        self.shuffle(side, events);
        found.map(|found| {
            let card = new_object(&mut self.next_object, found.def);
            if to_top {
                self.players[side].deck.push(card);
                let cards = vec![card];
                events.push(Event::Revealed { side, cards });
                let card = card.into();
                events.push(Event::PutOnTop { side, card });
            } else {
                self.players[side].hand.push(card);
                events.push(Event::Found { side, card });
            }
            card
        })
    }

    /// Takes a card the player has been looking at from the top of their deck,
    /// reveals it and adds it to their hand.
    pub fn take_from_top(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let taken = take(&mut self.players[side].deck, id);
        let card = new_object(&mut self.next_object, taken.def);
        self.players[side].hand.push(card);
        events.push(Event::Found { side, card });
    }

    /// Puts a random card from HQ on a card of the Runner's, face up.
    pub fn host_from_hq(&mut self, on: ObjectId, events: &mut Vec<Event>) {
        let hand = &mut self.players[Side::Corp].hand;
        if hand.is_empty() {
            return;
        }
        let taken = hand.remove(self.rng.index(hand.len()));
        self.host(taken.def, on, Origin::Hand, events);
    }

    /// Puts the top card of a player's deck on a card, face up.
    pub fn host_from_top(&mut self, side: Side, on: ObjectId, events: &mut Vec<Event>) {
        if let Some(top) = self.players[side].deck.pop() {
            self.host(top.def, on, Origin::Deck, events);
        }
    }

    /// Puts a card from a player's hand on a card, face up.
    pub fn host_from_hand(
        &mut self,
        side: Side,
        id: ObjectId,
        on: ObjectId,
        events: &mut Vec<Event>,
    ) {
        let taken = take(&mut self.players[side].hand, id);
        self.host(taken.def, on, Origin::Hand, events);
    }

    fn host(&mut self, def: &'static CardDef, on: ObjectId, from: Origin, events: &mut Vec<Event>) {
        let card = new_object(&mut self.next_object, def);
        self.hosted.push(HostedCard { card, on });
        events.push(Event::Hosted { card, on, from });
    }

    /// Cards a player can play and install as if they were in hand, apart from
    /// those that are.
    pub fn as_in_hand(&self, side: Side) -> Vec<Card> {
        let lends = |card: &Card| {
            let mut constants = card.def.constants();
            constants.any(|constant| *constant == Constant::HostedAsInHand)
        };
        let lenders = self.active_cards(side).filter(lends);
        lenders.flat_map(|card| self.hosted_on(card.id)).collect()
    }

    /// Returns a card that was on another to its owner's hand.
    pub fn return_hosted(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let index = self.hosted.iter().position(|hosted| hosted.card.id == id);
        let hosted = self
            .hosted
            .remove(index.expect("only hosted cards are offered"));
        let card = new_object(&mut self.next_object, hosted.card.def);
        let side = card.def.side;
        self.players[side].hand.push(card);
        events.push(Event::Returned {
            side,
            card: card.into(),
            faceup: true,
            to_deck: false,
        });
    }

    /// Trashes cards from a player's hand. The Corp's go face down, unless the
    /// Runner has just been shown them [4.4.6b].
    pub fn trash_from_hand(
        &mut self,
        side: Side,
        ids: &[ObjectId],
        revealed: bool,
        events: &mut Vec<Event>,
    ) {
        let cards = Cards::Known(self.discard_all(side, ids, revealed));
        events.push(Event::TrashedFromHand {
            side,
            cards,
            revealed,
        });
    }

    /// Trashes this many random cards from a hand, having revealed them.
    pub fn trash_at_random(&mut self, side: Side, cards: usize, events: &mut Vec<Event>) {
        let mut hand: Vec<ObjectId> = self.players[side].hand.iter().map(|c| c.id).collect();
        let picked: Vec<ObjectId> = (0..cards)
            .map(|_| hand.swap_remove(self.rng.index(hand.len())))
            .collect();
        self.trash_from_hand(side, &picked, true, events);
    }

    /// Trashes these cards from HQ and as many as are still needed from the top
    /// of R&D, all face down [10.12.2].
    pub fn sabotage(&mut self, from_hq: &[ObjectId], from_rd: usize, events: &mut Vec<Event>) {
        if !from_hq.is_empty() {
            self.trash_from_hand(Side::Corp, from_hq, false, events);
        }
        if from_rd == 0 {
            return;
        }
        let corp = &mut self.players[Side::Corp];
        let left = corp.deck.len().saturating_sub(from_rd);
        let cards: Vec<Card> = corp
            .deck
            .drain(left..)
            .rev()
            .map(|card| new_object(&mut self.next_object, card.def))
            .collect();
        corp.discard.extend(cards.iter().map(|&card| DiscardedCard {
            card,
            faceup: false,
        }));
        events.push(Event::TrashedFromDeck {
            side: Side::Corp,
            cards: Cards::Known(cards),
        });
    }

    fn discard_all(&mut self, side: Side, ids: &[ObjectId], revealed: bool) -> Vec<Card> {
        let faceup = revealed || side == Side::Runner;
        let player = &mut self.players[side];
        ids.iter()
            .map(|&id| {
                let from_hand = take(&mut player.hand, id);
                let card = new_object(&mut self.next_object, from_hand.def);
                player.discard.push(DiscardedCard { card, faceup });
                card
            })
            .collect()
    }

    /// Discards cards from hand, all at once [5.5.4c].
    pub fn discard(&mut self, side: Side, ids: &[ObjectId], events: &mut Vec<Event>) {
        self.just_discarded = self.discard_all(side, ids, false);
        let cards = Cards::Known(self.just_discarded.clone());
        events.push(Event::Discarded { side, cards });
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
