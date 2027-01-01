//! What a choice is called, and what is said about it.

use icebreach_engine::ability::{Amount, Do, Duration, Forbidden, Price, Zone};
use icebreach_engine::{
    Ability, CardDef, Choice, Cost, Counter, DamageKind, Decision, DecisionKind, Destination,
    Effect, ObjectId, ServerId, ServerView, Side, View,
};

use super::accessing_agenda;
use super::consequence::one_of_yours;
use super::find;
use super::ice_place;
use super::is_ice;
use super::offers::run_cost;
use super::questions::{attaches, looks_at_top, one_of_two, otherwise, saves_cards, threat};
use crate::reading;
use crate::show::{self, Shown, Standing, short};
use crate::text::{self, count};

pub(super) fn describe(view: &View, decision: &Decision, choice: Choice) -> Shown {
    let kind = decision.kind;
    let def = |id| {
        let mut waiting = decision.waiting.iter();
        let waiting = waiting.find(|waiting| waiting.card.id == id);
        let waiting = waiting.map(|waiting| waiting.card.def);
        waiting.or_else(|| find(view, id))
    };
    let title = |card| {
        def(card)
            .map_or("a hidden card", |def| def.title)
            .to_owned()
    };
    // Of an identity, the name before the epithet is enough.
    let own = |card| {
        let title = def(card).map_or("a hidden card", |def| def.title);
        short(title)
    };
    let about = |card: ObjectId, label: String| Shown {
        label,
        card: Some(show::id(card)),
        ..Shown::default()
    };
    match choice {
        Choice::Keep => plain("Keep hand", "Start the game"),
        Choice::Mulligan => plain(
            "Mulligan",
            "Shuffle your grip into your stack and draw 5 new cards. You must keep them.",
        ),
        Choice::EndTurn => standing(Standing::EndTurn, "End turn"),
        Choice::GainCredit => standing(Standing::GainCredit, "Gain 1 credit"),
        Choice::Draw => standing(Standing::Draw, "Draw a card"),
        Choice::RemoveTag => standing(Standing::RemoveTag, "Remove 1 tag"),
        Choice::Play(card) => about(card, format!("Play {}", title(card))),
        Choice::Install {
            card,
            at: Destination::On(ice),
        } => Shown {
            onto: Some(show::id(ice)),
            detail: ice_place(view, ice)
                .map_or_else(String::new, |(ice, place)| format!("On {ice}, {place}")),
            ..about(card, format!("Install {}", title(card)))
        },
        Choice::Install { card, .. } => about(card, format!("Install {}", title(card))),
        Choice::Use { card, ability } => match def(card).and_then(|def| hosts(def, ability)) {
            Some(what) => about(card, format!("Host {what} on {}", title(card))),
            None => Shown {
                detail: def(card).map_or_else(String::new, |def| one_of_two(def, ability)),
                ..about(card, format!("Use {}", own(card)))
            },
        },
        Choice::Prevent(card) => {
            let what = match kind {
                DecisionKind::PreventDamage(kind, _) => {
                    format!("Prevent 1 {} damage", format!("{kind:?}").to_lowercase())
                }
                _ if matches!(threat(decision), Some(Effect::Trace { .. })) => {
                    "Reduce it to 0".to_owned()
                }
                _ => "Prevent it".to_owned(),
            };
            about(card, format!("{what} with {}", title(card)))
        }
        Choice::UsePaid { card, ability } => {
            match def(card).and_then(|def| installs_hosted(def, ability)) {
                Some((what, detail)) => Shown {
                    detail: detail.to_owned(),
                    ..about(card, format!("Install {what} from {}", title(card)))
                },
                None => Shown {
                    detail: def(card).map_or_else(String::new, |def| one_of_two(def, ability)),
                    ..about(card, format!("Use {}", title(card)))
                },
            }
        }
        Choice::Run(server) if kind == DecisionKind::Detour => Shown {
            server: Some(server),
            ..plain(&format!("Breach {} instead", text::server(server)), "")
        },
        Choice::Run(server) => Shown {
            server: Some(server),
            detail: defences(view, server),
            costs: run_cost(view, server),
            ..plain(&format!("Run {}", text::server(server)), "")
        },
        Choice::Continue => match view.run.as_ref() {
            Some(run) if run.encounter.is_some() => plain("Stay in the encounter", ""),
            Some(run) if run.ice_ahead > 0 => plain(
                "Continue",
                &format!(
                    "Approach the next ice. {} left.",
                    text::pieces(run.ice_ahead)
                ),
            ),
            _ => plain("Continue", "Approach the server and breach it."),
        },
        Choice::JackOut => plain("Jack out", "End the run now, before the next danger."),
        Choice::Pay(cost @ Cost::Suffer(_, damage)) if damage as usize > view.own.hand.len() => {
            let pay = text::sentence(&text::cost(cost));
            plain(&pay, "It would flatline you.")
        }
        Choice::Pay(cost) => plain(&text::sentence(&text::cost(cost)), ""),
        Choice::Access(candidate) => match candidate {
            icebreach_engine::Candidate::Card(card) if def(card).is_none() => Shown {
                detail: advanced(view, card),
                ..about(card, "Access an unrezzed card".to_owned())
            },
            icebreach_engine::Candidate::Card(card) => {
                about(card, format!("Access {}", title(card)))
            }
            icebreach_engine::Candidate::FromHand => {
                plain("Access a card in HQ", "Chosen at random.")
            }
            icebreach_engine::Candidate::FromDeck => plain("Access the next card of R&D", ""),
        },
        Choice::HostInstead { card, on } => Shown {
            detail: "You don't access it.".to_owned(),
            ..about(card, format!("Host {} on {}", title(card), title(on)))
        },
        Choice::Bid(0) => plain("Bid nothing", ""),
        Choice::Bid(credits) => {
            let credits = count(credits as usize, "credit");
            plain(&format!("Bid {credits}"), "")
        }
        Choice::TrashAccessed => plain("Trash it", ""),
        Choice::Steal => plain("Steal it", ""),
        Choice::TrashAccessedWith(card) => plain(
            &format!("Trash it with {}", title(card)),
            &price_of_trashing(def(card)),
        ),
        Choice::Discard(card) if kind == DecisionKind::TrashFromHand => {
            about(card, format!("Trash {}", title(card)))
        }
        Choice::Discard(card) => about(card, format!("Discard {}", title(card))),
        Choice::Option(index) => match decision.asked_by.map(|asked| asked.effect) {
            Some(Effect::OneOf { options, .. }) => {
                plain(&text::option(&options[index].effects, decision.side), "")
            }
            _ => plain(CARRY_ON, ""),
        },
        Choice::Server(server) if kind == DecisionKind::NameServer => Shown {
            server: Some(server),
            ..plain(&text::server(server), "")
        },
        Choice::Pass if kind == DecisionKind::NameServer => plain("Choose no server", ""),
        Choice::Target(card) if is_ice(view, card) => {
            let (ice, place) = ice_place(view, card).unwrap_or_default();
            about(card, text::sentence(&format!("{ice}, {place}")))
        }
        Choice::Trigger(card) if decision.options.contains(&Choice::Pass) => {
            about(card, format!("Use {}", own(card)))
        }
        Choice::Trigger(card) => about(card, own(card).to_owned()),
        Choice::Target(card) if def(card).is_none() => {
            let mut servers = view.servers.iter();
            let holds = |server: &&ServerView| server.root.iter().any(|it| it.card.id == card);
            let place = servers.find(holds).map(|server| text::server(server.id));
            Shown {
                detail: advanced(view, card),
                ..about(
                    card,
                    place.map_or("An unrezzed card".to_owned(), |place| {
                        format!("The unrezzed card in {place}")
                    }),
                )
            }
        }
        Choice::Target(card) | Choice::Trash(card) => about(card, title(card)),
        Choice::Pass if kind == DecisionKind::Access => plain(
            "Access nothing more",
            "What is left was installed during this breach.",
        ),
        Choice::Pass if kind == DecisionKind::TrashAccessed && accessing_agenda(view) => {
            plain("Steal it", "")
        }
        Choice::Pass if kind == DecisionKind::TrashAccessed => {
            plain("Don't trash it", "It stays where it is.")
        }
        Choice::Pass if kind == DecisionKind::Pay => {
            let otherwise = otherwise(decision);
            plain("Don't pay", &format!("{}.", text::sentence(&otherwise)))
        }
        Choice::Pass if kind == DecisionKind::Steal => {
            plain("Don't steal it", "It stays where it is.")
        }
        Choice::Pass if kind == DecisionKind::Detour => {
            let server = view.run.as_ref().map(|run| text::server(run.server));
            let server = server.unwrap_or_default();
            plain(&format!("Carry on to {server}"), "")
        }
        Choice::Pass if matches!(kind, DecisionKind::PreventDamage(..)) => {
            plain("Take the damage", "")
        }
        Choice::Pass if kind == DecisionKind::PreventAbility => plain("Let it happen", ""),
        Choice::Pass if kind == DecisionKind::Server => plain("Don't run", ""),
        Choice::Pass if kind == DecisionKind::Play => plain("Don't play one", ""),
        Choice::Pass if kind == DecisionKind::Window => plain("Not now", ""),
        Choice::Pass if attaches(decision).is_some() => plain("Leave it where it is", ""),
        Choice::Pass if kind == DecisionKind::Target => plain("None of them", ""),
        Choice::Name(name) => {
            let named = icebreach_engine::cards::find(name.id());
            plain(named.map_or("", |def| def.title), "")
        }
        Choice::Done if saves_cards(decision) => plain("Save no more", ""),
        Choice::Done if kind == DecisionKind::Target => plain("That's all", ""),
        Choice::Pass if kind == DecisionKind::Trigger => plain("Don't use it", ""),
        Choice::Pass if kind == DecisionKind::Install => plain("Don't install", ""),
        Choice::Pass if looks_at_top(decision) => plain("Leave it there", ""),
        Choice::Pass if kind == DecisionKind::Search => plain("Find nothing", ""),
        _ => plain(CARRY_ON, ""),
    }
}

