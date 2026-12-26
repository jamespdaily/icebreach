//! Which icebreaker beats which ice.

use icebreach_engine::{DecisionKind, Destination, ServerId, Side};

use super::{Info, Outcome, Step, at, can_break, earn, holding, installed, learned};
use crate::script::{Move, rezzes};
use crate::show::Scene;

const PRIZE: &str = "offworld_office";
const REMOTE: &str = "Server 1";

/// What it costs to install Unity, and to get past both pieces of ice.
const UNITY: u32 = 3;
const BOTH: u32 = 5;

pub static INFO: Info = Info {
    word: "right-breaker",
    title: "The right breaker",
    about: "Barriers, code gates and sentries",
    more: "Most icebreakers beat one kind of ice. Look at what protects the server, \
           install the one that matches and raise its strength.",
    side: Side::Runner,
    goal: "Get past two kinds of ice in one run",
    first: "Fracters break barriers, decoders break code gates, killers break sentries.",
    corp: &[
        PRIZE,
        "palisade",
        "whitespace",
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
    runner: &["sure_gamble", "cleaver", "unity", "carmen", "sure_gamble"],
    before: &[
        Move::Install(PRIZE, Destination::NewRemote),
        Move::Install("palisade", Destination::Server(ServerId::Remote(1))),
        Move::Install("whitespace", Destination::Server(ServerId::Remote(1))),
        // The Runner finds out about the ice in front.
        Move::Play("sure_gamble"),
        Move::Run(ServerId::Remote(1)),
        Move::Install("cleaver", Destination::Rig),
        Move::Wait,
        Move::Wait,
        Move::Wait,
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
        if !run.encountering {
            return if kind != DecisionKind::JackOut {
                None
            } else if run.ahead > 0 {
                at(
                    REMOTE,
                    "One more piece of ice",
                    format!(
                        "You have {} credits left. You can jack out here, or carry on and see \
                         what it is.",
                        scene.credits
                    ),
                )
            } else {
                at(
                    REMOTE,
                    "You are past the ice",
                    "Continue to access the card.",
                )
            };
        }
        return match run.ice.as_ref()?.name {
            "whitespace" if can_break(scene) => at(
                REMOTE,
                "Break the code gate",
                "Unity is already stronger than Whitespace. Each subroutine takes 1 credit, and \
                 you can leave one unbroken if you can live with what it does.",
            ),
            "whitespace" => at(
                REMOTE,
                "Nothing to break it with",
                "Whitespace is a code gate. It takes 3 credits, and ends the run if that leaves \
                 you with 6 or fewer.",
            ),
            "palisade" if can_break(scene) => at(
                REMOTE,
                "This one is a barrier",
                "That is what Cleaver is for. It has to be as strong as the ice before it can \
                 break it: from 3 to 4 takes 2 credits here.",
            ),
            _ => at(
                REMOTE,
                "This one ends the run",
                "Palisade is a barrier, and breaking it takes 3 credits. Come back with more.",
            ),
        };
    }
    if kind != DecisionKind::Action {
        return None;
    }
    let needed = BOTH + if installed(scene, "unity") { 0 } else { UNITY };
    if scene.credits < needed {
        let sure = "Sure Gamble costs 5 credits and gives you 9. You will need some to break ice.";
        let gamble = (scene.credits >= 5)
            .then(|| holding(scene, "sure_gamble", "Get money first", sure))
            .flatten();
        return gamble.or_else(|| {
            earn("You need more to break what is in Server 1. Click your credits to gain 1.")
        });
    }
    if installed(scene, "unity") {
        return at(
            REMOTE,
            "Run on it",
            "Unity can deal with Whitespace. You still don\u{2019}t know what is behind it, but \
             Cleaver is ready if that is a barrier.",
        );
    }
    holding(
        scene,
        "unity",
        "Which one breaks a code gate?",
        "Whitespace, in front of Server 1, is a code gate. Unity is a decoder, so it breaks \
         those. Carmen is a killer, for sentries. Install Unity.",
    )
}

fn outcome(scene: &Scene) -> Option<Outcome> {
    scene.stolen.contains(&PRIZE).then(|| {
        learned(
            "The right tool for each",
            "With a fracter, a decoder and a killer you can get through almost any ice, as long \
             as you can pay for it.",
        )
    })
}
