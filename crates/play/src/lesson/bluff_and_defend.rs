//! Keeping the Runner out.

use icebreach_engine::{DecisionKind, Destination, ServerId, Side};

use super::{Info, Outcome, Step, at, earn, failed, holding, learned, server};
use crate::script::{Move, raids};
use crate::show::{Scene, Shown};

const PRIZE: &str = "offworld_office";
const TRAP: &str = "urtica_cipher";
const REMOTE: &str = "Server 1";

pub static INFO: Info = Info {
    word: "bluff-and-defend",
    title: "Bluff and defend",
    about: "Place ice, set a trap, stop the Runner",
    more: "The Runner can\u{2019}t see what you install. Make them pay for the wrong \
           guess.",
    side: Side::Corp,
    goal: "Score the winning agenda",
    first: "You have 4 agenda points and need 6. The Runner can get through your ice, and goes \
            for the card that was advanced most.",
    corp: &[
        PRIZE,
        "palisade",
        "whitespace",
        PRIZE,
        "tithe",
        "hedge_fund",
        TRAP,
        "seamless_launch",
        PRIZE,
        "diviner",
        "government_subsidy",
        "hedge_fund",
        "karuna",
        "hedge_fund",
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
        Move::Install("whitespace", Destination::Server(ServerId::Hq)),
        Move::Play("sure_gamble"),
        Move::Install("cleaver", Destination::Rig),
        Move::Draw,
        Move::Draw,
        Move::Advance(PRIZE),
        Move::Advance(PRIZE),
        Move::Advance(PRIZE),
        Move::Wait,
        Move::Advance(PRIZE),
        Move::Install(PRIZE, Destination::Server(ServerId::Remote(1))),
        Move::Install("tithe", Destination::Server(ServerId::Rd)),
        Move::Wait,
        Move::Advance(PRIZE),
        Move::Advance(PRIZE),
        Move::Advance(PRIZE),
        Move::Wait,
        Move::Advance(PRIZE),
        Move::Play("hedge_fund"),
        Move::Wait,
        Move::Wait,
    ],
    other: raids,
    step,
    outcome,
};

fn step(scene: &Scene) -> Option<Step> {
    let prompt = scene.prompt.as_ref()?;
    let offers = |start: &str| {
        let begins = |option: &Shown| option.label.starts_with(start);
        prompt.options.iter().any(begins)
    };
    if let Some(run) = &scene.run {
        let mut root = server(scene, &run.server)?.root.iter();
        if root.any(|card| card.name == Some(TRAP)) {
            return at(
                &run.server,
                "They took the bait",
                "Don\u{2019}t rez the trap. It goes off when they access it, so let them in.",
            );
        }
        return offers("Rez ").then(|| {
            at(
                &run.server,
                "Make them pay",
                "Ice they can break still costs them credits. Rez it if you can spare the money.",
            )
        })?;
    }
    if offers("Score ") {
        return at(
            REMOTE,
            "Score it",
            "That makes 6 points, and wins you the game.",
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
    let find = |name: &str| {
        let servers = scene.board.servers.iter();
        let mut roots =
            servers.flat_map(|server| server.root.iter().map(move |card| (server, card)));
        roots.find(|(_, card)| card.name == Some(name))
    };
    let Some((home, agenda)) = find(PRIZE) else {
        return holding(
            scene,
            PRIZE,
            "Install the agenda",
            "Drag it into Server 1, behind the ice. Don\u{2019}t advance it yet: that would tell \
             the Runner where to go.",
        );
    };
    let left = agenda.requirement? - agenda.advancement;
    // What can be done this turn: Seamless Launch is worth two.
    let launch = offers("Play Seamless Launch");
    let reach = scene.board.clicks + u32::from(launch);
    if left <= reach {
        if scene.board.credits == 0 {
            return earn("Advancing costs a credit too. Click your credits to gain 1.");
        }
        if launch && left >= 2 {
            return holding(
                scene,
                "seamless_launch",
                "Now finish it",
                "Seamless Launch puts 2 counters on the agenda at once. With two more clicks you \
                 can score it before the Runner gets another turn.",
            );
        }
        return at(
            &home.name,
            "Advance the agenda",
            format!("It needs {left} more, and you have the clicks for it this turn."),
        );
    }
    if let Some((there, trap)) = find(TRAP) {
        return if trap.advancement == 0 {
            at(
                &there.name,
                "Make it look like an agenda",
                "Click Urtica Cipher to advance it. Each counter also makes the trap worse.",
            )
        } else {
            at(
                &there.name,
                "The bait is set",
                "Advance it again if you like, or do something else. Leave the agenda alone until \
                 you can finish it in one turn.",
            )
        };
    }
    holding(
        scene,
        TRAP,
        "Set a trap",
        "Urtica Cipher does net damage to a Runner who accesses it. Drag it to an empty place, to \
         make a new server.",
    )
}

fn outcome(scene: &Scene) -> Option<Outcome> {
    if scene.ending.as_ref().is_some_and(|ending| ending.won) {
        return Some(if scene.board.scored.len() > 2 {
            learned(
                "You win",
                "The Runner only knows what you show them. Give them something to worry about, and \
                 score where they aren\u{2019}t looking.",
            )
        } else {
            learned(
                "You flatlined the Runner",
                "They had fewer cards in their grip than your trap did damage. That wins the game \
                 too.",
            )
        });
    }
    (!scene.stolen.is_empty()).then(|| {
        failed(
            "The Runner stole it",
            "They go for the card that was advanced most. Make that the trap.",
        )
    })
}
