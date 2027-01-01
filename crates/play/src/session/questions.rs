//! What the player is asked, and about what.

use icebreach_engine::ability::{Do, Filter, Pick, Price, Which, Zone};
use icebreach_engine::{
    Ability, CardDef, Choice, Cost, Decision, DecisionKind, Effect, Game, Payment, ServerId, Side,
    View,
};

use super::options::{if_any, outcome};
use super::waiting::{ends_the_corps_turn, is_between};
use crate::plan;
use crate::show::short;
use crate::text::{self, count};

pub(super) fn question(game: &Game, view: &View) -> (String, String) {
    let Some(decision) = game.decision() else {
        return Default::default();
    };
    let ask = |title: &str, detail: String| (title.to_owned(), detail);
    let cards = count(view.own.hand.len(), "card");
    let from_asker = || from_asker(decision);
    if let Some(payment) = decision.paying {
        return pay_with_what(payment);
    }
    match decision.kind {
        DecisionKind::Action => (
            match view.own.clicks {
                1 => "Last click".to_owned(),
                clicks => format!("{clicks} clicks left"),
            },
            String::new(),
        ),
        DecisionKind::Mulligan => ask(
            "Your opening grip",
            "Keep it, or take your one mulligan.".to_owned(),
        ),
        DecisionKind::EndTurn => ask(
            "No clicks left",
            "Once you end your turn, nothing can be taken back.".to_owned(),
        ),
        DecisionKind::PreventDamage(kind, damage) => {
            let kind = format!("{kind:?}").to_lowercase();
            ask(
                &format!("Prevent {kind} damage?"),
                format!("You are about to suffer {damage}. Your grip holds {cards}."),
            )
        }
        DecisionKind::PreventAbility => match threat(decision) {
            Some(Effect::EndRun) => ask(
                "Keep the run going?",
                "The Corp is about to end it.".to_owned(),
            ),
            Some(Effect::Trace { base, .. }) => ask(
                "Weaken this trace?",
                format!("Its base strength of {base} would become 0."),
            ),
            _ => ask(
                "Prevent what this ice does?",
                "It has an ability for when you encounter it.".to_owned(),
            ),
        },
        DecisionKind::Name => ask("Name an agenda", from_asker()),
        DecisionKind::MakeRoom if view.installing.is_none() => ask(
            "Not enough memory",
            "Your programs no longer fit. Trash one.".to_owned(),
        ),
        DecisionKind::TrashFromHand => ask("Trash a card", "Choose it from your grip.".to_owned()),
        DecisionKind::MakeRoom => ask(
            "Not enough memory",
            "Trash a program to make room.".to_owned(),
        ),
        DecisionKind::Trigger if decision.options.contains(&Choice::Pass) => {
            ask("Use an ability?", String::new())
        }
        DecisionKind::Trigger => ask("Which ability resolves first?", String::new()),
        DecisionKind::Window if ends_the_corps_turn(game) => ask(
            "The Corp's turn is about to end",
            "You can still use an ability.".to_owned(),
        ),
        DecisionKind::Window if is_between(game, Side::Runner) => {
            ask("Use an ability?", String::new())
        }
        DecisionKind::Window => {
            let damage = plan::encountered(game)
                .iter()
                .flat_map(|effects| effects.iter())
                .any(|effect| matches!(effect, Effect::Damage(..)));
            if damage {
                ask(
                    "Break subroutines?",
                    format!("Your grip holds {cards}. Each point of damage trashes 1 at random."),
                )
            } else {
                ask("Break subroutines?", String::new())
            }
        }
        DecisionKind::JackOut => match view.run.as_ref() {
            Some(run) if run.encounter.is_some() => {
                ask("Jack out?", format!("Your grip holds {cards}."))
            }
            Some(run) if no_ice(view, run.server) => {
                ask("No ice on this server", format!("Your grip holds {cards}."))
            }
            _ => ask("Ice passed", format!("Your grip holds {cards}.")),
        },
        DecisionKind::Server if decision.options.contains(&Choice::Pass) => {
            ask("Make a run?", from_asker())
        }
        DecisionKind::Server => ask("Run which server?", from_asker()),
        DecisionKind::NameServer => ask("Choose a server", from_asker()),
        DecisionKind::Detour => ask(
            "Go to another server?",
            "You are past the ice. It is not too late to change your mind.".to_owned(),
        ),
        DecisionKind::Steal => {
            let agenda = view.accessing.and_then(|card| card.known);
            let title = agenda.map_or("the agenda", |card| card.def.title);
            ask(
                &format!("Steal {title}?"),
                "That comes at a price.".to_owned(),
            )
        }
        DecisionKind::Bid => {
            let detail = match decision.asked_by.map(|asked| asked.effect) {
                Some(Effect::Psi { differ, same }) => format!(
                    "If your bids match, {}. If they differ, {}.",
                    if_any(same),
                    if_any(differ)
                ),
                _ => String::new(),
            };
            ask("Bid credits in secret", detail)
        }
        DecisionKind::Trace { own, other } => {
            let detail = match decision.asked_by.map(|asked| asked.effect) {
                Some(Effect::Trace { then, .. }) => format!(
                    "The trace strength is {other} and your link is {own}. Spend {} to \
                     get away. If you don't, {}.",
                    count(other.saturating_sub(own) as usize, "credit"),
                    outcome(then)
                ),
                _ => String::new(),
            };
            ask("Spend credits on your link strength", detail)
        }
        DecisionKind::Play => ask("Play a card?", from_asker()),
        DecisionKind::Access => ask("Choose a card to access", String::new()),
        DecisionKind::TrashAccessed => {
            let title = view
                .accessing
                .and_then(|card| card.known)
                .map(|card| card.def.title);
            ask(
                title.unwrap_or("A card"),
                if decision.options.contains(&Choice::TrashAccessed) {
                    "Accessed. Pay its trash cost?".to_owned()
                } else {
                    "Accessed. Trash it?".to_owned()
                },
            )
        }
        DecisionKind::Discard => {
            // A Runner who could keep fewer than none has already lost.
            let keep = usize::try_from(view.own.maximum_hand_size).unwrap_or(0);
            ask(
                &format!("Discard down to {keep}"),
                format!(
                    "Choose {} more from your grip.",
                    decision.options.len().saturating_sub(keep)
                ),
            )
        }
        DecisionKind::Pay => {
            let cost = decision.options.iter().find_map(|choice| match choice {
                Choice::Pay(Cost::TakeTags(1)) => Some("Take a tag".to_owned()),
                Choice::Pay(cost @ (Cost::Clicks(1) | Cost::TakeTags(_) | Cost::Suffer(..))) => {
                    Some(text::sentence(&text::cost(*cost)))
                }
                _ => None,
            });
            let pay = cost.unwrap_or_else(|| "Pay".to_owned());
            let detail = match decision.options[..] {
                [Choice::Pay(Cost::Suffer(..)), ..] => {
                    format!("Your grip holds {cards}.")
                }
                _ => String::new(),
            };
            ask(&format!("{pay}, or {}", otherwise(decision)), detail)
        }
        DecisionKind::Install => ask(
            if decision.options.contains(&Choice::Pass) {
                "Install a card?"
            } else {
                "Install which card?"
            },
            asker(decision).map_or_else(String::new, |card| {
                format!("{card} lets you. {}", price_of_installing(decision))
            }),
        ),
        DecisionKind::Search if looks_at_top(decision) => ask(
            "The top card of your stack",
            "You may reveal it and add it to your grip.".to_owned(),
        ),
        DecisionKind::Search => ask(
            "Search your stack",
            "Choose a card to take. Your stack is then shuffled.".to_owned(),
        ),
        DecisionKind::Target if picks_to(decision, Do::Swap) => {
            ask("Swap two pieces of ice", "Choose both of them.".to_owned())
        }
        DecisionKind::Target if picks_to(decision, Do::Host) => {
            match decision.asked_by.map(|asked| asked.effect) {
                Some(Effect::Pick(pick)) if pick.from.contains(&Zone::Deck) => ask(
                    "Host which cards from your stack?",
                    format!("{} You may pick {} of them.", from_asker(), pick.at_most),
                ),
                Some(Effect::Pick(pick)) if matches!(pick.like, Filter::Called(_)) => {
                    ask("Host which copy?", from_asker())
                }
                Some(Effect::Pick(pick)) if pick.at_most == 1 => ask(
                    &format!("Host {}?", text::a(&pick.like)),
                    "It stays faceup there until you install it.".to_owned(),
                ),
                _ => ask(
                    "Host which programs?",
                    "They stay faceup there until you install them.".to_owned(),
                ),
            }
        }
        DecisionKind::Target if attaches(decision) == Some(Which::It) => {
            ask("Move it to which ice?", from_asker())
        }
        DecisionKind::Target if attaches(decision).is_some() && picks_ice(decision) => {
            ask("Move it to which ice?", from_asker())
        }
        DecisionKind::Target if attaches(decision).is_some() => ask(
            asker(decision).map_or("Host it", |_| "Host it on which icebreaker?"),
            asker(decision).map_or_else(String::new, |card| format!("{card} makes it stronger.")),
        ),
        DecisionKind::Target if picks_to(decision, Do::PutOnBottom) => {
            match decision.asked_by.map(|asked| asked.effect) {
                Some(Effect::Pick(pick)) if pick.from.contains(&Zone::LookedAt) => ask(
                    "Add one of these to the bottom of your stack?",
                    "They are the top cards of your stack.".to_owned(),
                ),
                Some(Effect::Pick(pick)) if pick.like == Filter::Program => ask(
                    "Add a program to the bottom of your stack?",
                    "Choose one from your heap.".to_owned(),
                ),
                _ => ask(
                    "Add which card to the bottom of your stack?",
                    "Choose one from your heap.".to_owned(),
                ),
            }
        }
        DecisionKind::Target if picks_to(decision, Do::Derez) => ask(
            "Derez a card",
            "The Corp has to pay for it again.".to_owned(),
        ),
        DecisionKind::Target => match decision.asked_by.map(|asked| asked.effect) {
            Some(Effect::Pick(pick)) => {
                let what = text::sentence(&text::picking(pick, Side::Runner));
                pick_question(&what, pick, decision, &from_asker())
            }
            Some(Effect::TrashUnlessPaid(_, price)) => ask(
                "Save which of these cards?",
                format!(
                    "Each costs you {} to keep.",
                    count(*price as usize, "credit")
                ),
            ),
            _ => ask("Choose a card", from_asker()),
        },
        _ => ask("Choose one", from_asker()),
    }
}

