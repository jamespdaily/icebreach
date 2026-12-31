//! How a run goes, step by step [6.9], and what cards do during one.

use super::effects::Context;
use super::{Frame, Owed, Pending, Position, WindowKind};
use crate::ability::{Change, Constant, Do, Filter, Scope, Timing, Zone};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::past::Span;
use crate::refusal::{Refusal, ensure};
use crate::run::{Accessed, AccessedFrom, Encounter, Promise, RunPlan};
use crate::{
    Ability, Candidate, Card, Choice, Cost, Counter, DecisionKind, Effect, Event, ObjectId,
    RunCost, ServerId, Side,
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
    /// Approaching the server.
    Arrive,
    Succeed,
    Breach,
    End,
}

/// The steps of accessing a card [7.2].
#[derive(Clone, Copy, Debug)]
pub(super) enum AccessStep {
    OfferTrash,
    Trash,
    /// The card goes on this one.
    Host(ObjectId),
    Steal,
    /// The agenda is stolen, now that it is paid for.
    Take,
    /// The card stays where it is.
    Leave,
}

impl Position {
    /// Has the Runner pay what it costs to run a server, then run it. They pay
    /// before there is a run that anything could pay for [6.3.2b].
    pub(super) fn announce_run(
        &mut self,
        server: ServerId,
        plan: Option<(Card, Option<ObjectId>, &'static RunPlan)>,
        events: &mut Vec<Event>,
    ) {
        let free = plan.is_some_and(|(_, _, plan)| plan.free);
        let cost = if free {
            RunCost::default()
        } else {
            self.state.cost_to_run(server)
        };
        for _ in 0..cost.clicks {
            self.state.spend_click(Side::Runner, events);
        }
        if cost.credits == 0 {
            self.begin_run(server, plan, events);
            return;
        }
        self.frames.push(Frame::BeginRun { server, plan });
        self.owe(Side::Runner, cost.credits, Spending::Other);
    }

    pub(super) fn begin_run(
        &mut self,
        server: ServerId,
        plan: Option<(Card, Option<ObjectId>, &'static RunPlan)>,
        events: &mut Vec<Event>,
    ) {
        self.state.begin_run(server, plan, events);
        self.frames.push(Frame::Run(RunStep::Begin));
        let mut pending = self.hear(Happening::RunBegan(server));
        if let Some((source, it, plan)) = plan
            && !plan.at_first.is_empty()
        {
            pending.push(Pending::promised(Promise {
                source,
                it,
                server: Some(server),
                effects: &plan.at_first,
            }));
        }
        self.frames.push(Frame::Reaction(pending));
    }

    /// Passes the ice being encountered. Nothing else about the encounter
    /// happens any more [6.5.8].
    pub(super) fn bypass(&mut self, events: &mut Vec<Event>) {
        let Some(ice) = self.state.encountered() else {
            return;
        };
        events.push(Event::IceBypassed { card: ice.id });
        while let Some(frame) = self.frames.pop() {
            match frame {
                Frame::Run(_) => {
                    self.frames.push(Frame::Run(RunStep::Pass));
                    break;
                }
                Frame::ForcedEncounter { outer, .. } => {
                    self.frames
                        .push(Frame::ForcedEncounter { outer, over: true });
                    break;
                }
                _ => {}
            }
        }
        self.announce(Happening::Bypassed(ice));
    }

    /// Has the Runner pass ice that was derezzed or swapped away while they were
    /// encountering it [6.2.7c]. Whatever did that finishes first.
    pub(super) fn leave_ice(&mut self, ice: ObjectId) {
        if self
            .state
            .encountered()
            .is_none_or(|encountered| encountered.id != ice)
        {
            return;
        }
        let of_encounter =
            |frame: &Frame| matches!(frame, Frame::Run(_) | Frame::ForcedEncounter { .. });
        let Some(index) = self.frames.iter().rposition(of_encounter) else {
            return;
        };
        match &mut self.frames[index] {
            Frame::Run(step) => *step = RunStep::Pass,
            Frame::ForcedEncounter { over, .. } => *over = true,
            _ => {}
        }
        let mut place = 0;
        self.frames.retain(|frame| {
            place += 1;
            let is_open = matches!(
                frame,
                Frame::Break { .. }
                    | Frame::Interact
                    | Frame::Window {
                        kind: WindowKind::Encounter,
                        ..
                    }
            );
            !(place > index && is_open)
        });
    }

    /// Moves the Runner to the outermost position of another server, whatever
    /// they were doing.
    pub(super) fn move_runner(&mut self, server: ServerId, events: &mut Vec<Event>) {
        if self.state.run.is_none() {
            return;
        }
        let left = self.state.encountered();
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
        if let Some(ice) = left {
            self.announce(Happening::EncounterEnded(ice));
        }
    }

    /// Passes the ice the Runner is at.
    fn pass_ice(&mut self, events: &mut Vec<Event>) -> Vec<Pending> {
        let encountered = self.state.encountered();
        let fully_broken = self.state.has_fully_broken();
        let run = self.state.run_mut();
        let (server, ice) = (run.server, run.ice);
        let rezzed = self.state.encounter.is_some();
        self.state.last_encounter = None;
        self.state.end_encounter();
        events.push(Event::IcePassed { rezzed });
        let mut pending = Vec::new();
        if let Some(ice) = encountered {
            pending.extend(self.hear(Happening::EncounterEnded(ice)));
        }
        if let Some(ice) = ice {
            let there = self.state.find_installed(ice);
            let rezzed = there.filter(|ice| ice.is_faceup()).map(|ice| ice.card);
            let outermost = self.state.server(server).ice.last();
            let outermost = outermost.is_some_and(|outermost| outermost.card.id == ice);
            pending.extend(self.hear(Happening::Passed {
                ice,
                outermost,
                fully_broken,
                rezzed,
            }));
        }
        pending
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
            // It was uninstalled on the way, so there is nothing to approach or
            // to pass, and the movement phase is next [6.2.7e, 6.4.4].
            RunStep::Approach if self.state.run_mut().ice.is_none() => (RunStep::JackOut, None),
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
                        self.frames.push(Frame::Interact);
                        let mut pending = self.hear(Happening::Encountered(ice));
                        let run = self.state.run_mut();
                        let next = run.on_ice.and_then(|(source, each)| {
                            let (next, rest) = each.split_first()?;
                            run.on_ice = Some((source, rest));
                            Some((source, next))
                        });
                        if let Some((source, effects)) = next {
                            pending.push(Pending::promised(Promise {
                                source,
                                it: None,
                                server: Some(run.server),
                                effects,
                            }));
                        }
                        if let Some((known, source, effects)) = run.on_known_ice
                            && known == ice.id
                        {
                            pending.push(Pending::promised(Promise {
                                source,
                                it: None,
                                server: Some(run.server),
                                effects,
                            }));
                        }
                        self.frames.push(Frame::Reaction(pending));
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
                let pending = self.pass_ice(events);
                (RunStep::JackOut, Some(Frame::Reaction(pending)))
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
                self.take_detour(events);
                return;
            }
            RunStep::Arrive => {
                let server = self.state.run_mut().server;
                events.push(Event::ServerApproached { server });
                let pending = self.hear(Happening::ServerApproached(server));
                (RunStep::Succeed, Some(Frame::Reaction(pending)))
            }
            RunStep::Succeed if self.is_denied_success() => {
                self.state.run_mut().reached = true;
                (RunStep::Breach, None)
            }
            RunStep::Succeed => {
                self.state.succeed(events);
                let run = self.state.run_mut();
                let (server, if_successful) = (run.server, run.if_successful);
                let mut past = self.state.past(Span::ThisRun).iter();
                let resolved = |past: &Happening| matches!(past, Happening::SubroutineResolved);
                let after_subroutine = past.any(resolved);
                let mut pending = self.hear(Happening::RunSucceeded {
                    server,
                    after_subroutine,
                });
                if let Some((source, effects)) = if_successful
                    && !effects.is_empty()
                {
                    pending.push(Pending::promised(Promise {
                        source,
                        it: None,
                        server: Some(server),
                        effects,
                    }));
                }
                (RunStep::Breach, Some(Frame::Reaction(pending)))
            }
            RunStep::Breach => {
                let run = self.state.run_mut();
                let breach =
                    (!run.skips_breach).then(|| Frame::Breach(run.breaches.unwrap_or(run.server)));
                (RunStep::End, breach)
            }
            RunStep::End => {
                let left = self.state.encountered();
                let run = self.state.end_run(events);
                let mut pending: Vec<_> = run.after.into_iter().map(Pending::promised).collect();
                if let Some(ice) = left {
                    pending.extend(self.hear(Happening::EncounterEnded(ice)));
                }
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

    pub(super) fn breach_step(&mut self, server: ServerId, events: &mut Vec<Event>) {
        let turned_up = self.state.begin_breach(server, events);
        let mut pending = self.hear(Happening::Breached(server));
        if turned_up > 0 {
            pending.extend(self.hear(Happening::ArchivesTurnedUp(turned_up)));
        }
        self.frames.push(Frame::Accesses);
        self.frames.push(Frame::Reaction(pending));
    }

    /// Has the Runner access one more card, and asks which if there is a choice.
    pub(super) fn accesses_step(&mut self, events: &mut Vec<Event>) {
        let candidates = self.state.candidates();
        if candidates.is_empty() {
            self.state.breach = None;
            return;
        }
        self.frames.push(Frame::Accesses);
        let instead = self.ways_to_host_instead(&candidates);
        let optional = candidates.iter().all(|c| self.state.is_newcomer(*c));
        if let [only] = candidates[..]
            && !optional
            && instead.is_empty()
        {
            self.access(only, events);
            return;
        }
        let options = candidates.into_iter().map(Choice::Access).chain(instead);
        let options = options.chain(optional.then_some(Choice::Pass)).collect();
        self.ask(Side::Runner, DecisionKind::Access, options);
    }

    /// Cards in Archives that the Runner could put on one of theirs.
    fn ways_to_host_instead(&self, candidates: &[Candidate]) -> Vec<Choice> {
        let state = &self.state;
        let Some(breach) = &state.breach else {
            return Vec::new();
        };
        let hosts = state.active_cards(Side::Runner).filter(|card| {
            let mut constants = card.def.constants();
            constants.any(|constant| *constant == Constant::HostsFromArchives)
                && !breach.has_hosted.contains(&card.id)
        });
        let in_archives = |id: &ObjectId| state.find_installed(*id).is_none();
        let cards = candidates.iter().filter_map(|candidate| match candidate {
            Candidate::Card(id) => Some(*id).filter(in_archives),
            _ => None,
        });
        let cards: Vec<ObjectId> = cards.collect();
        hosts
            .flat_map(|host| {
                let on = host.id;
                cards
                    .iter()
                    .map(move |&card| Choice::HostInstead { card, on })
            })
            .collect()
    }

    fn is_denied_success(&mut self) -> bool {
        let server = self.state.run_mut().server;
        self.state.denies_success(server)
    }

    /// Takes the Runner to another server if a card does that now, or asks
    /// whether they would like to pay for it. They arrive next.
    fn take_detour(&mut self, events: &mut Vec<Event>) {
        self.frames.push(Frame::Run(RunStep::Arrive));
        let Some((card, detour)) = self.state.run_mut().detour.take() else {
            return;
        };
        let servers = self.state.servers_to_run(detour.to);
        match detour.cost {
            None => {
                if let Some(server) = servers.first() {
                    self.state.redirect(*server, events);
                }
            }
            Some(cost) if self.state.can_pay(Side::Runner, cost, card.id) => {
                self.frames.push(Frame::Detour(card, detour));
                let options = servers.into_iter().map(Choice::Run);
                let options = options.chain([Choice::Pass]).collect();
                self.ask(Side::Runner, DecisionKind::Detour, options);
            }
            Some(_) => {}
        }
    }

    pub(super) fn ask_to_jack_out(&mut self) {
        if self.state.run.is_none() {
            return;
        }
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
            // An encounter without a run is all there is to end.
            if self.state.encounter.is_some() {
                self.end_forced_encounter();
            }
            return;
        }
        while let Some(frame) = self.frames.pop() {
            if matches!(frame, Frame::Run(_)) {
                break;
            }
        }
        self.frames.push(Frame::Run(RunStep::End));
    }

    /// Has the Runner encounter a piece of ice wherever it is, in the middle of
    /// whatever they are doing [6.5.9].
    pub(super) fn force_encounter(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let ice = self.state.find_installed(id);
        let Some(ice) = ice.filter(|ice| ice.is_faceup()).map(|ice| ice.card) else {
            return;
        };
        let outer = self.state.encounter.take().map(Box::new);
        self.state.begin_encounter(ice, events);
        self.frames
            .push(Frame::ForcedEncounter { outer, over: false });
        self.frames.push(Frame::Interact);
        self.announce(Happening::Encountered(ice));
    }

    fn end_forced_encounter(&mut self) {
        while let Some(frame) = self.frames.pop() {
            if let Frame::ForcedEncounter { outer, .. } = frame {
                self.frames
                    .push(Frame::ForcedEncounter { outer, over: true });
                break;
            }
        }
    }

    /// Resolves the next subroutine of such an encounter. After the last, the
    /// Runner goes back to what they were doing.
    pub(super) fn forced_encounter_step(
        &mut self,
        outer: Option<Box<Encounter>>,
        over: bool,
        events: &mut Vec<Event>,
    ) {
        let next = (!over).then(|| self.state.next_subroutine(events));
        if let Some((ice, effects)) = next.flatten() {
            self.frames.push(Frame::ForcedEncounter { outer, over });
            self.resolve(Context::new(Side::Corp, ice), effects);
            return;
        }
        let ice = self.state.encountered();
        self.state.last_encounter = None;
        self.state.end_encounter();
        self.state.encounter = outer.map(|outer| *outer);
        if let Some(ice) = ice {
            self.announce(Happening::EncounterEnded(ice));
        }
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

    /// Accesses a card that an effect had the Runner pick.
    pub(super) fn access_picked(
        &mut self,
        id: ObjectId,
        spares_agendas: bool,
        events: &mut Vec<Event>,
    ) {
        if let Some(accessed) = self.state.access_picked(id, spares_agendas, events) {
            self.frames.push(Frame::Access(AccessStep::OfferTrash));
            self.announce_access(accessed);
        }
    }

    fn announce_access(&mut self, accessed: Accessed) {
        self.announce(Happening::Accessed {
            card: accessed.card.id,
            installed: accessed.from == AccessedFrom::Root,
            discarded: accessed.from == AccessedFrom::Discard,
        });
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
                let may_trash =
                    accessed.from != AccessedFrom::Discard && self.state.may_take(accessed.card);
                let funds = self.state.funds(Side::Runner, Spending::Trashing);
                let cost = self.state.trash_cost(accessed.card);
                let more = trashing_costs(accessed.card);
                let runner = Context::new(Side::Runner, accessed.card);
                let affordable =
                    cost.is_some_and(|cost| cost <= funds) && self.can_pay_all(&more, runner);
                let mut options = self.cards_that_take(accessed.card, may_trash);
                if affordable && may_trash {
                    options.insert(0, Choice::TrashAccessed);
                }
                if !options.is_empty() {
                    options.push(Choice::Pass);
                    self.ask(Side::Runner, DecisionKind::TrashAccessed, options);
                }
            }
            AccessStep::Host(on) => self.state.host_accessed(on, events),
            AccessStep::Trash => {
                let card = self.state.find_installed(accessed.card.id);
                let rezzed = card
                    .filter(|card| card.is_faceup() && !self.state.is_blank(card.card.id))
                    .map(|card| card.card);
                self.state.trash_accessed(events);
                self.announce(Happening::RunnerTrashed {
                    accessing: true,
                    installed: accessed.from == AccessedFrom::Root,
                    rezzed,
                });
            }
            AccessStep::Steal => {
                let costs = self.state.stealing_costs(accessed.card, accessed.server);
                let context = Context::new(Side::Runner, accessed.card);
                let next = if def.is_agenda()
                    && self.state.may_take(accessed.card)
                    && self.can_pay_all(&costs, context)
                {
                    if !costs.is_empty() {
                        let options = vec![Choice::Steal, Choice::Pass];
                        self.ask(Side::Runner, DecisionKind::Steal, options);
                        // Passing goes on to this. Paying takes its place.
                        self.frames.push(Frame::Access(AccessStep::Leave));
                        return;
                    }
                    AccessStep::Take
                } else {
                    AccessStep::Leave
                };
                self.frames.push(Frame::Access(next));
            }
            AccessStep::Take => {
                let from = accessed.server;
                let card = self.state.steal(events);
                self.announce(Happening::Stolen { card, from });
            }
            AccessStep::Leave => self.state.accessing = None,
        }
    }

    /// Cards the Runner can use now to trash the one they are accessing, or to
    /// put it on.
    fn cards_that_take(&self, accessed: Card, may_trash: bool) -> Vec<Choice> {
        let state = &self.state;
        let usable = |card: &Card| {
            let Some((index, ability)) = trashes_accessed(*card) else {
                return false;
            };
            let Ability::TrashAccessed {
                costs,
                like,
                once_per_turn,
                hosts,
                ..
            } = ability
            else {
                return false;
            };
            // Everything that takes cards like this has room for one.
            let possible = match hosts {
                true => state.hosted_on(card.id).next().is_none(),
                false => may_trash,
            };
            let mut all = costs.clone();
            if !*hosts {
                all.extend(trashing_costs(accessed));
            }
            possible
                && like.fits(accessed, None, state.turn)
                && self.can_pay_all(&all, Context::new(Side::Runner, *card))
                && !(*once_per_turn && state.used.contains(&(card.id, index)))
        };
        let cards = state.rig.iter().map(|installed| installed.card);
        let cards = cards.filter(|card| !state.is_blank(card.id));
        let played = state.play_area.iter().map(|played| played.card);
        cards
            .chain(played)
            .filter(usable)
            .map(|card| Choice::TrashAccessedWith(card.id))
            .collect()
    }

    pub(super) fn trash_accessed_with(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.usable(id);
        let Some((
            index,
            Ability::TrashAccessed {
                costs, then, hosts, ..
            },
        )) = trashes_accessed(card)
        else {
            unreachable!("only cards with the ability are offered");
        };
        self.state.used.push((id, index));
        let context = Context::new(Side::Runner, card);
        self.use_ability(context, then, events);
        self.note_use(card);
        self.frames.push(Frame::Access(if *hosts {
            AccessStep::Host(id)
        } else {
            AccessStep::Trash
        }));
        self.pay_all(costs, context, events);
        if !*hosts {
            self.pay_more_to_trash(events);
        }
    }

    /// Has the Runner pay for the agenda they are accessing, and then steal it.
    pub(super) fn pay_to_steal(&mut self, events: &mut Vec<Event>) {
        let accessed = self.state.accessing.expect("a card is being accessed");
        self.frames.pop();
        self.frames.push(Frame::Access(AccessStep::Take));
        let costs = self.state.stealing_costs(accessed.card, accessed.server);
        self.pay_all(&costs, Context::new(Side::Runner, accessed.card), events);
    }

    pub(super) fn trash_from_hand(
        &mut self,
        side: Side,
        cards: &[ObjectId],
        revealed: bool,
        events: &mut Vec<Event>,
    ) {
        self.state
            .trash_from_hand(side, side, cards, revealed, events);
        self.announce(Happening::TrashedFromHand(side));
    }

    /// Asks for one card at a time, then trashes them all.
    pub(super) fn trash_from_hand_step(
        &mut self,
        side: Side,
        cards: usize,
        like: &'static Filter,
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
            .filter(|card| !chosen.contains(&card.id) && like.fits(**card, None, self.state.turn))
            .map(|card| Choice::Discard(card.id))
            .collect();
        self.frames.push(Frame::TrashFromHand {
            side,
            cards,
            like,
            revealed,
            chosen,
        });
        self.ask(side, DecisionKind::TrashFromHand, options);
    }

    /// Pays what the accessed card says it costs to trash besides credits.
    fn pay_more_to_trash(&mut self, events: &mut Vec<Event>) {
        let accessed = self.state.accessing.expect("a card is being accessed").card;
        let context = Context::new(Side::Runner, accessed);
        self.pay_all(&trashing_costs(accessed), context, events);
    }

    pub(super) fn pay_to_trash(&mut self, events: &mut Vec<Event>) {
        let accessed = self.state.accessing.expect("a card is being accessed");
        let cost = self.state.trash_cost(accessed.card);
        let cost = cost.expect("only cards with a trash cost are offered");
        self.frames.push(Frame::Access(AccessStep::Trash));
        self.owe(Side::Runner, cost, Spending::Trashing);
        self.pay_more_to_trash(events);
    }

    /// Whether a paid ability of `card` with these effects can be used now, as
    /// far as when goes.
    pub(super) fn check_time(
        &self,
        timing: Timing,
        card: Card,
        side: Side,
        effects: &[Effect],
    ) -> Result<(), Refusal> {
        if timing == Timing::Anytime {
            return Ok(());
        }
        let ice = self.state.encountered().filter(|_| side == Side::Runner);
        let ice = ice.ok_or(Refusal::NoEncounter)?;
        for effect in effects {
            if let Effect::Break {
                kind: Some(kind), ..
            } = effect
            {
                ensure(self.state.is_kind(ice, *kind), Refusal::WrongIce(*kind))?;
            }
        }
        if timing != Timing::Interface {
            return Ok(());
        }
        let (has, needs) = (self.state.strength(card.id), self.state.strength(ice.id));
        let strong = has >= needs;
        let [needs, has] = [needs, has].map(Option::unwrap_or_default);
        ensure(strong, Refusal::Weak { needs, has })
    }

    /// Whether there is anything an effect could be about: subroutines to
    /// break, cards to install or put on this one, or a server to run.
    pub(super) fn check_target(&self, effect: &Effect, context: Context) -> Result<(), Refusal> {
        let state = &self.state;
        let card = context.source;
        let some = |there_is| ensure(there_is, Refusal::NothingToDo);
        let on = match effect {
            Effect::Break { kind, each, .. } => {
                let has = state.funds(context.side, Spending::Using(card));
                let needs = *each;
                ensure(needs <= has, Refusal::Credits { needs, has })?;
                *kind
            }
            Effect::BreakOnHost => None,
            Effect::MoveRunner(server) => return some(state.can_move_runner(*server)),
            // The click for the action is still to be spent.
            Effect::Run(plan) => return some(!state.affordable_runs(plan.servers, 1).is_empty()),
            Effect::Pay { costs, .. } => return self.check_costs(costs, context),
            Effect::Install(install) => return some(!self.installs(install, context).is_empty()),
            Effect::Pick(pick)
                if pick.from.contains(&Zone::RootHere)
                    || matches!(
                        pick.then,
                        Do::Choose
                            | Do::Attach(_)
                            | Do::Host
                            | Do::Protect
                            | Do::SwapWith(_)
                            | Do::MoveToAnotherRoot
                            | Do::Access { .. }
                    ) =>
            {
                return some(!self.to_pick_from(pick, context).is_empty());
            }
            Effect::Change(
                _,
                Change {
                    of: Scope::EncounteredIce(Some(kind)),
                    ..
                },
            ) => {
                let ice = state.encountered().ok_or(Refusal::NoEncounter)?;
                return ensure(state.is_kind(ice, *kind), Refusal::WrongIce(*kind));
            }
            _ => return Ok(()),
        };
        let ice = state.encountered().ok_or(Refusal::NoEncounter)?;
        let only_by = state.constants_of(ice).find_map(|constant| match constant {
            Constant::OnlyBrokenBy(subtype) => Some(*subtype),
            _ => None,
        });
        if let Some(kind) = on {
            ensure(state.is_kind(ice, kind), Refusal::WrongIce(kind))?;
        }
        some(
            !state.unbroken(card).is_empty()
                && only_by.is_none_or(|subtype| card.def.is(subtype))
                && (*effect != Effect::BreakOnHost || state.host_of(card.id) == Some(ice.id)),
        )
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
            ..
        } = owed;
        let mut purses = self.state.purses(side, spending);
        purses.retain(|(card, _)| !settled.contains(card));
        let Some(&(card, credits)) = purses.first() else {
            let on = spending.told(side);
            self.state.spend_credits(side, amount, on, events);
            return;
        };
        let elsewhere: u32 = purses.iter().skip(1).map(|(_, credits)| credits).sum();
        let elsewhere = elsewhere + self.state.pool_for(side, spending);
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
        let on = owed.spending.told(owed.side);
        owed.amount -= credits;
        owed.settled.push(card);
        // Whatever this sets off waits until all of it is paid.
        if credits > 0
            && !std::mem::replace(&mut owed.from_cards, true)
            && let Some(run) = &self.state.run
        {
            self.announce(Happening::SpentFromCards(run.server));
        }
        let installed = self.state.find_installed(card).filter(|_| credits > 0);
        if let Some(from) = installed.map(|installed| installed.card) {
            self.announce(Happening::SpentFromInstalled(from));
            self.note_use(from);
        }
        self.frames.push(Frame::Pay(owed));
        if credits > 0
            && let Some(emptied) = self.state.spend_hosted(card, credits, on, events)
        {
            self.announce(Happening::Emptied(emptied, Counter::Credit));
        }
    }

