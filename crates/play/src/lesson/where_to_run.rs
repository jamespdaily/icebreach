//! Where agendas are likely to be.

use icebreach_engine::{Choice, DecisionKind, Destination, Game, ServerId, Side};

use super::{Info, Outcome, Step, at, learned};
use crate::corp;
use crate::script::{Move, waits};
use crate::show::{Prompt, Scene};
use crate::text::count;

pub static INFO: Info = Info {
    word: "where-to-run",
    title: "Where to run",
    about: "HQ, R&D or a remote server: win a short game",
    more: "Agendas can be in HQ, in R&D or in a remote server. Work out where they \
           are and win from two points away.",
    side: Side::Runner,
    goal: "Win the game",
    first: "You have 4 agenda points and need 6. The Corp fights back in this one.",
    corp: &[
        "offworld_office",
        "palisade",
        "whitespace",
        "hedge_fund",
        "urtica_cipher",
        "offworld_office",
        "send_a_message",
        "nico_campaign",
        "tithe",
        "offworld_office",
        "karuna",
    ],
    runner: &[
        "sure_gamble",
        "cleaver",
        "unity",
        "telework_contract",
        "jailbreak",
        "sure_gamble",
        "carmen",
        "overclock",
        "creative_commission",
    ],
    before: &[
        Move::Install("offworld_office", Destination::NewRemote),
        Move::Install("palisade", Destination::Server(ServerId::Hq)),
        Move::Install("whitespace", Destination::Server(ServerId::Rd)),
        Move::Run(ServerId::Remote(1)),
        Move::Play("sure_gamble"),
        Move::Install("cleaver", Destination::Rig),
        Move::Draw,
        Move::Install("offworld_office", Destination::NewRemote),
        Move::Play("hedge_fund"),
        Move::Wait,
        Move::Run(ServerId::Remote(2)),
        Move::Play("sure_gamble"),
        Move::Install("unity", Destination::Rig),
        Move::Draw,
        Move::Install("urtica_cipher", Destination::NewRemote),
        Move::Advance("urtica_cipher"),
        Move::Wait,
    ],
    other,
    step,
    outcome,
};

fn other(game: &Game) -> Choice {
    corp::answer(game).unwrap_or_else(|| waits(game))
}

fn step(scene: &Scene, prompt: &Prompt) -> Option<Step> {
    if scene.run.is_some() || prompt.kind != DecisionKind::Action {
        return None;
    }
    // Once a turn, before anything is spent.
    if scene.clicks == 4 {
        return at(
            ServerId::Hq,
            "Where are the agendas?",
            format!(
                "HQ is the Corp\u{2019}s hand: you access a random card. R&D is its deck: you access \
                 the top card. Agendas are scored in remote servers. Breaking ice costs money, and \
                 you have {}.",
                count(scene.credits as usize, "credit"),
            ),
        );
    }
    let servers = scene.board.servers.iter();
    let mut advanced = servers.filter(|server| {
        let mut root = server.root.iter();
        server.id.is_remote() && root.any(|card| card.name.is_none() && card.advancement > 0)
    });
    let server = advanced.next()?;
    at(
        server.id,
        "This card was advanced",
        format!(
            "An agenda about to be scored, or a trap. You have {} in your grip.",
            count(scene.grip, "card")
        ),
    )
}

fn outcome(scene: &Scene) -> Option<Outcome> {
    scene.ending.as_ref().filter(|ending| ending.won)?;
    Some(learned(
        "You won",
        "That is a whole game in small. A real one starts from nothing, and you know all you \
         need to play it.",
    ))
}