/// The first part of the name of the card that asks for something.
pub(super) fn asker(decision: &Decision) -> Option<&'static str> {
    let title = decision.asked_by?.card.def.title;
    title.split(':').next()
}

/// That name as a sentence of its own.
pub(super) fn from_asker(decision: &Decision) -> String {
    asker(decision).map_or_else(String::new, |card| {
        format!("{}.", card.trim_end_matches(['!', '.']))
    })
}

/// What one of the abilities that a player can use on a card does, if it has
/// others to tell it from.
pub(super) fn one_of_two(def: &CardDef, ability: usize) -> String {
    let others = def.abilities.iter().enumerate();
    let mut others = others.filter(|(index, _)| *index != ability);
    let others =
        others.any(|(_, other)| matches!(other, Ability::Action { .. } | Ability::Paid { .. }));
    match def.abilities.get(ability) {
        Some(Ability::Action { costs, effects, .. } | Ability::Paid { costs, effects, .. })
            if others =>
        {
            let does = text::option(effects, def.side);
            let costs: Vec<String> = costs.iter().map(|cost| text::cost(*cost)).collect();
            if costs.is_empty() {
                format!("{does}.")
            } else {
                let costs = text::sentence(&costs.join(" and "));
                format!("{costs} to {}.", text::within(&does))
            }
        }
        _ => String::new(),
    }
}

