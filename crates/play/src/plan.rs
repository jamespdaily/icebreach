use std::collections::{HashSet, VecDeque};

use icebreach_engine::{
    Ability, CardDef, Choice, Cost, Counter, Decision, DecisionKind, Effect, Event, Game,
    InstalledView, ObjectId, ServerId, Side, View,
};

use crate::reading;

/// One way to deal with the ice being encountered: every choice up to letting
/// the rest of its subroutines fire.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The choices, in order.
    pub choices: Vec<Choice>,
    /// Which subroutines it breaks.
    pub broken: Vec<bool>,
    /// Credits it spends, wherever they come from.
    pub credits: u32,
    /// Clicks it spends.
    pub clicks: u32,
    /// Virus counters it spends.
    pub virus: u32,
    /// Power counters it spends.
    pub power: u32,
    /// Cards it gives up.
    pub trashed: Vec<ObjectId>,
    /// Cards it breaks with, and how strong each ends up.
    pub using: Vec<(ObjectId, Option<u32>)>,
}

impl Plan {
    /// What these choices came to, from how things were to how they are now.
    fn so_far(start: &View, now: &View, choices: Vec<Choice>) -> Self {
        let still_there = |card: &InstalledView| {
            let mut rig = now.rig.iter();
            rig.find(|i| i.card.id == card.card.id)
        };
        // What was on a card that is gone went with it.
        let spent = |counter: Counter| -> u32 {
            let rig = start.rig.iter();
            rig.filter_map(|was| Some((was, still_there(was)?)))
                .map(|(was, is)| was.counters[counter].saturating_sub(is.counters[counter]))
                .sum()
        };
        Self {
            using: using(now, &choices),
            choices,
            broken: broken(now),
            credits: credits(start).saturating_sub(credits(now)),
            clicks: start.own.clicks.saturating_sub(now.own.clicks),
            virus: spent(Counter::Virus),
            power: spent(Counter::Power),
            trashed: start
                .rig
                .iter()
                .filter(|card| still_there(card).is_none())
                .map(|card| card.card.id)
                .collect(),
        }
    }

    /// The smaller, the cheaper: what is hardest to get back comes first.
    fn price(&self) -> (usize, u32, u32, u32) {
        let counters = self.virus + self.power;
        (self.trashed.len(), self.clicks, self.credits, counters)
    }

    /// Whether another plan is no better than this one in any way.
    fn beats(&self, other: &Self) -> bool {
        let mut broken = self.broken.iter().zip(&other.broken);
        broken.all(|(this, other)| *this || !*other)
            && self.credits <= other.credits
            && self.clicks <= other.clicks
            && self.virus <= other.virus
            && self.power <= other.power
            && self.trashed.iter().all(|card| other.trashed.contains(card))
    }
}

/// More positions than any encounter with the starter decks reaches.
const MOST_POSITIONS: usize = 4_000;

/// Every way to deal with the ice that is not simply worse than another,
/// best first. The last one breaks nothing.
pub fn plans(game: &Game) -> Vec<Plan> {
    let view = game.view(Side::Runner);
    if !deciding(game, &view) {
        return Vec::new();
    }
    let start = view.clone();
    let nothing = Plan {
        choices: vec![Choice::Pass],
        broken: broken(&view),
        credits: 0,
        clicks: 0,
        virus: 0,
        power: 0,
        trashed: Vec::new(),
        using: Vec::new(),
    };
    let mut found: Vec<Plan> = Vec::new();
    let mut seen = HashSet::new();
    let mut queue = VecDeque::from([(game.clone(), view, Vec::new(), Stage::Weaken)]);
    while let Some((game, view, choices, stage)) = queue.pop_front() {
        let Some(decision) = game.decision() else {
            continue;
        };
        if decision.kind == DecisionKind::Window && !choices.is_empty() {
            let mut choices: Vec<Choice> = choices.clone();
            choices.push(Choice::Pass);
            found.push(Plan::so_far(&start, &view, choices));
        }
        if seen.len() > MOST_POSITIONS {
            break;
        }
        for choice in worth_trying(&view, &decision.options) {
            let stage = match choice {
                Choice::UsePaid { card, ability } => {
                    let next = Stage::of(&view, card, ability);
                    if next < stage {
                        continue;
                    }
                    next
                }
                _ => stage,
            };
            let mut next = game.clone();
            let Ok(events) = next.choose(choice) else {
                continue;
            };
            if let Some(over) = events.iter().position(ends_encounter) {
                let mut choices = choices.clone();
                choices.push(choice);
                found.push(last_plan(&start, &view, choices, &events[..over]));
                continue;
            }
            let view = next.view(Side::Runner);
            let mut choices = choices.clone();
            choices.push(choice);
            if deciding(&next, &view) && seen.insert((stage, position_key(&next, &view, &choices)))
            {
                queue.push_back((next, view, choices, stage));
            }
        }
    }
    let subroutines = encountered(game);
    let ends = |plan: &Plan| ends_the_run(&subroutines, &plan.broken);
    found.retain(|plan| plan.broken != nothing.broken && !ends(plan));
    let mut best: Vec<Plan> = Vec::new();
    for plan in found {
        if !best.iter().any(|other| other.beats(&plan)) {
            best.retain(|other| !plan.beats(other));
            best.push(plan);
        }
    }
    let unbroken = |plan: &Plan| plan.broken.iter().filter(|b| !**b).count();
    best.sort_by_key(|plan| (unbroken(plan), plan.price()));
    best.push(nothing);
    best
}

