//! How a run goes, step by step [6.9], and what cards do during one.

use super::{Frame, Position, WindowKind, pending};
use crate::card::Ability;
use crate::run::{AccessedFrom, RunPlan};
use crate::{
    Candidate, Card, CardType, Choice, Condition, Cost, DamageKind, DecisionKind, Effect, Event,
    IceKind, ObjectId, ServerId, Side, Trigger,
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
        plan: Option<(Card, RunPlan)>,
        events: &mut Vec<Event>,
    ) {
        self.state.begin_run(server, plan, events);
        self.frames.push(Frame::Run(RunStep::Begin));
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
                        (RunStep::Subroutines, Some(window(WindowKind::Encounter)))
                    }
                    None => (RunStep::Pass, None),
                }
            }
            RunStep::Subroutines => match self.state.next_subroutine(events) {
                Some((ice, effects)) => {
                    let resolve = Frame::Resolve {
                        side: Side::Corp,
                        source: ice.id,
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
                let server = self.state.run_mut().server;
                events.push(Event::ServerApproached { server });
                let root = &self.state.server(server).root;
                let pending = root
                    .iter()
                    .filter(|installed| installed.is_faceup())
                    .flat_map(|installed| pending(installed.card, Trigger::ServerApproached))
                    .collect();
                (RunStep::Succeed, Some(Frame::Reaction(pending)))
            }
            RunStep::Succeed => {
                self.state.succeed(events);
                let central = !self.state.run_mut().server.is_remote();
                let mut pending: Vec<_> = self
                    .state
                    .active_cards(Side::Runner)
                    .flat_map(|card| {
                        let on_central = pending(card, Trigger::SuccessfulRunOnCentral);
                        pending(card, Trigger::SuccessfulRun)
                            .chain(on_central.filter(move |_| central))
                    })
                    .collect();
                if let Some((source, effects)) = self.state.run_mut().if_successful
                    && !effects.is_empty()
                {
                    pending.push(super::Pending {
                        side: Side::Runner,
                        source,
                        optional: false,
                        effects,
                    });
                }
                (RunStep::Breach, Some(Frame::Reaction(pending)))
            }
            RunStep::Breach => {
                self.state.begin_breach(events);
                (RunStep::Accesses, None)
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
                let trash_after = self.state.end_run(events);
                self.frames.push(Frame::Reaction(
                    trash_after
                        .into_iter()
                        .map(|source| super::Pending {
                            side: Side::Runner,
                            source,
                            optional: false,
                            effects: &[Effect::TrashSelf],
                        })
                        .collect(),
                ));
                return;
            }
        };
        self.frames.push(Frame::Run(next));
        self.frames.extend(first);
    }

    fn ask_to_jack_out(&mut self) {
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
            self.trigger(accessed.card, Trigger::AccessedWhileInstalled);
        }
    }

    pub(super) fn access_step(&mut self, step: AccessStep, events: &mut Vec<Event>) {
        let Some(accessed) = self.state.accessing() else {
            return;
        };
        let def = accessed.card.def;
        match step {
            AccessStep::OfferTrash => {
                self.frames.push(Frame::Access(AccessStep::Steal));
                // Cards in Archives cannot be trashed again [7.1.5b].
                if accessed.from == AccessedFrom::Discard {
                    return;
                }
                let id = accessed.card.id;
                let affordable = def
                    .trash_cost()
                    .is_some_and(|cost| self.state.runner_can_pay(Cost::Credits(cost), id));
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
                let turn = self.state.turn;
                if std::mem::replace(&mut self.state.accessed_trashed_on, turn) != turn {
                    let identity = self.state.players[Side::Runner].identity;
                    self.trigger(identity, Trigger::FirstTrashedWhileAccessing);
                }
            }
            AccessStep::Steal => {
                if matches!(def.card_type, CardType::Agenda { .. }) {
                    let card = self.state.steal(events);
                    self.trigger(card, Trigger::Stolen);
                } else {
                    self.state.end_access();
                }
            }
        }
    }

    /// Cards the Runner can use now to trash the one they are accessing.
    fn cards_that_trash_accessed(&self) -> Vec<Choice> {
        let grip = self.state.players[Side::Runner].hand.len();
        let unused = self
            .state
            .rig
            .iter()
            .filter(|installed| installed.used_on != self.state.turn);
        unused
            .map(|installed| installed.card)
            .filter(|card| from_grip(*card).is_some_and(|cards| cards <= grip))
            .map(|card| Choice::TrashAccessedWith(card.id))
            .collect()
    }

    pub(super) fn trash_accessed_with(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let turn = self.state.turn;
        let installed = self.installed_mut(id);
        installed.used_on = turn;
        let card = installed.card;
        events.push(Event::AbilityUsed {
            side: Side::Runner,
            card,
        });
        self.frames.push(Frame::Access(AccessStep::Trash));
        self.frames.push(Frame::TrashFromGrip {
            cards: from_grip(card).expect("only cards with the ability are offered"),
            chosen: Vec::new(),
        });
    }

    /// Asks for one card at a time, then trashes them all.
    pub(super) fn trash_from_grip_step(
        &mut self,
        cards: usize,
        chosen: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        if chosen.len() == cards {
            self.state.trash_from_grip(&chosen, events);
            return;
        }
        let grip = self.state.players[Side::Runner].hand.iter();
        let options = grip
            .filter(|card| !chosen.contains(&card.id))
            .map(|card| Choice::Discard(card.id))
            .collect();
        self.frames.push(Frame::TrashFromGrip { cards, chosen });
        self.ask(Side::Runner, DecisionKind::TrashFromGrip, options);
    }

    pub(super) fn pay_to_trash(&mut self) {
        let accessed = self.state.accessing().expect("a card is being accessed");
        let cost = accessed.card.def.trash_cost();
        self.frames.push(Frame::Access(AccessStep::Trash));
        self.frames.push(Frame::Pay(
            cost.expect("only cards with a trash cost are offered"),
        ));
    }

    /// Paid abilities the Runner can use on the ice they are encountering.
    pub(super) fn encounter_options(&self) -> Vec<Choice> {
        let state = &self.state;
        let Some(ice) = state.encountered() else {
            return Vec::new();
        };
        let CardType::Ice { kind, .. } = ice.def.card_type else {
            unreachable!("only ice is encountered");
        };
        let unbroken = !state.unbroken().is_empty();
        let ice_strength = state.strength(ice.id);
        let usable = |card: Card, interface: bool, cost: Cost, effects: &[Effect]| {
            let has_target = effects.iter().all(|effect| match effect {
                Effect::Break { kind: only, .. } => {
                    unbroken && only.is_none_or(|only: IceKind| only == kind)
                }
                Effect::BreakOnHost => {
                    let host = state.find_installed(card.id).and_then(|card| card.host);
                    unbroken && host == Some(ice.id)
                }
                _ => true,
            });
            has_target
                && state.runner_can_pay(cost, card.id)
                && (!interface || state.strength(card.id) >= ice_strength)
        };
        let mut options = Vec::new();
        for card in state.active_cards(Side::Runner).chain([ice]) {
            for (index, ability) in card.def.abilities.iter().enumerate() {
                if let Ability::Paid {
                    cost,
                    interface,
                    effects,
                } = ability
                    && usable(card, *interface, *cost, effects)
                {
                    options.push(Choice::UsePaid {
                        card: card.id,
                        ability: index,
                    });
                }
            }
        }
        options
    }

    pub(super) fn use_paid(&mut self, id: ObjectId, index: usize, events: &mut Vec<Event>) {
        let card = self.installed_mut(id).card;
        let Ability::Paid { cost, effects, .. } = &card.def.abilities[index] else {
            unreachable!("only paid abilities are offered");
        };
        self.use_ability(Side::Runner, card, effects, events);
        self.pay(*cost, id, events);
    }

    /// Charges the Runner for an ability of `source` during a run. Credits are
    /// paid once anything already on the stack above them is done, so push the
    /// result first.
    pub(super) fn pay(&mut self, cost: Cost, source: ObjectId, events: &mut Vec<Event>) {
        match cost {
            Cost::Credits(amount) => self.frames.push(Frame::Pay(amount)),
            Cost::Clicks(amount) => {
                for _ in 0..amount {
                    self.state.spend_click(Side::Runner, events);
                }
            }
            Cost::LoseClicks(amount) => self.state.lose_clicks(Side::Runner, amount, events),
            Cost::VirusCounters(amount) => self.state.spend_virus(source, amount, events),
        }
    }

    /// Lets the Runner split a cost between their pool and a card such as
    /// Overclock, if there is more than one way to.
    pub(super) fn pay_step(&mut self, amount: u32, events: &mut Vec<Event>) {
        let pool = self.state.players[Side::Runner].credits;
        let least = amount.saturating_sub(pool);
        let most = amount.min(self.state.credits_for_this_run());
        if least == most {
            self.pay_split(amount, most, events);
        } else {
            self.frames.push(Frame::Pay(amount));
            let options = (least..=most).rev().map(Choice::PayFromCard).collect();
            self.ask(Side::Runner, DecisionKind::SplitPayment, options);
        }
    }

    pub(super) fn pay_split(&mut self, amount: u32, from_card: u32, events: &mut Vec<Event>) {
        self.state.spend_run_credits(from_card, events);
        self.state
            .spend_credits(Side::Runner, amount - from_card, events);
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

    /// Carries out an instruction about runs, ice or damage.
    pub(super) fn apply_in_run(
        &mut self,
        effect: Effect,
        source: ObjectId,
        events: &mut Vec<Event>,
    ) {
        match effect {
            Effect::Run(plan) => {
                let servers = self.state.servers_to_run(plan.servers);
                if !servers.is_empty() {
                    self.frames.push(Frame::ChooseServer { source, plan });
                    let options = servers.into_iter().map(Choice::Run).collect();
                    self.ask(Side::Runner, DecisionKind::Server, options);
                }
            }
            Effect::AccessMore(cards) => self.state.run_mut().extra_access += cards,
            Effect::RunnerLosesCredits(amount) => {
                self.state.lose_credits(Side::Runner, amount, events);
            }
            Effect::NetDamage(amount) => self.state.damage(DamageKind::Net, amount, events),
            Effect::CoreDamage(amount) => self.state.damage(DamageKind::Core, amount, events),
            Effect::NetDamagePlusAdvancement(amount) => {
                let counters = self
                    .state
                    .find_installed(source)
                    .map_or(0, |installed| installed.advancement);
                self.state
                    .damage(DamageKind::Net, amount + counters, events);
            }
            Effect::EndRun => self.end_the_run(),
            Effect::EndRunIf(condition) => {
                if self.holds(condition) {
                    self.end_the_run();
                }
            }
            Effect::EndRunUnlessPaid(costs) => {
                let options: Vec<Choice> = costs
                    .iter()
                    .filter(|cost| self.state.runner_can_pay(**cost, source))
                    .map(|cost| Choice::Pay(*cost))
                    .collect();
                if options.is_empty() {
                    self.end_the_run();
                } else {
                    self.frames.push(Frame::PayOrEndRun(source));
                    let options = options.into_iter().chain([Choice::Pass]).collect();
                    self.ask(Side::Runner, DecisionKind::Pay, options);
                }
            }
            Effect::MayJackOut => self.ask_to_jack_out(),
            Effect::Break { up_to, .. } => self.frames.push(Frame::Break {
                left: up_to,
                broken_any: false,
            }),
            Effect::BreakOnHost => self.frames.push(Frame::Break {
                left: 1,
                broken_any: false,
            }),
            Effect::WeakenIce(amount) => {
                if let Some(Card { id, .. }) = self.state.encountered() {
                    self.installed_mut(id).boost -= amount.cast_signed();
                    events.push(Event::StrengthLost { card: id, amount });
                }
            }
            Effect::AddStrength(amount) => self.boost(source, amount, events),
            Effect::AddStrengthPerIcebreaker => {
                let icebreakers = self.state.rig.iter();
                let count = icebreakers.filter(|c| c.card.def.is_icebreaker()).count();
                let amount = u32::try_from(count).expect("a rig never has that many cards");
                self.boost(source, amount, events);
            }
            Effect::TrashSelfAfterRun => {
                let card = self.installed_mut(source).card;
                let trash_after = &mut self.state.run_mut().trash_after;
                // Using it twice still trashes it only once.
                if !trash_after.contains(&card) {
                    trash_after.push(card);
                }
            }
            _ => unreachable!("{effect:?} is not about runs"),
        }
    }

    fn holds(&self, condition: Condition) -> bool {
        match condition {
            Condition::RunnerCreditsAtMost(amount) => {
                self.state.players[Side::Runner].credits <= amount
            }
            Condition::DamageTrashedOddCost => {
                self.state.damaged.iter().any(|card| card.def.cost % 2 == 1)
            }
        }
    }

    fn boost(&mut self, card: ObjectId, amount: u32, events: &mut Vec<Event>) {
        self.installed_mut(card).boost += amount.cast_signed();
        events.push(Event::StrengthGained { card, amount });
    }
}

/// How many cards from the grip this card takes to trash one being accessed,
/// if it can.
fn from_grip(card: Card) -> Option<usize> {
    card.def.abilities.iter().find_map(|ability| match ability {
        Ability::TrashAccessed { from_grip } => Some(*from_grip),
        _ => None,
    })
}
