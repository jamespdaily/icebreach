//! What helps somebody who builds a deck: which cards go well with one of them
//! and why, and what the deck has less of than others.
//!
//! How often cards are played comes from decks that people published, and why
//! they go together from the rules of the cards themselves.

mod published;
mod reasons;

use icebreach_engine::ability::{Constant, Stat};
use icebreach_engine::{Ability, CardDef, Effect, IceKind, Side, Subtype, cards};

pub use published::Published;
pub use reasons::reason;

use crate::Decklist;
use published::Group;

/// The most cards that are suggested at once.
const MOST: usize = 36;
/// A card is rarely tried with another if no more than this share of the decks
/// that play the other have it.
const RARE: f32 = 0.1;
/// Fewer decks than this say little about an identity or a card.
const ENOUGH: usize = 20;
/// How close two cards have to be for one to be suggested because of the other.
const CLOSE: f32 = 0.75;

/// Something a deck wants some of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Cards that bring in credits.
    Money,
    /// Cards that draw more.
    Draw,
    /// Icebreakers, whatever they break.
    Icebreakers,
    /// More room for programs.
    Memory,
    /// Ice of any kind.
    Ice,
    /// Ice that can end the run.
    EndsRuns,
    /// Something that breaks this kind of ice.
    Breaks(IceKind),
}

impl Need {
    /// What decks of a side are compared by.
    #[must_use]
    pub const fn measures(side: Side) -> [Self; 4] {
        match side {
            Side::Runner => [Self::Money, Self::Draw, Self::Icebreakers, Self::Memory],
            Side::Corp => [Self::Money, Self::Draw, Self::Ice, Self::EndsRuns],
        }
    }

    /// Whether a card is one of those.
    #[must_use]
    pub fn is_met_by(self, def: &CardDef) -> bool {
        // What ice does is up to the Runner.
        let acts = || {
            let abilities = def.abilities.iter();
            abilities.filter(|ability| !matches!(ability, Ability::Subroutine(_)))
        };
        let does = |wanted: fn(&Effect) -> bool| {
            let mut effects = acts().flat_map(Ability::effects);
            effects.any(|effect| does_for(def.side, effect, wanted))
        };
        match self {
            Self::Money => {
                let gains = |effect: &Effect| {
                    matches!(effect, Effect::GainCredits(_) | Effect::TakeCredits(_))
                };
                does(gains) || def.constants().any(|c| matches!(c, Constant::PaysFor(_)))
            }
            Self::Draw => {
                let draws =
                    |effect: &Effect| matches!(effect, Effect::Draw(_) | Effect::TakeLookedAt);
                does(draws)
                    || def
                        .constants()
                        .any(|c| matches!(c, Constant::FirstBasicDraw(_)))
            }
            Self::Icebreakers => def.is_icebreaker(),
            Self::Memory => def.constants().any(
                |c| matches!(c, Constant::Change(change) if change.stat == Stat::Memory && !change.less),
            ),
            Self::Ice => def.is_ice(),
            Self::EndsRuns => def.subroutines().flatten().any(|effect| {
                effect
                    .all()
                    .any(|effect| matches!(effect, Effect::EndRun))
            }),
            Self::Breaks(wanted) => {
                let mut effects = def.abilities.iter().flat_map(Ability::effects);
                def.side == Side::Runner
                    && effects.any(|effect| {
                        effect.all().any(|effect| match effect {
                            Effect::Break { kind, .. } => kind.is_none_or(|kind| kind == wanted),
                            Effect::BreakOnHost => true,
                            _ => false,
                        })
                    })
            }
        }
    }

    /// How many cards of a deck are.
    #[must_use]
    pub fn count(self, list: &Decklist) -> usize {
        let ours = list
            .deck
            .cards
            .iter()
            .filter(|(id, _)| cards::find(id).is_some_and(|def| self.is_met_by(def)));
        ours.map(|(_, copies)| copies).sum()
    }
}

/// Whether an instruction, or one inside it, does this for the player whose
/// card it is on.
fn does_for(owner: Side, effect: &Effect, wanted: fn(&Effect) -> bool) -> bool {
    let count = |effect: &Effect| effect.all().filter(|effect| wanted(effect)).count();
    let theirs = effect.all().filter(|effect| match effect {
        Effect::As(side, _) => *side != owner,
        _ => false,
    });
    count(effect) > theirs.map(count).sum()
}

/// Whose published decks something was found from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Decks with the same identity.
    Identity,
    /// Decks of its faction.
    Faction,
    /// All decks of its side.
    Side,
}

/// A card that is suggested.
#[derive(Clone, Debug)]
pub struct Suggestion {
    /// The card.
    pub card: &'static CardDef,
    /// Why, if its rules say so.
    pub why: Option<String>,
    /// How many of the decks that are compared play it, from 0 to 1.
    pub share: f32,
}

