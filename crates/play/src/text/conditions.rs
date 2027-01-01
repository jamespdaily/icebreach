//! When something applies, and why something can't be done.

use icebreach_engine::ability::Filter;
use icebreach_engine::{Condition, Deed, Often, Refusal, Side, Span};

use super::effects::{kind_of_ice, kinds, servers, types_of_card};
use super::told::told_to;
use super::{a, cost, count, counter, server, subtype};

/// What has to be true, such as "if you are tagged", in words for the Runner.
pub(super) fn when(condition: &Condition) -> String {
    match condition {
        Condition::RunnerCreditsAtMost(credits) => {
            format!("if you have {credits} credits or fewer")
        }
        Condition::Tagged => "if you are tagged".to_owned(),
        Condition::Counters(kind, least) => format!("with {least} or more {}s", counter(*kind)),
        Condition::CorpRicher => "if the Corp has more credits than you".to_owned(),
        Condition::DamageTrashedOddCost => "if the trashed card has an odd cost".to_owned(),
        Condition::Threat(level) => format!("if the threat level is {level} or greater"),
        Condition::TagsAtLeast(tags) => format!("if you have {tags} or more tags"),
        Condition::IsKind(kind) => format!("while this is a {}", kind_of_ice(*kind)),
        Condition::MoreInHqThanGrip => "if HQ holds more cards than your grip".to_owned(),
        Condition::Untagged => "if you are not tagged".to_owned(),
        Condition::RanUnsuccessfully => "if the run was unsuccessful".to_owned(),
        Condition::Happened(span, deed) => format!("if {} {}", did(deed), then(*span)),
        Condition::HappenedTimes(times, span, deed) => {
            format!("if {} {times} or more times {}", did(deed), then(*span))
        }
        Condition::All(conditions) => {
            let all = conditions.iter().map(when).collect::<Vec<_>>();
            all.join(" and ")
        }
        Condition::Not(condition) => match when(condition).strip_prefix("if ") {
            Some(rest) => format!("unless {rest}"),
            None => format!("unless {}", when(condition)),
        },
        Condition::LinkAtLeast(link) => format!("if you have {link} or more link"),
        Condition::IdentityIs(kind) => format!("if the identity is {}", subtype(*kind)),
        Condition::EncounteringChosen => "if this is the chosen ice".to_owned(),
        Condition::InstalledAtLeast(side, cards, like) => {
            format!(
                "if {} {} or more installed",
                has(*side),
                kinds(*cards, like)
            )
        }
        Condition::TypeNamed(kind) => format!("if the Corp chose {}", types_of_card(*kind)),
        Condition::ActionPhaseOf(side) => {
            format!("during {} action phase", whose(*side))
        }
        Condition::SameHandSizes => "if HQ and your grip hold as many cards".to_owned(),
        Condition::SameCredits => "if you have as many credits as the Corp".to_owned(),
        Condition::AdvancedIceHere => "if advanced ice protects this server".to_owned(),
        Condition::AnotherCopyScored => "if another copy of it is in a score area".to_owned(),
        Condition::NoneActive(kind) => format!("if there is no active {}", subtype(*kind)),
        Condition::TurnOf(side) => format!("during {} turn", whose(*side)),
        Condition::CardsInHqAtMost(cards) => {
            format!("if HQ holds {} or fewer", count(*cards, "card"))
        }
        Condition::FirstPlayed(like) => format!("if it is the first {} this turn", bare(like)),
        Condition::NoIceHere => "if no ice protects this server".to_owned(),
        Condition::HostIsNot(kind) => format!("unless it is on a {}", kind_of_ice(*kind)),
        Condition::Encountering(like) => format!("if the ice is {}", a(like)),
        Condition::EncounteringKind(kind) => {
            format!("if the ice is a {}", kind_of_ice(*kind))
        }
        Condition::EncounteredHosts(like) => format!("if the ice hosts {}", a(like)),
        Condition::RunOnHostServer => "during a run on the server it is at".to_owned(),
        Condition::RunOn(at) => format!("during a run on {}", server(*at)),
        Condition::PrintedUnbrokenBy(kind) => {
            format!("if no {} broke a printed subroutine", subtype(*kind))
        }
        Condition::PickedAny => "if any were chosen".to_owned(),
        Condition::FaceupInArchives(like) => format!("if {} is faceup in Archives", a(like)),
        Condition::IsStolen => "if you have stolen it".to_owned(),
        Condition::GripAtLeast(cards) => {
            format!("if your grip holds {} or more", count(*cards, "card"))
        }
        Condition::EncounteredWithin(kind) => {
            format!(
                "if the ice has no more strength than it has {}s",
                counter(*kind)
            )
        }
        Condition::DamageTrashedNamedCard => "if the named card was trashed".to_owned(),
        Condition::PointsAtLeast(side, points) => {
            let points = count(*points as usize, "agenda point");
            format!("if {} {points} or more", has(*side))
        }
        Condition::DamageTrashedNamed => "if a card of the chosen type was trashed".to_owned(),
        Condition::EncounteredStrengthAtMost(strength) => {
            format!("if the ice has {strength} or less strength")
        }
        Condition::TrashedThisEncounter => "if one was trashed this encounter".to_owned(),
        Condition::AccessesLeft(cards) => {
            format!("if you may access {} or more", count(*cards, "more card"))
        }
        Condition::HoldsCard => "if it hosts a card".to_owned(),
        Condition::CopiesInScoreArea(_, copies) => {
            format!("if a score area holds {copies} or more copies of it")
        }
        Condition::RunOnMark => "during a run on your mark".to_owned(),
        Condition::BrokeThisEncounter => "if you broke a subroutine this encounter".to_owned(),
        Condition::IceWhereRun => "if ice protects the attacked server".to_owned(),
        Condition::OnlyIceHere => "if no other ice protects this server".to_owned(),
        Condition::Installed(side, like) => {
            format!("if {} {} installed", has(*side), a(like))
        }
        Condition::OtherInstalled(side, like) => {
            let other = format!("another {}", bare(like));
            format!("if {} {other} installed", has(*side))
        }
        Condition::CorpCreditsAtLeast(credits) => {
            format!(
                "if the Corp has {} or more",
                count(*credits as usize, "credit")
            )
        }
        Condition::RunEventActive => "while a run event is resolving".to_owned(),
        Condition::NoActionYet => "as the first action of the turn".to_owned(),
        Condition::PlayedFromDiscard => "if it was played from the discard pile".to_owned(),
        Condition::Protects(at) => format!("if it protects {}", servers(*at)),
        Condition::ThisIs(like) => format!("if it is {}", a(like)),
        Condition::ArchivesUntouched => "if no card went to Archives this turn".to_owned(),
        Condition::FacedownInArchives => "if Archives holds a facedown card".to_owned(),
        Condition::MemoryFull => "if you have no memory left".to_owned(),
        Condition::MemoryUnused => "if you have memory left".to_owned(),
        Condition::RezzedIceWhereRun => "if rezzed ice protects the server you ran".to_owned(),
        Condition::Running => "during a run".to_owned(),
        Condition::RunHere => "during a run on this server".to_owned(),
        Condition::RunElsewhere => "during a run on another server".to_owned(),
        Condition::RunnerOutOfClicks => "if you have no clicks left".to_owned(),
        Condition::RunnerClicksAtLeast(clicks) => {
            format!(
                "if you have {} or more left",
                count(*clicks as usize, "click")
            )
        }
        Condition::Hosts(all) => {
            let all = all.iter().map(a).collect::<Vec<_>>();
            format!("if it hosts {}", all.join(" and "))
        }
    }
}

