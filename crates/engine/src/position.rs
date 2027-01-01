mod effects;
mod refusing;
mod run;

use std::mem::discriminant;

use self::effects::Context;
use self::run::{AccessStep, RunStep};
use crate::ability::{
    Constant, Cost, Counter, Duration, Filter, Forbidden, Install, Pick, Price, Users,
};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::refusal::{Often, Refusal, ensure};
use crate::run::{Detour, Encounter, Promise, RunPlan};
use crate::server::Installed;
use crate::setup::ResolvedDeck;
use crate::state::{Installing, STARTING_HAND, State, Tossed, Whence};
use crate::{
    Ability, Card, CardDef, CardType, Choice, DamageKind, Decision, DecisionKind, Destination,
    Effect, Event, Instruction, ObjectId, Pile, ServerId, Servers, Side, SpentOn, Subtype, Waiting,
    WinReason,
};

/// What either player's basic action about tags costs, on top of a click
/// [10.5.3, 10.5.4].
const TAG_ACTION_COST: u32 = 2;

/// Clicks the Corp spends to purge virus counters [5.2.6h].
const PURGE_CLICKS: u32 = 3;

/// Everything that changes as the game goes on.
#[derive(Clone, Debug)]
pub(crate) struct Position {
    pub state: State,
    /// What is left to do, most urgent last. Work pushed while resolving
    /// something finishes before the rest of it [9.1.2a].
    frames: Vec<Frame>,
    pub decision: Option<Decision>,
}

#[derive(Clone, Debug)]
enum Frame {
    OfferMulligan(Side),
    Turn(Side, TurnStep),
    DiscardDownTo {
        side: Side,
        limit: usize,
        chosen: Vec<ObjectId>,
    },
    /// A paid ability window [9.2.7]. It closes once both players pass in a row.
    Window {
        priority: Side,
        kind: WindowKind,
        passes: u8,
    },
    /// Conditional abilities waiting to resolve [9.2.8].
    Reaction(Vec<Pending>),
    /// Instructions still to carry out.
    Resolve {
        context: Context,
        effects: &'static [Effect],
    },
    /// Options for someone to pick from, and those they have picked already.
    OneOf {
        context: Context,
        effect: &'static Effect,
        taken: Vec<usize>,
    },
    /// Cards a player still has to trash from their hand to pay a cost.
    TrashFromHand {
        side: Side,
        cards: usize,
        like: &'static Filter,
        revealed: bool,
        chosen: Vec<ObjectId>,
    },
    /// A player has to put a card from their hand on this one, face down.
    HostFacedown {
        side: Side,
        on: ObjectId,
    },
    /// This card moves to the root of another server.
    MoveToRoot(ObjectId),
    /// A player has to forfeit an agenda.
    Forfeit(Side),
    /// Cards a player still has to return to HQ from another card.
    ReturnHosted {
        side: Side,
        host: ObjectId,
        left: usize,
    },
    /// Cards to pick before something happens to them all.
    Pick {
        context: Context,
        effect: &'static Effect,
        pick: &'static Pick,
        chosen: Vec<ObjectId>,
    },
    /// Someone is looking through their deck for a card, to add to their hand
    /// or to put on top.
    Search {
        to_top: bool,
    },
    /// Whatever cards someone was looking at go back.
    LookedAt,
    /// Whatever cards were set aside from this player's deck are shuffled back.
    ShuffleBack(Side),
    /// A card has the Corp rez one for so many credits less.
    MayRez(u32),
    /// The Corp has to pick a subroutine to resolve.
    ChooseSubroutine {
        /// Whether that takes trashing its ice.
        trash_first: bool,
    },
    /// The Runner may choose a server for this card.
    NameServer(Card),
    /// The Corp has to derez another piece of ice with this subtype.
    DerezOther {
        subtype: Subtype,
        but: ObjectId,
    },
    /// The Corp picks how many tags to remove.
    RemoveTags {
        tags: Vec<u32>,
        asked_by: Option<Instruction>,
    },
    /// The Corp has to trash a rezzed card like this where the run is.
    TrashWhereAttacked(Subtype),
    /// Someone may take a card they are looking at from the top of their deck.
    TakeFromTop,
    /// A card has its controller install up to this many, one at a time.
    InstallFrom {
        context: Context,
        effect: &'static Effect,
        install: &'static Install,
        left: usize,
    },
    /// Cards the Corp has picked from HQ, of this many it has to trash there or
    /// from the top of R&D.
    Sabotage {
        context: Context,
        effect: &'static Effect,
        cards: usize,
        chosen: Vec<ObjectId>,
    },
    /// A player has to trash one of their installed cards like this, but not
    /// the one that says so.
    TrashOwn {
        side: Side,
        like: &'static Filter,
        but: ObjectId,
    },
    /// A player has to add one of their programs or pieces of hardware to their
    /// hand.
    TakeBackGear(Side),
    /// The Runner draws this many cards.
    Draw(usize),
    /// A player names a card.
    Name,
    /// Virus counters a player still has to remove from their cards.
    SpendVirus {
        side: Side,
        left: u32,
    },
    /// The Corp may trash this many cards to end the run after all.
    HoldOut,
    /// A card allows its controller to play one.
    MayPlay,
    /// A card allows the Corp to score one.
    MayScore,
    /// An agenda is scored once whatever that costs is paid.
    Score(ObjectId),
    /// The next step of the run in progress. Everything above it belongs to
    /// the run and goes if the run ends.
    Run(RunStep),
    Access(AccessStep),
    /// A server for a card to run.
    ChooseServer {
        context: Context,
        plan: &'static RunPlan,
    },
    /// The Runner may go to another server at the last moment.
    Detour(Card, &'static Detour),
    /// Credits a player owes.
    Pay(Owed),
    /// What happens unless the Runner pays.
    Unless {
        context: Context,
        effects: &'static [Effect],
    },
    /// Subroutines an icebreaker may still break.
    Break {
        with: Card,
        left: usize,
        /// Credits to pay for each.
        each: u32,
        broken_any: bool,
    },
    /// Trash whatever the card being installed replaces, then pay for it.
    Install,
    /// Put the card being installed in its place, now that it is paid for.
    Installed,
    /// Turn this card face up, now that it is paid for.
    Rez(ObjectId),
    TrashPlayed {
        side: Side,
        card: Card,
    },
    /// An action on this card is done.
    Finished(Card),
    /// Trash this resource, now that everything it takes is paid.
    TrashResource(ObjectId),
    /// A run begins, now that it is paid for.
    BeginRun {
        server: ServerId,
        plan: Option<(Card, Option<ObjectId>, &'static RunPlan)>,
    },
    /// An encounter that a card forced on the Runner, whether or not they are
    /// on a run. Holds the one it interrupted, and whether it is over.
    ForcedEncounter {
        outer: Option<Box<Encounter>>,
        over: bool,
    },
    /// The Runner may interact with the ice they encounter, if it is still there
    /// after whatever meeting it set off [8.5.10].
    Interact,
    /// The Runner begins to access cards in this server.
    Breach(ServerId),
    /// The Runner accesses whatever is left in the server they are breaching.
    Accesses,
    /// Something is about to happen that either player may prevent. They get
    /// this many more chances to, starting with this side.
    Threatened {
        threat: Threat,
        side: Side,
        chances: u8,
        /// Cards that prevented some of it already and cannot again: those
        /// that cost nothing to use, which work once each time.
        used: Vec<ObjectId>,
    },
    /// Both players bid in secret, the Corp first.
    Psi {
        context: Context,
        effect: &'static Effect,
        corp: Option<u32>,
    },
    /// Both players spend on a trace, the Corp first. Holds the trace strength
    /// once that is settled.
    Trace {
        context: Context,
        effect: &'static Effect,
        base: u32,
        strength: Option<u32>,
    },
    /// Something may have to be done again.
    Again {
        context: Context,
        effect: &'static Effect,
    },
    /// A player chooses how many credits to pay.
    PayAsMany {
        context: Context,
        effect: &'static Effect,
    },
    /// The Runner may still save cards from being trashed.
    SaveCards {
        context: Context,
        effect: &'static Effect,
        saved: Vec<ObjectId>,
    },
}

/// What is about to happen [9.9].
#[derive(Clone, Copy, Debug)]
enum Threat {
    Damage {
        context: Context,
        effect: &'static Effect,
        kind: DamageKind,
        amount: u32,
    },
    /// An ability of ice that it has when it is encountered.
    Ability {
        context: Context,
        effects: &'static [Effect],
    },
    /// The Corp is about to trace.
    Trace {
        context: Context,
        effect: &'static Effect,
    },
    /// An ability of the Corp's is about to end the run.
    EndRun {
        context: Context,
        effect: &'static Effect,
    },
}

/// Credits still to be paid.
#[derive(Clone, Debug)]
struct Owed {
    side: Side,
    amount: u32,
    spending: Spending,
    /// Cards whose credits have been spent, or kept.
    settled: Vec<ObjectId>,
    /// Whether any came from a card yet.
    from_cards: bool,
}

/// What can be done in a paid ability window, besides using paid abilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowKind {
    /// The Corp may rez cards other than ice.
    Rez,
    /// The Corp may also score agendas.
    RezAndScore,
    /// The Corp may also rez the ice being approached.
    RezIce,
    /// Neither. The Runner can break subroutines.
    Encounter,
}

/// A conditional ability whose condition has been met.
#[derive(Clone, Copy, Debug)]
struct Pending {
    context: Context,
    /// Which of the card's abilities it is, if using it uses it up this turn.
    once: Option<usize>,
    optional: bool,
    /// Whether it is what ice does when it is encountered.
    on_encounter: bool,
    /// Whether it is lost if its card stops working before it is used [9.6.10].
    /// What a card does when it is trashed or accessed is not [9.1.8].
    needs_card: bool,
    effects: &'static [Effect],
}

impl Pending {
    /// What a card said would happen.
    const fn promised(promise: Promise) -> Self {
        let Promise {
            source,
            it,
            server,
            effects,
        } = promise;
        let context = Context::new(source.def.side, source);
        Self {
            context: Context {
                it,
                server,
                ..context
            },
            once: None,
            optional: false,
            on_encounter: false,
            needs_card: false,
            effects,
        }
    }
}

/// The steps of a turn [5.6, 5.7].
#[derive(Clone, Copy, Debug)]
enum TurnStep {
    GainClicks,
    Begin,
    MandatoryDraw,
    /// The window before each action.
    BeforeAction,
    Action,
    /// An action more, unlike any other this turn.
    DifferentAction,
    AfterAction,
    ActionPhaseEnds,
    Discard,
    AfterDiscard,
    DiscardPhaseEnds,
    End,
}

impl Position {
    /// Sets up a game and plays to the first decision.
    pub fn start(
        seed: u64,
        points_to_win: u32,
        corp: ResolvedDeck,
        runner: ResolvedDeck,
        events: &mut Vec<Event>,
    ) -> Self {
        let on_top = [&corp, &runner].map(|deck| deck.on_top.clone());
        let mut position = Self {
            state: State::new(seed, points_to_win, corp, runner),
            frames: vec![
                Frame::Turn(Side::Corp, TurnStep::GainClicks),
                Frame::OfferMulligan(Side::Runner),
                Frame::OfferMulligan(Side::Corp),
            ],
            decision: None,
        };
        for (side, on_top) in [Side::Corp, Side::Runner].into_iter().zip(on_top) {
            position.state.shuffle(side, events);
            position.state.stack(side, &on_top);
            position.state.draw(side, STARTING_HAND, events);
        }
        position.run(events);
        position
    }