/// Cards that go with another, and what that was found from.
#[derive(Clone, Debug)]
pub struct Partners {
    /// How many published decks play the card.
    pub decks: usize,
    /// Whose those are.
    pub whose: Whose,
    /// The best come first.
    pub cards: Vec<Suggestion>,
}

/// Cards that people often play with this one, or ones that they rarely do
/// though the rules of both fit. Leaves out what `identity` may not have.
#[must_use]
pub fn partners(identity: &CardDef, card: &'static CardDef, rarely: bool) -> Partners {
    let published = Published::ours();
    let own = published.of_faction(identity.faction);
    let own = own.filter(|group| group.playing(card.id) >= ENOUGH);
    let (groups, whose): (Vec<&Group>, _) = match own {
        Some(group) => (vec![group], Whose::Faction),
        None => (published.of_side(identity.side).collect(), Whose::Side),
    };
    let decks: usize = groups.iter().map(|group| group.playing(card.id)).sum();
    let all = cards::all().iter();
    let others = all.filter(|def| def.id != card.id && def.copies_with(identity) > 0);
    let mut found: Vec<(f32, Suggestion)> = others
        .filter_map(|def| {
            let both: usize = groups.iter().map(|group| group.both(card.id, def.id)).sum();
            // What it would be if the two had nothing to do with each other.
            // Each faction counts by itself, or its own cards would all seem to
            // go together.
            let expected: f32 = groups
                .iter()
                .map(|group| group.by_chance(card.id, def.id))
                .sum();
            let share = both as f32 / decks.max(1) as f32;
            let more = share - expected / decks.max(1) as f32;
            let why = reason(def, card);
            let doubt = (share * (1.0 - share) / decks.max(1) as f32).sqrt();
            let often = more > 2.0 * doubt && both >= ENOUGH / 4;
            let rank = if rarely {
                let (strength, _) = why.as_ref().filter(|_| share <= RARE && !often)?;
                let popular: usize = groups.iter().map(|group| group.playing(def.id)).sum();
                strength + popular as f32 / 1e6
            } else {
                often.then_some(more)?
            };
            let why = why.map(|(_, words)| words);
            Some((
                rank,
                Suggestion {
                    card: def,
                    why,
                    share,
                },
            ))
        })
        .collect();
    found.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    found.truncate(MOST);
    Partners {
        decks,
        whose,
        cards: found.into_iter().map(|(_, card)| card).collect(),
    }
}

/// How a deck stands next to published ones.
#[derive(Clone, Debug, PartialEq)]
pub struct Compared {
    /// How many decks that is.
    pub decks: usize,
    /// Whose those are.
    pub whose: Whose,
    /// One for each of [`Need::measures`].
    pub measures: Vec<Measure>,
}

/// How much of something a deck has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measure {
    /// Of what.
    pub need: Need,
    /// How many cards.
    pub there: usize,
    /// Half of the published decks have at least the first and at most the
    /// second.
    pub usual: (usize, usize),
}

impl Measure {
    /// Whether three quarters of the published decks have more.
    #[must_use]
    pub const fn is_low(&self) -> bool {
        self.there < self.usual.0
    }
}

/// The decks one with this identity can be compared with, if there are enough.
fn like(identity: &CardDef) -> Option<(&'static Group, Whose)> {
    let published = Published::ours();
    let groups = [
        (published.of_identity(identity.id), Whose::Identity),
        (published.of_faction(identity.faction), Whose::Faction),
    ];
    let mut groups = groups
        .into_iter()
        .filter_map(|(group, whose)| Some((group?, whose)));
    groups.find(|(group, _)| group.decks() >= ENOUGH)
}

/// Compares a deck with published ones, if there are any like it.
#[must_use]
pub fn compared(list: &Decklist) -> Option<Compared> {
    let identity = cards::find(&list.deck.identity)?;
    let (group, whose) = like(identity)?;
    let measures = Need::measures(identity.side).into_iter().zip(group.usual());
    let measures = measures.map(|(need, usual)| Measure {
        need,
        there: need.count(list),
        usual: *usual,
    });
    Some(Compared {
        decks: group.decks(),
        whose,
        measures: measures.collect(),
    })
}

fn is_close(card: &CardDef, other: &CardDef) -> bool {
    reason(card, other).is_some_and(|(close, _)| close >= CLOSE)
}