pub(super) fn plain(label: &str, detail: &str) -> Shown {
    Shown {
        label: label.to_owned(),
        detail: detail.to_owned(),
        ..Shown::default()
    }
}

fn standing(standing: Standing, label: &str) -> Shown {
    Shown {
        standing: Some(standing),
        ..plain(label, "")
    }
}

/// What an option is called that has no better name.
pub(super) const CARRY_ON: &str = "Carry on";

/// The cards that this action puts on its own card, if it does.
fn hosts(def: &CardDef, ability: usize) -> Option<String> {
    def.abilities[ability].effects().iter().find_map(|effect| {
        let Effect::Pick(pick) = effect else {
            return None;
        };
        (pick.then == Do::Host).then(|| match pick.at_most {
            1 => text::a(&pick.like),
            _ => text::several(&pick.like),
        })
    })
}

/// The card that this ability installs from its own, if it does, and a word on
/// what that costs.
fn installs_hosted(def: &CardDef, ability: usize) -> Option<(String, &'static str)> {
    let effects = def.abilities[ability].effects().iter();
    let installs = effects
        .flat_map(Effect::all)
        .filter_map(|effect| match effect {
            Effect::Install(install) if install.from[..] == [Zone::OnThis] => Some(install),
            _ => None,
        });
    let installs: Vec<_> = installs.collect();
    let what = text::a(&installs.first()?.like);
    let full = installs.iter().all(|install| install.price == Price::Full);
    let detail = if full {
        "You pay its install cost."
    } else {
        "You pay its install cost, which this can lower."
    };
    Some((what, detail))
}

