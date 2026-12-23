//! What things are called, and how amounts are written.

use icebreach_engine::{CardDef, CardType, Condition, Effect, IceKind, ServerId};

/// The kind of card, as printed on it.
pub const fn kind(def: &CardDef) -> &'static str {
    match def.card_type {
        CardType::Identity { .. } => "Identity",
        CardType::Event => "Event",
        CardType::Hardware { .. } => "Hardware",
        CardType::Program {
            strength: Some(_), ..
        } => "Icebreaker",
        CardType::Program { .. } => "Program",
        CardType::Resource => "Resource",
        CardType::Operation => "Operation",
        CardType::Agenda { .. } => "Agenda",
        CardType::Asset { .. } => "Asset",
        CardType::Upgrade { .. } => "Upgrade",
        CardType::Ice { kind, .. } => match kind {
            IceKind::Barrier => "Barrier",
            IceKind::CodeGate => "Code gate",
            IceKind::Sentry => "Sentry",
        },
    }
}

/// Whose style breaks the ice.
pub fn style(def: &CardDef) -> &'static str {
    match def.id {
        "cleaver" | "buzzsaw" | "botulus" => "anarch",
        "carmen" => "criminal",
        "unity" => "shaper",
        _ => "plain",
    }
}

/// Which place stands for this ice.
pub fn place(def: &CardDef) -> &'static str {
    match def.id {
        "bran_1_0" | "pharos" => "gatekeeper",
        "karuna" | "tithe" | "bumi_1_0" => "lotus",
        "palisade" | "ping" => "wall",
        "diviner" | "ballista" => "eye",
        "whitespace" => "arch",
        _ => "gate",
    }
}

/// What the server is called.
pub fn server(server: ServerId) -> String {
    match server {
        ServerId::Hq => "HQ".to_owned(),
        ServerId::Rd => "R&D".to_owned(),
        ServerId::Archives => "Archives".to_owned(),
        ServerId::Remote(number) => format!("Server {number}"),
    }
}

/// "1 credit", "2 credits".
pub fn count(amount: usize, one: &str) -> String {
    if amount == 1 {
        format!("1 {one}")
    } else {
        format!("{amount} {one}s")
    }
}

/// "No ice", "1 piece of ice", "2 pieces of ice".
pub fn pieces(ice: usize) -> String {
    match ice {
        0 => "No ice".to_owned(),
        1 => "1 piece of ice".to_owned(),
        more => format!("{more} pieces of ice"),
    }
}

/// A subroutine: its main point, and a second line when it has more to say.
pub fn subroutine(effects: &[Effect]) -> (String, String) {
    let mut parts = effects.iter().map(|effect| match effect {
        Effect::CorpPicks(options) => {
            let options: Vec<String> = options.iter().map(|o| subroutine(o).0).collect();
            let [first, rest @ ..] = options.as_slice() else {
                return Default::default();
            };
            let rest = rest.iter().map(|option| option.to_lowercase());
            let all: Vec<String> = [first.clone()].into_iter().chain(rest).collect();
            (all.join(" or "), "the Corp chooses".to_owned())
        }
        Effect::GiveTags(amount) => (
            format!("Take {}", count(*amount as usize, "tag")),
            String::new(),
        ),
        Effect::EndRun => ("End the run".to_owned(), String::new()),
        Effect::EndRunIf(condition) => (
            "End the run".to_owned(),
            match condition {
                Condition::RunnerCreditsAtMost(credits) => {
                    format!("if you have {credits} credits or fewer")
                }
                Condition::DamageTrashedOddCost => "if the trashed card has an odd cost".to_owned(),
            },
        ),
        Effect::NetDamage(amount) => (
            format!("{amount} net damage"),
            format!("trash {} at random", count(*amount as usize, "card")),
        ),
        Effect::CoreDamage(amount) => (
            format!("{amount} core damage"),
            format!(
                "trash {} at random, and your maximum hand size drops by {amount}",
                count(*amount as usize, "card")
            ),
        ),
        Effect::TrashProgram => (
            "Trash a program".to_owned(),
            "the Corp chooses which".to_owned(),
        ),
        Effect::MayJackOut => (String::new(), "then you may jack out".to_owned()),
        Effect::MayInstallIceInward => (
            "Corp may install ice".to_owned(),
            "directly inward, for free".to_owned(),
        ),
        Effect::GainCredits(amount) => (
            format!("Corp gains {}", count(*amount as usize, "credit")),
            String::new(),
        ),
        Effect::RunnerLosesCredits(amount) => (
            format!("Lose {}", count(*amount as usize, "credit")),
            String::new(),
        ),
        other => (format!("{other:?}"), String::new()),
    });
    let (main, mut more) = parts.next().unwrap_or_default();
    for (next, detail) in parts {
        more = [more, next.to_lowercase(), detail]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
    }
    (main, more)
}

#[cfg(test)]
mod tests {
    use super::*;
    use icebreach_engine::cards;

    /// The page has no lights to draw for a plain gate's subroutines.
    #[test]
    fn all_ice_has_a_place_of_its_own() {
        for def in cards::all().iter().filter(|def| def.is_ice()) {
            assert_ne!(place(def), "gate", "{}", def.id);
        }
    }

    #[test]
    fn every_subroutine_reads_as_words() {
        for def in cards::all() {
            for effects in def.subroutines() {
                let (main, more) = subroutine(effects);
                assert!(!main.is_empty() && !format!("{main}{more}").contains(['(', '{']));
            }
        }
    }
}
