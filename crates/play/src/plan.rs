use std::collections::{HashSet, VecDeque};

use icebreach_engine::{
    Ability, CardDef, CardType, Choice, DecisionKind, Effect, Event, Game, ObjectId, ServerId,
    Side, View,
};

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
    /// Cards it breaks with, and how strong each ends up.
    pub using: Vec<(ObjectId, Option<u32>)>,
}

/// More positions than any encounter with the starter decks reaches.
const MOST_POSITIONS: usize = 4_000;

/// Every way to deal with the ice that is not simply worse than another,
/// best first. The last one breaks nothing.
pub fn plans(game: &Game) -> Vec<Plan> {
    if !deciding(game) {
        return Vec::new();
    }
    let start = resources(game);
    let nothing = Plan {
        choices: vec![Choice::Pass],
        broken: broken(game),
        credits: 0,
        clicks: 0,
        virus: 0,
        using: Vec::new(),
    };
    let mut found: Vec<Plan> = Vec::new();
    let mut seen = HashSet::new();
    let mut queue = VecDeque::from([(game.clone(), Vec::new())]);
    while let Some((game, choices)) = queue.pop_front() {
        let Some(decision) = game.decision() else {
            continue;
        };
        if decision.kind == DecisionKind::Window && !choices.is_empty() {
            let left = resources(&game);
            let mut choices: Vec<Choice> = choices.clone();
            choices.push(Choice::Pass);
            found.push(Plan {
                using: using(&game, &choices),
                choices,
                broken: broken(&game),
                credits: start.credits - left.credits,
                clicks: start.clicks - left.clicks,
                virus: start.virus - left.virus,
            });
        }
        if seen.len() > MOST_POSITIONS {
            break;
        }
        for choice in worth_trying(&game, &decision.options) {
            let mut next = game.clone();
            let Ok(events) = next.choose(choice) else {
                continue;
            };
            if let Some(over) = events.iter().position(ends_encounter) {
                let mut choices = choices.clone();
                choices.push(choice);
                found.push(last_plan(&game, choices, &events[..over], start));
                continue;
            }
            if !deciding(&next) {
                continue;
            }
            if seen.insert(position_key(&next)) {
                let mut choices = choices.clone();
                choices.push(choice);
                queue.push_back((next, choices));
            }
        }
    }
    let ends = |plan: &Plan| ends_the_run(game, &plan.broken);
    found.retain(|plan| plan.broken != nothing.broken && !ends(plan));
    let mut best: Vec<Plan> = Vec::new();
    for plan in found {
        if !best.iter().any(|other| beats(other, &plan)) {
            best.retain(|other| !beats(&plan, other));
            best.push(plan);
        }
    }
    let unbroken = |plan: &Plan| plan.broken.iter().filter(|b| !**b).count();
    best.sort_by_key(|plan| (unbroken(plan), plan.clicks, plan.credits, plan.virus));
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
fn last_plan(game: &Game, choices: Vec<Choice>, events: &[Event], start: Resources) -> Plan {
    let left = resources(game);
    let mut plan = Plan {
        using: using(game, &choices),
        choices,
        broken: broken(game),
        credits: start.credits - left.credits,
        clicks: start.clicks - left.clicks,
        virus: start.virus - left.virus,
    };
    for event in events {
        match event {
            Event::SubroutineBroken { index, .. } => plan.broken[*index] = true,
            Event::CreditsSpent {
                side: Side::Runner,
                amount,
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
            Event::VirusSpent { amount, .. } => plan.virus += amount,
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
        let run = game.view(Side::Runner).run;
        let Some(ice) = run
            .as_ref()
            .and_then(|run| run.ice)
            .filter(|_| deciding(&game))
        else {
            let calm = [Choice::Pass, Choice::Continue];
            let choice = calm.into_iter().find(|c| decision.options.contains(c));
            let on_the_way = matches!(decision.kind, DecisionKind::Window | DecisionKind::JackOut);
            match choice.filter(|_| on_the_way && run.is_some()) {
                Some(choice) if game.choose(choice).is_ok() => continue,
                _ => break,
            }
        };
        let plan = plans(&game)
            .into_iter()
            .filter(|plan| plan.broken.iter().all(|broken| *broken))
            .min_by_key(|plan| (plan.clicks, plan.credits, plan.virus));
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

/// Whether the ice will certainly end the run if only these are broken.
pub fn ends_the_run(game: &Game, broken: &[bool]) -> bool {
    let subroutines = encountered(game);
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
    let view = game.view(Side::Runner);
    let ice = view.run.and_then(|run| run.ice);
    let mut ices = view.servers.into_iter().flat_map(|server| server.ice);
    ices.find(|installed| Some(installed.card.id) == ice)
        .and_then(|installed| installed.card.known)
        .map(|card| card.def.subroutines().collect())
        .unwrap_or_default()
}

/// Whether the Runner is partway through an encounter.
fn deciding(game: &Game) -> bool {
    game.view(Side::Runner)
        .run
        .is_some_and(|run| run.encounter.is_some())
        && game.decision().is_some_and(|decision| {
            let kinds = [
                DecisionKind::Window,
                DecisionKind::Break,
                DecisionKind::SplitPayment,
            ];
            decision.side == Side::Runner && kinds.contains(&decision.kind)
        })
}

/// Paying differently, passing early or strengthening a breaker for nothing is
/// never better, so none of them is tried.
fn worth_trying(game: &Game, options: &[Choice]) -> Vec<Choice> {
    let from_card = |choice: &Choice| match choice {
        Choice::PayFromCard(amount) => Some(*amount),
        _ => None,
    };
    if let Some(most) = options.iter().filter_map(from_card).max() {
        return vec![Choice::PayFromCard(most)];
    }
    let view = game.view(Side::Runner);
    let useful = |choice: &Choice| match choice {
        Choice::Pass => false,
        Choice::UsePaid { card, ability } => !is_wasted(&view, *card, *ability),
        _ => true,
    };
    options.iter().copied().filter(useful).collect()
}

/// Whether an ability only makes an icebreaker stronger or the ice weaker, when
/// the icebreaker is already as strong as the ice or cannot break it at all.
fn is_wasted(view: &View, card: ObjectId, ability: usize) -> bool {
    let Some(breaker) = view.rig.iter().find(|i| i.card.id == card) else {
        return false;
    };
    let ice_id = view.run.as_ref().and_then(|run| run.ice);
    let mut ices = view.servers.iter().flat_map(|server| &server.ice);
    let Some(ice) = ices.find(|ice| Some(ice.card.id) == ice_id) else {
        return false;
    };
    let (Some(def), Some(ice_def)) = (breaker.card.known, ice.card.known) else {
        return false;
    };
    let (def, ice_def) = (def.def, ice_def.def);
    let Some(Ability::Paid { effects, .. }) = def.abilities.get(ability) else {
        return false;
    };
    let strengthens = |effect: &Effect| {
        matches!(
            effect,
            Effect::AddStrength(_) | Effect::AddStrengthPerIcebreaker
        )
    };
    let weakens = |effect: &Effect| matches!(effect, Effect::WeakenIce(_));
    if effects.iter().all(weakens) {
        let mut rig = view.rig.iter();
        return !rig.any(|breaker| {
            let breaks_it = breaker.card.known.is_some_and(|c| breaks(c.def, ice_def));
            breaks_it && breaker.strength < ice.strength
        });
    }
    effects.iter().all(strengthens) && (!breaks(def, ice_def) || breaker.strength >= ice.strength)
}

/// Whether an icebreaker works on this kind of ice.
fn breaks(def: &CardDef, ice: &CardDef) -> bool {
    def.abilities.iter().any(|ability| match ability {
        Ability::Paid { effects, .. } => {
            effects.iter().any(|effect| match (effect, ice.card_type) {
                (
                    Effect::Break {
                        kind: Some(kind), ..
                    },
                    CardType::Ice { kind: ice, .. },
                ) => *kind == ice,
                (Effect::Break { kind: None, .. }, _) => true,
                _ => false,
            })
        }
        _ => false,
    })
}

fn beats(a: &Plan, b: &Plan) -> bool {
    let covers = a.broken.iter().zip(&b.broken).all(|(a, b)| *a || !*b);
    covers && a.credits <= b.credits && a.clicks <= b.clicks && a.virus <= b.virus
}

fn broken(game: &Game) -> Vec<bool> {
    let run = game.view(Side::Runner).run;
    run.and_then(|run| run.encounter)
        .map(|encounter| encounter.broken)
        .unwrap_or_default()
}

/// What the Runner can spend on breaking ice.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Resources {
    credits: u32,
    clicks: u32,
    virus: u32,
}

fn resources(game: &Game) -> Resources {
    let view = game.view(Side::Runner);
    let hosted: u32 = view.play_area.iter().map(|played| played.credits).sum();
    Resources {
        credits: view.own.credits + hosted,
        clicks: view.own.clicks,
        virus: view.rig.iter().map(|installed| installed.virus).sum(),
    }
}

fn using(game: &Game, choices: &[Choice]) -> Vec<(ObjectId, Option<u32>)> {
    let rig = game.view(Side::Runner).rig;
    let mut used: Vec<(ObjectId, Option<u32>)> = Vec::new();
    for choice in choices {
        if let Choice::UsePaid { card, .. } = choice
            && !used.iter().any(|(id, _)| id == card)
        {
            let installed = rig.iter().find(|i| i.card.id == *card);
            used.push((*card, installed.and_then(|i| i.strength)));
        }
    }
    used
}

type PositionKey = (Resources, Vec<bool>, Vec<(Option<u32>, u32)>, Vec<Choice>);

fn position_key(game: &Game) -> PositionKey {
    let view = game.view(Side::Runner);
    let ice = view.servers.iter().flat_map(|server| &server.ice);
    let options = game.decision().map(|d| d.options.clone());
    (
        resources(game),
        broken(game),
        ice.chain(&view.rig)
            .map(|installed| (installed.strength, installed.virus))
            .collect(),
        options.unwrap_or_default(),
    )
}