    /// Plays until someone must choose or the game ends.
    pub fn run(&mut self, events: &mut Vec<Event>) {
        self.decision = None;
        loop {
            // Drawing from an empty R&D ends the game before any checkpoint.
            if self.state.outcome.is_none() {
                self.state.checkpoint(events);
            }
            if self.state.outcome.is_some() {
                return;
            }
            self.state.lose_moved_access();
            self.catch_up(events);
            if self.ask_to_fit_memory() {
                return;
            }
            let frame = self.frames.pop().expect("a turn is always in progress");
            self.step(frame, events);
            if self.decision.is_some() {
                return;
            }
        }
    }

    /// Has abilities hear of what happened along the way to something else.
    fn catch_up(&mut self, events: &mut Vec<Event>) {
        let returning = std::mem::take(&mut self.state.returning_publicity);
        self.take_bad_publicity(returning, events);
        let mut unplayed = Vec::new();
        for tossed in std::mem::take(&mut self.state.tossed) {
            let Tossed { card, from, by, .. } = tossed;
            if from == Whence::Unplayed {
                unplayed.push(card);
            }
            self.announce(Happening::Tossed { card, from, by });
        }
        if !unplayed.is_empty() {
            self.state.just_discarded = unplayed;
            self.announce(Happening::TossedUnplayed);
        }
        for by in std::mem::take(&mut self.state.showed) {
            self.announce(Happening::Revealed(by));
        }
        for (server, rezzed) in std::mem::take(&mut self.state.trashed_from) {
            self.announce(Happening::TrashedFrom { server, rezzed });
        }
        for card in std::mem::take(&mut self.state.scrapped) {
            self.announce(Happening::Scrapped(card));
        }
        for card in std::mem::take(&mut self.state.reached) {
            self.announce(Happening::Reached(card));
        }
        if std::mem::take(&mut self.state.core_damaged) {
            self.announce(Happening::CoreDamaged);
        }
        for card in std::mem::take(&mut self.state.derezzed) {
            self.leave_ice(card.id);
            self.announce(Happening::Derezzed(card));
        }
    }

    /// Asks the Runner to trash a program if they have too little memory for
    /// what is installed [3.9.3c]. Returns whether it did.
    ///
    /// They may not trash more than they must [10.3.1e]. Nothing takes away
    /// more than 1 at a time, so any program that uses memory will do.
    fn ask_to_fit_memory(&mut self) -> bool {
        if self.state.memory_used() <= self.state.memory_limit() {
            return false;
        }
        let programs = self.state.rig.iter().map(|installed| installed.card);
        let options = programs
            .filter(|card| card.def.memory() > 0)
            .map(|card| Choice::Trash(card.id))
            .collect();
        self.ask(Side::Runner, DecisionKind::MakeRoom, options);
        true
    }