/// Cards that a deck could get more of something from. Those that go with what
/// is in it come first, and say what that is. Shares are of the returned decks.
#[must_use]
pub fn answers(list: &Decklist, need: Need) -> (Vec<Suggestion>, Whose) {
    let Some(identity) = cards::find(&list.deck.identity) else {
        return (Vec::new(), Whose::Side);
    };
    let (groups, whose) = match like(identity) {
        Some((group, whose)) => (vec![group], whose),
        None => {
            let side = Published::ours().of_side(identity.side);
            (side.collect(), Whose::Side)
        }
    };
    let decks: usize = groups.iter().map(|group| group.decks()).sum();
    let there: Vec<_> = list
        .deck
        .cards
        .iter()
        .filter_map(|(id, _)| cards::find(id))
        .collect();
    let wanted = cards::all()
        .iter()
        .filter(|def| need.is_met_by(def) && def.copies_with(identity) > 0);
    let wanted: Vec<_> = wanted.collect();
    // What goes with nearly all of them speaks for none.
    let telling = |other: &&&CardDef| {
        let fits = wanted.iter().filter(|def| is_close(def, other)).count();
        fits * 2 <= wanted.len()
    };
    let there: Vec<_> = there.iter().filter(telling).collect();
    let mut found: Vec<(f32, Suggestion)> = wanted
        .iter()
        .map(|def| {
            let playing: usize = groups.iter().map(|group| group.playing(def.id)).sum();
            let share = playing as f32 / decks.max(1) as f32;
            let best = there
                .iter()
                .filter_map(|other| Some((reason(def, other)?.0, other.title)))
                .filter(|(close, _)| *close >= CLOSE)
                .max_by(|(one, _), (other, _)| one.total_cmp(other));
            let why = match (best, need) {
                (Some((_, other)), _) => Some(format!("Goes with {other}")),
                (None, Need::Breaks(_)) if def.is(Subtype::Trojan) => {
                    Some("Breaks only the ice it is on".to_owned())
                }
                _ => None,
            };
            let rank = share + if best.is_some() { 0.2 } else { 0.0 };
            (
                rank,
                Suggestion {
                    card: def,
                    why,
                    share,
                },
            )
        })
        .collect();
    found.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    (found.into_iter().map(|(_, card)| card).collect(), whose)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Matchup;

    fn card(id: &str) -> &'static CardDef {
        cards::find(id).expect("it is a card")
    }

    #[test]
    fn cards_are_counted_for_what_they_do() {
        let fits = |need: Need, id| need.is_met_by(card(id));
        assert!(fits(Need::Money, "sure_gamble") && fits(Need::Money, "hedge_fund"));
        assert!(!fits(Need::Money, "jailbreak") && fits(Need::Draw, "jailbreak"));
        assert!(fits(Need::Draw, "verbal_plasticity"));
        assert!(fits(Need::Memory, "t400_memory_diamond"));
        assert!(fits(Need::EndsRuns, "palisade") && !fits(Need::EndsRuns, "hedge_fund"));
        // What breaks any ice breaks sentries too.
        let sentries = Need::Breaks(IceKind::Sentry);
        assert!(fits(sentries, "botulus") && fits(sentries, "mayfly"));
        assert!(!fits(sentries, "cleaver"));
    }

    #[test]
    fn partners_may_go_in_the_deck_and_are_not_the_card_itself() {
        let loup = card("rene_loup_arcemont_party_animal");
        let often = partners(loup, card("fermenter"), false);
        assert!(often.whose == Whose::Faction && often.decks >= ENOUGH);
        let ids: Vec<_> = often.cards.iter().map(|found| found.card.id).collect();
        assert!(ids.contains(&"cookbook") && !ids.contains(&"fermenter"));
        let rarely = partners(loup, card("fermenter"), true);
        assert!(!rarely.cards.is_empty());
        for found in &rarely.cards {
            assert!(found.why.is_some() && found.share <= RARE);
            assert!(!ids.contains(&found.card.id));
        }
        for found in often.cards.iter().chain(&rarely.cards) {
            assert!(found.card.copies_with(loup) > 0 && found.share <= 1.0);
        }
    }

    #[test]
    fn decks_are_compared_and_their_needs_are_answered() {
        for matchup in Matchup::ALL {
            for list in [matchup.corp(), matchup.runner()] {
                let identity = card(&list.deck.identity);
                for need in Need::measures(identity.side) {
                    let (answers, _) = answers(list, need);
                    assert!(!answers.is_empty(), "{need:?}");
                    for found in answers {
                        assert!(need.is_met_by(found.card) && found.share <= 1.0);
                        assert!(found.card.copies_with(identity) > 0);
                    }
                }
                // Hardly anybody publishes decks for those who teach the game.
                let Some(compared) = compared(list) else {
                    assert!(identity.faction.is_neutral(), "{}", identity.id);
                    continue;
                };
                assert!(compared.decks >= ENOUGH);
                for measure in &compared.measures {
                    let (least, most) = measure.usual;
                    assert!(least <= most && most <= list.size());
                }
            }
        }
    }
}
