//! What the player is offered and asked when they play the Corp, and where they
//! are asked at all.

use icebreach_engine::ability::{Constant, Do, Effect, Price, Trigger};
use icebreach_engine::{
    Ability, CardDef, CardType, Choice, Condition, Counter, Decision, DecisionKind, Destination,
    Game, InstalledView, ObjectId, ServerId, Side, View, WinReason,
};

use super::{Offer, costs, defences, find, goes_on, ice_place, is_between, is_ice, picks_to};
use crate::plan;
use crate::reading;
use crate::show::{self, Ending, Shown, Spot};
use crate::text::{self, count};

const YOU: Side = Side::Corp;

/// Where the game stands when the Corp could rez, score or use something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moment {
    /// Before the Corp's turn formally begins, while cards can still be rezzed in
    /// time for it [5.6.1b].
    BeforeTurn,
    /// The Runner approaches ice that is not rezzed.
    AtIce(ObjectId),
    /// The Runner is past all the ice and gets into this server next.
    AtServer(ServerId),
    Other,
}

impl Moment {
    /// `begun` is the last turn that has formally begun.
    fn of(game: &Game, begun: u32) -> Option<Self> {
        if !is_between(game, YOU) {
            return None;
        }
        let view = game.view(YOU);
        let Some(run) = &view.run else {
            let before = view.active == YOU && begun < view.turn;
            return Some(if before {
                Self::BeforeTurn
            } else {
                Self::Other
            });
        };
        Some(match run.ice {
            _ if run.encounter.is_some() => Self::Other,
            Some(ice) => match installed(&view, ice) {
                Some(ice) if !ice.faceup => Self::AtIce(ice.card.id),
                _ => Self::Other,
            },
            None if run.ice_ahead == 0 && !run.successful => Self::AtServer(run.server),
            None => Self::Other,
        })
    }
}

/// Whether to ask the player what to use here. They are left alone unless there
/// is something they may well want to do now, and could not do later.
pub fn stops_at(game: &Game, begun: u32, let_in: bool) -> bool {
    let (Some(moment), Some(decision)) = (Moment::of(game, begun), game.decision()) else {
        return false;
    };
    let view = game.view(YOU);
    let in_time = |choice: &Choice| match (moment, *choice) {
        (Moment::BeforeTurn, choice) => rezzed(choice)
            .and_then(|card| find(&view, card))
            .is_some_and(works_from_the_start),
        (Moment::AtIce(ice), choice) => rezzed(choice) == Some(ice),
        (Moment::AtServer(server), choice) if !let_in => match choice {
            Choice::UsePaid { card, ability } => {
                let ability = find(&view, card).and_then(|def| def.abilities.get(ability));
                ability.is_some_and(is_about_runs)
            }
            choice => rezzed(choice).is_some_and(|card| is_at(&view, server, card)),
        },
        _ => false,
    };
    decision.options.iter().any(in_time)
}

/// Whether passing here lets the Runner into the server.
pub fn is_letting_in(game: &Game) -> bool {
    matches!(Moment::of(game, u32::MAX), Some(Moment::AtServer(_)))
}

/// The card this rezzes.
const fn rezzed(choice: Choice) -> Option<ObjectId> {
    match choice {
        Choice::Rez(card) | Choice::RezWith { card, .. } => Some(card),
        _ => None,
    }
}

/// Whether a card has to be rezzed before a turn begins to be of use in it.
fn works_from_the_start(def: &CardDef) -> bool {
    let recurring = |constant: &Constant| matches!(constant, Constant::Recurring(_));
    reading::triggers(def).any(|trigger| *trigger == Trigger::TurnBegan)
        || def.constants().any(recurring)
}

/// Whether an ability is for stopping or redirecting a run.
fn is_about_runs(ability: &Ability) -> bool {
    let Ability::Paid {
        effects, only_if, ..
    } = ability
    else {
        return false;
    };
    let during_a_run = matches!(
        only_if,
        Some(Condition::Running | Condition::RunHere | Condition::RunElsewhere)
    );
    let mut all = effects.iter().flat_map(Effect::all);
    during_a_run || all.any(|effect| matches!(effect, Effect::EndRun | Effect::MoveRunner(_)))
}

fn installed(view: &View, id: ObjectId) -> Option<&InstalledView> {
    let servers = view.servers.iter();
    let mut cards = servers.flat_map(|server| server.ice.iter().chain(&server.root));
    cards.find(|installed| installed.card.id == id)
}

