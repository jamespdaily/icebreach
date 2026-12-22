use icebreach_engine::{CardDef, CardType, Condition, Effect, IceKind, ServerId};

/// What a card does, in our own words.
pub fn card(def: &CardDef) -> &'static str {
    match def.id {
        "creative_commission" => "Gain 5 credits. Lose a click if you have one left.",
        "jailbreak" => "Run HQ or R&D. If you get in, draw 1 card and access 1 more.",
        "overclock" => "Run any server with 5 credits to spend on that run only.",
        "sure_gamble" => "Gain 9 credits.",
        "tread_lightly" => "Run any server. Ice costs the Corp 3 more to rez.",
        "vrcation" => "Draw 4 cards. Lose a click if you have one left.",
        "docklands_pass" => "The first time you breach HQ each turn, access 1 more card.",
        "pennyshaver" => "1 more memory. Each successful run puts a credit here to collect.",
        "carmen" => "Breaks sentries. Costs 2 less after a successful run this turn.",
        "cleaver" => "Breaks barriers, two subroutines at a time.",
        "mayfly" => "Breaks anything, but is trashed when the run ends.",
        "unity" => "Breaks code gates. Grows with each icebreaker you have.",
        "red_team" => "Run a central server you have not run this turn, for 3 credits.",
        "smartware_distributor" => "Spend clicks to store credits. Pays 1 each turn.",
        "telework_contract" => "Holds 9 credits. Once a turn, spend a click to take 3.",
        "verbal_plasticity" => "Your first basic draw each turn is 2 cards.",
        _ => "",
    }
}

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
        "cleaver" => "anarch",
        "carmen" => "criminal",
        "unity" => "shaper",
        _ => "plain",
    }
}

/// Which place stands for this ice. The Corp can only afford to rez Karunā and
/// Brân 1.0 in this turn, so the rest share a plain gate.
pub fn place(def: &CardDef) -> &'static str {
    match def.id {
        "bran_1_0" => "gatekeeper",
        "karuna" => "lotus",
        _ => "gate",
    }
}

pub fn server(server: ServerId) -> String {
    match server {
        ServerId::Hq => "HQ".to_owned(),
        ServerId::Rd => "R&D".to_owned(),
        ServerId::Archives => "Archives".to_owned(),
        ServerId::Remote(number) => format!("Remote {number}"),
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
        Effect::EndRun => ("End the run".to_owned(), String::new()),
        Effect::EndRunIf(condition) => (
            "End the run".to_owned(),
            match condition {
                Condition::RunnerCreditsAtMost(credits) => {
                    format!("if you have {credits} credits or fewer")
                }
                Condition::DamageTrashedOddCost => {
                    "if the card you lose has an odd cost".to_owned()
                }
            },
        ),
        Effect::NetDamage(amount) => (
            format!("{amount} net damage"),
            format!("lose {} at random", count(*amount as usize, "card")),
        ),
        Effect::MayJackOut => (String::new(), "then you may jack out".to_owned()),
        Effect::MayInstallIceInward => (
            "Install more ice".to_owned(),
            "right behind this, for free".to_owned(),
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
    use icebreach_engine::{Side, cards};

    #[test]
    fn every_runner_card_says_what_it_does() {
        let runner = cards::all().iter().filter(|c| c.side == Side::Runner);
        for def in runner.filter(|c| !matches!(c.card_type, CardType::Identity { .. })) {
            assert!(!card(def).is_empty(), "{} has no text", def.id);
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
