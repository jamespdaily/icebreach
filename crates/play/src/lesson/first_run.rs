//! Stealing an agenda from an unprotected server.

use icebreach_engine::{DecisionKind, Destination, ServerId, Side};

use super::{Beside, Info, Outcome, Step, at, hint, learned};
use crate::script::{Move, waits};
use crate::show::{Prompt, Scene, Shown};
use crate::text;

/// The agenda to steal, and where it is.
const PRIZE: &str = "superconducting_hub";
const REMOTE: ServerId = ServerId::Remote(1);

pub static INFO: Info = Info {
    word: "first-run",
    title: "Your first run",
    about: "Run a server, access a card, steal an agenda",
    more: "The Corp has installed an agenda and left it unprotected. Run on it \
           and steal it before anyone notices.",
    side: Side::Runner,
    goal: "Steal the agenda in Server 1",
    first: "The Corp wins by scoring agendas. You win by stealing them.",
    // Nothing but the one agenda can be stolen for a long time.
    corp: &[
        "palisade",
        "whitespace",
        PRIZE,
        "hedge_fund",
        "government_subsidy",
        "hedge_fund",
        "seamless_launch",
        "tithe",
        "hedge_fund",
        "karuna",
        "government_subsidy",
        "diviner",
        "palisade",
    ],
    runner: &[
        "sure_gamble",
        "cleaver",
        "smartware_distributor",
        "creative_commission",
        "telework_contract",
    ],
    before: &[
        Move::Install("palisade", Destination::Server(ServerId::Hq)),
        Move::Install("whitespace", Destination::Server(ServerId::Rd)),
        Move::Install(PRIZE, Destination::NewRemote),
    ],
    other: waits,
    step,
    outcome,
};

fn step(scene: &Scene, prompt: &Prompt) -> Option<Step> {
    if let Some(run) = &scene.run {
        if prompt.kind != DecisionKind::JackOut {
            return None;
        }
        if run.server == REMOTE {
            return at(
                REMOTE,
                "Breach the server",
                "Nothing is in your way. Continue to get in and access the card there. If it \
                 is an agenda, you steal it.",
            );
        }
        let text = format!(
            "You are running on {}. Have a look, or jack out and run on {}.",
            text::server(run.server),
            text::server(REMOTE)
        );
        return at(REMOTE, "The agenda is here", text);
    }
    let can_run = |option: &Shown| option.server == Some(REMOTE);
    prompt.options.iter().any(can_run).then(|| Step {
        beside: Beside::Server(REMOTE),
        hints: vec![
            hint(
                "Run on this server",
                "The Corp hides its agendas in servers. It left no ice in front of this one. \
                 Click it to run.",
            ),
            hint(
                "A run costs 1 [click]",
                "You get four clicks each turn, for runs and everything else.",
            ),
        ],
    })
}

fn outcome(scene: &Scene) -> Option<Outcome> {
    scene.stolen.contains(&PRIZE).then(|| {
        let text = format!(
            "Superconducting Hub is worth 1 agenda point. Get to {} before the Corp does and \
             you win.",
            scene.points_to_win
        );
        learned("You stole an agenda", text)
    })
}