/// Why this side cannot use something, as a sentence for them.
pub fn refusal(side: Side, refusal: &Refusal) -> String {
    let short = |needs: u32, has: u32, one: &str| {
        let needs = count(needs as usize, one);
        match has {
            0 => format!("It takes {needs}, and you have none."),
            _ => format!("It takes {needs}, and you have {has}."),
        }
    };
    match *refusal {
        Refusal::NotYourTurn => "That has to wait for your turn.".to_owned(),
        Refusal::RunInProgress => "That has to wait until the run is over.".to_owned(),
        Refusal::NotNow => "You can't do that at this moment.".to_owned(),
        Refusal::SameAction => "This has to be an action you haven't taken this turn.".to_owned(),
        Refusal::NoEncounter => match side {
            Side::Corp => "It is used while the Runner is encountering ice.".to_owned(),
            Side::Runner => "It is used while encountering ice.".to_owned(),
        },
        Refusal::NotAccessing => "It is used while accessing a card.".to_owned(),
        Refusal::NothingToPrevent => "There is nothing for it to prevent now.".to_owned(),
        Refusal::NotApproached => {
            "Ice is rezzed when the Runner approaches it during a run.".to_owned()
        }
        Refusal::Only(condition) => {
            let when = told_to(side, &when(condition));
            match when.strip_prefix("unless ") {
                Some(rest) => format!("Not if {rest}."),
                None => format!("Only {when}."),
            }
        }
        Refusal::NotTagged => "You can trash it only if the Runner is tagged.".to_owned(),
        Refusal::Used(often) => {
            let often = match often {
                Often::OncePerTurn => "turn",
                Often::OncePerRun => "run",
                Often::OncePerEncounter => "encounter",
            };
            format!("It works once per {often}, and has been used.")
        }
        Refusal::Barred => "A card doesn't allow it now.".to_owned(),
        Refusal::NothingToDo => "There is nothing for it to do now.".to_owned(),
        Refusal::WrongIce(kind) => format!("It only works on a {}.", kind_of_ice(kind)),
        Refusal::Weak { needs, has } => {
            format!("Its strength is {has}, and the ice has {needs}.")
        }
        Refusal::NoIce => "It goes on a piece of ice, and there is none.".to_owned(),
        Refusal::NoServer => "There is no server it can go in.".to_owned(),
        Refusal::Memory { needs, has } => {
            format!("It takes {needs} memory, and you have {has} for it.")
        }
        Refusal::Advancements { needs, has } => {
            format!("It takes {needs} advancement counters to score, and has {has}.")
        }
        Refusal::Clicks { needs: 1, .. } => "You have no clicks left.".to_owned(),
        Refusal::Clicks { needs, has } => short(needs, has, "click"),
        Refusal::Credits { needs, has } => short(needs, has, "credit"),
        Refusal::Cost(cost) => format!("You can't {}.", told_to(side, &self::cost(cost))),
    }
}

