//! What can hurt the Runner.

use icebreach_engine::{DecisionKind, Destination, ServerId, Side};

use super::{Beside, Info, Outcome, Step, at, failed, hint, learned, server};
use crate::script::{Move, rezzes};
use crate::show::Scene;
use crate::text::count;

const PRIZE: &str = "offworld_office";
const TRAP: &str = "Server 1";
const SAFE: &str = "Server 2";

/// What all of Karun\u{101} does to the Runner.
const DAMAGE: usize = 4;
/// What Urtica Cipher does to them, advanced once.
const TRAP_DAMAGE: usize = 3;

pub static INFO: Info = Info {
    word: "danger",
    title: "Danger",
    about: "Damage, traps and when to jack out",
    more: "Some cards hurt you. Your grip is all that keeps you alive, so learn \
           what to be afraid of and when to jack out.",
    side: Side::Runner,
    goal: "Steal an agenda and stay alive",
    first: "Each point of net damage trashes a random card from your grip. If you can\u{2019}t \
            trash enough, you are flatlined and lose.",
    corp: &[
        "urtica_cipher",
        PRIZE,
        "karuna",
        "hedge_fund",
        "government_subsidy",
        "seamless_launch",
        "hedge_fund",
        "whitespace",
        "hedge_fund",
        "palisade",
        "government_subsidy",
        "diviner",
        "palisade",
    ],
    runner: &[
        "sure_gamble",
        "smartware_distributor",
        "creative_commission",
        "telework_contract",
        "vrcation",
    ],
    before: &[
        Move::Install("urtica_cipher", Destination::NewRemote),
        Move::Install(PRIZE, Destination::NewRemote),
        Move::Install("karuna", Destination::Server(ServerId::Remote(2))),
        Move::Wait,
        Move::Advance("urtica_cipher"),
        Move::Wait,
    ],
    other: rezzes,
    step,
    outcome,
};

fn step(scene: &Scene) -> Option<Step> {
    let kind = scene.prompt.as_ref()?.kind;
    let few = scene.grip;
    let cards = count(few, "card");
    if let Some(run) = &scene.run {
        return match run.server.as_str() {
            TRAP if kind == DecisionKind::JackOut => at(
                TRAP,
                "Can you afford to look?",
                format!(
                    "It could be a trap. You have {cards} in your grip, so you survive \
                     {cards} damage. Continue, or jack out."
                ),
            ),
            SAFE if run.encountering && kind == DecisionKind::JackOut => {
                if few < DAMAGE / 2 {
                    at(
                        SAFE,
                        "Jack out!",
                        format!(
                            "This sentry has done 2 net damage and is about to do 2 more. You have {cards} in your grip. Leave now, draw, and come back."
                        ),
                    )
                } else {
                    at(
                        SAFE,
                        "You can take 2 more",
                        format!(
                            "This sentry has done 2 net damage and is about to do 2 more. You have {cards} left, so carry on and you are past it."
                        ),
                    )
                }
            }
            SAFE if kind == DecisionKind::JackOut => at(
                SAFE,
                "You are past the ice",
                "This card was never advanced. Have a look.",
            ),
            _ => None,
        };
    }
    if kind != DecisionKind::Action {
        return None;
    }
    if !sprung(scene) {
        return Some(Step {
            beside: Beside::Server(TRAP.to_owned()),
            hints: vec![hint(
                "Agenda or trap?",
                "The Corp has advanced this card. That is how agendas are scored, but some traps \
                 can be advanced too. With 5 cards in your grip you can afford to find out.",
            )],
        });
    }
    if few <= DAMAGE {
        return Some(Step {
            beside: Beside::Deck,
            hints: vec![hint(
                "Draw before you run",
                format!(
                    "You have {cards} in your grip, and something protects Server 2. Your \
                     cards are all that keeps you alive. Click your stack to draw."
                ),
            )],
        });
    }
    at(
        SAFE,
        "Now try this one",
        format!("With {cards} you can survive most things. Run on it."),
    )
}

/// Whether the trap has done its worst: whoever survives that has lost cards.
fn sprung(scene: &Scene) -> bool {
    let there = server(scene, TRAP).is_some_and(|server| !server.root.is_empty());
    !there || scene.heap.len() >= TRAP_DAMAGE
}

fn outcome(scene: &Scene) -> Option<Outcome> {
    if scene.stolen.contains(&PRIZE) {
        return Some(learned(
            "You got out alive",
            "Keep cards in your grip when you don\u{2019}t know what is coming, and remember \
             that you can jack out.",
        ));
    }
    scene.ending.as_ref().filter(|ending| !ending.won)?;
    Some(failed(
        "You were flatlined",
        "You took more damage than you had cards in your grip.",
    ))
}
