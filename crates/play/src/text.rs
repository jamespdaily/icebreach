//! What things are called, and how amounts are written.

use icebreach_engine::ability::{Amount, Cost, Do, Duration, Filter, Forbidden};
use icebreach_engine::{
    CardDef, CardType, Condition, DamageKind, Effect, Faction, IceKind, ServerId, Side, Subtype,
};

use crate::reading;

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
        CardType::Operation { .. } => "Operation",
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
pub const fn style(def: &CardDef) -> &'static str {
    match def.faction {
        Faction::Anarch => "anarch",
        Faction::Criminal => "criminal",
        Faction::Shaper => "shaper",
        _ => "plain",
    }
}

/// Which place stands for this ice.
pub fn place(def: &CardDef) -> &'static str {
    let CardType::Ice { kind, strength } = def.card_type else {
        return "gate";
    };
    match kind {
        IceKind::Barrier if strength >= 5 => "gatekeeper",
        IceKind::Barrier => "wall",
        IceKind::Sentry if def.is(Subtype::Destroyer) => "eye",
        IceKind::Sentry => "lotus",
        IceKind::CodeGate if def.is(Subtype::Ap) => "eye",
        IceKind::CodeGate => "arch",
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

/// The same for an amount printed on a card.
fn number(amount: Amount, one: &str) -> String {
    count(amount.least() as usize, one)
}

/// What paying something is, such as "pay 2 credits".
pub fn cost(cost: Cost) -> String {
    match cost {
        Cost::Credits(credits) => format!("pay {}", count(credits as usize, "credit")),
        Cost::Clicks(clicks) | Cost::LoseClicks(clicks) => {
            format!("spend {}", count(clicks as usize, "click"))
        }
        Cost::Counters(_, counters) => {
            format!("spend {}", count(counters as usize, "counter"))
        }
        Cost::TrashThis => "trash it".to_owned(),
        Cost::TrashAnother => "trash another of your cards".to_owned(),
        Cost::RemoveThis => "remove it from the game".to_owned(),
        Cost::TrashFromHand(cards) => format!("trash {} from hand", count(cards, "card")),
        Cost::TakeTags(tags) => format!("take {}", count(tags as usize, "tag")),
        Cost::Forfeit => "forfeit an agenda".to_owned(),
        Cost::RevealAndTrash(cards) => {
            format!("reveal and trash {} from HQ", count(cards, "card"))
        }
        Cost::TrashAtRandom(cards) => {
            format!(
                "reveal and trash {} from HQ at random",
                count(cards, "card")
            )
        }
        Cost::ReturnHosted(cards) => format!("return {} to HQ", count(cards, "card")),
        Cost::RemoveTags(tags) => format!("remove {}", count(tags as usize, "tag")),
        Cost::TagsForStolen => "remove as many tags as the agenda is worth".to_owned(),
        Cost::SufferNetDamage(damage) => format!("suffer {damage} net damage"),
        Cost::TrashWhereAttacked(_) => "trash a rezzed card there".to_owned(),
    }
}

/// The same text with a capital letter to begin with.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// "No ice", "1 piece of ice", "2 pieces of ice".
pub fn pieces(ice: usize) -> String {
    match ice {
        0 => "No ice".to_owned(),
        1 => "1 piece of ice".to_owned(),
        more => format!("{more} pieces of ice"),
    }
}

/// What picking one of the Runner's options does.
pub fn option(effects: &[Effect]) -> String {
    let all = effects.iter().map(|effect| match effect {
        Effect::Draw(cards) => format!("draw {}", number(*cards, "card")),
        Effect::RemoveTags(tags) => format!("remove up to {tags} tags"),
        Effect::AccessHq => "access a card in HQ at random".to_owned(),
        other => subroutine(std::slice::from_ref(other)).0,
    });
    let all: Vec<String> = all.collect();
    if all.is_empty() {
        "Decline".to_owned()
    } else {
        sentence(&all.join(", then "))
    }
}

/// A subroutine: its main point, and a second line when it has more to say.
pub fn subroutine(effects: &[Effect]) -> (String, String) {
    let mut parts = effects.iter().map(|effect| match effect {
        Effect::OneOf { options, .. } => {
            let options = options.iter().map(|option| subroutine(&option.effects).0);
            let options: Vec<String> = options.collect();
            let [first, rest @ ..] = options.as_slice() else {
                return Default::default();
            };
            let rest = rest.iter().map(|option| option.to_lowercase());
            let all: Vec<String> = [first.clone()].into_iter().chain(rest).collect();
            (all.join(" or "), "the Corp chooses".to_owned())
        }
        Effect::GiveTags(amount) => (format!("Take {}", number(*amount, "tag")), String::new()),
        Effect::EndRun => ("End the run".to_owned(), String::new()),
        Effect::If {
            condition, then, ..
        } => (
            subroutine(then).0,
            match condition {
                Condition::RunnerCreditsAtMost(credits) => {
                    format!("if you have {credits} credits or fewer")
                }
                Condition::Tagged => "if you are tagged".to_owned(),
                Condition::DamageTrashedOddCost => "if the trashed card has an odd cost".to_owned(),
                Condition::Threat(level) => format!("if the threat level is {level} or greater"),
                Condition::TagsAtLeast(tags) => format!("if you have {tags} or more tags"),
                other => format!("{other:?}"),
            },
        ),
        Effect::Damage(kind, amount) => {
            let cards = number(*amount, "card");
            let amount = amount.least();
            match kind {
                DamageKind::Net => (
                    format!("{amount} net damage"),
                    format!("trash {cards} at random"),
                ),
                DamageKind::Meat => (
                    format!("{amount} meat damage"),
                    format!("trash {cards} at random"),
                ),
                DamageKind::Core => (
                    format!("{amount} core damage"),
                    format!(
                        "trash {cards} at random, and your maximum hand size drops by {amount}"
                    ),
                ),
            }
        }
        effect if reading::trashes_from_rig(effect) == Some(&Filter::Program) => (
            "Trash a program".to_owned(),
            "the Corp chooses which".to_owned(),
        ),
        effect if reading::trashes_from_rig(effect) == Some(&Filter::Resource) => (
            "Trash a resource".to_owned(),
            "the Corp chooses which".to_owned(),
        ),
        effect if reading::trashes_from_rig(effect) == Some(&Filter::Any) => (
            "Trash one of your cards".to_owned(),
            "the Corp chooses which".to_owned(),
        ),
        effect if reading::installs_inward(effect) => (
            "Corp may install ice".to_owned(),
            "directly inward, for free".to_owned(),
        ),
        effect if reading::advances(effect) => (
            "Corp may place 1 advancement counter".to_owned(),
            "on any card it can advance".to_owned(),
        ),
        Effect::Install(install) if install.like == Filter::Ice => (
            "Corp may install ice".to_owned(),
            "from Archives, for free".to_owned(),
        ),
        Effect::Install(_) => ("Corp may install a card".to_owned(), String::new()),
        Effect::MayRez(_, less) => (
            "Corp may rez ice".to_owned(),
            format!("paying {} less", count(*less as usize, "credit")),
        ),
        Effect::ResolveSubroutine(kind) => {
            let kind = match kind {
                IceKind::Barrier => "barrier",
                IceKind::CodeGate => "code gate",
                IceKind::Sentry => "sentry",
            };
            let main = "Resolve a subroutine on other ice".to_owned();
            (main, format!("on a rezzed {kind}, the Corp chooses"))
        }
        Effect::Draw(cards) => (
            format!("Corp draws {}", number(*cards, "card")),
            String::new(),
        ),
        Effect::Pick(pick) if pick.then == Do::PutOnTop => (
            "Corp may put a card from HQ on top of R&D".to_owned(),
            String::new(),
        ),
        Effect::Forbid(Duration::Run, Forbidden::StealingAndTrashing) => (
            "No stealing or trashing".to_owned(),
            "for the rest of this run".to_owned(),
        ),
        Effect::UnlessRunnerPays { costs, effects } => {
            let costs: Vec<String> = costs.iter().map(|cost| self::cost(*cost)).collect();
            let unless = format!("unless you {}", costs.join(" or "));
            (subroutine(effects).0, unless)
        }
        Effect::MayJackOut => (String::new(), "then you may jack out".to_owned()),
        Effect::GainCredits(amount) => (
            format!("Corp gains {}", number(*amount, "credit")),
            String::new(),
        ),
        Effect::LoseCredits(Side::Runner, amount) => {
            (format!("Lose {}", number(*amount, "credit")), String::new())
        }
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
