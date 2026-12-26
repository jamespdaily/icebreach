//! Scoring as the Corp.

use icebreach_engine::{DecisionKind, Side};

use super::{Info, Outcome, Step, at, earn, failed, holding, learned, server};
use crate::script::raids;
use crate::show::{Scene, ServerShown};

const PRIZE: &str = "offworld_office";
const REMOTE: &str = "Server 1";

pub static INFO: Info = Info {
    word: "build-and-score",
    title: "Build and score",
    about: "Install, advance and score an agenda",
    more: "Take the other side. Build a remote server, protect it, and advance an \
           agenda in it until you can score.",
    side: Side::Corp,
    goal: "Score an agenda",
    first: "Install it, advance it, and keep the Runner out until it is done.",
    corp: &[
        PRIZE,
        "palisade",
        "hedge_fund",
        "seamless_launch",
        "tithe",
        "whitespace",
        "hedge_fund",
        "government_subsidy",
        "karuna",
        "palisade",
        "hedge_fund",
        "diviner",
    ],
    runner: &[
        "sure_gamble",
        "smartware_distributor",
        "creative_commission",
        "telework_contract",
        "vrcation",
    ],
    before: &[],
    other: raids,
    step,
    outcome,
};

fn step(scene: &Scene) -> Option<Step> {
    let prompt = scene.prompt.as_ref()?;
    let remote = server(scene, REMOTE);
    if scene.run.is_some() {
        let rez = prompt
            .options
            .iter()
            .any(|option| option.label.starts_with("Rez "));
        return if rez {
            at(
                REMOTE,
                "The Runner is here. Rez your ice",
                "Your ice does nothing while it is facedown. Pay for it now, and it ends the run.",
            )
        } else {
            None
        };
    }
    let score = |label: &str| label.starts_with("Score ");
    if prompt.options.iter().any(|option| score(&option.label)) {
        return at(
            REMOTE,
            "Score it",
            "It has all the advancement counters it needs. Take your points.",
        );
    }
    if prompt.kind == DecisionKind::Target {
        return at(
            REMOTE,
            "Put them on the agenda",
            "Click Offworld Office. The counters do nothing for ice.",
        );
    }
    if prompt.kind != DecisionKind::Action {
        return None;
    }
    let guarded = |server: &&ServerShown| !server.ice.is_empty();
    let Some(remote) = remote.filter(guarded) else {
        return holding(
            scene,
            "hedge_fund",
            "Start with money",
            "Hedge Fund costs 5 credits and gives you 9. Click it to play it.",
        )
        .filter(|_| scene.board.clicks == 3 && scene.board.credits >= 5)
        .or_else(|| {
            holding(
                scene,
                "palisade",
                "Build a remote server",
                "Agendas are scored in remote servers. Drag this ice to an empty place, to protect \
                 a new one.",
            )
        });
    };
    let Some(agenda) = remote.root.iter().find(|card| card.name == Some(PRIZE)) else {
        return holding(
            scene,
            PRIZE,
            "Install the agenda behind it",
            "Drag it into Server 1. The Runner sees that a card is there, but not which.",
        );
    };
    let left = agenda.requirement? - agenda.advancement;
    if scene.board.credits == 0 {
        return earn("Advancing costs a credit too. Click your credits to gain 1.");
    }
    // It can do nothing for what was installed this turn.
    if left >= 2
        && scene.board.clicks == 3
        && let Some(step) = holding(
            scene,
            "seamless_launch",
            "Two for the price of one",
            "Seamless Launch puts 2 advancement counters on a card for 1 [click] and 1 credit.",
        )
    {
        return Some(step);
    }
    at(
        REMOTE,
        "Advance the agenda",
        format!(
            "Click Offworld Office to advance it, for 1 credit and a click. It needs {left} more \
             to be scored.",
        ),
    )
}

fn outcome(scene: &Scene) -> Option<Outcome> {
    if !scene.board.scored.is_empty() {
        return Some(learned(
            "You scored an agenda",
            "Offworld Office is worth 2 agenda points, and gives you 7 credits. Every turn it \
             lies in a server is a turn the Runner can come for it.",
        ));
    }
    (!scene.stolen.is_empty()).then(|| {
        failed(
            "The Runner stole it",
            "An agenda needs ice in front of it, and credits to rez that with.",
        )
    })
}
