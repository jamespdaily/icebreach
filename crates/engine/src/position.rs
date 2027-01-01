mod actions;
mod answer;
mod contests;
mod effects;
mod installing;
mod paid;
mod paying;
mod picking;
mod refusing;
mod run;
mod threats;
mod turn;
mod windows;

use std::mem::discriminant;

use self::effects::Context;
use self::paying::Owed;
use self::run::{AccessStep, RunStep};
use self::turn::TurnStep;
use crate::ability::{Filter, Install, Pick};
use crate::happening::Happening;
use crate::run::{Detour, Encounter, Promise, RunPlan};
use crate::server::Installed;
use crate::setup::ResolvedDeck;
use crate::state::{STARTING_HAND, State, Tossed, Whence};
use crate::{
    Card, Choice, DamageKind, Decision, DecisionKind, Effect, Event, Instruction, ObjectId,
    Payment, ServerId, Side, Subtype,
};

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
    /// A player has to pick this many more cards, or counters on them, to pay
    /// with.
    PickToPay {
        side: Side,
        payment: Payment,
        left: usize,
    },
    /// This card moves to the root of another server.
    MoveToRoot(ObjectId),
    /// A player has to forfeit an agenda.
    Forfeit(Side),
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
    /// The Corp picks how many tags to remove.
    RemoveTags {
        tags: Vec<u32>,
        asked_by: Option<Instruction>,
    },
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
    /// The Runner draws this many cards.
    Draw(usize),
    /// A player names a card.
    Name,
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
            Frame::PickToPay {
                side,
                payment,
                left,
            } => self.pick_to_pay_step(side, payment, left, events),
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
            Frame::Draw(cards) => self.state.draw(Side::Runner, cards, events),
            Frame::Install => self.install_step(),
            Frame::Installed => self.finish_install(events),
            Frame::Rez(id) => self.rez(id, events),
            Frame::TrashPlayed { side, card } => {
                if !card.def.lingers() {
                    self.state.trash_from_play(side, card.id, events);
                }
                if card.def.is(Subtype::Terminal) {
                    self.state.this_turn.action_phase_over = true;
                }
                self.announce(Happening::Finished(card));
            }
            Frame::Finished(card) => self.announce(Happening::Finished(card)),
            Frame::TrashResource(id) => {
                self.state.trash_installed(id, events);
            }
        }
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
            paying: None,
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
            paying: None,
            waiting: Vec::new(),
        });
    }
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