    fn step(&mut self, frame: Frame, events: &mut Vec<Event>) {
        match frame {
            Frame::OfferMulligan(side) => self.ask(
                side,
                DecisionKind::Mulligan,
                vec![Choice::Keep, Choice::Mulligan],
            ),
            Frame::Turn(side, step) => self.turn_step(side, step, events),
            Frame::DiscardDownTo {
                side,
                limit,
                chosen,
            } => {
                let hand = &self.state.players[side].hand;
                if hand.len() - chosen.len() <= limit {
                    self.state.discard(side, &chosen, events);
                    self.announce(Happening::DiscardedDown(side));
                } else {
                    let options = hand
                        .iter()
                        .filter(|card| !chosen.contains(&card.id))
                        .map(|card| Choice::Discard(card.id))
                        .collect();
                    self.frames.push(Frame::DiscardDownTo {
                        side,
                        limit,
                        chosen,
                    });
                    self.ask(side, DecisionKind::Discard, options);
                }
            }
            Frame::Window {
                priority,
                kind,
                passes,
            } => self.window_step(priority, kind, passes),
            Frame::Reaction(pending) => self.reaction_step(pending, events),
            Frame::Resolve { context, effects } => {
                if let [first, rest @ ..] = effects {
                    self.resolve(context, rest);
                    self.apply(first, context, events);
                }
            }
            Frame::Pick {
                context,
                effect,
                pick,
                chosen,
            } => self.pick_step(context, effect, pick, chosen, events),
            Frame::Run(step) => self.run_step(step, events),
            Frame::Access(step) => self.access_step(step, events),
            Frame::Pay(owed) => self.pay_step(owed, events),
            Frame::Break {
                with,
                left,
                each,
                broken_any,
            } => self.break_step(with, left, each, broken_any, events),
            Frame::BeginRun { server, plan } => self.begin_run(server, plan, events),
            Frame::ForcedEncounter { outer, over } => {
                self.forced_encounter_step(outer, over, events);
            }
            Frame::Interact => {
                if self.state.encountered().is_some() {
                    self.frames.push(Frame::Window {
                        priority: Side::Runner,
                        kind: WindowKind::Encounter,
                        passes: 0,
                    });
                }
            }
            Frame::Breach(server) => self.breach_step(server, events),
            Frame::Accesses => self.accesses_step(events),
            Frame::Psi {
                context,
                effect,
                corp,
            } => self.psi_step(context, effect, corp, events),
            Frame::Trace {
                context,
                effect,
                base,
                strength,
            } => self.trace_step(context, effect, base, strength, events),
            Frame::Again { context, effect } => {
                if let Effect::RepeatWhile(condition, _) = effect
                    && self.state.holds(condition, context.source.id)
                {
                    self.apply(effect, context, events);
                }
            }
            Frame::SaveCards {
                context,
                effect,
                saved,
            } => self.save_cards_step(context, effect, saved, events),
            Frame::Threatened {
                threat,
                side,
                chances,
                used,
            } => self.threat_step(threat, side, chances, used, events),
            Frame::TrashFromHand {
                side,
                cards,
                like,
                revealed,
                chosen,
            } => self.trash_from_hand_step(side, cards, like, revealed, chosen, events),
            Frame::HostFacedown { side, on } => {
                let hand = self.state.players[side].hand.iter();
                let options = hand.map(|card| Choice::Target(card.id)).collect();
                self.frames.push(Frame::HostFacedown { side, on });
                self.ask(side, DecisionKind::Target, options);
            }
            Frame::RemoveTags { tags, asked_by } => {
                let options = tags.iter().map(|tags| Choice::RemoveTags(*tags)).collect();
                self.frames.push(Frame::RemoveTags { tags, asked_by });
                self.ask(Side::Corp, DecisionKind::Tags, options);
                if let Some(decision) = &mut self.decision {
                    decision.asked_by = asked_by;
                }
            }
            Frame::MoveToRoot(id) => self.move_to_root_step(id),
            Frame::OneOf {
                context,
                effect,
                taken,
            } => self.one_of_step(context, effect, taken),
            Frame::Forfeit(side) => self.forfeit_step(side, events),
            Frame::ReturnHosted { side, host, left } => {
                self.return_hosted_step(side, host, left, events);
            }
            Frame::ChooseServer { .. }
            | Frame::Detour(..)
            | Frame::Unless { .. }
            | Frame::Search { .. }
            | Frame::MayRez(_)
            | Frame::ChooseSubroutine { .. }
            | Frame::NameServer(_)
            | Frame::Name
            | Frame::PayAsMany { .. }
            | Frame::TakeFromTop
            | Frame::HoldOut
            | Frame::MayScore
            | Frame::MayPlay => {
                unreachable!("{frame:?} is answered before the game goes on")
            }
            Frame::InstallFrom {
                context,
                effect,
                install,
                left,
            } => self.install_from_step(context, effect, install, left, events),
            Frame::Sabotage {
                context,
                effect,
                cards,
                chosen,
            } => self.sabotage_step(context, effect, cards, chosen, events),
            Frame::LookedAt => self.state.looking = None,
            Frame::ShuffleBack(deck) => {
                self.state.looking = None;
                self.state.shuffle(deck, events);
            }
            Frame::Score(id) => self.score(id, events),
            Frame::TrashWhereAttacked(subtype) => {
                self.trash_where_attacked_step(subtype, events);
            }
            Frame::DerezOther { subtype, but } => self.derez_other_step(subtype, but, events),
            Frame::TrashOwn { side, like, but } => {
                let turn = self.state.turn;
                let cards = self.state.installed(side);
                let cards = cards.filter(|installed| {
                    installed.card.id != but && like.fits(installed.card, Some(installed), turn)
                });
                let options = cards.map(|installed| Choice::Target(installed.card.id));
                let options = options.collect();
                self.frames.push(Frame::TrashOwn { side, like, but });
                self.ask(side, DecisionKind::Target, options);
            }
            Frame::Draw(cards) => self.state.draw(Side::Runner, cards, events),
            Frame::TakeBackGear(side) => self.take_back_gear_step(side),
            Frame::SpendVirus { side, left } => self.spend_virus_step(side, left, events),
            Frame::Install => self.install_step(),
            Frame::Installed => self.finish_install(events),
            Frame::Rez(id) => self.rez(id, events),
            Frame::TrashPlayed { side, card } => {
                if !card.def.lingers() {
                    self.state.trash_from_play(side, card.id, events);
                }
                if card.def.is(Subtype::Terminal) {
                    self.state.action_phase_over = true;
                }
                self.announce(Happening::Finished(card));
            }
            Frame::Finished(card) => self.announce(Happening::Finished(card)),
            Frame::TrashResource(id) => {
                self.state.trash_installed(id, events);
            }
        }
    }