/// What a player is asked when they pay with one of several cards.
pub(super) fn pay_with_what(payment: Payment) -> (String, String) {
    let card = short(payment.card.def.title);
    let card = card.trim_end_matches(['!', '.']);
    let detail = match payment.cost {
        Cost::HostFacedown(_) => format!("It goes on {card} facedown, from your grip."),
        _ => format!("It is part of the price of {card}."),
    };
    (text::pick_to_pay(payment.cost).to_owned(), detail)
}

/// What a card allows the Runner to pay for the one they install.
fn price_of_installing(decision: &Decision) -> String {
    match decision.asked_by.map(|asked| asked.effect) {
        Some(Effect::Install(install)) => match install.price {
            Price::Full => "You pay its cost.".to_owned(),
            Price::Less(less) => format!("You pay {} less.", count(less as usize, "credit")),
            Price::More(more) => format!("You pay {} more.", count(more as usize, "credit")),
            Price::LessEach(of) => format!("You pay 1 credit less for each {}.", text::each_of(of)),
            Price::Free | Price::NoCredits => "You pay nothing.".to_owned(),
        },
        _ => String::new(),
    }
}

/// Which card ends up hosted on the one being picked, if one does.
pub(super) fn attaches(decision: &Decision) -> Option<Which> {
    match decision.asked_by.map(|asked| asked.effect) {
        Some(Effect::Pick(pick)) => match pick.then {
            Do::Attach(which) => Some(which),
            _ => None,
        },
        _ => None,
    }
}