    /// Breaks a subroutine with this card, for this many credits more than the
    /// ability already cost.
    pub(super) fn break_subroutine(
        &mut self,
        index: usize,
        with: Card,
        price: u32,
        events: &mut Vec<Event>,
    ) {
        self.state.break_subroutine(index, with, events);
        self.hear_of_broken();
        if price > 0 {
            self.owe(Side::Runner, price, Spending::Using(with));
        }
    }

    /// Lets abilities hear that a subroutine was broken.
    fn hear_of_broken(&mut self) {
        let Some(ice) = self.state.encountered() else {
            return;
        };
        let encounter = self.state.encounter.as_ref();
        let first = encounter.is_some_and(|encounter| encounter.breaks.len() == 1);
        let last = encounter.and_then(|encounter| {
            let (index, _) = encounter.breaks.last()?;
            Some(encounter.printed.contains(index))
        });
        let mut pending = self.hear(Happening::SubroutineBroken {
            ice,
            first,
            printed: last == Some(true),
        });
        if self.state.strength(ice.id) == Some(0) {
            pending.extend(self.hear(Happening::WeakIceBroken));
        }
        if self.state.has_fully_broken() {
            let by = self.state.sole_breaker();
            pending.extend(self.hear(Happening::FullyBroken { ice, by }));
        }
        if !pending.is_empty() {
            self.frames.push(Frame::Reaction(pending));
        }
    }