    fn turn_step(&mut self, side: Side, step: TurnStep, events: &mut Vec<Event>) {
        // Agendas are scored only in some windows of the Corp's own turn.
        let main = match side {
            Side::Corp => WindowKind::RezAndScore,
            Side::Runner => WindowKind::Rez,
        };
        let window = |kind| Frame::Window {
            priority: side,
            kind,
            passes: 0,
        };
        let (next, first) = match step {
            TurnStep::GainClicks => {
                self.state.begin_turn(side);
                let clicks = self.state.allotment(side);
                self.state.gain_clicks(side, clicks, events);
                (TurnStep::Begin, Some(window(main)))
            }
            TurnStep::Begin => {
                let turn = self.state.turn;
                events.push(Event::TurnBegan { side, turn });
                // Before anything can hear that the turn began [8.6.6c].
                let lingering: Vec<Card> = self.state.lingering().collect();
                for card in lingering.iter().filter(|card| card.def.side == side) {
                    self.state.trash_from_play(side, card.id, events);
                }
                let active: Vec<Card> = self.state.active_cards(side).collect();
                for card in active {
                    self.state.refill(card, events);
                }
                let pending = self.hear(Happening::TurnBegan(side));
                let next = match side {
                    Side::Corp => TurnStep::MandatoryDraw,
                    Side::Runner => TurnStep::BeforeAction,
                };
                (next, Some(Frame::Reaction(pending)))
            }
            TurnStep::MandatoryDraw => {
                self.state.draw(side, 1, events);
                (TurnStep::BeforeAction, None)
            }
            TurnStep::BeforeAction if self.state.action_phase_over => {
                let left = self.state.players[side].clicks;
                self.state.lose_clicks(side, left, events);
                (TurnStep::ActionPhaseEnds, None)
            }
            TurnStep::BeforeAction => {
                self.state.in_action_phase = true;
                (TurnStep::Action, Some(window(main)))
            }
            TurnStep::Action if self.state.players[side].clicks > 0 => {
                self.ask(side, DecisionKind::Action, self.actions(side));
                (TurnStep::AfterAction, None)
            }
            TurnStep::DifferentAction if self.state.action_phase_over => {
                (TurnStep::BeforeAction, None)
            }
            TurnStep::DifferentAction => {
                self.state.gain_clicks(side, 1, events);
                let mut actions = self.actions(side);
                actions.retain(|action| {
                    let mut taken = self.state.actions.iter();
                    taken.all(|taken| !is_same_action(*taken, *action))
                });
                if actions.is_empty() {
                    self.state.lose_clicks(side, 1, events);
                    (TurnStep::BeforeAction, None)
                } else {
                    self.ask(side, DecisionKind::Action, actions);
                    (TurnStep::AfterAction, None)
                }
            }
            TurnStep::AfterAction => {
                self.state.finished_action = true;
                let taken = self.state.actions.split_last();
                let times = taken.map_or(0, |(last, before)| {
                    1 + before.iter().filter(|b| is_same_action(**b, *last)).count()
                });
                let pending = self.hear(Happening::ActionTaken { side, times });
                (TurnStep::BeforeAction, Some(Frame::Reaction(pending)))
            }
            // Nothing is left to choose, but the turn does not slip away: once
            // it ends the opponent may act, and nothing can be taken back.
            TurnStep::Action => {
                self.ask(side, DecisionKind::EndTurn, vec![Choice::EndTurn]);
                (TurnStep::ActionPhaseEnds, None)
            }
            TurnStep::ActionPhaseEnds => {
                self.state.in_action_phase = false;
                let pending = self.hear(Happening::ActionPhaseEnded(side));
                (TurnStep::Discard, Some(Frame::Reaction(pending)))
            }
            TurnStep::Discard if self.state.skips_discard => (TurnStep::AfterDiscard, None),
            TurnStep::Discard => {
                let Ok(limit) = usize::try_from(self.state.maximum_hand_size(side)) else {
                    self.state
                        .end(side.opponent(), WinReason::Flatlined, events);
                    return;
                };
                let over = self.state.players[side].hand.len() > limit;
                let discard = over.then(|| Frame::DiscardDownTo {
                    side,
                    limit,
                    chosen: Vec::new(),
                });
                (TurnStep::AfterDiscard, discard)
            }
            TurnStep::AfterDiscard => {
                let window = window(WindowKind::Rez);
                (TurnStep::DiscardPhaseEnds, Some(window))
            }
            TurnStep::DiscardPhaseEnds => {
                let mut pending = self.hear(Happening::DiscardPhaseEnded(side));
                let promised = std::mem::take(&mut self.state.at_turn_end);
                pending.extend(promised.into_iter().map(Pending::promised));
                (TurnStep::End, Some(Frame::Reaction(pending)))
            }
            TurnStep::End => {
                self.state.expire(Duration::Turn);
                let turn = self.state.turn;
                events.push(Event::TurnEnded { side, turn });
                self.frames
                    .push(Frame::Turn(side.opponent(), TurnStep::GainClicks));
                return;
            }
        };
        self.frames.push(Frame::Turn(side, next));
        self.frames.extend(first);
    }

    /// Every action the player can take now [5.2.6, 5.2.7].
    fn actions(&self, side: Side) -> Vec<Choice> {
        let state = &self.state;
        let player = &state.players[side];
        let mut actions = vec![Choice::GainCredit, Choice::Draw];
        match side {
            Side::Runner => {
                let servers = state.affordable_runs(Servers::Any, 1);
                actions.extend(servers.into_iter().map(Choice::Run));
                if state.tags > 0 && player.credits >= TAG_ACTION_COST {
                    actions.push(Choice::RemoveTag);
                }
            }
            Side::Corp => {
                if player.clicks >= PURGE_CLICKS {
                    actions.push(Choice::Purge);
                }
                let cards = state.rig.iter().map(|installed| installed.card);
                let resources = cards.filter(|card| {
                    card.def.card_type == CardType::Resource
                        && self.check_trash_resource(*card).is_ok()
                });
                actions.extend(resources.map(|card| Choice::TrashResource(card.id)));
            }
        }
        let from_hand = player.hand.iter();
        actions.extend(from_hand.flat_map(|card| self.actions_on(*card, side)));
        for card in player.hand.iter().copied().chain(state.as_in_hand(side)) {
            if card.def.is_playable() {
                if self.can_play(card, 1) {
                    actions.push(Choice::Play(card.id));
                }
            } else {
                actions.extend(self.ways_to_install(card, Price::Full));
            }
        }
        let is_installed = |card: &Card| state.find_installed(card.id).is_some();
        let elsewhere = state.active_cards(side).filter(|card| !is_installed(card));
        actions.extend(elsewhere.flat_map(|card| self.actions_on(card, side)));
        let again = player.discard.iter().map(|discarded| discarded.card);
        let again = again.filter(|card| {
            let mut constants = card.def.constants();
            constants.any(|c| *c == Constant::PlayableFromDiscard) && self.can_play(*card, 1)
        });
        actions.extend(again.map(|card| Choice::Play(card.id)));
        for installed in [Side::Corp, Side::Runner]
            .into_iter()
            .flat_map(|owner| state.installed(owner))
        {
            let card = installed.card;
            if installed.is_faceup() && !state.is_blank(card.id) {
                actions.extend(self.actions_on(card, side));
            }
            if side == Side::Corp
                && card.def.side == side
                && self.check_advance().is_ok()
                && state.is_advanceable(card)
            {
                actions.push(Choice::Advance(card.id));
            }
        }
        actions
    }

    /// The actions on an active card, or one in hand, that a player can take
    /// with a click to spend.
    fn actions_on(&self, card: Card, side: Side) -> Vec<Choice> {
        let abilities = 0..card.def.abilities.len();
        let usable = abilities.filter(|it| self.check_action(card, side, *it) == Some(Ok(())));
        let card = card.id;
        let choices = usable.map(|ability| Choice::Use { card, ability });
        choices.collect()
    }

    /// Whether a player with a click to spend can take the action with this
    /// number on a card. Nothing if it is not one they may ever take from where
    /// the card is.
    fn check_action(&self, card: Card, side: Side, index: usize) -> Option<Result<(), Refusal>> {
        let Ability::Action {
            costs,
            once_per_turn,
            users,
            only_if,
            from_hand,
            effects,
        } = &card.def.abilities[index]
        else {
            return None;
        };
        let may_use = match users {
            Users::Controller => card.def.side == side,
            Users::Opponent => card.def.side != side,
            Users::Either => true,
        };
        let player = &self.state.players[side];
        if !may_use || *from_hand != player.hand.contains(&card) {
            return None;
        }
        let check = || {
            if let Some(condition) = only_if {
                let holds = self.state.holds(condition, card.id);
                ensure(holds, Refusal::Only(condition))?;
            }
            let used = *once_per_turn && self.state.used.contains(&(card.id, index));
            ensure(!used, Refusal::Used(Often::OncePerTurn))?;
            // Told together with the click for the action itself.
            let more = costs.iter().map(|cost| match cost {
                Cost::Clicks(clicks) => *clicks,
                _ => 0,
            });
            let (needs, has) = (1 + more.sum::<u32>(), player.clicks);
            ensure(needs <= has, Refusal::Clicks { needs, has })?;
            let context = Context::new(side, card);
            self.check_costs(costs, context)?;
            effects
                .iter()
                .try_for_each(|effect| self.check_target(effect, context))
        };
        Some(check())
    }