/// Whether an event can only come once the Runner is done breaking.
const fn ends_encounter(event: &Event) -> bool {
    matches!(
        event,
        Event::SubroutineResolved { .. } | Event::IcePassed { .. }
    )
}

/// A plan whose last choice left the Runner nothing more to use, so that the
/// game went straight on. `events` are what that choice did before it did.
fn last_plan(start: &View, view: &View, choices: Vec<Choice>, events: &[Event]) -> Plan {
    let last = choices.last().copied();
    let mut plan = Plan::so_far(start, view, choices);
    if let Some(Choice::UsePaid { card, ability }) = last
        && gives_up_itself(view, card, ability)
    {
        plan.trashed.push(card);
    }
    for event in events {
        match event {
            Event::SubroutineBroken { index, .. } => plan.broken[*index] = true,
            Event::CreditsSpent {
                side: Side::Runner,
                amount,
                ..
            }
            | Event::HostedCreditsSpent { amount, .. } => plan.credits += amount,
            Event::ClicksSpent {
                side: Side::Runner,
                amount,
            }
            | Event::ClicksLost {
                side: Side::Runner,
                amount,
            } => plan.clicks += amount,
            Event::CountersSpent {
                counter: Counter::Virus,
                amount,
                ..
            } => plan.virus += amount,
            Event::CountersSpent {
                counter: Counter::Power,
                amount,
                ..
            } => plan.power += amount,
            _ => {}
        }
    }
    plan
}

/// Plays a run on `server` in which the Corp rezzes nothing more, and returns
/// the cheapest way to break all of each piece of ice, outermost first. It
/// stops at the first one that cannot be broken completely, because what
/// happens after that is up to chance or the player.
pub fn tolls(game: &Game, server: ServerId) -> Vec<(ObjectId, Option<Plan>)> {
    let mut game = game.clone();
    let mut tolls = Vec::new();
    if game.choose(Choice::Run(server)).is_err() {
        return tolls;
    }
    while let Some(decision) = game.decision() {
        let view = game.view(Side::Runner);
        let run = view.run.as_ref();
        let Some(ice) = run
            .and_then(|run| run.ice)
            .filter(|_| deciding(&game, &view))
        else {
            match going_on(decision).filter(|_| run.is_some()) {
                Some(choice) if game.choose(choice).is_ok() => continue,
                _ => break,
            }
        };
        let plan = breaks_all(&game);
        let choices = plan.as_ref().map(|plan| plan.choices.clone());
        tolls.push((ice, plan));
        for choice in choices.unwrap_or_default() {
            if game.choose(choice).is_err() {
                return tolls;
            }
        }
        if tolls.last().is_some_and(|(_, plan)| plan.is_none()) {
            break;
        }
    }
    tolls
}

/// What would happen at ice the Runner is approaching if the Corp rezzed it now:
/// the cheapest way to break all of it, if there is one. There is no telling if
/// something else happens first.
pub fn if_rezzed(game: &Game, ice: ObjectId) -> Option<Option<Plan>> {
    let mut game = game.clone();
    let mut next = Choice::Rez(ice);
    loop {
        let events = game.choose(next).ok()?;
        // The Runner is not even asked if they have nothing to use.
        let fires = |event: &Event| matches!(event, Event::SubroutineResolved { .. });
        if events.iter().any(fires) {
            return Some(None);
        }
        let view = game.view(Side::Runner);
        let run = view.run.as_ref()?;
        if run.ice != Some(ice) {
            return None;
        }
        if deciding(&game, &view) {
            return Some(breaks_all(&game));
        }
        next = going_on(game.decision()?)?;
    }
}