/// Whether a card is in or in front of a server.
fn is_at(view: &View, server: ServerId, card: ObjectId) -> bool {
    let mut servers = view.servers.iter().filter(|it| it.id == server);
    servers.any(|server| {
        let mut cards = server.ice.iter().chain(&server.root);
        cards.any(|installed| installed.card.id == card)
    })
}

pub fn offers(game: &Game, begun: u32) -> Vec<Offer> {
    let Some(decision) = game.decision() else {
        return Vec::new();
    };
    let view = game.view(YOU);
    let moment = Moment::of(game, begun);
    let offer = |choice: &Choice| {
        let shown = match (choice, moment) {
            (Choice::Pass, Some(moment)) => letting_go(moment),
            _ => describe(&view, decision, *choice),
        };
        Offer {
            shown: Shown {
                costs: costs(game, *choice),
                goes_on: goes_on(*choice),
                ..shown
            },
            choices: vec![*choice],
            in_window: false,
            leaves_run: false,
        }
    };
    let mut offers: Vec<Offer> = decision.options.iter().map(offer).collect();
    if moment.is_some() && view.run.is_some() {
        offers.push(Offer {
            shown: Shown {
                goes_on: true,
                ..plain(
                    "step",
                    "No more stops this run",
                    "Nothing else of yours is used until the run ends.",
                )
            },
            choices: vec![Choice::Pass],
            in_window: false,
            leaves_run: true,
        });
    }
    offers
}

/// Using nothing at one of these moments.
fn letting_go(moment: Moment) -> Shown {
    match moment {
        Moment::BeforeTurn => plain("step", "Begin your turn", ""),
        Moment::AtIce(_) => plain("step", "Let them pass", "The ice stays unrezzed."),
        Moment::AtServer(_) => plain("step", "Let them in", ""),
        Moment::Other => plain("step", "Not now", ""),
    }
}

fn plain(group: &'static str, label: &str, detail: &str) -> Shown {
    Shown {
        group,
        label: label.to_owned(),
        detail: detail.to_owned(),
        ..Shown::default()
    }
}

/// What a choice is called. What is the same for both sides is only told to the
/// Corp in its own words.
pub fn describe(view: &View, decision: &Decision, choice: Choice) -> Shown {
    let kind = decision.kind;
    let title = |card| {
        find(view, card)
            .map_or("a hidden card", |def| def.title)
            .to_owned()
    };
    let about = |group, card: ObjectId, label: String| Shown {
        card: Some(show::id(card)),
        ..plain(group, &label, "")
    };
    match choice {
        // These are written to whoever picks them.
        Choice::Option(_) => super::describe(view, decision, choice),
        Choice::Mulligan => plain(
            "step",
            "Mulligan",
            "Shuffle HQ into R&D and draw 5 new cards. You must keep them.",
        ),
        Choice::Install { card, at } => install(view, card, at, false),
        Choice::InstallFaceup { card, at } => install(view, card, at, true),
        Choice::Purge => plain("basic", "Purge virus counters", &viruses(view)),
        Choice::Advance(card) => Shown {
            detail: progress(view, card),
            ..about("rig", card, format!("Advance {}", title(card)))
        },
        Choice::TrashResource(card) => about("rig", card, format!("Trash {}", title(card))),
        Choice::Rez(card) => Shown {
            detail: where_it_is(view, card),
            ..about("rig", card, format!("Rez {}", title(card)))
        },
        Choice::RezWith { card, cost } => Shown {
            detail: format!("You also {}.", text::cost(cost)),
            ..about("rig", card, format!("Rez {}", title(card)))
        },
        Choice::Score(card) => Shown {
            detail: worth(find(view, card)),
            ..about("rig", card, format!("Score {}", title(card)))
        },
        Choice::Forfeit(card) => about("step", card, format!("Forfeit {}", title(card))),
        Choice::Resolve { card, subroutine } => {
            let subroutines = installed(view, card)
                .and_then(|installed| show::ice(view, installed))
                .map(|ice| ice.subroutines)
                .or_else(|| Some(show::printed(YOU, find(view, card)?)));
            let text = subroutines.and_then(|all| all.into_iter().nth(subroutine));
            let (main, more) = text.unwrap_or_default();
            Shown {
                detail: [format!("On {}", title(card)), more]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(": "),
                ..about("step", card, main)
            }
        }
        Choice::RemoveTags(tags) => plain(
            "step",
            &format!("Remove {}", count(tags as usize, "tag")),
            "",
        ),
        Choice::Bid(0) => plain("step", spending(kind, "nothing").trim(), ""),
        Choice::Bid(credits) => {
            let credits = count(credits as usize, "credit");
            plain("step", &spending(kind, &credits), "")
        }
        Choice::Pay(cost) => plain("step", &text::sentence(&text::cost(cost)), ""),
        Choice::Server(server) => Shown {
            server: Some(text::server(server)),
            detail: defences(view, server),
            ..plain("step", &text::server(server), "")
        },
        Choice::Target(card) if installed(view, card).is_some() && !is_ice(view, card) => Shown {
            detail: where_it_is(view, card),
            ..about("step", card, title(card))
        },
        Choice::Trash(card) => Shown {
            detail: where_it_is(view, card),
            ..about("step", card, format!("Trash {}", title(card)))
        },
        Choice::Done if kind == DecisionKind::MakeRoom => plain("step", "Trash nothing more", ""),
        Choice::Pass if matches!(kind, DecisionKind::PreventDamage(..)) => {
            plain("step", "Let it happen", "")
        }
        Choice::Pass if kind == DecisionKind::Pay => plain("step", "Don't pay", ""),
        Choice::Pass if kind == DecisionKind::Rez => plain("step", "Don't rez it", ""),
        Choice::Pass if kind == DecisionKind::Score => plain("step", "Don't score it", ""),
        Choice::Pass if kind == DecisionKind::Subroutine => {
            plain("step", "Resolve none of them", "")
        }
        Choice::Pass => {
            let shown = super::describe(view, decision, choice);
            if shown.label == "Carry on" {
                plain("step", "None of them", "")
            } else {
                shown
            }
        }
        _ => {
            let shown = super::describe(view, decision, choice);
            Shown {
                label: text::told_to(YOU, &shown.label),
                detail: text::told_to(YOU, &shown.detail),
                ..shown
            }
        }
    }
}

