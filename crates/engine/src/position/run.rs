//! How a run goes, step by step [6.9], and what cards do during one.

use super::effects::Context;
use super::{Frame, Owed, Pending, Position, WindowKind};
use crate::ability::{Constant, Do, Timing};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::run::{Accessed, AccessedFrom, RunPlan};
use crate::{
    Ability, Candidate, Card, CardType, Choice, Cost, DecisionKind, Effect, Event, ObjectId,
    ServerId, Side,
};

/// The steps of a run. Paid ability windows where the Corp cannot rez and
/// nobody has an ability to use are left out.
#[derive(Clone, Copy, Debug)]
pub(super) enum RunStep {
    Begin,
    Enter,
    Approach,
    /// After the Corp's chance to rez the ice.
    Approached,
    Subroutines,
    Pass,
    JackOut,
    Move,
    /// After the window that follows moving. Holds whether there is ice here.
    Moved(bool),
    Succeed,
    Breach,
    Accesses,
    End,
}

/// The steps of accessing a card [7.2].
#[derive(Clone, Copy, Debug)]
pub(super) enum AccessStep {
    OfferTrash,
    Trash,
    Steal,
}

impl Position {
    pub(super) fn begin_run(
        &mut self,
        server: ServerId,
        plan: Option<(Card, &'static RunPlan)>,
        events: &mut Vec<Event>,
    ) {
        self.state.begin_run(server, plan, events);
        self.frames.push(Frame::Run(RunStep::Begin));
        self.announce(Happening::RunBegan(server));
    }

    /// Passes the ice being encountered. Nothing else about the encounter
    /// happens any more [6.5.8].
    pub(super) fn bypass(&mut self, events: &mut Vec<Event>) {
        let Some(ice) = self.state.encountered() else {
            return;
        };
        while let Some(frame) = self.frames.pop() {
            if matches!(frame, Frame::Run(_)) {
                break;
            }
        }
        events.push(Event::IceBypassed { card: ice.id });
        self.frames.push(Frame::Run(RunStep::Pass));
    }

    /// Moves the Runner to the outermost position of another server, whatever
    /// they were doing.
    pub(super) fn move_runner(&mut self, server: ServerId, events: &mut Vec<Event>) {
        while let Some(frame) = self.frames.pop() {
            if matches!(frame, Frame::Run(_)) {
                break;
            }
        }
        let step = if self.state.move_runner(server, events) {
            RunStep::Approach
        } else {
            RunStep::JackOut
        };
        self.frames.push(Frame::Run(step));
    }

    pub(super) fn run_step(&mut self, step: RunStep, events: &mut Vec<Event>) {
        let window = |kind| Frame::Window {
            priority: Side::Runner,
            kind,
            passes: 0,
        };
        // A run ends when its server is gone [4.6.8e]. Windows still open then
        // are above this frame, so they have closed by now.
        let step = if self.state.is_run_nowhere() {
            RunStep::End
        } else {
            step
        };
        let (next, first) = match step {
            RunStep::Begin => (RunStep::Enter, Some(window(WindowKind::Rez))),
            RunStep::Enter if self.state.move_inward() => (RunStep::Approach, None),
            RunStep::Enter => (RunStep::JackOut, None),
            RunStep::Approach => {
                let card = self.state.run_mut().ice.expect("there is ice here");
                events.push(Event::IceApproached { card });
                let server = self.state.run_mut().server;
                self.frames.push(Frame::Run(RunStep::Approached));
                self.frames.push(window(WindowKind::RezIce));
                self.announce(Happening::IceApproached(server));
                return;
            }
            RunStep::Approached => {
                let ice = self.state.run_mut().ice;
                let ice = ice.and_then(|id| self.state.find_installed(id));
                match ice.filter(|ice| ice.is_faceup()).map(|ice| ice.card) {
                    Some(ice) => {
                        self.state.begin_encounter(ice, events);
                        self.frames.push(Frame::Run(RunStep::Subroutines));
                        self.frames.push(window(WindowKind::Encounter));
                        self.announce(Happening::Encountered(ice));
                        return;
                    }
                    None => (RunStep::Pass, None),
                }
            }
            RunStep::Subroutines => match self.state.next_subroutine(events) {
                Some((ice, effects)) => {
                    let resolve = Frame::Resolve {
                        context: Context::new(Side::Corp, ice),
                        effects,
                    };
                    (RunStep::Subroutines, Some(resolve))
                }
                None => (RunStep::Pass, None),
            },
            RunStep::Pass => {
                let rezzed = self.state.run_mut().encounter.is_some();
                self.state.end_encounter();
                events.push(Event::IcePassed { rezzed });
                (RunStep::JackOut, None)
            }
            RunStep::JackOut => {
                self.ask_to_jack_out();
                (RunStep::Move, None)
            }
            RunStep::Move => {
                let moved = self.state.move_inward();
                (RunStep::Moved(moved), Some(window(WindowKind::Rez)))
            }
            RunStep::Moved(true) => (RunStep::Approach, None),
            RunStep::Moved(false) => {
                let run = self.state.run_mut();
                if let Some(server) = run.instead.take() {
                    run.server = server;
                    events.push(Event::RunMoved { server });
                }
                let server = run.server;
                events.push(Event::ServerApproached { server });
                let pending = self.hear(Happening::ServerApproached(server));
                (RunStep::Succeed, Some(Frame::Reaction(pending)))
            }
            RunStep::Succeed => {
                self.state.succeed(events);
                let run = self.state.run_mut();
                let (server, if_successful) = (run.server, run.if_successful);
                let after_subroutine = run.subroutine_resolved;
                let mut pending = self.hear(Happening::RunSucceeded {
                    server,
                    after_subroutine,
                });
                if let Some((source, effects)) = if_successful
                    && !effects.is_empty()
                {
                    pending.push(Pending::promised(source, effects));
                }
                (RunStep::Breach, Some(Frame::Reaction(pending)))
            }
            RunStep::Breach => {
                self.state.begin_breach(events);
                let server = self.state.run_mut().server;
                let pending = self.hear(Happening::Breached(server));
                (RunStep::Accesses, Some(Frame::Reaction(pending)))
            }
            RunStep::Accesses => {
                let candidates = self.state.candidates();
                if candidates.is_empty() {
                    (RunStep::End, None)
                } else {
                    self.frames.push(Frame::Run(RunStep::Accesses));
                    let optional = candidates.iter().all(|c| self.state.is_newcomer(*c));
                    if let [only] = candidates[..]
                        && !optional
                    {
                        self.access(only, events);
                    } else {
                        let options = candidates.into_iter().map(Choice::Access);
                        let options = options.chain(optional.then_some(Choice::Pass)).collect();
                        self.ask(Side::Runner, DecisionKind::Access, options);
                    }
                    return;
                }
            }
            RunStep::End => {
                let run = self.state.end_run(events);
                let after = run.after.into_iter();
                let mut pending: Vec<_> = after
                    .map(|(source, effects)| Pending::promised(source, effects))
                    .collect();
                pending.extend(self.hear(Happening::RunEnded {
                    server: run.server,
                    successful: run.successful,
                }));
                self.state.outlasting.clear();
                self.frames.push(Frame::Reaction(pending));
                return;
            }
        };
        self.frames.push(Frame::Run(next));
        self.frames.extend(first);
    }

    pub(super) fn ask_to_jack_out(&mut self) {
        self.ask(
            Side::Runner,
            DecisionKind::JackOut,
            vec![Choice::Continue, Choice::JackOut],
        );
    }

    pub(super) fn jack_out(&mut self, events: &mut Vec<Event>) {
        events.push(Event::JackedOut);
        self.end_the_run();
    }

    /// The Corp ends the run, unless a card keeps it going this once.
    pub(super) fn corp_ends_the_run(&mut self, events: &mut Vec<Event>) {
        let held = self.state.run.as_mut();
        let Some(card) = held.and_then(|run| run.holds_out.take()) else {
            self.end_the_run();
            return;
        };
        let server = self.state.run_mut().server;
        let mut servers = self.state.servers.iter();
        let attacked = servers.find(|other| other.id == server);
        let cards = attacked.map_or(0, |server| server.root.len());
        if cards == 0 {
            self.end_the_run();
            return;
        }
        events.push(Event::AbilityUsed {
            side: Side::Runner,
            card,
        });
        let cost = Cost::TrashAtRandom(cards);
        if self.state.can_pay(Side::Corp, cost, card.id) {
            self.frames.push(Frame::HoldOut);
            let options = vec![Choice::Pay(cost), Choice::Pass];
            self.ask(Side::Corp, DecisionKind::Pay, options);
        }
    }

    /// Drops everything the run was in the middle of, including any breach or
    /// access, and goes to its last phase [6.1.4]. The rules let some reaction
    /// windows finish first [6.8.2c]; no card yet leaves anything in one.
    pub(super) fn end_the_run(&mut self) {
        if self.state.run.is_none() {
            return;
        }
        while let Some(frame) = self.frames.pop() {
            if matches!(frame, Frame::Run(_)) {
                break;
            }
        }
        self.frames.push(Frame::Run(RunStep::End));
    }

    pub(super) fn access(&mut self, candidate: Candidate, events: &mut Vec<Event>) {
        let accessed = self.state.access(candidate, events);
        self.frames.push(Frame::Access(AccessStep::OfferTrash));
        self.announce_access(accessed);
    }

    /// Has the Runner access a random card in HQ, whatever else is going on.
    pub(super) fn access_hq(&mut self, events: &mut Vec<Event>) {
        self.state.access_hq(events);
        self.frames.push(Frame::Access(AccessStep::OfferTrash));
        if let Some(accessed) = self.state.accessing {
            self.announce_access(accessed);
        }
    }

    fn announce_access(&mut self, accessed: Accessed) {
        if accessed.from != AccessedFrom::Discard {
            self.announce(Happening::Accessed {
                card: accessed.card.id,
                installed: accessed.from == AccessedFrom::Root,
            });
        }
    }

    pub(super) fn access_step(&mut self, step: AccessStep, events: &mut Vec<Event>) {
        let Some(accessed) = self.state.accessing else {
            return;
        };
        let def = accessed.card.def;
        match step {
            AccessStep::OfferTrash => {
                self.frames.push(Frame::Access(AccessStep::Steal));
                // Cards in Archives cannot be trashed again [7.1.5b].
                if accessed.from == AccessedFrom::Discard || !self.state.may_take_corp_cards() {
                    return;
                }
                let funds = self.state.funds(Side::Runner, Spending::Trashing);
                let cost = self.state.trash_cost(accessed.card);
                let affordable = cost.is_some_and(|cost| cost <= funds);
                let mut options = self.cards_that_trash(accessed.card);
                if affordable {
                    options.insert(0, Choice::TrashAccessed);
                }
                if !options.is_empty() {
                    options.push(Choice::Pass);
                    self.ask(Side::Runner, DecisionKind::TrashAccessed, options);
                }
            }
            AccessStep::Trash => {
                let card = self.state.find_installed(accessed.card.id);
                let rezzed = card.filter(|card| card.is_faceup()).map(|card| card.card);
                self.state.trash_accessed(events);
                self.announce(Happening::RunnerTrashed {
                    accessing: true,
                    installed: accessed.from == AccessedFrom::Root,
                    rezzed,
                });
            }
            AccessStep::Steal => {
                if matches!(def.card_type, CardType::Agenda { .. })
                    && self.state.may_take_corp_cards()
                {
                    let from = accessed.server;
                    let card = self.state.steal(events);
                    self.announce(Happening::Stolen { card, from });
                } else {
                    self.state.accessing = None;
                }
            }
        }
    }

    /// Cards the Runner can use now to trash the one they are accessing.
    fn cards_that_trash(&self, accessed: Card) -> Vec<Choice> {
        let state = &self.state;
        let usable = |card: &Card| {
            let Some((index, ability)) = trashes_accessed(*card) else {
                return false;
            };
            let Ability::TrashAccessed {
                cost,
                like,
                once_per_turn,
                ..
            } = ability
            else {
                return false;
            };
            like.fits(accessed, None, state.turn)
                && state.can_pay(Side::Runner, *cost, card.id)
                && !(*once_per_turn && state.used.contains(&(card.id, index)))
        };
        let cards = state.rig.iter().map(|installed| installed.card);
        cards
            .filter(usable)
            .map(|card| Choice::TrashAccessedWith(card.id))
            .collect()
    }

    pub(super) fn trash_accessed_with(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.installed_mut(id).card;
        let Some((index, Ability::TrashAccessed { cost, then, .. })) = trashes_accessed(card)
        else {
            unreachable!("only cards with the ability are offered");
        };
        self.state.used.push((id, index));
        let context = Context::new(Side::Runner, card);
        self.use_ability(context, then, events);
        self.frames.push(Frame::Access(AccessStep::Trash));
        self.pay(*cost, context, events);
    }

    pub(super) fn trash_from_hand(
        &mut self,
        side: Side,
        cards: &[ObjectId],
        revealed: bool,
        events: &mut Vec<Event>,
    ) {
        self.state.trash_from_hand(side, cards, revealed, events);
        self.announce(Happening::TrashedFromHand(side));
    }

    /// Asks for one card at a time, then trashes them all.
    pub(super) fn trash_from_hand_step(
        &mut self,
        side: Side,
        cards: usize,
        revealed: bool,
        chosen: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        if chosen.len() == cards {
            self.trash_from_hand(side, &chosen, revealed, events);
            return;
        }
        let hand = self.state.players[side].hand.iter();
        let options = hand
            .filter(|card| !chosen.contains(&card.id))
            .map(|card| Choice::Discard(card.id))
            .collect();
        self.frames.push(Frame::TrashFromHand {
            side,
            cards,
            revealed,
            chosen,
        });
        self.ask(side, DecisionKind::TrashFromHand, options);
    }

    pub(super) fn pay_to_trash(&mut self) {
        let accessed = self.state.accessing.expect("a card is being accessed");
        let cost = self.state.trash_cost(accessed.card);
        let cost = cost.expect("only cards with a trash cost are offered");
        self.frames.push(Frame::Access(AccessStep::Trash));
        self.owe(Side::Runner, cost, Spending::Trashing);
    }

    /// Whether a paid ability of `card` can be used now, as far as when goes.
    pub(super) fn is_time_for(&self, timing: Timing, card: Card, side: Side) -> bool {
        let ice = || self.state.encountered().filter(|_| side == Side::Runner);
        match timing {
            Timing::Anytime => card.def.side == side,
            Timing::Encounter => ice().is_some(),
            Timing::Interface => {
                ice().is_some_and(|ice| self.state.strength(card.id) >= self.state.strength(ice.id))
            }
        }
    }

    /// Whether there is anything an effect could be about: subroutines to
    /// break, cards to install or put on this one, or a server to run.
    pub(super) fn has_target(&self, effect: &Effect, context: Context) -> bool {
        let state = &self.state;
        let card = context.source;
        let on = match effect {
            Effect::Break { kind, .. } => *kind,
            Effect::BreakOnHost => None,
            Effect::MoveRunner(server) => return state.can_move_runner(*server),
            Effect::Run(plan) => return !state.servers_to_run(plan.servers).is_empty(),
            Effect::Install(install) => return !self.installs(install, context).is_empty(),
            Effect::Pick(pick) if pick.then == Do::Host => {
                return !self.candidates(&pick.from, &pick.like, context).is_empty();
            }
            _ => return true,
        };
        let Some(ice) = state.encountered() else {
            return false;
        };
        let only_by = ice.def.constants().find_map(|constant| match constant {
            Constant::OnlyBrokenBy(subtype) => Some(*subtype),
            _ => None,
        });
        !state.unbroken().is_empty()
            && only_by.is_none_or(|subtype| card.def.is(subtype))
            && on.is_none_or(|only| state.is_kind(ice, only))
            && (*effect != Effect::BreakOnHost || state.host_of(card.id) == Some(ice.id))
    }

    /// Lets a player split a cost between their pool and cards with credits for
    /// it, such as Overclock, one card at a time. They are asked only if there
    /// is more than one way to.
    pub(super) fn pay_step(&mut self, owed: Owed, events: &mut Vec<Event>) {
        let Owed {
            side,
            amount,
            spending,
            ref settled,
        } = owed;
        let mut purses = self.state.purses(side, spending);
        purses.retain(|(card, _)| !settled.contains(card));
        let Some(&(card, credits)) = purses.first() else {
            self.state.spend_credits(side, amount, events);
            return;
        };
        let elsewhere: u32 = purses.iter().skip(1).map(|(_, credits)| credits).sum();
        let elsewhere = elsewhere + self.state.players[side].credits;
        let least = amount.saturating_sub(elsewhere);
        let most = amount.min(credits);
        if least == most {
            self.pay_from(owed, card, most, events);
        } else {
            self.frames.push(Frame::Pay(owed));
            let options = (least..=most).rev();
            let options = options.map(|credits| Choice::PayFromCard { card, credits });
            self.ask(side, DecisionKind::SplitPayment, options.collect());
        }
    }

    /// Pays this much of what is owed from one card, and goes on to the rest.
    pub(super) fn pay_from(
        &mut self,
        mut owed: Owed,
        card: ObjectId,
        credits: u32,
        events: &mut Vec<Event>,
    ) {
        owed.amount -= credits;
        owed.settled.push(card);
        self.frames.push(Frame::Pay(owed));
        if credits > 0
            && let Some(emptied) = self.state.spend_hosted(card, credits, events)
        {
            self.announce(Happening::Emptied(emptied));
        }
    }

    /// Breaks subroutines one at a time. The Runner may stop after the first.
    pub(super) fn break_step(&mut self, left: usize, broken_any: bool, events: &mut Vec<Event>) {
        let unbroken = self.state.unbroken();
        if left == 0 || unbroken.is_empty() {
            return;
        }
        if let [only] = unbroken[..]
            && !broken_any
        {
            self.state.break_subroutine(only, events);
            return;
        }
        self.frames.push(Frame::Break { left, broken_any });
        let stop = broken_any.then_some(Choice::Done);
        let options = unbroken.into_iter().map(Choice::Break).chain(stop);
        let options = options.collect();
        self.ask(Side::Runner, DecisionKind::Break, options);
    }
}

/// Which ability of this card trashes a card being accessed, if any does.
fn trashes_accessed(card: Card) -> Option<(usize, &'static Ability)> {
    let mut abilities = card.def.abilities.iter().enumerate();
    abilities.find(|(_, ability)| matches!(ability, Ability::TrashAccessed { .. }))
}