/// What it takes to trash the card being accessed with this one.
fn price_of_trashing(def: Option<&CardDef>) -> String {
    let mut abilities = def.into_iter().flat_map(|def| &def.abilities);
    let found = abilities.find_map(|ability| match ability {
        Ability::TrashAccessed { costs, then, .. } => Some((costs, then)),
        _ => None,
    });
    let Some((costs, then)) = found else {
        return String::new();
    };
    let cost = match costs[..] {
        [Cost::TrashThis] => "It is trashed as well.".to_owned(),
        [Cost::TrashFromHand(cards)] => format!("Trash {} from your grip.", count(cards, "card")),
        _ => {
            let costs: Vec<String> = costs.iter().map(|cost| text::cost(*cost)).collect();
            format!("{}.", text::sentence(&costs.join(" and ")))
        }
    };
    let then = then.iter().map(|effect| match effect {
        Effect::Draw(cards) => format!(" You draw {}.", count(cards.least() as usize, "card")),
        _ => String::new(),
    });
    cost + &then.collect::<String>()
}

/// The same, or that nothing happens.
pub(super) fn if_any(effects: &[Effect]) -> String {
    match effects {
        [] => "nothing happens".to_owned(),
        effects => outcome(effects),
    }
}

/// What these come to for the Runner, such as "the run ends".
pub(super) fn outcome(effects: &[Effect]) -> String {
    match effects {
        [] | [Effect::EndRun] => "the run ends".to_owned(),
        [Effect::Forbid(Duration::Run, Forbidden::StealingAndTrashing)] => {
            "you can't steal or trash the Corp's cards this run".to_owned()
        }
        [Effect::GiveTags(Amount::Fixed(tags))] => {
            format!("you take {}", count(*tags as usize, "tag"))
        }
        [Effect::Damage(kind, Amount::Fixed(amount))] => {
            let kind = match kind {
                DamageKind::Net => "net",
                DamageKind::Meat => "meat",
                DamageKind::Core => "core",
            };
            format!("you take {amount} {kind} damage")
        }
        [effect] if let Some(like) = reading::trashes_from_rig(effect) => {
            format!("the Corp trashes {}", one_of_yours(like))
        }
        [Effect::RemoveBadPublicity(amount)] => {
            format!("the Corp removes {amount} bad publicity")
        }
        [Effect::ClicksNextTurn(Side::Corp, clicks)] => {
            let clicks = count(clicks.unsigned_abs() as usize, "more click");
            format!("the Corp gets {clicks} next turn")
        }
        effects => text::within(&text::subroutine(effects).0),
    }
}

/// What stands in front of a server, as far as the Runner can tell.
pub(super) fn defences(view: &View, id: ServerId) -> String {
    let Some(server) = view.servers.iter().find(|server| server.id == id) else {
        return String::new();
    };
    let ServerView { ice, root, .. } = server;
    let ice = text::pieces(ice.len());
    let most = root
        .iter()
        .map(|card| card.counters[Counter::Advancement])
        .max();
    let inside = match most {
        None => String::new(),
        Some(0) => ", 1 card inside".to_owned(),
        Some(1) => ", 1 card advanced once".to_owned(),
        Some(2) => ", 1 card advanced twice".to_owned(),
        Some(times) => format!(", 1 card advanced {times} times"),
    };
    format!("{ice}{inside}")
}

/// How far a card in a server has been advanced, if it has.
fn advanced(view: &View, id: ObjectId) -> String {
    let mut root = view.servers.iter().flat_map(|server| &server.root);
    let counters = root
        .find(|card| card.card.id == id)
        .map_or(0, |card| card.counters[Counter::Advancement]);
    match counters {
        0 => String::new(),
        counters => format!(
            "It has {}.",
            count(counters as usize, "advancement counter")
        ),
    }
}