fn spending(kind: DecisionKind, credits: &str) -> String {
    match kind {
        DecisionKind::Trace { .. } => format!("Spend {credits}"),
        DecisionKind::PayAsMany => format!("Pay {credits}"),
        _ => format!("Bid {credits}"),
    }
}

fn install(view: &View, card: ObjectId, at: Destination, faceup: bool) -> Shown {
    let def = find(view, card);
    let title = def.map_or("a hidden card", |def| def.title);
    let ice = def.is_some_and(CardDef::is_ice);
    let (server, place) = match at {
        Destination::Server(server) => {
            let server = text::server(server);
            let place = if ice {
                format!("protecting {server}")
            } else {
                format!("in {server}")
            };
            (Some(server), place)
        }
        _ if ice => (None, "protecting a new server".to_owned()),
        _ => (None, "in a new server".to_owned()),
    };
    let faceup = if faceup { "faceup " } else { "" };
    let replaced = match at {
        Destination::Server(server) if !ice => def.and_then(|def| replaced(view, server, def)),
        _ => None,
    };
    Shown {
        card: Some(show::id(card)),
        at: Some(Spot { server, ice }),
        ..plain(
            "hand",
            &format!("Install {title} {faceup}{place}"),
            &replaced.map_or_else(String::new, |old| {
                format!("{} there is trashed.", old.title)
            }),
        )
    }
}

/// The card this one takes the place of in the root of a server, if there can
/// only be one of them [8.5.6].
fn replaced(view: &View, server: ServerId, new: &CardDef) -> Option<&'static CardDef> {
    let alone = |def: &CardDef| {
        matches!(
            def.card_type,
            CardType::Agenda { .. } | CardType::Asset { .. }
        )
    };
    let server = view.servers.iter().find(|it| it.id == server)?;
    let known = server.root.iter().filter_map(|card| card.card.known);
    let mut others = known.map(|card| card.def).filter(|def| alone(def));
    others.next().filter(|_| alone(new))
}

/// How far a card has been advanced, and how far it has to be.
fn progress(view: &View, id: ObjectId) -> String {
    let Some(card) = installed(view, id) else {
        return String::new();
    };
    let counters = card.counters[Counter::Advancement];
    match card.requirement {
        Some(needed) => format!("{counters} of {needed} so far."),
        None => match counters {
            0 => String::new(),
            counters => format!("{} so far.", count(counters as usize, "counter")),
        },
    }
}

fn worth(def: Option<&CardDef>) -> String {
    match def.map(|def| &def.card_type) {
        Some(CardType::Agenda { points, .. }) => {
            format!("Worth {}.", count(*points as usize, "point"))
        }
        _ => String::new(),
    }
}

fn viruses(view: &View) -> String {
    let servers = view.servers.iter();
    let theirs = servers.flat_map(|server| server.ice.iter().chain(&server.root));
    let all = theirs
        .chain(&view.rig)
        .map(|card| card.counters[Counter::Virus]);
    match all.sum::<u32>() {
        0 => "There are none.".to_owned(),
        viruses => format!("There are {viruses}."),
    }
}

