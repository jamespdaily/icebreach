//! Everything the player can pick, and what each of them costs.

use icebreach_engine::{
    Ability, Choice, Cost, Counter, DecisionKind, Effect, Event, Game, ObjectId, RunCost, ServerId,
    Side, View,
};

use super::Offer;
use super::as_corp;
use super::consequence::{ORDINALS, consequence};
use super::find;
use super::options::describe;
use super::waiting::is_between;
use crate::plan::{self, Plan};
use crate::reading;
use crate::show::{self, RunShown, Shown, Unit};
use crate::text::{self, count, counter};

pub(super) fn offers(game: &Game) -> Vec<Offer> {
    let Some(decision) = game.decision() else {
        return Vec::new();
    };
    let view = game.view(Side::Runner);
    let plans = plan::plans(game);
    if !plans.is_empty() {
        let about_ice = plans.into_iter().map(|plan| offer_plan(game, &view, plan));
        let others = decision.options.iter().filter(|choice| {
            matches!(choice, Choice::UsePaid { card, ability }
                if !plan::helps(&view, *card, *ability))
        });
        let others = others.map(|choice| Offer {
            shown: describe(&view, decision, *choice),
            choices: vec![*choice],
            in_window: false,
            leaves_run: false,
        });
        return about_ice.chain(others).collect();
    }
    // The price of the card being installed is not the price of making room.
    let priced = decision.kind != DecisionKind::MakeRoom;
    let offer = |choice: &Choice| Offer {
        shown: Shown {
            costs: if priced {
                costs(game, *choice)
            } else {
                Vec::new()
            },
            goes_on: goes_on(*choice),
            ..describe(&view, decision, *choice)
        },
        choices: vec![*choice],
        in_window: false,
        leaves_run: false,
    };
    decision.options.iter().map(offer).collect()
}

/// Where the player would be asked to use a card once they have picked this.
/// Nothing is given away, because it looks no further than what could be undone.
pub(super) fn look_ahead(game: &Game, you: Side, choice: Choice) -> Vec<(String, Choice, String)> {
    let mut game = game.clone();
    let mut next = choice;
    loop {
        let Ok(events) = game.choose(next) else {
            return Vec::new();
        };
        if events.iter().any(Event::prevents_undo) {
            return Vec::new();
        }
        if !is_between(&game, you) {
            return spots(&game, you);
        }
        next = Choice::Pass;
    }
}