    /// Whether the Corp can spend a click to trash this resource.
    fn check_trash_resource(&self, resource: Card) -> Result<(), Refusal> {
        ensure(self.state.tags > 0, Refusal::NotTagged)?;
        let player = &self.state.players[Side::Corp];
        let (needs, has) = (TAG_ACTION_COST, player.credits);
        ensure(needs <= has, Refusal::Credits { needs, has })?;
        let tax = self.state.trashing_tax(resource);
        ensure(
            tax <= player.hand.len(),
            Refusal::Cost(Cost::TrashFromHand(tax)),
        )
    }

    /// Whether the Corp can spend a click to advance a card that can be
    /// advanced.
    fn check_advance(&self) -> Result<(), Refusal> {
        let (needs, has) = (1, self.state.players[Side::Corp].credits);
        ensure(needs <= has, Refusal::Credits { needs, has })
    }

    fn can_play(&self, card: Card, clicks: u32) -> bool {
        self.check_play(card, clicks).is_ok()
    }

    /// Whether a card can be played now, by spending this many clicks on top of
    /// what it costs itself.
    fn check_play(&self, card: Card, clicks: u32) -> Result<(), Refusal> {
        let state = &self.state;
        let side = card.def.side;
        let spared = u32::from(state.double_is_cheaper(card));
        for constant in card.def.constants() {
            match constant {
                Constant::PlayOnlyIf(condition) => {
                    ensure(state.holds(condition, card.id), Refusal::Only(condition))?;
                }
                Constant::PlayAlsoCosts(Cost::Clicks(more)) => {
                    let needs = clicks + more - spared;
                    let has = state.players[side].clicks;
                    ensure(needs <= has, Refusal::Clicks { needs, has })?;
                }
                Constant::PlayAlsoCosts(cost) => {
                    // The card itself is no longer in hand to pay with.
                    let hand = &state.players[side].hand;
                    let others = hand.iter().filter(|it| it.id != card.id).count();
                    let can_pay =
                        cost.cards_from_hand() <= others && state.can_pay(side, *cost, card.id);
                    ensure(can_pay, Refusal::Cost(*cost))?;
                }
                _ => {}
            }
        }
        let needs = state.play_cost(card);
        let has = state.funds(side, Spending::Playing(card));
        ensure(needs <= has, Refusal::Credits { needs, has })
    }