/// Which server a card is in or in front of.
fn where_it_is(view: &View, id: ObjectId) -> String {
    let at_ice = view.run.as_ref().is_some_and(|run| run.ice == Some(id));
    if at_ice {
        return "The Runner is approaching it.".to_owned();
    }
    if is_ice(view, id) {
        let place = ice_place(view, id);
        let place = place.split_once(", ").map_or("", |(_, place)| place);
        return format!("{}.", text::sentence(place));
    }
    let mut servers = view.servers.iter();
    let server = servers.find(|server| server.root.iter().any(|card| card.card.id == id));
    server.map_or_else(String::new, |server| {
        format!("In {}.", text::server(server.id))
    })
}

/// What the player is asked, and more about it. `begun` is the last turn that has
/// formally begun.
pub fn question(game: &Game, view: &View, begun: u32) -> (String, String) {
    let Some(decision) = game.decision() else {
        return Default::default();
    };
    let ask = |title: &str, detail: String| (title.to_owned(), detail);
    let from_asker = || {
        let title = decision.asked_by.map_or("", |asked| asked.card.def.title);
        match title.split(':').next().unwrap_or(title) {
            "" => String::new(),
            card => format!("{}.", card.trim_end_matches(['!', '.'])),
        }
    };
    let effect = decision.asked_by.map(|asked| asked.effect);
    if let Some(moment) = Moment::of(game, begun) {
        return match moment {
            Moment::BeforeTurn => ask(
                "Before your turn begins",
                "What you rez now is in time for it.".to_owned(),
            ),
            Moment::AtIce(ice) => {
                let title = find(view, ice).map_or("your ice", |def| def.title);
                let broken = could_break(game, view, ice);
                let detail = format!("{broken} {}", runner_has(view));
                ask(&format!("Rez {title}?"), detail.trim().to_owned())
            }
            Moment::AtServer(server) => ask(
                &format!("The Runner is about to get into {}", text::server(server)),
                "This is your last chance to rez or use something first.".to_owned(),
            ),
            Moment::Other => ask("Use something?", String::new()),
        };
    }
    match decision.kind {
        DecisionKind::Action => ask(
            &match view.own.clicks {
                1 => "Last click".to_owned(),
                clicks => format!("{clicks} clicks left"),
            },
            String::new(),
        ),
        DecisionKind::Mulligan => ask(
            "Your opening hand",
            "Keep it, or take your one mulligan.".to_owned(),
        ),
        DecisionKind::Discard => {
            let keep = usize::try_from(view.own.maximum_hand_size).unwrap_or(0);
            ask(
                &format!("Discard down to {keep}"),
                format!(
                    "Choose {} more from HQ. They go to Archives facedown.",
                    decision.options.len().saturating_sub(keep)
                ),
            )
        }
        DecisionKind::EndTurn => ask(
            "No clicks left",
            "Once you end your turn, nothing can be taken back.".to_owned(),
        ),
        DecisionKind::PreventDamage(kind, damage) => ask(
            &format!("Prevent {} damage?", text::kind_of_damage(kind)),
            format!("The Runner is about to suffer {damage}."),
        ),
        DecisionKind::Bid => {
            let detail = match effect {
                Some(Effect::Psi { differ, same }) => {
                    let [same, differ] =
                        [same, differ].map(|then| text::told_to(YOU, &super::if_any(then)));
                    format!("If the bids match, {same}. If they differ, {differ}.")
                }
                _ => String::new(),
            };
            ask("Bid credits in secret", detail)
        }
        DecisionKind::MakeRoom => ask(
            "Trash something to make room?",
            "Each piece of ice there makes a new one cost 1 credit more.".to_owned(),
        ),
        DecisionKind::TrashFromHand => ask("Trash a card", "Choose it from HQ.".to_owned()),
        DecisionKind::Rez => ask("Rez a card?", from_asker()),
        DecisionKind::Score => ask("Score an agenda?", from_asker()),
        DecisionKind::Subroutine => ask("Resolve which subroutine?", from_asker()),
        DecisionKind::Tags => ask("Remove how many tags?", from_asker()),
        DecisionKind::Forfeit => ask(
            "Forfeit which agenda?",
            "It is part of the price.".to_owned(),
        ),
        DecisionKind::Root => ask("Move it to which server?", from_asker()),
        DecisionKind::PayAsMany => ask("Pay how many credits?", from_asker()),
        DecisionKind::Name => ask("Name a card", from_asker()),
        DecisionKind::Option => ask("Choose one", from_asker()),
        DecisionKind::Pay => ask("Pay for it?", from_asker()),
        DecisionKind::Search => ask(
            "Search R&D",
            "Choose a card to take. R&D is then shuffled.".to_owned(),
        ),
        DecisionKind::Install => {
            let detail = match effect {
                Some(Effect::Install(install)) => match install.price {
                    Price::Free | Price::NoCredits => "You pay nothing.",
                    _ => "",
                },
                _ => "",
            };
            let detail = format!("{} {detail}", from_asker());
            ask("Install a card?", detail.trim().to_owned())
        }
        DecisionKind::Trace { own, other } => ask(
            "Spend credits on the trace",
            format!(
                "Its strength is {own}, and the Runner's link is {other}. {} They can still \
                 spend credits on their link.",
                runner_has(view)
            ),
        ),
        DecisionKind::Target if effect.is_none() => ask("Choose a card", String::new()),
        DecisionKind::Target if picks_to(decision, Do::Swap) => {
            ask("Swap two pieces of ice", "Choose both of them.".to_owned())
        }
        DecisionKind::Target => match effect {
            Some(Effect::Pick(pick)) => {
                let what = text::told_to(YOU, &text::sentence(&text::picking(pick, YOU)));
                let mark = if decision.options.contains(&Choice::Pass) {
                    "?"
                } else {
                    ""
                };
                let detail = match (pick.at_most, pick.at_least) {
                    (1, _) => from_asker(),
                    (most, least) if most == least => {
                        format!("{} This happens {most} times.", from_asker())
                    }
                    (usize::MAX, _) => format!("{} You may pick any number.", from_asker()),
                    (most, _) => format!("{} You may pick {most} of them.", from_asker()),
                };
                ask(&format!("{what}{mark}"), detail.trim().to_owned())
            }
            _ => ask("Choose a card", from_asker()),
        },
        _ => {
            let (title, detail) = super::question(game, view);
            (text::told_to(YOU, &title), text::told_to(YOU, &detail))
        }
    }
}