/// The cheapest way to break everything on the ice being encountered.
fn breaks_all(game: &Game) -> Option<Plan> {
    plans(game)
        .into_iter()
        .filter(|plan| plan.broken.iter().all(|broken| *broken))
        .min_by_key(Plan::price)
}

/// The choice that lets a run go on without doing anything, for either side.
fn going_on(decision: &Decision) -> Option<Choice> {
    let on_the_way = matches!(decision.kind, DecisionKind::Window | DecisionKind::JackOut);
    let mut calm = [Choice::Pass, Choice::Continue].into_iter();
    calm.find(|choice| on_the_way && decision.options.contains(choice))
}

/// Whether the ice will certainly end the run if only these are broken.
fn ends_the_run(subroutines: &[&[Effect]], broken: &[bool]) -> bool {
    let fires = subroutines
        .iter()
        .zip(broken)
        .filter(|(_, broken)| !**broken);
    fires
        .into_iter()
        .any(|(effects, _)| effects.contains(&Effect::EndRun))
}

/// The subroutines of the ice being encountered.
pub fn encountered(game: &Game) -> Vec<&'static [Effect]> {
    let run = game.view(Side::Runner).run;
    let encounter = run.and_then(|run| run.encounter);
    encounter.map_or_else(Vec::new, |encounter| encounter.subroutines)
}

/// Whether the Runner is to break ice or let its subroutines fire.
pub fn is_encounter(view: &View, decision: &Decision) -> bool {
    let kinds = [
        DecisionKind::Window,
        DecisionKind::Break,
        DecisionKind::SplitPayment,
    ];
    let encounter = view.run.as_ref().and_then(|run| run.encounter.as_ref());
    encounter.is_some() && decision.side == Side::Runner && kinds.contains(&decision.kind)
}

/// Whether the Runner is partway through an encounter.
fn deciding(game: &Game, view: &View) -> bool {
    game.decision()
        .is_some_and(|decision| is_encounter(view, decision))
}

/// Paying differently, passing early or strengthening a breaker for nothing is
/// never better, so none of them is tried.
fn worth_trying(view: &View, options: &[Choice]) -> Vec<Choice> {
    if let Some(most) = reading::most_from_card(options) {
        return vec![most];
    }
    // A plan is about this ice. What else a card can do now is offered beside
    // it.
    let useful = |choice: &Choice| match choice {
        Choice::Pass => false,
        Choice::UsePaid { card, ability } => {
            helps(view, *card, *ability) && !is_wasted(view, *card, *ability)
        }
        _ => true,
    };
    options.iter().copied().filter(useful).collect()
}

/// The order abilities are tried in. Strength lasts for the whole encounter, so
/// any plan comes to the same if it weakens the ice first, then strengthens one
/// icebreaker after another, then breaks. Other orders are not worth a look.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Stage {
    Weaken,
    /// The icebreaker's place in the rig.
    Strengthen(usize),
    Break,
}

impl Stage {
    fn of(view: &View, card: ObjectId, ability: usize) -> Self {
        let place = view.rig.iter().position(|i| i.card.id == card);
        let def = place.and_then(|place| view.rig[place].card.known);
        let ability = def.and_then(|card| card.def.abilities.get(ability));
        match (place, ability) {
            (Some(_), Some(Ability::Paid { effects, .. })) if effects.iter().all(weakens) => {
                Self::Weaken
            }
            (Some(place), Some(Ability::Paid { effects, .. }))
                if effects.iter().all(strengthens) =>
            {
                Self::Strengthen(place)
            }
            _ => Self::Break,
        }
    }
}

const fn strengthens(effect: &Effect) -> bool {
    effect.strengthens().is_some()
}

const fn weakens(effect: &Effect) -> bool {
    effect.weakens_ice().is_some()
}

/// Whether an ability does something about the ice being encountered.
pub fn helps(view: &View, card: ObjectId, ability: usize) -> bool {
    let mut rig = view.rig.iter();
    let Some(known) = rig.find(|i| i.card.id == card).and_then(|i| i.card.known) else {
        // Some ice lets the Runner pay to break it.
        return true;
    };
    let ability = known.def.abilities.get(ability);
    let helps = |effect: &Effect| {
        strengthens(effect)
            || weakens(effect)
            || matches!(effect, Effect::Break { .. } | Effect::BreakOnHost)
    };
    ability.is_some_and(|ability| ability.effects().iter().any(helps))
}