/// Whether the card being picked is ice.
fn picks_ice(decision: &Decision) -> bool {
    let effect = decision.asked_by.map(|asked| asked.effect);
    matches!(effect, Some(Effect::Pick(pick)) if pick.like == Filter::Ice)
}

/// Whether the Runner is paying to keep cards that are about to be trashed.
pub(super) fn saves_cards(decision: &Decision) -> bool {
    let effect = decision.asked_by.map(|asked| asked.effect);
    matches!(effect, Some(Effect::TrashUnlessPaid(..)))
}

/// What the Runner is asked whether to prevent.
pub(super) fn threat(decision: &Decision) -> Option<&'static Effect> {
    decision.waiting.last()?.effects.first()
}

/// Whether the Runner is only shown the top card of their stack.
pub(super) fn looks_at_top(decision: &Decision) -> bool {
    let effect = decision.asked_by.map(|asked| asked.effect);
    matches!(effect, Some(Effect::TakeFromTop(_)))
}

fn no_ice(view: &View, id: ServerId) -> bool {
    let mut servers = view.servers.iter();
    servers.any(|server| server.id == id && server.ice.is_empty())
}

/// The question that picking cards for something comes down to, and how many.
pub(super) fn pick_question(
    what: &str,
    pick: &Pick,
    decision: &Decision,
    from_asker: &str,
) -> (String, String) {
    let optional = decision.options.contains(&Choice::Pass);
    let mark = if optional { "?" } else { "" };
    let detail = match (pick.at_most, pick.at_least) {
        (1, _) => from_asker.to_owned(),
        (most, least) if most == least => format!("{from_asker} This happens {most} times."),
        (usize::MAX, _) => format!("{from_asker} You may pick any number."),
        (most, _) => format!("{from_asker} You may pick {most} of them."),
    };
    (format!("{what}{mark}"), detail.trim().to_owned())
}

/// Whether this is what happens to the cards being picked.
pub(super) fn picks_to(decision: &Decision, then: Do) -> bool {
    let effect = decision.asked_by.map(|asked| asked.effect);
    matches!(effect, Some(Effect::Pick(pick)) if pick.then == then)
}

/// What happens to a Runner who does not pay.
pub(super) fn otherwise(decision: &Decision) -> String {
    match decision.asked_by.map(|asked| asked.effect) {
        Some(Effect::UnlessRunnerPays { effects, .. }) => outcome(effects),
        _ => outcome(&[]),
    }
}
