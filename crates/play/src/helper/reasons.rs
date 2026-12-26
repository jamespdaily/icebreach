//! Why two cards go together, read from what each does.
//!
//! Most cards that help others say which: a virus, a piece of ice, an event.
//! The fewer cards that is, the closer the two belong together.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use icebreach_engine::ability::{
    Amount, Change, Constant, Do, Filter, Install, Pick, Price, Purpose, Scope, Stat, Trigger,
    Which, Zone,
};
use icebreach_engine::{
    Ability, CardDef, CardType, Condition, Cost, Counter, Effect, Side, Subtype, cards,
};

use super::Need;
use crate::net::words;
use crate::text::{count, counter, damage, deck_of, sentence, subtype, within};

/// A card that works with more of its side's cards than this says nothing about
/// any of them.
const COMMON: f32 = 0.6;

/// Kinds of card that decks are built around.
const THEMES: [Subtype; 4] = [
    Subtype::Virus,
    Subtype::Harmonic,
    Subtype::Companion,
    Subtype::Stealth,
];

/// Something a card does for others like this.
struct Help {
    like: &'static Filter,
    /// What else has to be true of the other card.
    also: fn(&Known) -> bool,
    /// What it does for "it".
    words: String,
    /// The share of its side's cards that it does this for.
    share: f32,
}

/// What is read from a card.
struct Known {
    def: &'static CardDef,
    /// The words that describe its abilities.
    does: HashSet<String>,
    helps: Vec<Help>,
}

static KNOWN: LazyLock<HashMap<&'static str, Known>> = LazyLock::new(|| {
    let mut known: HashMap<_, _> = cards::all()
        .iter()
        .map(|def| {
            let does = words(def)
                .into_iter()
                .filter_map(|word| Some(word.strip_prefix("does ")?.to_owned()));
            let read = Known {
                def,
                does: does.collect(),
                helps: Vec::new(),
            };
            (def.id, read)
        })
        .collect();
    let helps: Vec<_> = cards::all()
        .iter()
        .map(|def| {
            let mut helps = helps(def);
            let ours = known.values().filter(|other| other.def.side == def.side);
            for help in &mut helps {
                let fit = ours.clone().filter(|other| help.is_for(other)).count();
                help.share = fit as f32 / ours.clone().count() as f32;
            }
            helps.retain(|help| help.share <= COMMON);
            (def.id, helps)
        })
        .collect();
    for (id, helps) in helps {
        if let Some(read) = known.get_mut(id) {
            read.helps = helps;
        }
    }
    known
});

impl Known {
    fn says(&self, word: &str) -> bool {
        self.does.contains(word)
    }
}

impl Help {
    fn is_for(&self, other: &Known) -> bool {
        fits(self.like, other) == Some(true) && (self.also)(other)
    }
}

/// Whether a card is like this, unless that depends on how a game goes.
fn fits(filter: &Filter, card: &Known) -> Option<bool> {
    let def = card.def;
    Some(match filter {
        Filter::Agenda => def.is_agenda(),
        Filter::Asset => matches!(def.card_type, CardType::Asset { .. }),
        Filter::Upgrade => matches!(def.card_type, CardType::Upgrade { .. }),
        Filter::Operation => matches!(def.card_type, CardType::Operation { .. }),
        Filter::Event => def.card_type == CardType::Event,
        Filter::Advanceable => def.is_advanceable(),
        Filter::Ice => def.is_ice(),
        Filter::Program => matches!(def.card_type, CardType::Program { .. }),
        Filter::Hardware => matches!(def.card_type, CardType::Hardware { .. }),
        Filter::Resource => def.card_type == CardType::Resource,
        Filter::Is(subtype) => def.is(*subtype),
        Filter::Called(id) => def.id == *id,
        Filter::Unique => def.unique,
        Filter::With(kind) => card.says(&format!("Place {kind:?}")),
        Filter::TrashesItself => def.abilities.iter().any(Ability::trashes_itself),
        Filter::PointsAtMost(most) => def.is_agenda() && def.points() <= *most,
        Filter::CostAtLeast(least) => def.cost >= *least,
        Filter::Any | Filter::Rezzed | Filter::Unrezzed | Filter::NotInstalledThisTurn => {
            return None;
        }
        Filter::Not(other) => !fits(other, card)?,
        Filter::Either(any) => {
            let any: Vec<_> = any.iter().map(|one| fits(one, card)).collect();
            if !any.contains(&Some(true)) && any.contains(&None) {
                return None;
            }
            any.contains(&Some(true))
        }
        Filter::Both(all) => {
            let all: Vec<_> = all.iter().map(|one| fits(one, card)).collect();
            if all.iter().all(Option::is_none) {
                return None;
            }
            !all.contains(&Some(false))
        }
    })
}