/// What it would take the Runner to break this ice with what they have installed.
fn could_break(game: &Game, view: &View, ice: ObjectId) -> String {
    let Some(plan) = plan::if_rezzed(game, ice) else {
        return String::new();
    };
    let Some(plan) = plan else {
        return "They can\u{2019}t break all of it now.".to_owned();
    };
    let using = plan.using.iter();
    let with: Vec<_> = using
        .filter_map(|(card, _)| find(view, *card))
        .map(|def| def.title)
        .collect();
    let costs: Vec<_> = super::plan_costs(&plan)
        .into_iter()
        .map(|(amount, unit)| match unit {
            "virus" => count(amount as usize, "virus counter"),
            unit => count(amount as usize, unit),
        })
        .collect();
    let costs: Vec<_> = costs.iter().map(String::as_str).collect();
    let who = if with.is_empty() {
        "They".to_owned()
    } else {
        show::list(&with)
    };
    format!("{who} can break it for {}.", show::list(&costs))
}

/// What the Runner has to spend.
fn runner_has(view: &View) -> String {
    let credits = count(view.funds as usize, "credit");
    format!("The Runner has {credits}.")
}

pub fn ending(game: &Game) -> Option<Ending> {
    let outcome = game.outcome()?;
    let won = outcome.winner == YOU;
    let view = game.view(YOU);
    let taken = |cards: &[icebreach_engine::Card]| {
        let titles: Vec<_> = cards.iter().map(|card| card.def.title).collect();
        show::list(&titles)
    };
    let (title, detail) = match (won, outcome.reason) {
        (true, WinReason::Flatlined) => (
            "Runner flatlined",
            "They took more damage than they had cards in their grip. You win.".to_owned(),
        ),
        (true, WinReason::BoreholeEmptied) => (
            "You win",
            "Superdeep Borehole broke through before anyone could stop it.".to_owned(),
        ),
        (true, _) => (
            "You win",
            format!("You scored {}.", taken(&view.own.score_area)),
        ),
        (false, WinReason::CorpDeckedOut) => (
            "R&D is empty",
            "You had to draw a card and had none left.".to_owned(),
        ),
        (false, WinReason::Assassinations) => (
            "The Runner wins",
            "Three times they got to someone you could not do without.".to_owned(),
        ),
        (false, _) => (
            "The Runner wins",
            format!("They stole {}.", taken(&view.opponent.score_area)),
        ),
    };
    Some(Ending { won, title, detail })
}