    /// Breaks subroutines one at a time. The Runner may stop after the first.
    pub(super) fn break_step(
        &mut self,
        with: Card,
        left: usize,
        each: u32,
        broken_any: bool,
        events: &mut Vec<Event>,
    ) {
        let unbroken = self.state.unbroken(with);
        let affordable = each <= self.state.funds(Side::Runner, Spending::Using(with));
        if left == 0 || unbroken.is_empty() || !affordable {
            return;
        }
        if let [only] = unbroken[..]
            && !broken_any
        {
            self.break_subroutine(only, with, each, events);
            return;
        }
        self.frames.push(Frame::Break {
            with,
            left,
            each,
            broken_any,
        });
        let stop = broken_any.then_some(Choice::Done);
        let options = unbroken.into_iter().map(Choice::Break).chain(stop);
        let options = options.collect();
        self.ask(Side::Runner, DecisionKind::Break, options);
    }
}

/// What the Runner has to pay to trash this card on top of anything else.
fn trashing_costs(card: Card) -> Vec<Cost> {
    let constants = card.def.constants();
    let costs = constants.filter_map(|constant| match constant {
        Constant::TrashingAlsoCosts(cost) => Some(*cost),
        _ => None,
    });
    costs.collect()
}

/// Which ability of this card trashes a card being accessed, if any does.
fn trashes_accessed(card: Card) -> Option<(usize, &'static Ability)> {
    let mut abilities = card.def.abilities.iter().enumerate();
    abilities.find(|(_, ability)| matches!(ability, Ability::TrashAccessed { .. }))
}