/// Something that happened, in words that follow "if".
fn did(deed: &Deed) -> String {
    match deed {
        Deed::Played(like) => format!("{} was played", a(like)),
        Deed::Installed(like) => format!("you installed {}", a(like)),
        Deed::InstalledFromThis => "you installed a card from it".to_owned(),
        Deed::InstalledFromHq => "the Corp installed a card from HQ".to_owned(),
        Deed::Rezzed(like) => format!("the Corp rezzed {}", a(like)),
        Deed::RezzedThis => "it was rezzed".to_owned(),
        Deed::DerezzedIce => "ice was derezzed".to_owned(),
        Deed::ScoredThis => "it was scored".to_owned(),
        Deed::ScoredAfterWaiting => {
            "the Corp scored an agenda installed on an earlier turn".to_owned()
        }
        Deed::Stole => "you stole an agenda".to_owned(),
        Deed::TookAgenda => "an agenda was scored or stolen".to_owned(),
        Deed::Robbed => "you stole or trashed a Corp card".to_owned(),
        Deed::RigTrashed(like) => format!("{} you had installed was trashed", a(like)),
        Deed::TrashedOwn => "you trashed one of your installed cards".to_owned(),
        Deed::RanSuccessfully(at) => {
            format!("you made a successful run on {}", servers(*at))
        }
        Deed::RanHere => "you made a successful run on this server".to_owned(),
        Deed::PassedIce => "you passed ice".to_owned(),
        Deed::BrokeSubroutine => "you broke a subroutine".to_owned(),
        Deed::SubroutineResolved => "a subroutine resolved".to_owned(),
        Deed::Breached(at) => format!("you breached {}", servers(*at)),
        Deed::Accessed => "you accessed a card".to_owned(),
        Deed::GainedClicksInRun => "you gained clicks during a run".to_owned(),
    }
}

/// When something happened.
pub(super) const fn then(span: Span) -> &'static str {
    match span {
        Span::ThisTurn => "this turn",
        Span::RunnersLastTurn => "during your last turn",
        Span::ThisRun => "this run",
    }
}

const fn has(side: Side) -> &'static str {
    match side {
        Side::Corp => "the Corp has",
        Side::Runner => "you have",
    }
}

pub(super) const fn whose(side: Side) -> &'static str {
    match side {
        Side::Corp => "the Corp's",
        Side::Runner => "your",
    }
}

/// A kind of card without an article, such as "rezzed upgrade".
pub(super) fn bare(like: &Filter) -> String {
    let one = a(like);
    let name = one.strip_prefix("an ").or_else(|| one.strip_prefix("a "));
    name.unwrap_or(&one).to_owned()
}