    /// Whether a card can be installed now, wherever it goes and whatever it
    /// costs.
    fn check_installable(&self, card: Card) -> Result<(), Refusal> {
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
    fn ways_to_install(&self, card: Card, price: Price) -> Vec<Choice> {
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

    fn install_step(&mut self) {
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

    fn pay_to_install(&mut self) {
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

    fn finish_install(&mut self, events: &mut Vec<Event>) {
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

    /// Offers the player with priority what they can do, or passes for them if
    /// there is nothing.
    fn window_step(&mut self, priority: Side, kind: WindowKind, passes: u8) {
        if passes == 2 {
            return;
        }
        let options = self.window_options(priority, kind);
        self.frames.push(Frame::Window {
            priority,
            kind,
            passes,
        });
        if options.is_empty() {
            self.pass_priority();
        } else {
            let options = [Choice::Pass].into_iter().chain(options).collect();
            self.ask(priority, DecisionKind::Window, options);
        }
    }

    fn window_options(&self, side: Side, kind: WindowKind) -> Vec<Choice> {
        let mut options = self.paid_options(side);
        if side == Side::Runner || kind == WindowKind::Encounter {
            return options;
        }
        let approached = match (&self.state.run, kind) {
            (Some(run), WindowKind::RezIce) => run.ice,
            _ => None,
        };
        let may_score = kind == WindowKind::RezAndScore;
        for installed in self.state.installed(side) {
            let Card { id, def } = installed.card;
            if def.is_agenda() {
                if may_score && self.can_score(installed) {
                    options.push(Choice::Score(id));
                }
            } else if !installed.is_faceup()
                && (def.rezzes_in_a_window()
                    || approached == Some(id)
                    || self.rezzes_like_others(installed.card))
            {
                options.extend(self.ways_to_rez(installed.card, 0));
            }
        }
        options
    }

    /// Whether this is ice that can be rezzed at any time during the run in
    /// progress.
    fn rezzes_like_others(&self, card: Card) -> bool {
        let mut constants = card.def.constants();
        let attacked = self.state.run.as_ref().map(|run| run.server);
        attacked.is_some()
            && constants.any(|constant| *constant == Constant::RezzedLikeOthers)
            && self.state.whereabouts(card.id) == attacked
    }

    /// Every way the Corp could pay to rez a card for so many credits less.
    fn ways_to_rez(&self, card: Card, less: u32) -> Vec<Choice> {
        let side = Side::Corp;
        if self.state.check_rezzable(card).is_err() {
            return Vec::new();
        }
        let price = self.state.rez_cost(card).saturating_sub(less);
        let funds = self.state.funds(side, Spending::Rezzing(card));
        let can_pay = |cost: Cost| self.state.can_pay(side, cost, card.id);
        let mut plain = price <= funds;
        let mut ways = Vec::new();
        for constant in self.state.constants_of(card) {
            match constant {
                Constant::RezAlsoCosts(costs) => {
                    let costs = costs
                        .iter()
                        .filter(|cost| price <= funds && can_pay(**cost));
                    ways.extend(costs);
                    plain = false;
                }
                Constant::RezForLess(cost, less) => {
                    ways.extend((price <= funds + less && can_pay(*cost)).then_some(cost));
                }
                _ => {}
            }
        }
        let card = card.id;
        let ways = ways.into_iter().map(|&cost| Choice::RezWith { card, cost });
        let plain = plain.then_some(Choice::Rez(card));
        plain.into_iter().chain(ways).collect()
    }

    /// Charges for rezzing a card, then turns it face up.
    fn begin_rez(&mut self, id: ObjectId, with: Option<Cost>, events: &mut Vec<Event>) {
        let mut allowance = 0;
        if let Some(Frame::MayRez(less)) = self.frames.last() {
            allowance = *less;
            self.frames.pop();
        }
        self.acted();
        let card = self.installed_mut(id).card;
        let less = card.def.constants().find_map(|constant| match constant {
            Constant::RezForLess(cost, less) if Some(*cost) == with => Some(*less),
            _ => None,
        });
        let less = less.unwrap_or(0).saturating_add(allowance);
        let price = self.state.rez_cost(card).saturating_sub(less);
        self.frames.push(Frame::Rez(id));
        self.owe(Side::Corp, price, Spending::Rezzing(card));
        if let Some(cost) = with {
            self.pay(cost, Context::new(Side::Corp, card), events);
        }
    }

    /// Has a player pay credits next.
    fn owe(&mut self, side: Side, amount: u32, spending: Spending) {
        self.frames.push(Frame::Pay(Owed {
            side,
            amount,
            spending,
            settled: Vec::new(),
            from_cards: false,
        }));
    }

    fn pass_priority(&mut self) {
        match self.frames.last_mut() {
            Some(Frame::Window {
                priority, passes, ..
            }) => {
                *priority = priority.opponent();
                *passes += 1;
            }
            other => unreachable!("priority is passed in a window, not {other:?}"),
        }
    }

    /// Resolves the active player's abilities, then their opponent's.
    ///
    /// Those that would do nothing are passed over, but stay: something else
    /// that happens here may give them something to do.
    fn reaction_step(&mut self, mut pending: Vec<Pending>, events: &mut Vec<Event>) {
        pending.retain(|it| !it.needs_card || self.state.is_active(it.context.source));
        let active = self.state.active;
        let useful: Vec<Pending> = pending
            .iter()
            .filter(|pending| !self.is_pointless(pending))
            .copied()
            .collect();
        let Some(side) = [active, active.opponent()]
            .into_iter()
            .find(|side| useful.iter().any(|p| p.context.side == *side))
        else {
            return;
        };
        let mut theirs = useful;
        theirs.retain(|pending| pending.context.side == side);
        self.frames.push(Frame::Reaction(pending));
        if let [only] = theirs[..]
            && !only.optional
        {
            self.resolve_pending(only.context.source.id, events);
            return;
        }
        // A card with two abilities waiting is asked about one at a time.
        let all_optional = theirs.iter().all(|pending| pending.optional);
        let mut sources = Vec::new();
        theirs.retain(|pending| {
            let source = pending.context.source.id;
            let first = !sources.contains(&source);
            sources.push(source);
            first
        });
        let mut options: Vec<Choice> = theirs
            .iter()
            .map(|pending| Choice::Trigger(pending.context.source.id))
            .collect();
        if all_optional {
            options.push(Choice::Pass);
        }
        self.decision = Some(Decision {
            side,
            kind: DecisionKind::Trigger,
            options,
            asked_by: None,
            waiting: theirs
                .iter()
                .map(|pending| Waiting {
                    card: pending.context.source,
                    effects: pending.effects,
                })
                .collect(),
        });
    }

    /// Declines the next ability of each card that a player was offered.
    fn decline(&mut self, side: Side) {
        let pending = self.reaction().clone();
        let mut sources = Vec::new();
        let kept = pending.into_iter().filter(|pending| {
            let source = pending.context.source.id;
            let offered = pending.context.side == side
                && !sources.contains(&source)
                && !self.is_pointless(pending);
            if offered {
                sources.push(source);
            }
            !offered
        });
        *self.reaction_mut() = kept.collect();
    }

    fn reaction(&self) -> &Vec<Pending> {
        match self.frames.last() {
            Some(Frame::Reaction(pending)) => pending,
            other => unreachable!("abilities resolve in a reaction window, not {other:?}"),
        }
    }

    fn reaction_mut(&mut self) -> &mut Vec<Pending> {
        match self.frames.last_mut() {
            Some(Frame::Reaction(pending)) => pending,
            other => unreachable!("abilities resolve in a reaction window, not {other:?}"),
        }
    }

    fn resolve_pending(&mut self, source: ObjectId, events: &mut Vec<Event>) {
        let mut pending = self.reaction().iter();
        let index = pending
            .position(|p| p.context.source.id == source && !self.is_pointless(p))
            .expect("only pending abilities are offered");
        let Pending {
            context,
            once,
            on_encounter,
            effects,
            optional,
            needs_card: _,
        } = self.reaction_mut().remove(index);
        if let Some(ability) = once {
            self.state.used.push((source, ability));
        }
        // Something mandatory is not used, but happens [9.1.6].
        if optional {
            self.note_use(context.source);
        }
        if on_encounter {
            self.threaten(Threat::Ability { context, effects });
        } else {
            self.use_ability(context, effects, events);
        }
    }

    /// Lets abilities hear that an installed card was used, if there is a run.
    fn note_use(&mut self, card: Card) {
        if self.state.run.is_some() && self.state.find_installed(card.id).is_some() {
            self.announce(Happening::UsedInRun(card));
        }
    }

    fn rez(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        self.state.rez(id, events);
        let card = self.installed_mut(id).card;
        // The server being run on is gone if its last card was just stolen.
        let run_here = self.state.run.as_ref().is_some_and(|run| {
            let mut servers = self.state.servers.iter();
            servers.any(|server| {
                server.id == run.server && server.ice.iter().any(|ice| ice.card.id == id)
            })
        });
        let during = self.state.run.as_ref().map(|run| run.server);
        self.announce(Happening::Rezzed {
            card,
            run_here,
            during,
        });
    }

    fn installed_mut(&mut self, id: ObjectId) -> &mut Installed {
        self.state
            .find_installed_mut(id)
            .expect("choices name only cards that are installed")
    }

    /// An active card, or ice, which are what can be used, or one in hand that
    /// is used from there.
    fn usable(&self, id: ObjectId) -> Card {
        let found = self.state.locate(id);
        found.expect("only active cards are offered").card
    }

    fn ask(&mut self, side: Side, kind: DecisionKind, options: Vec<Choice>) {
        self.decision = Some(Decision {
            side,
            kind,
            options,
            asked_by: None,
            waiting: Vec::new(),
        });
    }

    /// Asks for something that an instruction needs to know.
    fn ask_for(
        &mut self,
        card: Card,
        effect: &'static Effect,
        side: Side,
        kind: DecisionKind,
        options: Vec<Choice>,
    ) {
        self.decision = Some(Decision {
            side,
            kind,
            options,
            asked_by: Some(Instruction { card, effect }),
            waiting: Vec::new(),
        });
    }

    /// Carries out a legal choice.
    pub fn answer(&mut self, side: Side, choice: Choice, events: &mut Vec<Event>) {
        // A program trashed to fit the others in is no action.
        if matches!(
            self.frames.last(),
            Some(Frame::Turn(_, TurnStep::AfterAction))
        ) && !matches!(choice, Choice::Trash(_))
        {
            self.state.actions.push(choice);
        }
        match choice {
            Choice::Keep | Choice::EndTurn => {}
            Choice::Mulligan => {
                self.state.return_hand_to_deck(side, events);
                self.state.draw(side, STARTING_HAND, events);
            }
            Choice::GainCredit => {
                self.state.spend_click(side, events);
                self.state.gain_credits(side, 1, None, events);
            }
            Choice::Draw => {
                self.state.spend_click(side, events);
                let cards = self.state.basic_draw(side);
                self.draw(side, cards, events);
            }
            Choice::Play(id) => {
                if matches!(self.frames.last(), Some(Frame::MayPlay)) {
                    self.frames.pop();
                } else {
                    self.state.spend_click(side, events);
                }
                self.play(side, id, events);
            }
            Choice::Install { card, at } => self.install(side, card, at, false, events),
            Choice::InstallFaceup { card, at } => self.install(side, card, at, true, events),
            Choice::RemoveTag => {
                self.state.spend_click(side, events);
                self.state
                    .spend_credits(side, TAG_ACTION_COST, SpentOn::RemovingTags, events);
                self.remove_tags(side, 1, events);
            }
            Choice::TrashResource(id) => {
                self.state.spend_click(side, events);
                self.state
                    .spend_credits(side, TAG_ACTION_COST, SpentOn::Trashing, events);
                let resource = self.installed_mut(id).card;
                let tax = self.state.trashing_tax(resource);
                self.frames.push(Frame::TrashResource(id));
                if tax > 0 {
                    let context = Context::new(side, resource);
                    self.pay(Cost::TrashFromHand(tax), context, events);
                }
            }
            Choice::Purge => {
                for _ in 0..PURGE_CLICKS {
                    self.state.spend_click(side, events);
                }
                self.purge(events);
            }
            Choice::Advance(id) => {
                self.state.spend_click(side, events);
                self.state
                    .spend_credits(side, 1, SpentOn::Advancing, events);
                let installed = self.installed_mut(id);
                let counters = &mut installed.counters[Counter::Advancement];
                let untouched = *counters == 0;
                *counters += 1;
                events.push(Event::Advanced { card: id });
                self.announce(Happening::Advanced {
                    card: id,
                    untouched,
                });
            }
            Choice::Use { card: id, ability } => {
                self.state.spend_click(side, events);
                let card = self.usable(id);
                let Ability::Action { costs, effects, .. } = &card.def.abilities[ability] else {
                    unreachable!("only actions are offered");
                };
                self.state.used.push((id, ability));
                let context = Context::new(side, card);
                self.frames.push(Frame::Finished(card));
                self.use_ability(context, effects, events);
                if self.state.find_installed(id).is_some() {
                    self.announce(Happening::TookActionOn(card));
                }
                self.pay_all(costs, context, events);
            }
            Choice::Prevent(id) => self.prevent(id, events),
            Choice::Discard(id) => match self.frames.last_mut() {
                Some(Frame::DiscardDownTo { chosen, .. } | Frame::TrashFromHand { chosen, .. }) => {
                    chosen.push(id);
                }
                other => unreachable!("cards leave a hand for a reason, not {other:?}"),
            },
            Choice::Trash(id) => self.state.trash_own(id, events),
            Choice::Forfeit(id) => {
                self.frames.pop();
                self.forfeit(side, id, events);
            }
            Choice::Done => match self.frames.pop() {
                Some(Frame::SaveCards {
                    context,
                    effect,
                    saved,
                }) => self.trash_unsaved(context, effect, &saved, events),
                Some(Frame::Install) => self.pay_to_install(),
                Some(Frame::Pick {
                    context,
                    pick,
                    chosen,
                    ..
                }) => self.finish_pick(pick, &chosen, context, events),
                Some(Frame::Sabotage { cards, chosen, .. }) => {
                    self.sabotage(&chosen, cards - chosen.len(), events);
                }
                _ => {}
            },
            Choice::Rez(id) => self.begin_rez(id, None, events),
            Choice::RezWith { card, cost } => self.begin_rez(card, Some(cost), events),
            Choice::Score(id) => {
                if matches!(self.frames.last(), Some(Frame::MayScore)) {
                    self.frames.pop();
                }
                self.acted();
                self.frames.push(Frame::Score(id));
                let card = self.installed_mut(id).card;
                let costs = scoring_costs(card);
                self.pay_all(&costs, Context::new(side, card), events);
            }
            Choice::Trigger(id) => self.resolve_pending(id, events),
            Choice::Target(id) => match self.frames.last_mut() {
                Some(Frame::Pick { chosen, .. } | Frame::Sabotage { chosen, .. }) => {
                    chosen.push(id);
                }
                Some(Frame::SaveCards { effect, saved, .. }) => {
                    saved.push(id);
                    if let Effect::TrashUnlessPaid(_, credits) = effect {
                        self.owe(side, *credits, Spending::Other);
                    }
                }
                Some(Frame::TrashOwn { .. }) => {
                    self.frames.pop();
                    self.state.cost_of_trashed = self.installed_mut(id).card.def.cost;
                    self.state.trash_own(id, events);
                }
                Some(Frame::TakeBackGear(_)) => {
                    self.frames.pop();
                    self.state.cost_of_trashed = self.installed_mut(id).card.def.cost;
                    self.state.give_back(id, Pile::Hand, events);
                }
                Some(Frame::SpendVirus { left, .. }) => {
                    *left -= 1;
                    self.spend_counters(id, Counter::Virus, 1, events);
                }
                Some(&mut Frame::HostFacedown { on, .. }) => {
                    self.frames.pop();
                    self.state.put_onto(id, on, false, events);
                }
                Some(Frame::DerezOther { .. }) => {
                    self.frames.pop();
                    self.state.derez(id, events);
                }
                Some(Frame::TrashWhereAttacked(_)) => {
                    self.frames.pop();
                    self.state.trash_own(id, events);
                }
                Some(&mut Frame::Search { to_top }) => {
                    self.frames.pop();
                    self.found(side, Some(id), to_top, events);
                }
                Some(Frame::TakeFromTop) => {
                    self.frames.pop();
                    self.state.looking = None;
                    self.state.take_from_top(id, events);
                }
                Some(Frame::ReturnHosted { left, .. }) => {
                    *left -= 1;
                    self.state.give_back(id, Pile::Hand, events);
                }
                other => unreachable!("cards are picked for an effect, not {other:?}"),
            },
            Choice::Option(index) => match self.frames.pop() {
                Some(Frame::OneOf {
                    context,
                    effect,
                    taken,
                }) => self.take_option(context, effect, taken, index),
                other => unreachable!("options are picked for an effect, not {other:?}"),
            },
            Choice::Run(server) => match self.frames.pop() {
                Some(Frame::ChooseServer { context, plan }) => {
                    self.announce_run(server, Some((context.source, context.it, plan)), events);
                }
                Some(Frame::Detour(card, detour)) => {
                    self.state.redirect(server, events);
                    if let Some(cost) = detour.cost {
                        self.pay(cost, Context::new(side, card), events);
                    }
                }
                turn => {
                    self.frames.extend(turn);
                    self.state.spend_click(side, events);
                    self.announce_run(server, None, events);
                }
            },
            Choice::UsePaid { card, ability } => {
                self.acted();
                self.use_paid(side, card, ability, events);
            }
            Choice::Break(index) => match self.frames.last_mut() {
                Some(Frame::Break {
                    with,
                    left,
                    each,
                    broken_any,
                }) => {
                    *left -= 1;
                    *broken_any = true;
                    let (with, each) = (*with, *each);
                    self.break_subroutine(index, with, each, events);
                }
                other => unreachable!("an icebreaker breaks subroutines, not {other:?}"),
            },
            Choice::Bid(credits) => match self.frames.pop() {
                Some(Frame::Psi {
                    context,
                    effect,
                    corp,
                }) => self.bid(context, effect, corp, credits, events),
                Some(Frame::Trace {
                    context,
                    effect,
                    base,
                    strength,
                }) => self.spend_on_trace(context, effect, base, strength, credits, events),
                Some(Frame::PayAsMany { context, effect }) => {
                    self.state.just_paid = credits;
                    if let Effect::PayAsMany(_, then) = effect
                        && credits > 0
                    {
                        self.resolve(context, then);
                        self.owe(side, credits, Spending::Other);
                    }
                }
                other => unreachable!("nothing else asks how much to spend, not {other:?}"),
            },
            Choice::HostInstead { card, on } => self.state.host_instead(card, on, events),
            Choice::Resolve { card, subroutine } => {
                let trash_first = matches!(
                    self.frames.pop(),
                    Some(Frame::ChooseSubroutine { trash_first: true })
                );
                self.resolve_subroutine(card, subroutine, trash_first, events);
            }
            Choice::RemoveTags(tags) => {
                self.frames.pop();
                self.remove_tags_for(tags, events);
            }
            Choice::JackOut => self.jack_out(events),
            Choice::Continue => {}
            Choice::Pay(Cost::TrashAtRandom(cards)) => {
                self.frames.pop();
                let trashed = self.state.at_random(side, cards);
                let trashed: Vec<ObjectId> = trashed.iter().map(|card| card.id).collect();
                self.state
                    .trash_from_hand(side, side, &trashed, true, events);
                self.end_the_run();
                self.announce(Happening::TrashedFromHand(side));
            }
            Choice::Pay(cost) => {
                let Some(Frame::Unless { context, .. }) = self.frames.pop() else {
                    unreachable!("only a threat asks for one of several costs");
                };
                let side = Side::Runner;
                self.pay(cost, Context { side, ..context }, events);
            }
            Choice::PayFromCard { card, credits } => match self.frames.pop() {
                Some(Frame::Pay(owed)) => self.pay_from(owed, card, credits, events),
                other => unreachable!("only costs are split, not {other:?}"),
            },
            Choice::Name(name) => {
                self.frames.pop();
                self.state.named = Some(name.id());
                events.push(Event::Named { side, name });
            }
            Choice::Access(candidate) => self.access(candidate, events),
            Choice::TrashAccessed => self.pay_to_trash(events),
            Choice::TrashAccessedWith(id) => self.trash_accessed_with(id, events),
            Choice::Steal => self.pay_to_steal(events),
            Choice::Server(server) => match self.frames.pop() {
                Some(Frame::MoveToRoot(id)) => self.move_to_root(id, server, events),
                Some(Frame::NameServer(card)) => {
                    self.state.chosen_servers.push((card.id, server));
                    events.push(Event::ServerChosen { card, server });
                }
                other => unreachable!("servers are chosen for a card, not {other:?}"),
            },
            Choice::Pass => match self.frames.last_mut() {
                Some(Frame::Reaction(_)) => self.decline(side),
                Some(&mut Frame::Search { to_top }) => {
                    self.frames.pop();
                    self.found(side, None, to_top, events);
                }
                Some(Frame::TakeFromTop) => {
                    self.frames.pop();
                    self.state.looking = None;
                }
                Some(Frame::Sabotage { cards, .. }) => {
                    let cards = *cards;
                    self.frames.pop();
                    self.sabotage(&[], cards, events);
                }
                Some(&mut Frame::InstallFrom { install, .. }) => {
                    self.frames.pop();
                    self.stop_searching(install, side, events);
                }
                Some(&mut Frame::Pick { context, pick, .. }) => {
                    self.frames.pop();
                    self.finish_pick(pick, &[], context, events);
                }
                Some(
                    Frame::MayPlay
                    | Frame::MayRez(_)
                    | Frame::MayScore
                    | Frame::ChooseServer { .. }
                    | Frame::ChooseSubroutine { .. }
                    | Frame::NameServer(_)
                    | Frame::Detour(..)
                    | Frame::HoldOut,
                ) => {
                    self.frames.pop();
                }
                // The Runner leaves whatever came in during the breach alone.
                Some(Frame::Accesses) => {
                    self.frames.pop();
                    self.state.end_breach();
                }
                Some(Frame::Unless { context, effects }) => {
                    let (context, effects) = (*context, *effects);
                    self.frames.pop();
                    self.resolve(context, effects);
                }
                Some(Frame::Access(_)) => {}
                Some(Frame::Threatened { side, chances, .. }) => {
                    *side = side.opponent();
                    *chances -= 1;
                }
                _ => self.pass_priority(),
            },
        }
    }

    /// Plays a card from hand or the discard pile.
    fn play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.state.put_into_play(side, id, events);
        let context = Context::new(side, card);
        let price = self.state.play_cost(card);
        let spared = u32::from(self.state.double_is_cheaper(card));
        self.frames.push(Frame::TrashPlayed { side, card });
        for ability in &card.def.abilities {
            if let Ability::Play(effects) = ability {
                self.resolve(context, effects);
            }
        }
        self.announce(Happening::Played(card));
        for constant in card.def.constants() {
            match constant {
                Constant::PlayAlsoCosts(Cost::Clicks(clicks)) => {
                    self.pay(Cost::Clicks(clicks - spared), context, events);
                }
                Constant::PlayAlsoCosts(cost) => self.pay(*cost, context, events),
                _ => {}
            }
        }
        if self.state.purses(side, Spending::Playing(card)).is_empty() {
            // Paid at once, in case the card locks the player's pool.
            self.state
                .spend_credits(side, price, SpentOn::Playing, events);
        } else {
            self.owe(side, price, Spending::Playing(card));
        }
    }

    /// Whether the Corp could score this agenda now, if it had the chance.
    pub(super) fn can_score(&self, agenda: &Installed) -> bool {
        self.check_score(agenda).is_ok()
    }

    fn check_score(&self, agenda: &Installed) -> Result<(), Refusal> {
        let card = agenda.card;
        let needs = self.state.requirement(card).ok_or(Refusal::NotNow)?;
        let has = agenda.counters[Counter::Advancement];
        ensure(needs <= has, Refusal::Advancements { needs, has })?;
        let barred =
            self.state.is_forbidden(Forbidden::Scoring) || self.state.unscorable.contains(&card.id);
        ensure(!barred, Refusal::Barred)?;
        for constant in card.def.constants() {
            if let Constant::ScoreOnlyIf(condition) = constant {
                let holds = self.state.holds(condition, card.id);
                ensure(holds, Refusal::Only(condition))?;
            }
        }
        self.check_costs(&scoring_costs(card), Context::new(Side::Corp, card))
    }

    /// Scores an agenda. If it was installed this turn, some of the Runner's
    /// cards go to the Corp's score area first.
    fn score(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        // What scoring it cost may have led to another card taking its place.
        let Some(from) = self.state.whereabouts(id) else {
            return;
        };
        let fresh = self.installed_mut(id).installed_on == self.state.turn;
        if fresh {
            let burden = |card: &Card| {
                let mut constants = card.def.constants();
                constants.any(|constant| *constant == Constant::BurdensHaste)
            };
            let burdens = self.state.active_cards(Side::Runner).filter(burden);
            let burdens: Vec<ObjectId> = burdens.map(|card| card.id).collect();
            for burden in burdens {
                self.state.make_agenda(burden, Side::Corp, -1, events);
            }
        }
        let advanced =
            self.state.history.iter().any(
                |happening| matches!(happening, Happening::Advanced { card, .. } if *card == id),
            );
        let (card, excess) = self.state.score(id, events);
        self.announce(Happening::Scored {
            card,
            from,
            fresh,
            advanced,
            excess,
        });
    }

    pub(super) fn move_to_root(&mut self, id: ObjectId, server: ServerId, events: &mut Vec<Event>) {
        if let Some(installed) = self.state.find_installed(id) {
            let card = installed.card;
            self.state.move_to_root(id, server, events);
            self.announce(Happening::Moved(card));
        }
    }

    /// Asks where a card goes that is moving to another root.
    fn move_to_root_step(&mut self, id: ObjectId) {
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

    /// Begins to install a card, as an action or because a card says so.
    fn install(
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

    /// Notes that the player with priority did something, so their opponent
    /// gets another chance to respond.
    fn acted(&mut self) {
        if let Some(Frame::Window { passes, .. }) = self.frames.last_mut() {
            *passes = 0;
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

/// Whatever scoring this agenda takes besides its counters.
fn scoring_costs(agenda: Card) -> Vec<Cost> {
    let constants = agenda.def.constants();
    let costs = constants.filter_map(|constant| match constant {
        Constant::ScoringAlsoCosts(cost) => Some(*cost),
        _ => None,
    });
    costs.collect()
}

/// Whether two choices are the same action. Which card it is about matters only
/// if the action is on that card.
pub(crate) fn is_same_action(a: Choice, b: Choice) -> bool {
    match (a, b) {
        (Choice::Use { .. }, Choice::Use { .. }) => a == b,
        (
            Choice::Install { .. } | Choice::InstallFaceup { .. },
            Choice::Install { .. } | Choice::InstallFaceup { .. },
        ) => true,
        _ => discriminant(&a) == discriminant(&b),
    }
}

const fn is_program(card: Card) -> bool {
    matches!(card.def.card_type, CardType::Program { .. })
}
