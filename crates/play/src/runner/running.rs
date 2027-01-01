//! Where the Runner runs, and what a run is worth to them.

use icebreach_engine::ability::{Amount, Change, Constant, Count, Do, Limit, Pick, Stat, Trigger};
use icebreach_engine::{
    Ability, Choice, Condition, Cost, Counter, DecisionKind, Deed, Effect, Game, IceKind,
    InstalledView, ObjectId, RunPlan, ServerId, ServerView, Servers, Side, Span, View,
};

use super::harm::{best_tactic, leaves_it_to_chance, worth_bypassing};
use super::{Thinking, broken_kinds, cost_of_using, points, run_plan, way_to_pay};
use crate::plan::is_encounter;
use crate::reading;
use crate::tactics::{Tactic, stealth_credits};
use crate::worth::{CARD, CLICK, PROGRAM, TAG};

impl Thinking<'_> {
    /// The run most worth making among everything that could start one, and
    /// what it is worth, if that is `more_than` this.
    pub(super) fn best_run(&self, more_than: f32) -> Option<(Choice, f32)> {
        let mut best: Option<(Choice, f32)> = None;
        for choice in self.options {
            // What a card takes to use, beyond the click for the action.
            let mut price = 0.0;
            let plan = match choice {
                Choice::Run(_) => None,
                Choice::Play(id) => {
                    let card = self.at_hand().find(|card| card.id == *id);
                    let Some(plan) = card.as_ref().and_then(|card| run_plan(card, None)) else {
                        continue;
                    };
                    Some(plan)
                }
                Choice::Use { card: id, ability } => {
                    let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
                    let card = rig.find(|card| card.id == *id);
                    let runs = |card| run_plan(card, Some(*ability));
                    let Some(plan) = card.as_ref().and_then(runs) else {
                        continue;
                    };
                    price = card.map_or(0.0, |card| cost_of_using(card.def, *ability));
                    Some(plan)
                }
                _ => continue,
            };
            let least = |best: Option<(Choice, f32)>| best.map_or(more_than, |(_, most)| most);
            // Getting in is never better than free, so most runs need no more
            // thought.
            let servers = self.view.servers.iter().map(|server| server.id);
            let goals = servers.filter(|server| match choice {
                Choice::Run(id) => id == server,
                _ => true,
            });
            // Some cards take the Runner to another server in the end.
            let prize = |server: ServerId| self.prize(self.goal(server, plan), plan) - price;
            let goals = goals.map(|server| (server, prize(server)));
            let goals: Vec<_> = goals.filter(|(_, prize)| *prize > least(best)).collect();
            if goals.is_empty() {
                continue;
            }
            let mut start = self.game.clone();
            if start.choose(*choice).is_err() {
                continue;
            }
            let to_choose = start
                .decision()
                .is_some_and(|decision| decision.kind == DecisionKind::Server);
            for (server, prize) in goals {
                if prize <= least(best) {
                    continue;
                }
                let mut start = start.clone();
                if to_choose && start.choose(Choice::Run(server)).is_err() {
                    continue;
                }
                if start.running_on() != Some(server) {
                    continue;
                }
                let worth = self.worth_of_running(server, plan, start, prize);
                if let Some(worth) = worth.filter(|worth| *worth > least(best)) {
                    best = Some((*choice, worth));
                }
            }
        }
        best
    }

    /// Where a run on this server ends up, if a card can take the Runner to
    /// another.
    fn goal(&self, server: ServerId, plan: Option<&RunPlan>) -> ServerId {
        let instead = plan.into_iter().flat_map(|plan| &plan.if_successful);
        let mut instead = instead.filter_map(|effect| match effect {
            Effect::BreachInstead(other) => Some(*other),
            _ => None,
        });
        if let Some(other) = instead.next() {
            return other;
        }
        let Some(detour) = plan.and_then(|plan| plan.detour.as_ref()) else {
            return server;
        };
        let affordable = match detour.cost {
            None => true,
            Some(Cost::StealthCredits(credits)) => stealth_credits(self.view) >= credits,
            Some(_) => false,
        };
        let servers = self.view.servers.iter().map(|server| server.id);
        let reachable = servers.filter(|server| affordable && detour.to.include(*server));
        let inside = |server: &ServerId| self.worth_of_breaching(*server, 0);
        reachable
            .max_by(|a, b| inside(a).total_cmp(&inside(b)))
            .unwrap_or(server)
    }

    /// What a run would be worth if it cost nothing and nothing went wrong.
    fn prize(&self, server: ServerId, plan: Option<&RunPlan>) -> f32 {
        let mut lost = 0;
        let mut extra = 0.0;
        let effects = plan.into_iter().flat_map(|plan| {
            // What only happens to a run that fails is counted there.
            let afterwards = plan.afterwards.iter().flat_map(|effect| match effect {
                Effect::If {
                    condition:
                        Condition::Happened(Span::ThisRun, Deed::RanSuccessfully(Servers::Any)),
                    then,
                    ..
                } => &then[..],
                Effect::If {
                    condition: Condition::RanUnsuccessfully,
                    otherwise,
                    ..
                } => &otherwise[..],
                effect => std::slice::from_ref(effect),
            });
            let afterwards = afterwards.flat_map(Effect::all);
            plan.if_successful.iter().chain(afterwards)
        });
        for effect in effects {
            extra += match effect {
                Effect::TakeBadPublicity(_) => {
                    let effect = std::slice::from_ref(effect);
                    self.scales()
                        .effects(effect, self.view.own.identity.def, None)
                }
                Effect::TakeCredits(amount) => *amount as f32,
                Effect::Draw(cards) => cards.least() as f32 * CARD,
                Effect::LoseCredits(Side::Corp, amount) => {
                    lost = amount.least().min(self.view.opponent.credits);
                    lost as f32 * 0.8
                }
                Effect::GainCredits(Amount::Each(each, Count::CreditsJustLost)) => {
                    (each * lost) as f32
                }
                Effect::GainCredits(amount) => amount.least() as f32,
                Effect::GiveTags(tags) => -(tags.least() as f32 * TAG),
                Effect::Install(install) => self.best_install(install),
                // Nothing is accessed after all.
                Effect::InsteadOfBreach => -self.worth_of_breaching(server, more_accesses(plan)),
                Effect::Sabotage(_)
                | Effect::TrashRoot
                | Effect::OneOf { .. }
                | Effect::Pick(Pick {
                    then: Do::Access { .. },
                    ..
                }) => self.scales().effects(
                    std::slice::from_ref(effect),
                    self.view.own.identity.def,
                    None,
                ),
                _ => 0.0,
            };
        }
        // The card that starts the run could have been kept for later.
        let card = if self.is_playing_a_card(plan) {
            CARD
        } else {
            0.0
        };
        self.worth_of_breaching(server, more_accesses(plan)) + extra + self.worth_of_success(server)
            - card
    }

    /// What a run is worth that has got as far as `start`, or nothing if it
    /// should not be made at all.
    fn worth_of_running(
        &self,
        server: ServerId,
        plan: Option<&RunPlan>,
        start: Game,
        prize: f32,
    ) -> Option<f32> {
        let goal = self.goal(server, plan);
        let inside = self.worth_of_breaching(goal, more_accesses(plan));
        let during = plan.into_iter().flat_map(|plan| &plan.during);
        let dearer = during.filter(|change| change.stat == Stat::RezCost);
        let dearer = dearer.map(|change| change.by.least()).sum();
        let way = self.way_in(start, inside)?;
        let (mut through, trouble) = self.unknown_ice(self.server(server)?, &way, dearer)?;
        let guarded = !self.server(server)?.root.is_empty();
        if guarded && plan.is_some_and(|plan| plan.holds_out) {
            // The Corp has to pay to stop this one.
            through = f32::midpoint(through, 1.0);
        }
        if self.might_be_flatlined(goal, way.grip) {
            return None;
        }
        // Failing loses all of it, along with any card that was played.
        let lost = if self.is_playing_a_card(plan) {
            CARD
        } else {
            0.0
        };
        let lost = lost + self.price_of_failing(plan);
        // What it takes to start one, unless it already has.
        let to_start = match self.view.run {
            Some(_) => 0.0,
            None => {
                let cost = self.server(server)?.run_cost;
                cost.credits as f32 + cost.clicks as f32 * CLICK
            }
        };
        Some(through * (prize + lost) - lost - way.cost - trouble - to_start)
    }

    /// What the card that starts a run does to the Runner if it fails.
    fn price_of_failing(&self, plan: Option<&RunPlan>) -> f32 {
        let afterwards = plan.into_iter().flat_map(|plan| &plan.afterwards);
        let failing = afterwards.filter_map(|effect| match effect {
            Effect::If {
                condition: Condition::RanUnsuccessfully,
                then,
                ..
            } => Some(
                self.scales()
                    .effects(then, self.view.own.identity.def, None),
            ),
            _ => None,
        });
        -failing.sum::<f32>()
    }

    fn is_playing_a_card(&self, plan: Option<&RunPlan>) -> bool {
        plan.is_some_and(|plan| self.at_hand().any(|c| run_plan(&c, None) == Some(plan)))
    }

    /// What the Runner's own cards give for getting in at all.
    fn worth_of_success(&self, server: ServerId) -> f32 {
        let helps = |trigger: &Trigger| match trigger {
            Trigger::RunSucceeded(servers)
            | Trigger::RunEnded(servers)
            | Trigger::SuccessfulRunEnded(servers) => servers.include(server),
            _ => false,
        };
        let scales = self.scales();
        let cards = self.rig().chain([self.view.own.identity.def]);
        let mut worth: f32 = cards
            .flat_map(|def| def.abilities.iter().map(move |ability| (def, ability)))
            .filter_map(|(def, ability)| match ability {
                Ability::When {
                    triggers, effects, ..
                } if triggers.iter().any(helps) => Some(scales.effects(effects, def, None)),
                _ => None,
            })
            .sum();
        let waiting = self.view.own.hand.iter().any(|card| {
            let cheaper = |ability: &Ability| {
                matches!(
                    ability,
                    Ability::Always(Constant::Change(Change {
                        stat: Stat::InstallCost,
                        only_if: Some(Condition::Happened(
                            Span::ThisTurn,
                            Deed::RanSuccessfully(_)
                        )),
                        ..
                    }))
                )
            };
            card.def.abilities.iter().any(cheaper) && self.worth_of_a_breaker(card.def) > 0.0
        });
        if waiting && self.view.own.clicks > 1 {
            worth += 2.0;
        }
        worth
    }

    /// What the Runner can expect to find in a server.
    pub(super) fn worth_of_breaching(&self, server: ServerId, extra: usize) -> f32 {
        let opponent = &self.view.opponent;
        match server {
            ServerId::Hq if opponent.hand_size == 0 => 0.0,
            ServerId::Hq => {
                let cards = (1 + extra + self.more_in(server)).min(opponent.hand_size) as f32;
                let hand = opponent.hand_size as f32;
                let unseen = (hand - self.memory.seen_in_hq as f32).max(0.0) / hand;
                cards * unseen * POINTS_PER_CARD * self.memory.habits.point
            }
            ServerId::Rd => {
                let cards = (1 + extra + self.more_in(server)).min(opponent.deck_size);
                let unseen = cards.saturating_sub(self.memory.seen_in_rd);
                unseen as f32 * POINTS_PER_CARD * self.memory.habits.point
            }
            ServerId::Archives => {
                let agendas = opponent.discard.iter().filter_map(|card| points(card.def));
                // The Corp seldom lets an agenda go there.
                let hidden = opponent.facedown_discards as f32 * 0.15;
                (agendas.sum::<u32>() as f32 + hidden) * self.memory.habits.point
            }
            ServerId::Remote(_) => self.server(server).map_or(0.0, |server| {
                let guarded = !server.ice.is_empty();
                let cards = server.root.iter();
                cards.map(|card| self.worth_in_remote(card, guarded)).sum()
            }),
        }
    }

    /// How many more cards the Runner's own cards let them access there.
    fn more_in(&self, server: ServerId) -> usize {
        let known = self.view.rig.iter().filter_map(|installed| {
            let known = installed.card.known?;
            Some((known.def, Some(installed)))
        });
        let cards = known.chain([(self.view.own.identity.def, None)]);
        let abilities = cards.flat_map(|(def, on)| def.abilities.iter().map(move |a| (a, on)));
        let abilities = abilities.filter_map(|(ability, on)| match ability {
            Ability::When {
                triggers,
                effects,
                limit,
                ..
            } if triggers.contains(&Trigger::Breached(server)) => {
                let used = *limit != Limit::None && self.memory.breached.contains(&server);
                (!used).then_some((effects, on))
            }
            _ => None,
        });
        let more = abilities.flat_map(|(effects, on)| {
            effects.iter().map(move |effect| match effect {
                Effect::Pay { costs, then } => {
                    let has = |cost: &Cost| match cost {
                        Cost::Counters(counter, amount) => {
                            on.is_some_and(|on| on.counters[*counter] >= *amount)
                        }
                        _ => false,
                    };
                    if costs.iter().all(has) {
                        accesses(then)
                    } else {
                        0
                    }
                }
                effect => accesses(std::slice::from_ref(effect)),
            })
        });
        more.sum()
    }

    fn worth_in_remote(&self, card: &InstalledView, guarded: bool) -> f32 {
        let urgent = if self.is_desperate() { 2.0 } else { 1.0 };
        let Some(def) = self.known(card) else {
            // Most Corps only advance or hide away what matters.
            let agenda = match (card.counters[Counter::Advancement], guarded) {
                (1.., _) => 0.75,
                (0, true) => 0.5,
                (0, false) => 0.2,
            };
            let agenda = (agenda * self.memory.habits.suspicion).min(1.0);
            return agenda * 2.1 * self.memory.habits.point * urgent + (1.0 - agenda) * 1.5;
        };
        if let Some(points) = points(def) {
            return points as f32 * self.memory.habits.point * urgent;
        }
        self.worth_of_trashing(def, Some(card))
    }

    /// Whether a trap in there could do more damage than the Runner has cards.
    /// A Corp about to win has to be stopped all the same.
    fn might_be_flatlined(&self, server: ServerId, grip: usize) -> bool {
        let Some(server) = self.server(server).filter(|server| server.id.is_remote()) else {
            return false;
        };
        let damage = |card: &InstalledView| {
            let advanced = 2 + card.counters[Counter::Advancement] as usize;
            match self.known(card) {
                Some(def) => reading::trap(self.view, def, card) as usize,
                None if self.is_desperate() => 0,
                None => advanced,
            }
        };
        server.root.iter().any(|card| damage(card) > grip)
    }

    /// Plays a run on a copy of the game, up to the server itself, as if the
    /// Corp rezzes nothing more. Nothing that depends on chance or on hidden
    /// cards is looked at.
    fn way_in(&self, mut game: Game, inside: f32) -> Option<Way> {
        let mut at: Option<(ObjectId, Tactic)> = None;
        loop {
            let view = game.view(Side::Runner);
            let run = view.run.as_ref()?;
            let decision = game.decision()?;
            if decision.kind == DecisionKind::JackOut && run.ice_ahead == 0 {
                return Some(self.arrival(&view));
            }
            let next = match (decision.side, decision.kind) {
                (Side::Runner, DecisionKind::JackOut) => Choice::Continue,
                (Side::Runner, _) if is_encounter(&view, decision) => {
                    let ice = run.ice?;
                    let known = at.take().filter(|(id, _)| *id == ice);
                    let mut tactic = if let Some((_, tactic)) = known {
                        tactic
                    } else {
                        let (tactic, cost) = best_tactic(&view, inside)?;
                        if cost >= inside + STOPPED || leaves_it_to_chance(&view, &tactic) {
                            return None;
                        }
                        tactic
                    };
                    let next = tactic.next(&view, decision);
                    at = Some((ice, tactic));
                    next
                }
                (_, DecisionKind::Window) => Choice::Pass,
                // Something on the ice for the Corp to decide. Take the first.
                (Side::Corp, _) => decision.options[0],
                (Side::Runner, DecisionKind::Trigger) => {
                    let bypass = decision.options.contains(&Choice::Pass)
                        && run.encounter.is_some()
                        && !worth_bypassing(&view, inside);
                    if bypass {
                        Choice::Pass
                    } else {
                        decision.options[0]
                    }
                }
                // Only how many cards are left matters, not which.
                (Side::Runner, DecisionKind::Pay) => way_to_pay(&view, decision)?,
                (Side::Runner, _) => return None,
            };
            game.choose(next).ok()?;
        }
    }

    fn arrival(&self, view: &View) -> Way {
        let lost = |before: u32, after: u32| before.saturating_sub(after) as f32;
        let programs = |view: &View| view.rig.len() as f32;
        let virus = |view: &View| {
            let counters = view.rig.iter().map(|card| card.counters[Counter::Virus]);
            counters.sum::<u32>()
        };
        let in_action = self.view.run.is_none();
        // The first click is what every action costs.
        let clicks = lost(self.view.own.clicks, view.own.clicks) - f32::from(u8::from(in_action));
        let grip = self.grip().saturating_sub(view.own.hand.len()) as f32;
        // Only what trashes itself gets past this ice.
        let last_resort = self.stuck_at().is_some() && self.rig().any(reading::wears_out);
        Way {
            cost: self.credits() as f32 - view.own.credits as f32
                + clicks.max(0.0) * CLICK
                + grip * CARD
                + (programs(self.view) - programs(view)).max(0.0) * PROGRAM
                + lost(virus(self.view), virus(view)) * 0.7
                + (view.tags.saturating_sub(self.view.tags)) as f32 * TAG
                + if last_resort { 2.0 } else { 0.0 },
            credits: view.own.credits,
            grip: view.own.hand.len(),
        }
    }

    /// The chance of getting past the ice nobody has seen yet, and what it is
    /// likely to cost. Nothing if the Runner has too few cards to risk it.
    fn unknown_ice(&self, server: &ServerView, way: &Way, dearer: u32) -> Option<(f32, f32)> {
        let ahead = self
            .view
            .run
            .as_ref()
            .map_or(server.ice.len(), |run| run.ice_ahead);
        let hidden = server.ice.iter().take(ahead).filter(|ice| !ice.faceup);
        let hidden = i32::try_from(hidden.count()).unwrap_or(i32::MAX);
        let rezzes = match self.view.opponent.credits.saturating_sub(dearer) {
            0 => 0.0,
            1 | 2 => 0.3,
            3..=5 => 0.6,
            _ => 0.85_f32,
        };
        if hidden == 0 || rezzes == 0.0 {
            return Some((1.0, 0.0));
        }
        if way.grip < self.memory.habits.grip && !self.is_desperate() {
            return None;
        }
        let kinds = [IceKind::Barrier, IceKind::CodeGate, IceKind::Sentry];
        let breaks = |kind: &&IceKind| self.rig().any(|def| broken_kinds(def).contains(kind));
        let ready = kinds.iter().filter(breaks).count() as f32 / 3.0;
        let ready = ready * (way.credits as f32 / 5.0).min(1.0);
        let through = (1.0 - rezzes * 0.8 * (1.0 - ready)).powi(hidden);
        let each = rezzes * (3.0 * ready + 1.5);
        let fear = self.memory.habits.fear;
        // Making the Corp pay for its ice is worth something in itself.
        let trouble = hidden as f32 * (each * fear - rezzes * 1.5);
        Some((through.powf(fear), trouble))
    }

    /// Carries on for as long as the rest of the way is worth it.
    pub(super) fn jack_out(&self) -> Choice {
        let Some(run) = &self.view.run else {
            return Choice::Continue;
        };
        if run.ice_ahead == 0 {
            return if self.might_be_flatlined(run.bound_for, self.grip()) {
                Choice::JackOut
            } else {
                Choice::Continue
            };
        }
        let inside = self.worth_of_breaching(run.bound_for, 0);
        let mut start = self.game.clone();
        let carries_on = start.choose(Choice::Continue).is_ok();
        let worth = || {
            let way = self.way_in(start, inside)?;
            let (through, trouble) = self.unknown_ice(self.server(run.server)?, &way, 0)?;
            Some(through * (inside + 1.0) - way.cost - trouble)
        };
        if carries_on && worth().is_some_and(|worth| worth > 0.0) {
            Choice::Continue
        } else {
            Choice::JackOut
        }
    }

    /// Rezzed ice that ends the run and that no installed icebreaker breaks.
    pub(super) fn stuck_at(&self) -> Option<ObjectId> {
        let breaks = |ice: &InstalledView| {
            !ice.unbreakable
                && self.rig().any(|def| match broken_kinds(def)[..] {
                    [kind] => reading::is_kind(self.view, ice, kind),
                    _ => false,
                })
        };
        let mut ice = self.view.servers.iter().flat_map(|server| &server.ice);
        ice.find(|ice| ice.card.known.is_some() && !breaks(ice))
            .map(|ice| ice.card.id)
    }
}

/// What it takes to get to a server past the ice that is already rezzed.
struct Way {
    /// Everything spent and lost on the way.
    cost: f32,
    /// Credits left on arrival.
    credits: u32,
    /// Cards left in the grip on arrival.
    grip: usize,
}

/// What being stopped by ice costs beyond what is behind it.
pub(super) const STOPPED: f32 = 6.0;

/// Agenda points on an average Corp card. Decks must hold about this many
/// [1.4.6a].
const POINTS_PER_CARD: f32 = 0.42;

/// How many more cards a card lets the Runner access in the run it starts.
fn more_accesses(plan: Option<&RunPlan>) -> usize {
    plan.map_or(0, |plan| accesses(&plan.if_successful))
}

fn accesses(effects: &[Effect]) -> usize {
    let more = effects.iter().map(|effect| match effect {
        Effect::AccessMore(cards) => cards.least() as usize,
        _ => 0,
    });
    more.sum()
}