/// Everything a card says it does for others.
fn helps(def: &'static CardDef) -> Vec<Help> {
    let mut helps = Vec::new();
    let mut add = |like: &'static Filter, also: fn(&Known) -> bool, words: String| {
        helps.push(Help {
            like,
            also,
            words,
            share: 0.0,
        });
    };
    let any = |_: &Known| true;
    for ability in &def.abilities {
        if let Ability::When {
            triggers, effects, ..
        } = ability
        {
            for trigger in triggers {
                if let Some((like, also, when)) = set_off(trigger) {
                    add(like, also, format!("{} {when}", briefly(effects)));
                }
            }
        }
        if let Ability::Always(constant) = ability
            && let Some((like, also, words)) = lasting(constant)
        {
            add(like, also, words);
        }
        for effect in ability.effects().iter().flat_map(Effect::all) {
            match effect {
                Effect::Whenever(watch) => {
                    for trigger in &watch.triggers {
                        if let Some((like, also, when)) = set_off(trigger) {
                            add(like, also, format!("{} {when}", briefly(&watch.effects)));
                        }
                    }
                }
                Effect::Install(install) => {
                    if let Some(words) = installs(install, def.side) {
                        add(&install.like, any, words);
                    }
                }
                Effect::Pick(pick) => {
                    if let Some(words) = picks(pick, def.side) {
                        add(&pick.like, any, words);
                    }
                }
                Effect::Search(like) | Effect::SearchToTop(like) => {
                    add(like, any, format!("Finds it in {}", deck_of(def.side)));
                }
                Effect::TakeFromTop(like) => {
                    add(
                        like,
                        any,
                        format!("May find it on top of {}", deck_of(def.side)),
                    );
                }
                Effect::MayPlay(Zone::Discard, like) => {
                    add(
                        like,
                        any,
                        format!("Plays it again from {}", pile_of(def.side)),
                    );
                }
                Effect::MayPlay(_, like) => add(like, any, "Plays it as well".to_owned()),
                Effect::MayRez(like, less) => {
                    add(like, any, format!("Rezzes it for {less} less"));
                }
                _ => {}
            }
        }
        for condition in conditions(ability) {
            if let Condition::Installed(side, like)
            | Condition::OtherInstalled(side, like)
            | Condition::InstalledAtLeast(side, _, like) = condition
                && *side == def.side
            {
                add(like, any, "Does more once it is installed".to_owned());
            }
        }
    }
    helps
}

