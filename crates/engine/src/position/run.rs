//! How a run goes, step by step [6.9], and what cards do during one.

use super::effects::Context;
use super::{Frame, Owed, Pending, Position, WindowKind};
use crate::ability::Timing;
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::run::{AccessedFrom, RunPlan};
use crate::{
    Ability, Candidate, Card, CardType, Choice, Cost, DecisionKind, Effect, Event, IceKind,
    ObjectId, ServerId, Side,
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
                (RunStep::Approached, Some(window(WindowKind::RezIce)))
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
                let mut pending = self.hear(Happening::RunSucceeded(server));
                if let Some((source, effects)) = if_successful
                    && !effects.is_empty()
                {
                    pending.push(promised(source, effects));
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
                    if let [only] = candidates[..] {
                        self.access(only, events);
                    } else {
                        let options = candidates.into_iter().map(Choice::Access).collect();
                        self.ask(Side::Runner, DecisionKind::Access, options);
                    }
                    return;
                }
            }
            RunStep::End => {
                let run = self.state.end_run(events);
                let after = run.after.into_iter();
                let mut pending: Vec<_> = after
                    .map(|(source, effects)| promised(source, effects))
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
        if accessed.from == AccessedFrom::Root {
            self.announce(Happening::AccessedInstalled(accessed.card.id));
        }
    }

    /// Has the Runner access a random card in HQ, whatever else is going on.
    pub(super) fn access_hq(&mut self, events: &mut Vec<Event>) {
        self.state.access_hq(events);
        self.frames.push(Frame::Access(AccessStep::OfferTrash));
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
                let id = accessed.card.id;
                let affordable = self
                    .state
                    .trash_cost(accessed.card)
                    .is_some_and(|cost| self.state.can_pay(Side::Runner, Cost::Credits(cost), id));
                let mut options = self.cards_that_trash_accessed();
                if affordable {
                    options.insert(0, Choice::TrashAccessed);
                }
                if !options.is_empty() {
                    options.push(Choice::Pass);
                    self.ask(Side::Runner, DecisionKind::TrashAccessed, options);
                }
            }
            AccessStep::Trash => {
                self.state.trash_accessed(events);
                self.announce(Happening::TrashedWhileAccessing);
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
    fn cards_that_trash_accessed(&self) -> Vec<Choice> {
        let grip = self.state.players[Side::Runner].hand.len();
        let cards = self.state.rig.iter().map(|installed| installed.card);
        cards
            .filter(|card| {
                from_grip(*card).is_some_and(|(index, cards)| {
                    cards <= grip && !self.state.used.contains(&(card.id, index))
                })
            })
            .map(|card| Choice::TrashAccessedWith(card.id))
            .collect()
    }

    pub(super) fn trash_accessed_with(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.installed_mut(id).card;
        let (index, cards) = from_grip(card).expect("only cards with the ability are offered");
        self.state.used.push((id, index));
        events.push(Event::AbilityUsed {
            side: Side::Runner,
            card,
        });
        self.frames.push(Frame::Access(AccessStep::Trash));
        self.frames.push(Frame::TrashFromHand {
            side: Side::Runner,
            cards,
            revealed: false,
            chosen: Vec::new(),
        });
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
            self.state.trash_from_hand(side, &chosen, revealed, events);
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
        self.owe(Side::Runner, cost, Spending::Other);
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

    /// Whether an effect that breaks subroutines has any it could break.
    pub(super) fn has_target(&self, effect: &Effect, card: Card) -> bool {
        let state = &self.state;
        let on = match effect {
            Effect::Break { kind, .. } => *kind,
            Effect::BreakOnHost => None,
            _ => return true,
        };
        let Some(ice) = state.encountered() else {
            return false;
        };
        let CardType::Ice { kind, .. } = ice.def.card_type else {
            unreachable!("only ice is encountered");
        };
        let host = || state.find_installed(card.id).and_then(|card| card.host);
        !state.unbroken().is_empty()
            && on.is_none_or(|only: IceKind| only == kind)
            && (*effect != Effect::BreakOnHost || host() == Some(ice.id))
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

/// What the card behind a run said would happen.
const fn promised(source: Card, effects: &'static [Effect]) -> Pending {
    Pending {
        context: Context::new(Side::Runner, source),
        once: None,
        optional: false,
        effects,
    }
}

/// Which ability of this card trashes a card being accessed, if any does, and
/// how many cards from the grip it takes.
fn from_grip(card: Card) -> Option<(usize, usize)> {
    let mut abilities = card.def.abilities.iter().enumerate();
    abilities.find_map(|(index, ability)| match ability {
        Ability::TrashAccessed { from_grip } => Some((index, *from_grip)),
        _ => None,
    })
}