/// Whether an ability only makes an icebreaker stronger or the ice weaker, when
/// the icebreaker is already as strong as the ice or cannot break it at all.
fn is_wasted(view: &View, card: ObjectId, ability: usize) -> bool {
    let Some(breaker) = view.rig.iter().find(|i| i.card.id == card) else {
        return false;
    };
    let Some(ice) = view.ice_here() else {
        return false;
    };
    let Some(def) = breaker.card.known.map(|card| card.def) else {
        return false;
    };
    let Some(Ability::Paid { effects, .. }) = def.abilities.get(ability) else {
        return false;
    };
    if effects.iter().all(weakens) {
        let mut rig = view.rig.iter();
        return !rig.any(|breaker| {
            let breaks_it = breaker.card.known.is_some_and(|c| breaks(view, c.def, ice));
            breaks_it && breaker.strength < ice.strength
        });
    }
    effects.iter().all(strengthens) && (!breaks(view, def, ice) || breaker.strength >= ice.strength)
}

/// Whether an icebreaker works on this kind of ice.
fn breaks(view: &View, def: &CardDef, ice: &InstalledView) -> bool {
    let only = ice
        .card
        .known
        .and_then(|card| reading::only_broken_by(card.def));
    let able = !ice.unbreakable && only.is_none_or(|only| def.is(only));
    able && def.abilities.iter().any(|ability| match ability {
        Ability::Paid { effects, .. } => effects.iter().any(|effect| match effect {
            Effect::Break { kind, .. } => kind.is_none_or(|kind| reading::is_kind(view, ice, kind)),
            _ => false,
        }),
        _ => false,
    })
}

fn broken(view: &View) -> Vec<bool> {
    let encounter = view.run.as_ref().and_then(|run| run.encounter.as_ref());
    encounter
        .map(|encounter| encounter.broken.clone())
        .unwrap_or_default()
}

/// Everything there is to spend on breaking ice, whatever it is good for.
pub fn credits(view: &View) -> u32 {
    view.funds + reading::kept_for(view, |_| true)
}

/// Whether a card in the rig is trashed to use it like this.
fn gives_up_itself(view: &View, card: ObjectId, ability: usize) -> bool {
    let installed = view.rig.iter().find(|i| i.card.id == card);
    let known = installed.and_then(|installed| installed.card.known);
    known
        .and_then(|card| card.def.abilities.get(ability))
        .is_some_and(|ability| {
            matches!(ability, Ability::Paid { costs, .. } if costs.contains(&Cost::TrashThis))
        })
}

fn using(view: &View, choices: &[Choice]) -> Vec<(ObjectId, Option<u32>)> {
    let mut used: Vec<(ObjectId, Option<u32>)> = Vec::new();
    for choice in choices {
        if let Choice::UsePaid { card, .. } = choice
            && !used.iter().any(|(id, _)| id == card)
        {
            let installed = view.rig.iter().find(|i| i.card.id == *card);
            used.push((*card, installed.and_then(|i| i.strength)));
        }
    }
    used
}

type PositionKey = (
    Option<Choice>,
    (u32, u32),
    Vec<bool>,
    Vec<(ObjectId, Option<u32>, u32, u32)>,
    Vec<Choice>,
);

fn position_key(game: &Game, view: &View, choices: &[Choice]) -> PositionKey {
    let ice = view.servers.iter().flat_map(|server| &server.ice);
    let options = game.decision().map(|d| d.options.clone());
    // Partway through breaking, it matters with what: some icebreakers go on
    // to break more for the same price.
    let breaking = game.decision().filter(|d| d.kind != DecisionKind::Window);
    let mut used = choices.iter().rev().copied();
    let with = breaking.and_then(|_| used.find(|c| matches!(c, Choice::UsePaid { .. })));
    (
        with,
        (credits(view), view.own.clicks),
        broken(view),
        ice.chain(&view.rig)
            .map(|installed| {
                let counters = &installed.counters;
                let (virus, power) = (counters[Counter::Virus], counters[Counter::Power]);
                (installed.card.id, installed.strength, virus, power)
            })
            .collect(),
        options.unwrap_or_default(),
    )
}
