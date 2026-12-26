//! Getting past ice.

use icebreach_engine::{DecisionKind, Destination, ServerId, Side};

use super::{Info, Outcome, Step, at, can_break, earn, holding, installed, learned, server};
use crate::script::{Move, rezzes};
use crate::show::Scene;

const PRIZE: &str = "offworld_office";
const REMOTE: &str = "Server 1";

/// What it costs to install Cleaver, and to get it through Palisade.
const CLEAVER: u32 = 3;
const PALISADE: u32 = 3;

pub static INFO: Info = Info {
    word: "ice",
    title: "Ice",
    about: "Rezzing, subroutines and your first icebreaker",
    more: "The Corp protects its servers with ice. See what it does to you, then \
           install an icebreaker and pay your way through.",
    side: Side::Runner,
    goal: "Get past the ice and steal the agenda",
    first: "The Corp installs ice facedown and pays to rez it when you run into it.",
    corp: &[
        PRIZE,
        "palisade",
        "hedge_fund",
        "government_subsidy",
        "seamless_launch",
        "hedge_fund",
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
        Move::Install(PRIZE, Destination::NewRemote),
        Move::Install("palisade", Destination::Server(ServerId::Remote(1))),
        Move::Wait,
    ],
    other: rezzes,
    step,
    outcome,
};

fn step(scene: &Scene) -> Option<Step> {
    let kind = scene.prompt.as_ref()?.kind;
    if let Some(run) = &scene.run {
        if run.server != REMOTE {
            return None;
        }
        return if run.encountering && installed(scene, "cleaver") {
            if can_break(scene) {
                at(
                    REMOTE,
                    "Break the subroutine",
                    "Cleaver has strength 3 and Palisade has 4 here. Pay 2 credits to raise \
                     Cleaver and 1 to break. A broken subroutine does nothing.",
                )
            } else {
                at(
                    REMOTE,
                    "You can\u{2019}t pay for it",
                    format!("Getting past Palisade takes {PALISADE} credits. It ends the run."),
                )
            }
        } else if run.encountering {
            at(
                REMOTE,
                "This is ice",
                "The Corp paid to rez Palisade. Its one subroutine ends the run, and you have \
                 nothing to break it with. You lose nothing but the click.",
            )
        } else if kind == DecisionKind::JackOut {
            at(
                REMOTE,
                "You are past the ice",
                "Nothing else is in your way. Continue to access the card.",
            )
        } else {
            None
        };
    }
    if kind != DecisionKind::Action {
        return None;
    }
    let ice = server(scene, REMOTE)?.ice.first()?;
    if !ice.faceup {
        return at(
            REMOTE,
            "Something protects this server",
            "That card is ice. You can\u{2019}t see which until you run into it. Run on the \
             server and find out.",
        );
    }
    let needed = PALISADE
        + if installed(scene, "cleaver") {
            0
        } else {
            CLEAVER
        };
    if scene.credits < needed {
        let short = "You have {} credits. Installing Cleaver and breaking Palisade takes";
        let money = "Sure Gamble costs 5 credits and gives you 9.";
        let first = format!(
            "{} {needed}.",
            short.replace("{}", &scene.credits.to_string())
        );
        if scene.credits >= 5
            && let Some(step) = holding(
                scene,
                "sure_gamble",
                "Get money first",
                format!("{first} {money} Click it to play it."),
            )
        {
            return Some(step);
        }
        return earn(format!(
            "Getting past Palisade takes {needed} credits in all. Click your credits to gain 1."
        ));
    }
    if installed(scene, "cleaver") {
        return at(
            REMOTE,
            "Run again",
            "Cleaver breaks barriers, and Palisade is one. Now you can pay your way through.",
        );
    }
    holding(
        scene,
        "cleaver",
        "Install an icebreaker",
        "Palisade is a barrier, and Cleaver breaks barriers. It costs 3 credits, and stays in \
         your rig for the rest of the game.",
    )
}

fn outcome(scene: &Scene) -> Option<Outcome> {
    scene.stolen.contains(&PRIZE).then(|| {
        learned(
            "You broke through",
            "Offworld Office is worth 2 agenda points. The Corp paid for its ice once. You pay \
             every time you break it, so choose your runs.",
        )
    })
}
