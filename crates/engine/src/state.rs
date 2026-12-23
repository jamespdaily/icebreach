use std::ops::{Index, IndexMut};

use crate::ability::{Constant, Duration, Forbidden, Install, Price, Stat, Watch};
use crate::happening::Happening;
use crate::ongoing::Lasting;
use crate::rng::Rng;
use crate::run::{Accessed, Breach, Encounter, LastRun, Promise, Run};
use crate::server::{Counters, Installed, Kinds, Server};
use crate::setup::ResolvedDeck;
use crate::{
    Card, CardDef, CardType, Cards, Choice, Counter, DamageKind, Destination, Event, ObjectId,
    Origin, Pile, ServerId, Side, cards,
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
    /// The Runner has three assassinations in their score area. Jeitinho says
    /// so.
    Assassinations,
    /// The Corp emptied a Superdeep Borehole of its bad publicity.
    BoreholeEmptied,
}

/// Someone looking at the top of a deck, their own or not.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Looking {
    pub by: Side,
    pub deck: Side,
    pub cards: usize,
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
    /// Whether a card has gone to their discard pile this turn.
    pub buried: bool,
    /// Cards of theirs that are out of the game.
    pub removed: Vec<Card>,
}

impl Player {
    /// Puts a card in the discard pile.
    pub fn bury(&mut self, card: Card, faceup: bool) {
        self.discard.push(DiscardedCard { card, faceup });
        self.buried = true;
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
    pub then: Option<(Card, &'static Install)>,
    /// The object it was before.
    pub was: ObjectId,
    /// Whether it was in its owner's hand.
    pub from_hand: bool,
    /// The card it was on, if it was on one.
    pub from_host: Option<ObjectId>,
}

/// A card in a score area that is not printed as an agenda.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MadeAgenda {
    pub card: ObjectId,
    pub points: i32,
}

/// A card in the play area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayedCard {
    /// The card.
    pub card: Card,
    /// What is on it.
    pub counters: Counters,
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
    /// Whether both players know what it is.
    pub faceup: bool,
    /// Whether it has been used by turning it face down.
    pub turned_down: bool,
}

/// Where a card was trashed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whence {
    /// The rig.
    Rig,
    /// A hand or a deck.
    Unplayed,
    /// The play area, once it was played.
    Play,
    /// Another card that it was on.
    Host,
}