/// What has to be true for something an ability does, or for all of it.
fn conditions(ability: &'static Ability) -> Vec<&'static Condition> {
    let first = match ability {
        Ability::Action { only_if, .. }
        | Ability::Paid { only_if, .. }
        | Ability::Prevents { only_if, .. } => only_if.as_ref(),
        _ => None,
    };
    let inside = ability.effects().iter().flat_map(Effect::all);
    let inside = inside.flat_map(|effect| match effect {
        Effect::If { condition, .. } => vec![condition],
        Effect::OneOf { options, .. } => {
            let checked = options.iter().filter_map(|option| option.only_if.as_ref());
            checked.collect()
        }
        _ => Vec::new(),
    });
    first.into_iter().chain(inside).collect()
}

/// Cards like this of which something else is true too, and words about that.
type Such<T> = (&'static Filter, fn(&Known) -> bool, T);

/// What a card does for others for as long as it is there.
fn lasting(constant: &'static Constant) -> Option<Such<String>> {
    let any: fn(&Known) -> bool = |_| true;
    Some(match constant {
        Constant::PaysFor(Purpose::Installing(like)) => (like, any, "Pays to install it".into()),
        Constant::PaysFor(Purpose::Playing(like)) => (like, any, "Pays to play it".into()),
        Constant::PaysFor(Purpose::Using(like) | Purpose::UsingInRuns(like)) => {
            let costs = |card: &Known| card.def.abilities.iter().any(costs_credits);
            (like, costs, "Pays to use it".into())
        }
        Constant::HostsInstalls(like, less) => (like, any, format!("Installs it for {less} less")),
        Constant::Change(Change {
            stat,
            of: Scope::Every(like) | Scope::Here(like),
            by,
            less,
            ..
        }) => {
            let by = match by {
                Amount::Fixed(by) => format!("{by} "),
                _ => String::new(),
            };
            let words = match (stat, less) {
                (Stat::InstallCost, true) => format!("Installs it for {by}less"),
                (Stat::PlayCost, true) => format!("Plays it for {by}less"),
                (Stat::RezCost, true) => format!("Rezzes it for {by}less"),
                (Stat::Strength, false) => format!("Gives it {by}more strength"),
                (Stat::TrashCost, false) => format!("Makes it cost {by}more to trash"),
                _ => return None,
            };
            (like, any, words)
        }
        _ => return None,
    })
}

fn costs_credits(ability: &Ability) -> bool {
    let (Ability::Action { costs, .. } | Ability::Paid { costs, .. }) = ability else {
        return false;
    };
    let credits = |cost: &Cost| matches!(cost, Cost::Credits(credits) if *credits > 0);
    costs.iter().any(credits)
}

/// The cards that set something off, and when that is.
fn set_off(trigger: &'static Trigger) -> Option<Such<&'static str>> {
    let any: fn(&Known) -> bool = |_| true;
    Some(match trigger {
        Trigger::YouInstalled(like) => (like, any, "when you install it"),
        Trigger::YouPlayed(like) | Trigger::Finished(like) => {
            (like, |card| card.def.is_playable(), "when you play it")
        }
        Trigger::YouTrashed(like)
        | Trigger::RunnersTrashed(like)
        | Trigger::CorpTrashedRezzed(like) => (like, any, "when it is trashed"),
        Trigger::AnyRezzed(like)
        | Trigger::RezzedDuringRun(like)
        | Trigger::RezzedDuringRunOnHere(like) => (like, any, "when you rez it"),
        Trigger::GainedCreditsFrom(like) => (
            like,
            |card| Need::Money.is_met_by(card.def),
            "when you gain credits from it",
        ),
        Trigger::SpentFromInstalled(like) => (
            like,
            |card| card.says("PaysFor"),
            "when you spend credits from it",
        ),
        Trigger::TookActionOn(like) => (
            like,
            |card| {
                card.def
                    .abilities
                    .iter()
                    .any(|a| matches!(a, Ability::Action { .. }))
            },
            "when you use its action",
        ),
        Trigger::UsedInRun(like) => (
            like,
            |card| {
                card.def
                    .abilities
                    .iter()
                    .any(|a| matches!(a, Ability::Paid { .. }))
            },
            "when you use it in a run",
        ),
        _ => return None,
    })
}

/// The first thing these do, in few words.
fn briefly(effects: &[Effect]) -> String {
    let mut all = effects.iter().flat_map(Effect::all);
    let said = all.find_map(|effect| {
        Some(match effect {
            Effect::GainCredits(Amount::Fixed(credits)) => {
                format!("Gains {}", count(*credits as usize, "credit"))
            }
            Effect::Draw(Amount::Fixed(cards)) => {
                format!("Draws {}", count(*cards as usize, "card"))
            }
            Effect::GainClicks(clicks) => format!("Gains {}", count(*clicks as usize, "click")),
            Effect::Place(kind, Amount::Fixed(amount), Which::It) => {
                format!("Puts {} on it", count(*amount as usize, counter(*kind)))
            }
            Effect::Place(kind, Amount::Fixed(amount), _) => {
                format!("Gets {}", count(*amount as usize, counter(*kind)))
            }
            Effect::Damage(kind, Amount::Fixed(amount)) => {
                format!("Does {}", damage(*kind, *amount))
            }
            Effect::GiveTags(Amount::Fixed(tags)) => {
                format!("Gives {}", count(*tags as usize, "tag"))
            }
            Effect::Change(
                _,
                Change {
                    stat: Stat::Strength,
                    of: Scope::Cause,
                    by: Amount::Fixed(by),
                    less: false,
                    ..
                },
            ) => format!("Gives it {by} more strength"),
            Effect::Sabotage(cards) => format!("Sabotages {cards}"),
            Effect::LookAtRd => "Looks at the top of R&D".to_owned(),
            Effect::LookAtTop { deck, .. } => {
                let deck = match deck {
                    Side::Corp => "R&D",
                    Side::Runner => "the stack",
                };
                format!("Looks at the top of {deck}")
            }
            Effect::Install(_) => "Installs another card".to_owned(),
            _ => return None,
        })
    });
    said.unwrap_or_else(|| "Is set off".to_owned())
}

const fn pile_of(side: Side) -> &'static str {
    match side {
        Side::Corp => "Archives",
        Side::Runner => "your heap",
    }
}

fn installs(install: &Install, side: Side) -> Option<String> {
    // Another copy of itself, or one that something else was said about.
    if install.only.is_some() {
        return None;
    }
    let price = match install.price {
        Price::Free | Price::NoCredits => " for free".to_owned(),
        Price::Less(less) => format!(" for {less} less"),
        _ => String::new(),
    };
    let has = |zone| install.from.contains(&zone);
    if has(Zone::Deck) || has(Zone::LookedAt) {
        Some(format!("Finds and installs it{price}"))
    } else if has(Zone::Discard) {
        Some(format!("Installs it from {}{price}", pile_of(side)))
    } else if has(Zone::Hand) {
        Some(if price.is_empty() {
            "Installs it as well".to_owned()
        } else {
            format!("Installs it{price}")
        })
    } else {
        None
    }
}

fn picks(pick: &Pick, side: Side) -> Option<String> {
    let from = |zone| pick.from.contains(&zone);
    match pick.then {
        Do::AddToHand | Do::Host if from(Zone::Deck) || from(Zone::LookedAt) => {
            Some(format!("Finds it in {}", deck_of(side)))
        }
        Do::AddToHand if from(Zone::Discard) => {
            Some(format!("Takes it back from {}", pile_of(side)))
        }
        Do::Place(kind, amount) if from(Zone::Installed(side)) => Some(match amount {
            Amount::Fixed(amount) => {
                format!("Puts {} on it", count(amount as usize, counter(kind)))
            }
            _ => format!("Puts {}s on it", counter(kind)),
        }),
        Do::Rez if from(Zone::Installed(side)) => Some("Rezzes it for free".to_owned()),
        _ => None,
    }
}

/// Something that one card has and another needs, though neither says which
/// cards it means: how close that is, and what to say of the card that has it
/// and of the one that needs it.
struct Trade {
    has: fn(&Known) -> bool,
    needs: fn(&Known) -> bool,
    close: f32,
    giver: Option<&'static str>,
    taker: Option<&'static str>,
}

const TRADES: [Trade; 7] = [
    Trade {
        has: |card| card.def.side == Side::Corp && card.says("GiveTags"),
        needs: |card| {
            let corp = card.def.side == Side::Corp;
            corp && ["Tagged", "TagsAtLeast", "Tags", "RemoveTags"]
                .iter()
                .any(|word| card.says(word))
        },
        close: 0.8,
        giver: Some("Gives the tags it uses"),
        taker: Some("Uses the tags it gives"),
    },
    Trade {
        has: |card| card.def.is(Subtype::Stealth) && card.says("PaysFor"),
        needs: |card| card.says("StealthCredits") || card.says("StealthForAccessed"),
        close: 0.95,
        giver: Some("Stealth credits for it"),
        taker: Some("Uses its stealth credits"),
    },
    Trade {
        has: |card| card.def.is(Subtype::Virus) && card.says("Place Virus"),
        needs: |card| card.says("VirusCounters"),
        close: 0.9,
        giver: Some("Virus counters for it"),
        taker: Some("Uses its virus counters"),
    },
    Trade {
        has: |card| card.def.is(Subtype::Virus) && card.says("Place Virus"),
        needs: |card| card.def.side == Side::Runner && gains_from_purges(card.def),
        close: 0.85,
        giver: None,
        taker: Some("Hurts the Corp for purging it"),
    },
    Trade {
        has: |card| places_advancements(card.def),
        needs: |card| card.def.is_advanceable(),
        close: 0.8,
        giver: Some("Advances it"),
        taker: None,
    },
    Trade {
        has: |card| card.def.is_advanceable() && !card.def.is_agenda(),
        needs: |card| places_advancements(card.def),
        close: 0.75,
        giver: Some("Can be advanced with it"),
        taker: None,
    },
    Trade {
        has: |card| Need::Memory.is_met_by(card.def),
        needs: |card| matches!(card.def.card_type, CardType::Program { memory, .. } if memory > 0),
        close: 0.3,
        giver: Some("Memory for it"),
        taker: None,
    },
];

/// Whether it puts advancement counters on other cards.
fn places_advancements(def: &CardDef) -> bool {
    let mut effects = def
        .abilities
        .iter()
        .flat_map(Ability::effects)
        .flat_map(Effect::all);
    effects.any(|effect| match effect {
        Effect::Place(Counter::Advancement, _, which) => *which != Which::This,
        Effect::Pick(pick) => matches!(pick.then, Do::Place(Counter::Advancement, _)),
        _ => false,
    })
}

/// Whether something other than losing the card comes of the Corp purging virus
/// counters.
fn gains_from_purges(def: &CardDef) -> bool {
    def.abilities.iter().any(|ability| match ability {
        Ability::When {
            triggers, effects, ..
        } => triggers.contains(&Trigger::Purged) && effects[..] != [Effect::Trash(Which::This)],
        _ => false,
    })
}

/// Whether the first card does more the more there are of the second.
fn counts(card: &Known, other: &Known) -> bool {
    let of_kind = |what: &str| {
        let mut subtypes = other.def.subtypes.iter();
        subtypes.any(|subtype| card.says(&format!("{what} {subtype:?}")))
    };
    match other.def.card_type {
        CardType::Ice { .. } => of_kind("RezzedIce"),
        CardType::Hardware { .. } => of_kind("HardwareInRig"),
        CardType::Resource => other.def.unique && of_kind("UniqueResources"),
        CardType::Program { .. } => {
            other.def.is_icebreaker() && card.says("Icebreakers") || of_kind("InHeap")
        }
        _ => false,
    }
}

/// Everything that speaks for having `card` beside `other`: how close that makes
/// them, and why in a few words about `card`, where "it" is the other one.
fn all(card: &Known, other: &Known) -> Vec<(f32, String)> {
    let mut found = Vec::new();
    // What the other card does is said with its name, as "it" is taken.
    let name = other.def.title.split(':').next().unwrap_or_default();
    let turned = |words: &str| format!("{name} {}", within(words));
    for help in card.helps.iter().filter(|help| help.is_for(other)) {
        found.push((1.0 - help.share, help.words.clone()));
    }
    for help in other.helps.iter().filter(|help| help.is_for(card)) {
        found.push((0.95 - help.share, turned(&help.words)));
    }
    if counts(card, other) {
        found.push((0.9, "Does more for each card like it".to_owned()));
    }
    if counts(other, card) {
        found.push((0.9, format!("{name} does more for each like this")));
    }
    for trade in &TRADES {
        if (trade.has)(card)
            && (trade.needs)(other)
            && let Some(words) = trade.giver
        {
            found.push((trade.close, words.to_owned()));
        }
        if (trade.has)(other)
            && (trade.needs)(card)
            && let Some(words) = trade.taker
        {
            found.push((trade.close, words.to_owned()));
        }
    }
    let shared = |theme: &&Subtype| card.def.is(**theme) && other.def.is(**theme);
    if let Some(theme) = THEMES.iter().find(shared) {
        let name = subtype(*theme);
        let words = match theme {
            Subtype::Virus | Subtype::Companion => format!("A {name} too"),
            _ => format!("{} too", sentence(&name)),
        };
        found.push((0.4, words));
    }
    found
}

/// The best reason to have `card` in a deck with `other`, and how close it makes
/// them, from 0 to 1. In its words, "it" is the other card.
#[must_use]
pub fn reason(card: &CardDef, other: &CardDef) -> Option<(f32, String)> {
    let (card, other) = (KNOWN.get(card.id)?, KNOWN.get(other.id)?);
    if card.def.side != other.def.side || card.def.id == other.def.id {
        return None;
    }
    let found = all(card, other).into_iter();
    found.max_by(|(one, _), (other, _)| one.total_cmp(other))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(card: &str, other: &str) -> Option<String> {
        let find = |id| cards::find(id).expect("it is a card");
        reason(find(card), find(other)).map(|(_, words)| words)
    }

    #[test]
    fn reasons_say_what_one_card_does_for_the_other() {
        let said = |card, other, words: &str| {
            assert_eq!(why(card, other).as_deref(), Some(words), "{card}, {other}");
        };
        let puts = "Puts 1 virus counter on it when you install it";
        said("cookbook", "fermenter", puts);
        said(
            "fermenter",
            "cookbook",
            &format!("Cookbook {}", within(puts)),
        );
        said("heliamphora", "fermenter", "Hurts the Corp for purging it");
        said("retribution", "public_trail", "Uses the tags it gives");
        said("public_trail", "retribution", "Gives the tags it uses");
        said("seamless_launch", "urtica_cipher", "Advances it");
        said(
            "urtica_cipher",
            "seamless_launch",
            "Can be advanced with it",
        );
        said("botulus", "leech", "A virus too");
        said("t400_memory_diamond", "botulus", "Memory for it");
        said(
            "avgustina_ivanovskaya",
            "botulus",
            "Sabotages 1 when you install it",
        );
    }

    #[test]
    fn cards_that_help_nearly_all_say_nothing_about_any() {
        assert_eq!(why("sure_gamble", "botulus"), None);
        assert_eq!(why("botulus", "botulus"), None);
        assert_eq!(why("hedge_fund", "sure_gamble"), None);
    }

    #[test]
    fn every_reason_is_short_and_says_something() {
        for card in cards::all() {
            for other in cards::all() {
                let Some((close, words)) = reason(card, other) else {
                    continue;
                };
                assert_eq!(card.side, other.side);
                assert!((0.0..=1.0).contains(&close), "{words}");
                assert!(words.chars().count() <= 90, "{words}");
                assert!(!words.contains("set off"), "{}: {words}", card.id);
            }
        }
    }
}