/// The installed cards to pick from, if the player is to pick just one of those:
/// how each is picked, and what it is called.
pub(super) fn spots(game: &Game, you: Side) -> Vec<(String, Choice, String)> {
    let asked = game.decision().filter(|decision| {
        decision.side == you
            && matches!(decision.kind, DecisionKind::Target | DecisionKind::Install)
    });
    let Some(decision) = asked else {
        return Vec::new();
    };
    let view = game.view(you);
    let installed = |id: &String| {
        let mut all = view.in_servers().chain(&view.rig);
        all.any(|installed| show::id(installed.card.id) == *id)
    };
    let real = decision.options.iter();
    let real = real.filter(|choice| !matches!(choice, Choice::Pass | Choice::Done));
    let spots = real.map(|&choice| {
        let shown = match you {
            Side::Runner => describe(&view, decision, choice),
            Side::Corp => as_corp::describe(&view, decision, choice),
        };
        let card = shown.onto.or(shown.card).filter(installed)?;
        Some((card, choice, text::within(&shown.label)))
    });
    spots.collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// Whether a choice goes on, stops or declines, rather than picking one of
/// several things.
pub(super) fn goes_on(choice: Choice) -> bool {
    matches!(
        choice,
        Choice::Keep
            | Choice::Mulligan
            | Choice::Continue
            | Choice::JackOut
            | Choice::Pass
            | Choice::Done
            | Choice::TrashAccessed
            | Choice::Steal
    )
}

/// What kind of counter these choices spend from a card, and how many.
pub(super) fn counters_spent(view: &View, card: ObjectId, choices: &[Choice]) -> (Counter, u32) {
    let used = choices.iter().filter_map(|choice| match choice {
        Choice::UsePaid {
            card: used,
            ability,
        } if *used == card => plan::ability_of(view, card, *ability),
        _ => None,
    });
    let costs = used.flat_map(|ability| match ability {
        Ability::Paid { costs, .. } => &costs[..],
        _ => &[],
    });
    let counters = costs.filter_map(|cost| match cost {
        Cost::Counters(kind, amount) => Some((*kind, *amount)),
        _ => None,
    });
    let sum = counters.reduce(|(kind, all), (_, amount)| (kind, all + amount));
    sum.unwrap_or((Counter::Virus, 0))
}

fn offer_plan(game: &Game, view: &View, plan: Plan) -> Offer {
    let left = plan.broken.iter().filter(|broken| !**broken).count();
    let label = if plan.using.is_empty() {
        "Let them fire".to_owned()
    } else if left == 0 {
        match plan.broken.len() {
            1 => "Break the subroutine".to_owned(),
            2 => "Break both subroutines".to_owned(),
            3 => "Break all three subroutines".to_owned(),
            _ => "Break every subroutine".to_owned(),
        }
    } else if breaks_every_end(game, &plan.broken) {
        "Break only \"End the run\"".to_owned()
    } else {
        let broken = plan
            .broken
            .iter()
            .enumerate()
            .filter(|(_, broken)| **broken);
        let numbers: Vec<_> = broken.map(|(i, _)| ORDINALS[i.min(3)]).collect();
        let word = if numbers.len() == 1 {
            "subroutine"
        } else {
            "subroutines"
        };
        format!("Break the {} {word}", show::list(&numbers))
    };
    let tools: Vec<String> = plan
        .using
        .iter()
        .map(|(card, strength)| match (find(view, *card), strength) {
            (Some(def), _) if plan.trashed.contains(card) => format!("Trash {}.", def.title),
            (Some(def), Some(strength)) => format!("{} at strength {strength}.", def.title),
            // It spends counters, unless this is the ice's own way out.
            (Some(def), None) if view.rig.iter().any(|i| i.card.id == *card) => {
                let (kind, spent) = counters_spent(view, *card, &plan.choices);
                let counters = count(spent as usize, counter(kind));
                format!("{counters} from {}.", def.title)
            }
            _ if plan.clicks > 0 => {
                format!("Lose {} to break.", count(plan.clicks as usize, "click"))
            }
            _ => "Pay the ice itself to break.".to_owned(),
        })
        .collect();
    let costs = plan_costs(&plan);
    Offer {
        shown: Shown {
            label,
            detail: [tools.join(" "), consequence(game, view, &plan.broken)]
                .join(" ")
                .trim()
                .to_owned(),
            costs,
            goes_on: plan.using.is_empty(),
            // Not the ice itself, which some can be paid to let the Runner by.
            with: plan
                .using
                .iter()
                .filter(|(card, _)| view.rig.iter().any(|i| i.card.id == *card))
                .map(|(card, _)| show::id(*card))
                .collect(),
            breaks: Some(plan.broken),
            ..Shown::default()
        },
        choices: plan.choices,
        in_window: false,
        leaves_run: false,
    }
}

/// Ice stops being shown once it is passed, which is when the Runner is asked
/// whether to jack out.
pub(super) fn past_ice(game: &Game, view: &View, mut run: RunShown) -> RunShown {
    let asked = game
        .decision()
        .is_some_and(|decision| decision.kind == DecisionKind::JackOut);
    let encountering = view.run.as_ref().is_some_and(|run| run.encounter.is_some());
    if asked && !encountering {
        run.at_ice = false;
        run.ice = None;
    }
    run
}

pub(super) fn plan_costs(plan: &Plan) -> Vec<(u32, Unit)> {
    let mut costs = vec![
        (plan.credits, Unit::Credit),
        (plan.clicks, Unit::Click),
        (plan.virus, Unit::Virus),
        (plan.power, Unit::Power),
    ];
    costs.retain(|(amount, _)| *amount > 0);
    if costs.is_empty() && plan.trashed.is_empty() {
        costs.push((0, Unit::Credit));
    }
    costs
}

/// Whether these are exactly the subroutines that end the run.
fn breaks_every_end(game: &Game, broken: &[bool]) -> bool {
    let subroutines = plan::encountered(game);
    let ends = subroutines
        .iter()
        .map(|effects| effects.contains(&Effect::EndRun));
    ends.eq(broken.iter().copied())
}

/// What a choice costs whoever makes it now, with every discount counted.
pub(super) fn costs(game: &Game, choice: Choice) -> Vec<(u32, Unit)> {
    let you = game.decision().map(|decision| decision.side);
    let mut game = game.clone();
    let mut events = game.choose(choice).unwrap_or_default();
    // Installing asks about making room, and which credits to use, before it
    // takes the money.
    while let Some(decision) = game.decision() {
        let next = match decision.kind {
            DecisionKind::MakeRoom => Some(Choice::Done),
            DecisionKind::SplitPayment => reading::most_from_card(&decision.options),
            _ => None,
        };
        let Some(Ok(more)) = next.map(|next| game.choose(next)) else {
            break;
        };
        events.extend(more);
    }
    let (mut clicks, mut credits) = (0, 0);
    for event in &events {
        match event {
            Event::ClicksSpent { side, amount } if Some(*side) == you => clicks += amount,
            Event::CreditsSpent { side, amount, .. } if Some(*side) == you => credits += amount,
            Event::HostedCreditsSpent { amount, .. } => credits += amount,
            _ => {}
        }
    }
    let costs = [(clicks, Unit::Click), (credits, Unit::Credit)];
    costs
        .into_iter()
        .filter(|(amount, _)| *amount > 0)
        .collect()
}

/// What it costs to run a server besides the click.
pub(super) fn run_cost(view: &View, server: ServerId) -> Vec<(u32, Unit)> {
    let mut servers = view.servers.iter();
    let cost = servers
        .find(|it| it.id == server)
        .map_or_else(RunCost::default, |it| it.run_cost);
    let costs = [(cost.clicks, Unit::Click), (cost.credits, Unit::Credit)];
    costs.into_iter().filter(|(cost, _)| *cost > 0).collect()
}