/// A card of the Runner's that has just been trashed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tossed {
    pub card: Card,
    pub from: Whence,
    /// Who trashed it, unless the rules did.
    pub by: Option<Side>,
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
    /// Who is looking at the top of a deck.
    pub looking: Option<Looking>,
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
    /// The breach in progress, usually part of a run.
    pub breach: Option<Breach>,
    /// The card being accessed.
    pub accessing: Option<Accessed>,
    /// What has come of the run in progress, or of the last one.
    pub last_run: LastRun,
    /// The encounter in progress, usually part of a run [6.5.9].
    pub encounter: Option<Encounter>,
    /// The encounter that last ended.
    pub last_encounter: Option<Encounter>,
    /// The cards accessed in Archives during that run.
    pub accessed_in_archives: Vec<&'static str>,
    /// What has happened this turn that abilities may ask about.
    pub history: Vec<Happening>,
    /// Abilities that have had their one use this turn, by card and place on
    /// the card.
    pub used: Vec<(ObjectId, usize)>,
    /// The same for abilities that have one use each run.
    pub used_this_run: Vec<(ObjectId, usize)>,
    /// The same for abilities that have one use each encounter.
    pub used_this_encounter: Vec<(ObjectId, usize)>,
    /// Every action taken this turn.
    pub actions: Vec<Choice>,
    /// Whether the active player has finished an action this turn.
    pub finished_action: bool,
    /// Whether a terminal operation has ended the action phase [5.4.3].
    pub action_phase_over: bool,
    /// Whether the action phase is going on.
    pub in_action_phase: bool,
    /// Cards that cannot be scored for the rest of the turn.
    pub unscorable: Vec<ObjectId>,
    /// Cards that cannot be rezzed for the rest of the turn.
    pub unrezzable: Vec<ObjectId>,
    /// Whether there is no discard step this turn.
    pub skips_discard: bool,
    /// What cards said to do when the turn ends.
    pub at_turn_end: Vec<Promise>,
    /// How many cards were last picked for something.
    pub just_picked: usize,
    /// How many of them were agendas.
    pub agendas_picked: usize,
    /// Cards an effect let the Runner pick to access, since it last set some
    /// aside.
    pub picked_accesses: Vec<ObjectId>,
    /// How many credits the last loss of credits came to.
    pub just_lost: u32,
    /// How many tags were last removed to pay for something.
    pub just_removed_tags: u32,
    /// Clicks players are allotted for their next turn beyond the usual, or
    /// short of it.
    pub more_clicks: Vec<(Side, i32)>,
    /// Bad publicity the Corp has [10.6].
    pub bad_publicity: u32,
    /// Bad publicity that was on cards that left play, which the Corp has yet
    /// to take back.
    pub returning_publicity: u32,
    /// Trashed cards of the Runner's that abilities have yet to hear about.
    pub tossed: Vec<Tossed>,
    /// The same for rezzed cards the Corp trashed, and not to install others.
    pub scrapped: Vec<Card>,
    /// The same for cards that got as many counters as they were waiting for.
    pub reached: Vec<Card>,
    /// Whether the same goes for core damage.
    pub core_damaged: bool,
    /// The same for cards of the Corp's that were turned face down again.
    pub derezzed: Vec<Card>,
    /// The servers that cards of the Corp's were trashed from, with those that
    /// were rezzed, which abilities have yet to hear about too.
    pub trashed_from: Vec<(ServerId, Option<Card>)>,
    /// The Runner's mark, if they have one this turn [10.11].
    pub mark: Option<ServerId>,
    /// Servers chosen for cards this turn, until the Runner encounters ice
    /// there.
    pub chosen_servers: Vec<(ObjectId, ServerId)>,
    /// Cards chosen for others, each after the card it was chosen for.
    pub chosen_cards: Vec<(ObjectId, ObjectId)>,
    /// Installed cards without their abilities, and the last turn of that.
    pub blank: Vec<(ObjectId, u32)>,
    /// Cards that count as agendas because a card says so.
    pub made_agendas: Vec<MadeAgenda>,
    /// The other side the Corp has secretly given its identity.
    pub other_side: Option<&'static str>,
    /// Cards the Runner cannot steal or trash copies of during this run.
    pub protected: Vec<&'static str>,
    /// Credits left over from what the ice being installed is cheaper by.
    pub spare: u32,
    /// A card whose hosted cards an ability still needs though it is gone
    /// [9.5.5].
    pub set_aside_from: Option<ObjectId>,
    /// Whether the Runner made a successful run during their last turn.
    pub successful_last_turn: bool,
    /// The servers they made one on then.
    pub run_last_turn: Vec<ServerId>,
    /// Whether the Runner stole an agenda then.
    pub stole_last_turn: bool,
    /// Whether the Runner stole or trashed a card of the Corp's then.
    pub robbed_last_turn: bool,
    /// Counters that were on cards when they left play this turn, and the
    /// servers those were in. Abilities may still ask.
    pub departed: Vec<(ObjectId, Counters, Option<ServerId>)>,
    /// Cards trashed in this run whose persistent abilities still work, and
    /// the servers they were in [9.12.5].
    pub outlasting: Vec<(Card, ServerId)>,
    /// Numbers that are different for a while.
    pub lasting: Vec<Lasting>,
    /// What nobody can do for a while.
    pub forbidden: Vec<(Duration, Forbidden)>,
    /// What the last damage trashed.
    pub damaged: Vec<Card>,
    /// What was last discarded for being over a maximum hand size, or trashed
    /// from the top of the stack.
    pub just_discarded: Vec<Card>,
    /// What the installed card last trashed for an ability cost.
    pub cost_of_trashed: u32,
    /// Cards that wait for something for a while, and what for.
    pub watching: Vec<(Card, &'static Watch)>,
    /// The id of the card last named.
    pub named: Option<&'static str>,
    /// How many cards the Runner is about to draw.
    pub about_to_draw: u32,
    /// Credits just paid for as much of something as a player liked.
    pub just_paid: u32,
    /// Who has revealed cards that nothing has heard of yet.
    pub showed: Vec<Side>,
    /// What the first card last picked for something cost.
    pub cost_of_picked: u32,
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
            buried: false,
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
            breach: None,
            accessing: None,
            last_run: LastRun::default(),
            encounter: None,
            last_encounter: None,
            accessed_in_archives: Vec::new(),
            history: Vec::new(),
            used: Vec::new(),
            used_this_run: Vec::new(),
            used_this_encounter: Vec::new(),
            actions: Vec::new(),
            finished_action: false,
            action_phase_over: false,
            in_action_phase: false,
            unscorable: Vec::new(),
            unrezzable: Vec::new(),
            skips_discard: false,
            at_turn_end: Vec::new(),
            just_picked: 0,
            agendas_picked: 0,
            picked_accesses: Vec::new(),
            just_lost: 0,
            just_removed_tags: 0,
            more_clicks: Vec::new(),
            bad_publicity: 0,
            returning_publicity: 0,
            tossed: Vec::new(),
            scrapped: Vec::new(),
            reached: Vec::new(),
            core_damaged: false,
            derezzed: Vec::new(),
            trashed_from: Vec::new(),
            mark: None,
            chosen_servers: Vec::new(),
            chosen_cards: Vec::new(),
            blank: Vec::new(),
            made_agendas: Vec::new(),
            other_side: None,
            protected: Vec::new(),
            spare: 0,
            set_aside_from: None,
            successful_last_turn: false,
            run_last_turn: Vec::new(),
            stole_last_turn: false,
            robbed_last_turn: false,
            departed: Vec::new(),
            outlasting: Vec::new(),
            lasting: Vec::new(),
            forbidden: Vec::new(),
            damaged: Vec::new(),
            just_discarded: Vec::new(),
            cost_of_trashed: 0,
            watching: Vec::new(),
            named: None,
            about_to_draw: 0,
            just_paid: 0,
            showed: Vec::new(),
            cost_of_picked: 0,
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

    /// Makes a random central server the Runner's mark for the rest of the turn,
    /// unless they have one [10.11].
    pub fn identify_mark(&mut self, events: &mut Vec<Event>) {
        if self.mark.is_none() {
            let centrals = [ServerId::Hq, ServerId::Rd, ServerId::Archives];
            let server = centrals[self.rng.index(centrals.len())];
            self.mark = Some(server);
            events.push(Event::Marked { server });
        }
    }

    /// Forgets whatever only mattered during the turn that just ended.
    pub fn begin_turn(&mut self, side: Side) {
        if self.active == Side::Runner && self.turn > 0 {
            self.successful_last_turn = self.has_run_successfully();
            let run = |happening: &Happening| match happening {
                Happening::RunSucceeded { server, .. } => Some(*server),
                _ => None,
            };
            self.run_last_turn = self.history.iter().filter_map(run).collect();
            let stole = |happening: &Happening| matches!(happening, Happening::Stolen { .. });
            self.stole_last_turn = self.history.iter().any(stole);
            self.robbed_last_turn = self.history.iter().any(|happening| {
                matches!(
                    happening,
                    Happening::Stolen { .. } | Happening::RunnerTrashed { .. }
                )
            });
        }
        self.active = side;
        self.turn += 1;
        self.history.clear();
        self.used.clear();
        self.actions.clear();
        self.departed.clear();
        self.finished_action = false;
        self.action_phase_over = false;
        self.in_action_phase = false;
        self.unscorable.clear();
        self.unrezzable.clear();
        self.skips_discard = false;
        for side in [Side::Corp, Side::Runner] {
            self.players[side].buried = false;
        }
        self.mark = None;
        let lingering: Vec<ObjectId> = self.lingering().map(|card| card.id).collect();
        self.chosen_servers
            .retain(|(card, _)| lingering.contains(card));
        self.blank.retain(|(_, until)| *until >= self.turn);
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

    /// The credits in a player's pool that they can lose or spend.
    pub fn pool(&self, side: Side) -> u32 {
        let locks = |played: &PlayedCard| {
            let mut constants = played.card.def.constants();
            constants.any(|constant| *constant == Constant::PoolLocked)
        };
        if side == Side::Runner && self.play_area.iter().any(locks) {
            0
        } else {
            self.players[side].credits
        }
    }

    /// The clicks a player is allotted for the turn they are beginning.
    pub fn allotment(&mut self, side: Side) -> u32 {
        let more = self.more_clicks.iter().filter(|(whose, _)| *whose == side);
        let more: i32 = more.map(|(_, clicks)| clicks).sum();
        self.more_clicks.retain(|(whose, _)| *whose != side);
        let always = self.change_to_player(Stat::Clicks, side);
        side.clicks_per_turn().saturating_add_signed(always + more)
    }

    /// What a card in a score area is worth there.
    pub fn worth(&self, agenda: Card) -> i32 {
        let mut made = self.made_agendas.iter();
        if let Some(made) = made.find(|made| made.card == agenda.id) {
            return made.points;
        }
        let stolen = self.players[Side::Runner].score_area.contains(&agenda);
        let less = agenda.def.constants().find_map(|constant| match constant {
            Constant::WorthLessToRunner(less) => Some(less.cast_signed()),
            _ => None,
        });
        let less = less.filter(|_| stolen).unwrap_or(0);
        let printed = agenda.def.points().cast_signed() - less;
        let on = self.counters(agenda.id);
        if on.is_none_or(|on| on[Counter::Agenda] == 0) {
            return printed;
        }
        let mut constants = agenda.def.constants();
        let changed = constants.find_map(|constant| match constant {
            Constant::WorthMoreWithCounter => Some(printed + 1),
            Constant::StolenWithCounters(_) if stolen => Some(0),
            _ => None,
        });
        changed.unwrap_or(printed)
    }

    /// The agenda points a player has.
    pub fn points(&self, side: Side) -> u32 {
        let area = self.players[side].score_area.iter();
        let points: i32 = area.map(|agenda| self.worth(*agenda)).sum();
        u32::try_from(points).unwrap_or(0)
    }

    /// Agendas a player can forfeit.
    pub fn forfeitable(&self, side: Side) -> Vec<Card> {
        let area = self.players[side].score_area.iter().copied();
        area.filter(|agenda| self.worth(*agenda) >= 0).collect()
    }

    /// The agenda points a player needs to win.
    pub fn points_to_win(&self, side: Side) -> u32 {
        let change = self.change_to_player(Stat::PointsToWin, side);
        self.points_to_win.saturating_add_signed(change)
    }

    /// Moves a card in play, or being accessed, to a score area, as an agenda
    /// worth this much.
    pub fn make_agenda(&mut self, id: ObjectId, side: Side, points: i32, events: &mut Vec<Event>) {
        let played = self.play_area.iter().position(|p| p.card.id == id);
        let def = match played {
            Some(index) => self.play_area.remove(index).card.def,
            None if self.is_accessing(id) => self.remove_accessed(),
            None => self.uninstall(id).card.def,
        };
        let card = new_object(&mut self.next_object, def);
        self.players[side].score_area.push(card);
        self.on_others.push((card.id, Counters::default()));
        self.made_agendas.push(MadeAgenda {
            card: card.id,
            points,
        });
        events.push(Event::MadeAgenda {
            side,
            card,
            was: id,
            points,
        });
    }

    pub fn take_bad_publicity(&mut self, amount: u32, events: &mut Vec<Event>) {
        self.bad_publicity += amount;
        events.push(Event::BadPublicityTaken { amount });
    }

    /// Removes this many bad publicity, or as many as there are.
    pub fn remove_bad_publicity(&mut self, amount: u32, events: &mut Vec<Event>) {
        let amount = amount.min(self.bad_publicity);
        self.bad_publicity -= amount;
        if amount > 0 {
            events.push(Event::BadPublicityRemoved { amount });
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
            counters: Counters::default(),
            from_discard,
        });
        events.push(Event::Played { side, card });
        card
    }

    /// Trashes a card from the play area, if it is still there. Every card that
    /// lets one be played from the discard pile has it removed from the game
    /// instead, and a few remove themselves.
    pub fn trash_from_play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        self.revealed.clear();
        let Some(index) = self.play_area.iter().position(|p| p.card.id == id) else {
            return;
        };
        let in_play = self.play_area.remove(index);
        let card = new_object(&mut self.next_object, in_play.card.def);
        let mut constants = card.def.constants();
        if in_play.from_discard || constants.any(|c| *c == Constant::RemovedAfterPlay) {
            self.players[side].removed.push(card);
            events.push(Event::Removed { side, card });
            return;
        }
        self.players[side].bury(card, true);
        self.toss(&[card], Whence::Play, Some(side));
        events.push(Event::Trashed {
            side,
            card: card.into(),
            faceup: true,
        });
    }

    /// Turns every card in Archives face down, and mixes them up.
    pub fn turn_archives_down(&mut self, events: &mut Vec<Event>) {
        for discarded in &mut self.players[Side::Corp].discard {
            discarded.faceup = false;
            discarded.card = new_object(&mut self.next_object, discarded.card.def);
        }
        self.rng.shuffle(&mut self.players[Side::Corp].discard);
        events.push(Event::ArchivesTurnedDown);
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
    /// the Corp's score area [3.2.3], unless they say they are installed face up
    /// [3.2.3a]. One or two say they work in the Runner's as well.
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
        let waits = |card: &Card| {
            matches!(card.def.card_type, CardType::Agenda { .. }) && !card.def.installs_faceup()
        };
        let is_agenda = |card: &Card| matches!(card.def.card_type, CardType::Agenda { .. });
        self.installed(side)
            .filter(|installed| installed.is_faceup())
            .map(|installed| installed.card)
            .filter(move |card| !waits(card) && !self.is_blank(card.id))
            .chain(scored.iter().copied().filter(is_agenda))
            .chain(stolen)
            .chain(
                [self.players[side].identity]
                    .into_iter()
                    .filter(|card| !self.is_blank(card.id)),
            )
            .chain(self.lingering().filter(move |card| card.def.side == side))
    }

    /// Cards in the play area that stay there once they have been played.
    pub fn lingering(&self) -> impl Iterator<Item = Card> {
        let played = self.play_area.iter().map(|played| played.card);
        played.filter(|card| card.def.lingers())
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
    pub fn damage(&mut self, by: Side, kind: DamageKind, amount: u32, events: &mut Vec<Event>) {
        self.damaged.clear();
        for _ in 0..amount {
            let grip = &mut self.players[Side::Runner].hand;
            if grip.is_empty() {
                break;
            }
            let trashed = grip.remove(self.rng.index(grip.len()));
            let card = new_object(&mut self.next_object, trashed.def);
            self.players[Side::Runner].bury(card, true);
            self.damaged.push(card);
        }
        if kind == DamageKind::Core {
            self.core_damage += amount;
            self.core_damaged |= amount > 0;
        }
        let cards = self.damaged.clone();
        self.toss(&cards, Whence::Unplayed, Some(by));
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

    /// How many cards the basic action draws now, which some cards make more.
    pub fn basic_draw(&mut self, side: Side) -> usize {
        let drew = |happening: &Happening| matches!(happening, Happening::BasicDraw);
        let first = !self.history.iter().any(drew);
        self.history.push(Happening::BasicDraw);
        let larger = self.first_basic_draw(side).filter(|_| first);
        larger.unwrap_or(1)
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
    pub fn take_out(&mut self, side: Side, id: ObjectId) -> (&'static CardDef, bool) {
        if let Some(index) = self.hosted.iter().position(|h| h.card.id == id) {
            let hosted = self.hosted.remove(index);
            return (hosted.card.def, hosted.faceup);
        }
        if let Some(card) = self.take_looked_at(side, id) {
            return (card.def, false);
        }
        if let Some(index) = self.play_area.iter().position(|p| p.card.id == id) {
            return (self.play_area.remove(index).card.def, true);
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

    /// Cards a player is looking at from the top of a deck, topmost first.
    pub fn looked_at(&self, side: Side) -> impl Iterator<Item = Card> {
        let looking = self.looking.filter(|looking| looking.by == side);
        let cards = looking.into_iter().flat_map(|looking| {
            let deck = self.players[looking.deck].deck.iter();
            deck.rev().take(looking.cards)
        });
        cards.copied()
    }

    /// Takes a card out of this player's deck, if someone is looking at it.
    pub fn take_looked_at(&mut self, side: Side, id: ObjectId) -> Option<Card> {
        let by = self.looking.filter(|looking| looking.deck == side)?.by;
        self.looked_at(by).find(|card| card.id == id)?;
        if let Some(looking) = &mut self.looking {
            looking.cards -= 1;
        }
        Some(take(&mut self.players[side].deck, id))
    }

    /// What has happened since the run in progress began, last first.
    pub fn this_run(&self) -> impl Iterator<Item = &Happening> {
        let past = self.history.iter().rev();
        past.take_while(|happening| !matches!(happening, Happening::RunBegan(_)))
    }

    /// Trashes a card that someone is looking at in R&D. The Runner's trashing
    /// one leaves it face up, since they know it [4.4.6b].
    pub fn trash_looked_at(&mut self, by: Side, id: ObjectId, events: &mut Vec<Event>) {
        if let Some(taken) = self.take_looked_at(Side::Corp, id) {
            let card = new_object(&mut self.next_object, taken.def);
            self.players[Side::Corp].bury(card, by == Side::Runner);
            events.push(Event::TrashedFromDeck {
                side: Side::Corp,
                cards: Cards::Known(vec![card]),
            });
        }
    }

    /// Puts these cards back on top of the deck they are in, the first one
    /// topmost. They are the ones the player is looking at.
    pub fn arrange(&mut self, side: Side, ids: &[ObjectId], events: &mut Vec<Event>) {
        let owner = self.looking.map_or(side, |looking| looking.deck);
        let deck = &mut self.players[owner].deck;
        for id in ids.iter().rev() {
            let card = take(deck, *id);
            deck.push(card);
        }
        let cards = ids.len();
        events.push(Event::Arranged {
            side,
            deck: owner,
            cards,
        });
    }

    /// Adds the cards a player is looking at to their hand. They are not drawn.
    pub fn take_all_looked_at(&mut self, side: Side, events: &mut Vec<Event>) {
        let ids: Vec<ObjectId> = self.looked_at(side).map(|card| card.id).collect();
        for id in ids {
            self.put_back(side, id, false, events);
        }
    }

    /// Has a player reveal cards of either's that stay where they are.
    pub fn reveal(&mut self, by: Side, cards: Vec<Card>, events: &mut Vec<Event>) {
        if let Some(first) = cards.first() {
            let side = first.def.side;
            self.revealed.extend(&cards);
            self.showed.push(by);
            events.push(Event::Revealed { side, cards });
        }
    }

    /// Whose card this is, installed or in a hand or discard pile.
    pub fn owner(&self, id: ObjectId) -> Side {
        if let Some(installed) = self.find_installed(id) {
            return installed.card.def.side;
        }
        let runner = &self.players[Side::Runner];
        let heap = runner.discard.iter().map(|discarded| &discarded.card);
        let hosted = self.hosted.iter().map(|hosted| &hosted.card);
        let played = self.play_area.iter().map(|played| &played.card);
        let elsewhere = hosted.chain(played);
        let mut cards = [&runner.identity]
            .into_iter()
            .chain(&runner.hand)
            .chain(&runner.deck)
            .chain(heap)
            .chain(elsewhere.filter(|card| card.def.side == Side::Runner));
        if cards.any(|card| card.id == id) {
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
        let from_hand = self.players[side].hand.iter().any(|card| card.id == id);
        let mut hosted = self.hosted.iter();
        let from_host = hosted.find(|hosted| hosted.card.id == id);
        let from_host = from_host.map(|hosted| hosted.on);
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
            was: id,
            from_hand,
            from_host,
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

    /// Moves an installed card to its owner's hand or deck. A deck may still
    /// need shuffling after.
    pub fn take_back(&mut self, id: ObjectId, to: Pile, events: &mut Vec<Event>) {
        if self.goes_for_good(id) {
            self.remove_from_game(id, events);
            return;
        }
        let taken = self.uninstall(id);
        let side = taken.card.def.side;
        let card = new_object(&mut self.next_object, taken.card.def);
        let player = &mut self.players[side];
        match to {
            Pile::Hand => player.hand.push(card),
            Pile::Deck => player.deck.push(card),
        }
        events.push(Event::TakenBack {
            side,
            was: id,
            card: card.into(),
            faceup: taken.is_faceup(),
            to,
        });
    }

    /// Shuffles every card on this one into a player's deck.
    pub fn shuffle_hosted_in(&mut self, side: Side, on: ObjectId, events: &mut Vec<Event>) {
        self.set_aside_from = None;
        let hosted: Vec<ObjectId> = self.hosted_on(on).map(|card| card.id).collect();
        for id in hosted {
            self.put_back(side, id, true, events);
        }
        self.shuffle(side, events);
    }

    /// Removes a card in a discard pile from the game.
    pub fn remove_discarded(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let (def, _) = self.take_out(side, id);
        let card = new_object(&mut self.next_object, def);
        self.players[side].removed.push(card);
        events.push(Event::Removed { side, card });
    }

    /// Puts a card from hand, the discard pile or the top of the deck on the
    /// bottom of its owner's deck.
    pub fn put_on_bottom(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let (def, seen) = self.take_out(side, id);
        let card = new_object(&mut self.next_object, def);
        self.players[side].deck.insert(0, card);
        let card = card.into();
        events.push(Event::PutOnBottom { side, card, seen });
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

    /// Whether a card of the Corp's could be exactly where an installed one is
    /// [8.8.2].
    pub fn could_replace(&self, card: Card, old: ObjectId) -> bool {
        let is_main = |def: &CardDef| {
            matches!(
                def.card_type,
                CardType::Agenda { .. } | CardType::Asset { .. }
            )
        };
        self.servers.iter().any(|server| {
            let mut others = server.root.iter().filter(|other| other.card.id != old);
            if others.clone().count() == server.root.len() {
                let ice = &mut server.ice.iter();
                return card.def.is_ice() && ice.any(|ice| ice.card.id == old);
            }
            let fits = match card.def.card_type {
                CardType::Upgrade { .. } => true,
                _ if is_main(card.def) => {
                    server.id.is_remote() && !others.any(|other| is_main(other.card.def))
                }
                _ => false,
            };
            fits && card.def.can_be_in(server.id)
        })
    }

    /// Swaps an installed card of the Corp's with one from HQ or Archives, which
    /// goes in unrezzed exactly where the other was [8.8.4].
    pub fn swap_in(&mut self, old: ObjectId, new: ObjectId, events: &mut Vec<Event>) {
        let corp = &self.players[Side::Corp];
        let to_archives = corp.discard.iter().any(|d| d.card.id == new);
        let (def, seen) = self.take_out(Side::Corp, new);
        let card = new_object(&mut self.next_object, def);
        let turn = self.turn;
        let mut places = self
            .servers
            .iter_mut()
            .flat_map(|server| server.ice.iter_mut().chain(&mut server.root));
        let place = places.find(|place| place.card.id == old);
        let place = place.expect("only an installed card can be swapped");
        let replaced = std::mem::replace(
            place,
            Installed {
                card,
                installed_on: turn,
                active_since: None,
                counters: Counters::default(),
                host: None,
                became: Kinds::default(),
            },
        );
        self.departed.push((old, replaced.counters, None));
        if let Some(run) = &mut self.run
            && run.ice == Some(old)
        {
            run.ice = Some(card.id);
        }
        let faceup = replaced.is_faceup();
        let back = new_object(&mut self.next_object, replaced.card.def);
        let corp = &mut self.players[Side::Corp];
        if to_archives {
            corp.bury(back, faceup);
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
        let secret = self.other_side.filter(|_| side == Side::Corp);
        let identity = &mut self.players[side].identity;
        let front = !identity.def.back;
        let other = secret.filter(|_| front).or(identity.def.other_side);
        if let Some(other) = other.and_then(cards::find) {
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
        // Ice that is only passed or approached stays where it was put, and the
        // Runner where they were [6.2.5].
        if let Some(run) = &mut self.run
            && self.encounter.is_none()
        {
            run.ice = match run.ice {
                Some(id) if id == ice[0] => Some(ice[1]),
                Some(id) if id == ice[1] => Some(ice[0]),
                other => other,
            };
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
            became: Kinds::default(),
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
            installed.became = Kinds::default();
            let card = installed.card;
            self.derezzed.push(card);
            if self.run.is_some() && card.def.is_ice() {
                self.last_run.derezzed_ice = true;
            }
            events.push(Event::Derezzed { card });
        }
    }

    /// Moves an installed agenda to the Corp's score area as a new object.
    /// Returns it, and how many advancement counters it had to spare.
    pub fn score(&mut self, id: ObjectId, events: &mut Vec<Event>) -> (Card, u32) {
        let agenda = self.find_installed(id).map(|agenda| agenda.card);
        let requirement = agenda.and_then(|agenda| self.requirement(agenda));
        let agenda = self.uninstall(id);
        let card = new_object(&mut self.next_object, agenda.card.def);
        let advanced = agenda.counters[Counter::Advancement];
        let excess = advanced.saturating_sub(requirement.unwrap_or(advanced));
        self.players[Side::Corp].score_area.push(card);
        self.on_others.push((card.id, Counters::default()));
        let points = self.worth(card);
        events.push(Event::Scored { card, points });
        (card, excess)
    }

    /// Takes an agenda out of a score area and the game [8.2.5].
    pub fn forfeit(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) -> Card {
        let agenda = take(&mut self.players[side].score_area, id);
        self.on_others.retain(|(card, _)| *card != id);
        self.made_agendas.retain(|made| made.card != id);
        let card = new_object(&mut self.next_object, agenda.def);
        self.players[card.def.side].removed.push(card);
        events.push(Event::Forfeited { side, card });
        card
    }

    /// Whether an installed card leaves the game when it leaves play.
    fn goes_for_good(&self, id: ObjectId) -> bool {
        self.find_installed(id).is_some_and(|installed| {
            let mut constants = self.constants_of(installed.card);
            constants.any(|constant| *constant == Constant::RemovedWhenUninstalled)
        })
    }

    /// Notes where a card of the Corp's is about to be trashed from.
    pub fn note_trashed(&mut self, id: ObjectId) {
        let installed = self.find_installed(id);
        let rezzed = installed.filter(|card| card.is_faceup() && !self.is_blank(id));
        let rezzed = rezzed.map(|installed| installed.card);
        if self.installing.is_none()
            && let Some(server) = self.whereabouts(id)
        {
            self.trashed_from.push((server, rezzed));
        }
    }

    /// Trashes an installed card and returns what it became.
    pub fn trash_installed(&mut self, id: ObjectId, events: &mut Vec<Event>) -> Card {
        let card = self.scrap(id, events);
        self.toss(&[card], Whence::Rig, Some(Side::Corp));
        card
    }

    /// Trashes an installed card because the rules do not let it stay.
    fn trash_stranded(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.scrap(id, events);
        self.toss(&[card], Whence::Rig, None);
    }

    fn scrap(&mut self, id: ObjectId, events: &mut Vec<Event>) -> Card {
        let for_good = self.goes_for_good(id);
        self.note_trashed(id);
        let trashed = self.uninstall(id);
        let side = trashed.card.def.side;
        let faceup = trashed.is_faceup();
        let card = new_object(&mut self.next_object, trashed.card.def);
        if for_good {
            self.players[side].removed.push(card);
            events.push(Event::Removed { side, card });
            return card;
        }
        self.players[side].bury(card, faceup);
        events.push(Event::Trashed {
            side,
            card: card.into(),
            faceup,
        });
        card
    }

    /// Trashes an installed card on its controller's own account, which some
    /// of the Runner's cards like to hear about.
    pub fn trash_own(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let rezzed = self.find_installed(id).is_some_and(Installed::is_faceup);
        let card = self.scrap(id, events);
        if card.def.side == Side::Corp && rezzed && self.installing.is_none() {
            self.scrapped.push(card);
        }
        self.toss(&[card], Whence::Rig, Some(card.def.side));
    }

    /// Takes an installed card, or the one being accessed, out of the game for
    /// good.
    pub fn remove_from_game(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let def = if self.is_accessing(id) {
            self.remove_accessed()
        } else {
            self.uninstall(id).card.def
        };
        let card = new_object(&mut self.next_object, def);
        self.players[def.side].removed.push(card);
        events.push(Event::Removed {
            side: def.side,
            card,
        });
    }

    pub fn uninstall(&mut self, id: ObjectId) -> Installed {
        let server = self.whereabouts(id);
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
        self.departed.push((id, uninstalled.counters, server));
        let returns = self
            .constants_of(uninstalled.card)
            .any(|constant| *constant == Constant::ReturnsBadPublicity);
        if returns {
            self.returning_publicity += uninstalled.counters[Counter::BadPublicity];
        }
        uninstalled
    }

    /// Puts right anything the rules do not allow to stand, and ends the game
    /// if someone has won [10.3.1].
    ///
    /// Programs that no longer fit in the Runner's memory go here too, but the
    /// Runner picks which, so the caller asks them.
    pub fn checkpoint(&mut self, events: &mut Vec<Event>) {
        for side in [Side::Corp, Side::Runner] {
            if self.points(side) >= self.points_to_win(side) {
                self.end(side, WinReason::AgendaPoints, events);
                return;
            }
        }
        while let Some(replaced) = self.replaced_card() {
            // The rules trash it, and neither player.
            self.trash_stranded(replaced, events);
        }
        while let Some(stranded) = self.stranded_card() {
            self.trash_stranded(stranded, events);
        }
        let gone = |hosted: &HostedCard| {
            self.set_aside_from != Some(hosted.on) && self.find_installed(hosted.on).is_none()
        };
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
            self.players[side].bury(card, true);
            self.toss(&[card], Whence::Host, None);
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

    /// Removes every virus counter [10.1.2].
    pub fn purge(&mut self, events: &mut Vec<Event>) {
        let servers = self.servers.iter_mut();
        let ice = servers.flat_map(|server| server.ice.iter_mut().chain(&mut server.root));
        let counters = ice
            .chain(&mut self.rig)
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
                self.showed.push(side);
                let cards = vec![card];
                events.push(Event::Revealed { side, cards });
                let card = card.into();
                events.push(Event::PutOnTop { side, card });
            } else {
                self.players[side].hand.push(card);
                self.showed.push(side);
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
        self.showed.push(side);
        events.push(Event::Found { side, card });
    }

    /// Puts a random card from HQ on a card of the Runner's, face up.
    pub fn host_from_hq(&mut self, on: ObjectId, events: &mut Vec<Event>) {
        let hand = &mut self.players[Side::Corp].hand;
        if hand.is_empty() {
            return;
        }
        let taken = hand.remove(self.rng.index(hand.len()));
        self.host(taken.def, on, Origin::Hand, true, events);
    }

    /// Puts the top card of a player's deck on a card, face up.
    pub fn host_from_top(&mut self, side: Side, on: ObjectId, events: &mut Vec<Event>) {
        if let Some(top) = self.players[side].deck.pop() {
            self.host(top.def, on, Origin::Deck, true, events);
        }
    }

    /// Puts a card from a player's hand on a card.
    pub fn host_from_hand(
        &mut self,
        side: Side,
        id: ObjectId,
        on: ObjectId,
        faceup: bool,
        events: &mut Vec<Event>,
    ) {
        let taken = take(&mut self.players[side].hand, id);
        self.host(taken.def, on, Origin::Hand, faceup, events);
    }

    /// Puts a card from a deck that someone is looking at on a card, face up.
    pub fn host_from_deck(
        &mut self,
        side: Side,
        id: ObjectId,
        on: ObjectId,
        events: &mut Vec<Event>,
    ) {
        let (def, _) = self.take_out(side, id);
        self.host(def, on, Origin::Deck, true, events);
    }

    /// Turns cards on others face up or down, where everyone still knows them.
    pub fn turn_hosted(&mut self, ids: &[ObjectId], down: bool, events: &mut Vec<Event>) {
        for hosted in &mut self.hosted {
            if ids.contains(&hosted.card.id) && hosted.turned_down != down {
                hosted.turned_down = down;
                let card = hosted.card;
                events.push(Event::HostedTurned { card, down });
            }
        }
    }

    pub fn host(
        &mut self,
        def: &'static CardDef,
        on: ObjectId,
        from: Origin,
        faceup: bool,
        events: &mut Vec<Event>,
    ) {
        let card = new_object(&mut self.next_object, def);
        self.hosted.push(HostedCard {
            card,
            on,
            faceup,
            turned_down: false,
        });
        events.push(Event::Hosted {
            side: def.side,
            card: card.into(),
            on,
            from,
            faceup,
        });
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

    /// Has a player trash cards from someone's hand. The Corp's go face down,
    /// unless the Runner has just been shown them [4.4.6b].
    pub fn trash_from_hand(
        &mut self,
        side: Side,
        by: Side,
        ids: &[ObjectId],
        revealed: bool,
        events: &mut Vec<Event>,
    ) {
        let cards = self.discard_all(side, ids, revealed);
        if side == Side::Runner {
            self.toss(&cards, Whence::Unplayed, Some(by));
        }
        let cards = Cards::Known(cards);
        events.push(Event::TrashedFromHand {
            side,
            cards,
            revealed,
        });
    }

    /// This many random cards from a hand, or all of them if it has fewer.
    pub fn at_random(&mut self, side: Side, cards: usize) -> Vec<Card> {
        let mut hand = self.players[side].hand.clone();
        (0..cards.min(hand.len()))
            .map(|_| hand.swap_remove(self.rng.index(hand.len())))
            .collect()
    }

    /// Removes a card from the game that its owner is looking at in their deck.
    pub fn remove_looked_at(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        if let Some(taken) = self.take_looked_at(side, id) {
            let card = new_object(&mut self.next_object, taken.def);
            self.players[side].removed.push(card);
            events.push(Event::Removed { side, card });
        }
    }

    /// Removes cards on top of a player's deck from the game.
    pub fn remove_from_top(&mut self, side: Side, cards: usize, events: &mut Vec<Event>) {
        let player = &mut self.players[side];
        let left = player.deck.len().saturating_sub(cards);
        for card in player.deck.drain(left..).rev() {
            let card = new_object(&mut self.next_object, card.def);
            player.removed.push(card);
            events.push(Event::Removed { side, card });
        }
    }

    /// Shuffles a player's hand and discard pile into their deck.
    pub fn shuffle_all_in(&mut self, side: Side, events: &mut Vec<Event>) {
        let player = &self.players[side];
        let discard = player.discard.iter().map(|discarded| discarded.card);
        let cards = player.hand.iter().copied().chain(discard);
        let ids: Vec<ObjectId> = cards.map(|card| card.id).collect();
        for id in ids {
            self.put_back(side, id, true, events);
        }
        self.shuffle(side, events);
    }

    /// Adds an agenda in hand to its owner's score area.
    pub fn claim(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let (def, _) = self.take_out(side, id);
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

    /// Turns cards in Archives face up.
    pub fn turn_up(&mut self, ids: &[ObjectId], events: &mut Vec<Event>) {
        let archives = self.players[Side::Corp].discard.iter_mut();
        let turned = archives.filter(|discarded| ids.contains(&discarded.card.id));
        let cards = turned.map(|discarded| {
            discarded.faceup = true;
            discarded.card
        });
        let cards = cards.collect();
        events.push(Event::ArchivesTurnedUp { cards });
    }

    /// Moves an installed piece of ice to the outermost position protecting
    /// the attacked server.
    pub fn move_to_outermost(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let run = self.run.as_mut().expect("a run is in progress");
        let to = run.server;
        let mut servers = self.servers.iter();
        let attacked = servers.find(|server| server.id == to);
        // Nobody has approached any ice yet if every piece is still ahead.
        let outside = attacked.is_some_and(|server| run.inward == server.ice.len());
        let place = attacked.and_then(|s| s.ice.iter().position(|ice| ice.card.id == id));
        if place.is_some_and(|place| place < run.inward) {
            run.inward -= 1;
        }
        let mut places = self.servers.iter_mut().map(|server| &mut server.ice);
        let moved = places.find_map(|ice| {
            let index = ice.iter().position(|installed| installed.card.id == id)?;
            Some(ice.remove(index))
        });
        let mut servers = self.servers.iter_mut();
        if let Some(moved) = moved
            && let Some(server) = servers.find(|server| server.id == to)
        {
            server.ice.push(moved);
            if outside {
                run.inward = server.ice.len();
            }
            events.push(Event::Moved {
                card: moved.card,
                server: to,
            });
        }
    }

    /// Trashes these cards from HQ and as many as are still needed from the top
    /// of R&D, all face down [10.12.2].
    pub fn sabotage(&mut self, from_hq: &[ObjectId], from_rd: usize, events: &mut Vec<Event>) {
        if !from_hq.is_empty() {
            self.trash_from_hand(Side::Corp, Side::Corp, from_hq, false, events);
        }
        if from_rd == 0 {
            return;
        }
        self.trash_from_top(Side::Corp, from_rd, events);
    }

    /// Trashes this many cards from the top of a deck, or as many as it has.
    pub fn trash_from_top(&mut self, side: Side, cards: usize, events: &mut Vec<Event>) {
        let player = &mut self.players[side];
        let left = player.deck.len().saturating_sub(cards);
        let cards: Vec<Card> = player
            .deck
            .drain(left..)
            .rev()
            .map(|card| new_object(&mut self.next_object, card.def))
            .collect();
        let faceup = side == Side::Runner;
        for card in &cards {
            player.bury(*card, faceup);
        }
        if side == Side::Runner {
            self.toss(&cards, Whence::Unplayed, Some(side));
            self.just_discarded.clone_from(&cards);
        }
        events.push(Event::TrashedFromDeck {
            side,
            cards: Cards::Known(cards),
        });
    }

    /// Notes that cards were trashed, for as many as are the Runner's.
    fn toss(&mut self, cards: &[Card], from: Whence, by: Option<Side>) {
        let cards = cards.iter().filter(|card| card.def.side == Side::Runner);
        self.tossed
            .extend(cards.map(|&card| Tossed { card, from, by }));
    }

    fn discard_all(&mut self, side: Side, ids: &[ObjectId], revealed: bool) -> Vec<Card> {
        let faceup = revealed || side == Side::Runner;
        let player = &mut self.players[side];
        ids.iter()
            .map(|&id| {
                let from_hand = take(&mut player.hand, id);
                let card = new_object(&mut self.next_object, from_hand.def);
                player.bury(card, faceup);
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
