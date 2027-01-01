//! What effects do, in words.

use icebreach_engine::ability::{
    Amount, Change, Do, Duration, Filter, Forbidden, Pick, Price, RigType, Scope, Stat, Where,
    Which,
};
use icebreach_engine::{Condition, DamageKind, Effect, IceKind, Servers, Side};

use super::conditions::{bare, when};
use super::told::told_to;
use super::{
    a, cost, count, counter, deck_of, each_of, kind_of_damage, number, picking, place_of, sentence,
    server, subtype, within,
};
use crate::reading;

/// What picking one of the options a card gives this player does, in words for
/// them.
pub fn option(effects: &[Effect], by: Side) -> String {
    let deck = deck_of(by);
    let all = effects.iter().map(|effect| match effect {
        Effect::GainClicks(clicks) => format!("gain {}", count(*clicks as usize, "click")),
        Effect::Run(plan) => format!("run {}", servers(plan.servers)),
        Effect::Place(kind, amount, Which::This | Which::It) => {
            format!("place {} on it", number(*amount, counter(*kind)))
        }
        Effect::Install(install) => {
            let price = match install.price {
                Price::Full => String::new(),
                Price::Less(less) => format!(", paying {} less", count(less as usize, "credit")),
                Price::More(more) => format!(", paying {} more", count(more as usize, "credit")),
                Price::LessEach(of) => format!(", paying 1 credit less for each {}", each_of(of)),
                Price::Free | Price::NoCredits => " for free".to_owned(),
            };
            let from = place_of(&install.from, by);
            format!("install {} from {from}{price}", a(&install.like))
        }
        Effect::Draw(cards) => format!("draw {}", number(*cards, "card")),
        Effect::RemoveTags(1) => "remove 1 tag".to_owned(),
        Effect::RemoveTags(tags) => format!("remove up to {tags} tags"),
        Effect::ClicksNextTurn(side, clicks) => {
            let who = if *side == by {
                "you have"
            } else {
                match side {
                    Side::Corp => "the Corp has",
                    Side::Runner => "the Runner has",
                }
            };
            let compared = if *clicks < 0 { "fewer" } else { "more" };
            let clicks = count(clicks.unsigned_abs() as usize, "click");
            format!("{who} {clicks} {compared} next turn")
        }
        Effect::LookAtTop { cards, then, deck } => {
            let top = told_to(by, &top_of(*cards, *deck));
            let look = format!("look at the top {top}");
            match first_pick(then) {
                Some(pick) if pick.then == Do::Arrange => format!("{look} and arrange them"),
                Some(pick) if pick.then == Do::Reveal => {
                    format!("{look}, to reveal {}", a(&pick.like))
                }
                _ if then[..] == [Effect::RevealLookedAt] => format!("reveal the top {top}"),
                _ => look,
            }
        }
        Effect::MayPlay(_, like) => format!("play {}", a(like)),
        Effect::NameType(kind) => format!("choose {}", types_of_card(*kind)),
        Effect::PayAsMany(up_to, _) => {
            let of = told_to(by, &each_of(*up_to));
            format!("pay up to 1 credit for each {of}")
        }
        Effect::SetOtherSide(id) => {
            let side = icebreach_engine::cards::find(id);
            let title = side.map_or("the other side", |def| def.title);
            format!("choose {title} in secret")
        }
        Effect::TakeDifferentAction => {
            "take an action you have not taken this turn, for 1 click less".to_owned()
        }
        // The Runner cannot remove bad publicity, but some of their cards make
        // the Corp do it.
        Effect::RemoveBadPublicity(amount) => match by {
            Side::Corp => format!("remove {amount} bad publicity"),
            Side::Runner => format!("the Corp removes {amount} bad publicity"),
        },
        Effect::Pick(pick) => told_to(by, &picking(pick, by)),
        Effect::AccessHq => "access a card in HQ at random".to_owned(),
        Effect::GainCredits(amount) => format!("gain {}", number(*amount, "credit")),
        Effect::Dig { like, cards, .. } => format!(
            "turn over {deck} until {} turn up, and install 1 of them for free",
            kinds(*cards, like)
        ),
        Effect::Shuffle => format!("shuffle {deck}"),
        Effect::Search(like) => format!("search {deck} for {}", a(like)),
        Effect::EncounteredBecomes(kind) => format!("make it a {}", kind_of_ice(*kind)),
        Effect::BecomeKind(kind) => format!("become a {}", kind_of_ice(*kind)),
        Effect::As(side, effects) if *side == by => within(&option(effects, by)),
        Effect::AddToScoreArea(points) => {
            let unit = if points.abs() == 1 { "point" } else { "points" };
            format!("add it to your score area as an agenda worth {points} {unit}")
        }
        Effect::ShuffleThisIn => format!("shuffle it into {deck}"),
        Effect::RemoveThis => "it is removed from the game".to_owned(),
        Effect::Trash(Which::This) => "trash it".to_owned(),
        Effect::Pay { costs, then } => {
            let costs: Vec<String> = costs.iter().map(|cost| self::cost(*cost)).collect();
            if then.is_empty() {
                costs.join(" and ")
            } else {
                paying_for(&costs.join(" and "), &within(&option(then, by)))
            }
        }
        other => told_to(by, &subroutine(std::slice::from_ref(other)).0),
    });
    let all: Vec<String> = all.map(|one| within(&one)).collect();
    if all.is_empty() {
        "Decline".to_owned()
    } else {
        sentence(&all.join(", then "))
    }
}

/// "Pay 2 credits to draw 1 card". What comes of it is not always something the
/// player does.
fn paying_for(costs: &str, then: &str) -> String {
    let happens = ["the Runner ", "the Corp ", "you "];
    if happens.iter().any(|who| then.starts_with(who)) {
        format!("{costs} so that {then}")
    } else if then.starts_with(|letter: char| letter.is_ascii_digit()) {
        format!("{costs} to do {then}")
    } else {
        format!("{costs} to {then}")
    }
}

/// What is first picked among the cards looked at.
fn first_pick(effects: &[Effect]) -> Option<&Pick> {
    effects
        .iter()
        .flat_map(Effect::all)
        .find_map(|effect| match effect {
            Effect::Pick(pick) => Some(pick),
            _ => None,
        })
}

/// "card of R&D", "3 cards of your stack".
fn top_of(cards: Amount, deck: Side) -> String {
    let deck = deck_of(deck);
    match cards {
        Amount::Fixed(1) => format!("card of {deck}"),
        cards => format!("{} of {deck}", number(cards, "card")),
    }
}

/// The servers a card lets the Runner run, such as "any server".
pub(super) fn servers(servers: Servers) -> &'static str {
    match servers {
        Servers::Any => "any server",
        Servers::Central => "a central server",
        Servers::Remote => "a remote server",
        Servers::Hq => "HQ",
        Servers::Rd => "R&D",
        Servers::Archives => "Archives",
        Servers::Mark => "your mark",
        Servers::HqOrRd => "HQ or R&D",
        Servers::CentralNotRunThisTurn => "a central server you have not run this turn",
        Servers::LastRun => "the same server again",
        Servers::ProtectedByIce => "a server protected by ice",
    }
}

/// Everything these do, in a single line.
fn in_one(effects: &[Effect]) -> String {
    let each = effects
        .iter()
        .map(|effect| subroutine(std::slice::from_ref(effect)).0);
    let mut each = each.enumerate().map(|(index, effect)| match index {
        0 => effect,
        _ => within(&effect),
    });
    let first = each.next().unwrap_or_default();
    each.fold(first, |all, next| format!("{all} and {next}"))
}

/// "2 programs", "2 pieces of hardware".
pub(super) fn kinds(cards: usize, like: &Filter) -> String {
    match like {
        Filter::Hardware => format!("{cards} pieces of hardware"),
        like => count(cards, &bare(like)),
    }
}

/// A subroutine: its main point, and a second line when it has more to say.
pub fn subroutine(effects: &[Effect]) -> (String, String) {
    let mut parts = effects.iter().map(|effect| match effect {
        Effect::OneOf { options, .. } => {
            let real = options.iter().filter(|option| !option.effects.is_empty());
            let real: Vec<String> = real.map(|option| subroutine(&option.effects).0).collect();
            let [first, rest @ ..] = real.as_slice() else {
                return Default::default();
            };
            if real.len() < options.len() {
                let may = first.replacen("Corp ", "Corp may ", 1);
                return (may.replace(" draws ", " draw "), String::new());
            }
            let rest = rest.iter().map(|option| within(option));
            let all: Vec<String> = [first.clone()].into_iter().chain(rest).collect();
            (all.join(" or "), "the Corp chooses".to_owned())
        }
        Effect::GiveTags(amount) => (format!("Take {}", number(*amount, "tag")), String::new()),
        Effect::EndRun => ("End the run".to_owned(), String::new()),
        Effect::Trace { base, then } => (
            format!("Trace {base}"),
            format!("if successful, {}", within(&in_one(then))),
        ),
        Effect::RevealGrip => ("Reveal your grip".to_owned(), String::new()),
        // The Corp named a type when the encounter began.
        Effect::If {
            condition: Condition::TypeNamed(first),
            ..
        } => match first {
            RigType::Event => (
                "Corp may trash a card of the chosen type".to_owned(),
                String::new(),
            ),
            _ => Default::default(),
        },
        Effect::If {
            condition: Condition::Counters(kind, least),
            then,
            otherwise,
        } if !otherwise.is_empty() => (
            in_one(otherwise),
            format!(
                "or with {least} or more {}s, {}",
                counter(*kind),
                within(&in_one(then))
            ),
        ),
        Effect::If {
            condition: Condition::TrashedThisEncounter,
            otherwise,
            ..
        } => (
            subroutine(otherwise).0,
            "unless one was trashed this encounter".to_owned(),
        ),
        Effect::If {
            condition, then, ..
        } => (in_one(then), when(condition)),
        Effect::Damage(kind, Amount::Each(each, of)) => {
            let kind = kind_of_damage(*kind);
            let of = each_of(*of);
            (format!("{each} {kind} damage for each {of}"), String::new())
        }
        Effect::Damage(kind, Amount::AtMost(most, of)) => {
            let kind = kind_of_damage(*kind);
            let of = each_of(*of);
            (
                format!("1 {kind} damage for each {of}"),
                format!("up to {most}"),
            )
        }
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
        effect if reading::trashes_from_rig(effect) == Some(&Filter::Hardware) => (
            "Trash a piece of hardware".to_owned(),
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
            "on any card that can be advanced".to_owned(),
        ),
        Effect::Install(install) if install.like == Filter::Ice => {
            let from = place_of(&install.from, Side::Corp);
            let to = match install.to {
                Where::AnotherServer => " on another server",
                _ => "",
            };
            (
                "Corp may install ice".to_owned(),
                format!("from {from}{to}, for free"),
            )
        }
        Effect::Install(_) => ("Corp may install a card".to_owned(), String::new()),
        Effect::MayRez(_, less) => (
            "Corp may rez ice".to_owned(),
            format!("paying {} less", count(*less as usize, "credit")),
        ),
        Effect::ResolveSubroutine(kind) => {
            let kind = kind_of_ice(*kind);
            let main = "Resolve a subroutine on other ice".to_owned();
            (main, format!("on a rezzed {kind}, the Corp chooses"))
        }
        Effect::Draw(cards) => (
            format!("Corp draws {}", number(*cards, "card")),
            String::new(),
        ),
        Effect::Forbid(Duration::Run, Forbidden::StealingAndTrashing) => (
            "No stealing or trashing".to_owned(),
            "for the rest of this run".to_owned(),
        ),
        Effect::Forbid(duration, forbidden) => (
            match forbidden {
                Forbidden::Scoring => "Corp can't score agendas".to_owned(),
                Forbidden::Success => "Runs can't be successful".to_owned(),
                Forbidden::StealingAndTrashing => "No stealing or trashing".to_owned(),
                Forbidden::EndingTheRunHere => "This ice can't end the run".to_owned(),
                Forbidden::BreakingPrinted => {
                    "You can't break printed subroutines on this ice".to_owned()
                }
                Forbidden::PayingIce(kind) => {
                    format!("You can't use paid abilities on {} ice", subtype(*kind))
                }
            },
            during(*duration).to_owned(),
        ),
        Effect::Pick(pick) => {
            let main = picking(pick, Side::Corp);
            let main = if pick.at_least == 0 {
                format!("Corp may {main}")
            } else {
                sentence(&main)
            };
            let after = within(&subroutine(&pick.after).0);
            (main, after)
        }
        Effect::LookAtTop { cards, then, deck } => match &then[..] {
            [Effect::RevealLookedAt] => (
                format!("Reveal the top {}", within(&top_of(*cards, *deck))),
                String::new(),
            ),
            [Effect::Pick(pick)] if pick.then == Do::Arrange => (
                "Corp arranges the top of R&D".to_owned(),
                format!("its top {}", number(*cards, "card")),
            ),
            _ => {
                let top = format!("Corp looks at the top {}", top_of(*cards, *deck));
                (top, subroutine(then).0.replacen("Corp ", "and ", 1))
            }
        },
        Effect::SetAside {
            cards,
            deck: Side::Corp,
            ..
        } => plain(&format!("Set aside the top {}", top_of(*cards, Side::Corp))),
        Effect::SetAside {
            cards,
            deck: Side::Runner,
            ..
        } => (
            format!("Reveal the top {}", top_of(*cards, Side::Runner)),
            "1 of them goes to your grip and the Corp gains its cost".to_owned(),
        ),
        Effect::Place(kind, amount, which) => {
            let on = match which {
                Which::This => "this ice",
                which => that(*which),
            };
            let counters = number(*amount, counter(*kind));
            plain(&format!("Place {counters} on {on}"))
        }
        Effect::Trash(Which::This) => plain("Trash this ice"),
        Effect::Trash(which) => plain(&format!("Trash {}", that(*which))),
        Effect::LoseClicks(u32::MAX) => ("Lose all your clicks".to_owned(), String::new()),
        Effect::LoseClicks(clicks) => (
            format!("Lose {}", count(*clicks as usize, "click")),
            String::new(),
        ),
        Effect::As(side, effects) if effects.len() == 1 => match &effects[0] {
            Effect::GainCredits(amount) if *side == Side::Runner => {
                plain(&format!("You gain {}", number(*amount, "credit")))
            }
            Effect::Draw(cards) => (format!("Draw {}", number(*cards, "card")), String::new()),
            effect => subroutine(std::slice::from_ref(effect)),
        },
        Effect::As(_, effects) => plain(&in_one(effects)),
        Effect::Change(
            Duration::Run,
            Change {
                stat: Stat::Strength,
                of: Scope::Every(Filter::Ice),
                by,
                less: false,
                ..
            },
        ) => (
            format!("All ice gets +{} strength", by.least()),
            "for the rest of this run".to_owned(),
        ),
        Effect::Change(duration, change) => (changed(change), during(*duration).to_owned()),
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
        Effect::LoseCredits(Side::Corp, amount) => {
            plain(&format!("Corp loses {}", number(*amount, "credit")))
        }
        Effect::Pay { costs, then } => {
            let costs: Vec<String> = costs.iter().map(|cost| self::cost(*cost)).collect();
            let to = within(&in_one(then));
            let costs = costs.join(" and ").replace(" from hand", " from HQ");
            (format!("Corp {costs} to {to}"), String::new())
        }
        Effect::BackToOutermost => (
            "Send you back to the outermost position".to_owned(),
            "where you may jack out".to_owned(),
        ),
        Effect::Bypass => ("Bypass the ice".to_owned(), String::new()),
        Effect::AccessOnly(_) => (
            "You can access only this card".to_owned(),
            "for the rest of this run".to_owned(),
        ),
        Effect::CannotAccess(_) => (
            "You can't access this card".to_owned(),
            "for the rest of this run".to_owned(),
        ),
        Effect::ShuffleAllIn => plain("Shuffle your hand and discard pile into your deck"),
        Effect::Shuffle => plain("Shuffle your deck"),
        Effect::RemoveFromTop(cards) => plain(&format!(
            "Remove the top {} of your deck from the game",
            count(*cards, "card")
        )),
        Effect::GainClicks(clicks) => plain(&format!("Gain {}", count(*clicks as usize, "click"))),
        Effect::ClicksNextTurn(side, clicks) => {
            let who = match side {
                Side::Corp => "Corp has",
                Side::Runner => "You have",
            };
            let compared = if *clicks < 0 { "fewer" } else { "more" };
            let clicks = count(clicks.unsigned_abs() as usize, "click");
            plain(&format!("{who} {clicks} {compared} next turn"))
        }
        Effect::RemoveTags(tags) => {
            plain(&format!("Remove up to {}", count(*tags as usize, "tag")))
        }
        Effect::RemoveAnyTags => plain("Remove any number of tags"),
        Effect::TakeBadPublicity(amount) => plain(&format!("Corp takes {amount} bad publicity")),
        Effect::RemoveBadPublicity(amount) => {
            plain(&format!("Corp removes {amount} bad publicity"))
        }
        Effect::Reveal(which) => plain(&format!("Reveal {}", that(*which))),
        Effect::RevealAtRandom(side, cards, _) => {
            let hand = match side {
                Side::Corp => "HQ",
                Side::Runner => "your grip",
            };
            plain(&format!(
                "Reveal {} from {hand} at random",
                count(*cards, "card")
            ))
        }
        Effect::RemoveCounters(kind, amount) => plain(&format!(
            "Remove {} from it",
            count(*amount as usize, counter(*kind))
        )),
        Effect::TakeCredits(credits) => plain(&format!(
            "Take {} from it",
            count(*credits as usize, "credit")
        )),
        Effect::TrashFromTop(cards) => plain(&format!(
            "Trash the top {} of your deck",
            count(*cards, "card")
        )),
        Effect::ShuffleThisIn => plain("Shuffle it into its owner's deck"),
        Effect::RemoveThis => plain("Remove it from the game"),
        Effect::Derez(which) => plain(&format!("Derez {}", that(*which))),
        Effect::Rez(which) => (format!("Rez {}", that(*which)), "for free".to_owned()),
        Effect::CannotScore(which) => (
            format!("Corp can't score {}", that(*which)),
            "for the rest of this turn".to_owned(),
        ),
        Effect::CannotRez(which) => (
            format!("Corp can't rez {}", that(*which)),
            "for the rest of this turn".to_owned(),
        ),
        Effect::MayScore(which) => plain(&format!("Corp may score {}", that(*which))),
        Effect::SkipDiscard => plain("Skip your discard step this turn"),
        Effect::Repeat(times, effects) => {
            (in_one(effects), format!("done {}", number(*times, "time")))
        }
        Effect::TrashRoot => plain("Trash every card in the root of this server"),
        Effect::BecomeKind(kind) => (
            format!("This ice becomes a {}", kind_of_ice(*kind)),
            "for as long as it is rezzed".to_owned(),
        ),
        Effect::Purge => plain("Purge virus counters"),
        Effect::TurnArchivesDown => plain("Turn every card in Archives facedown"),
        Effect::EncounteredBecomes(kind) => (
            format!("The ice becomes a {}", kind_of_ice(*kind)),
            "for the rest of this encounter".to_owned(),
        ),
        Effect::NameType(kind) => plain(&format!("Choose {}", types_of_card(*kind))),
        Effect::Whenever(watch) => (in_one(&watch.effects), during(watch.until).to_owned()),
        Effect::RepeatWhile(condition, effects) => {
            (in_one(effects), format!("and again {}", when(condition)))
        }
        Effect::PayAsMany(up_to, then) => (
            format!("Pay up to 1 credit for each {}", each_of(*up_to)),
            within(&in_one(then)),
        ),
        Effect::TrashUnlessPaid(like, credits) => (
            format!("Trash every {}", bare(like)),
            format!("unless you pay {} each", count(*credits as usize, "credit")),
        ),
        Effect::TakeDifferentAction => (
            "Take an action you have not taken this turn".to_owned(),
            "for 1 click less".to_owned(),
        ),
        Effect::NameCard(like) => plain(&format!("Name {}", a(like))),
        Effect::StealAccessed => plain("Steal it, ignoring all costs"),
        Effect::Search(like) => plain(&format!("Search your deck for {}", a(like))),
        Effect::SearchToTop(like) => (
            format!("Search your deck for {}", a(like)),
            "to put on top".to_owned(),
        ),
        Effect::Dig { like, cards, then } => (
            format!(
                "Reveal cards from your deck until {} turn up",
                kinds(*cards, like)
            ),
            within(&in_one(then)),
        ),
        Effect::LookAtRd => plain("Look at the top card of R&D"),
        Effect::PutOnTop(which) => {
            plain(&format!("Put {} on top of its owner's deck", that(*which)))
        }
        Effect::PutOnBottom(which) => plain(&format!(
            "Put {} on the bottom of its owner's deck",
            that(*which)
        )),
        Effect::AddToHand(which) => plain(&format!("Add {} to its owner's hand", that(*which))),
        Effect::RevealLookedAt => plain("Reveal those cards"),
        Effect::TakeLookedAt => plain("Add those cards to your hand"),
        Effect::TakeFromTop(like) => (
            "Look at the top card of your deck".to_owned(),
            format!("and add it to your hand if it is {}", a(like)),
        ),
        Effect::MayPlay(_, like) => plain(&format!("You may play {}", a(like))),
        Effect::RezIt => plain("Rez it"),
        Effect::MoveToServerOf(which) => {
            plain(&format!("Move it to the server of {}", that(*which)))
        }
        Effect::MoveToAnotherRoot => plain("Move it to the root of another server"),
        Effect::MoveToOutermost => plain("Move this ice to the outermost position"),
        Effect::HostFromHq => plain("Host a card from HQ on it at random"),
        Effect::HostFromTop => plain("Host the top card of your deck on it"),
        Effect::TrashHosted => plain("Trash every card hosted on it"),
        Effect::ShuffleHostedIn => plain("Shuffle every card hosted on it into your deck"),
        Effect::Flip => plain("Flip your identity"),
        Effect::SetOtherSide(_) => plain("Secretly choose the other side of your identity"),
        Effect::AddToScoreArea(points) => {
            let points = match points.abs() {
                1 => format!("{points} point"),
                _ => format!("{points} points"),
            };
            plain(&format!("Add it to your score area, worth {points}"))
        }
        Effect::Win(_) => plain("Win the game"),
        Effect::TrashFromHq(cards) => {
            plain(&format!("Corp trashes {} from HQ", count(*cards, "card")))
        }
        Effect::TrashFromHqAtRandom(cards) => plain(&format!(
            "Corp trashes {} from HQ at random",
            count(*cards, "card")
        )),
        Effect::Sabotage(cards) => (
            format!("Sabotage {cards}"),
            "the Corp trashes that many cards from HQ or the top of R&D".to_owned(),
        ),
        Effect::IfIt(like, effects) => (in_one(effects), format!("if it is {}", a(like))),
        Effect::Psi { differ, same } => (
            "Both players bid 0 to 2 credits".to_owned(),
            [("if the bids differ", differ), ("if they match", same)]
                .into_iter()
                .filter(|(_, effects)| !effects.is_empty())
                .map(|(when, effects)| format!("{when}, {}", within(&in_one(effects))))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        Effect::Run(plan) => plain(&format!("Run {}", servers(plan.servers))),
        Effect::AccessMore(cards) => plain(&format!("Access {} more", number(*cards, "card"))),
        Effect::AccessHq => plain("Access a card in HQ at random"),
        Effect::Breach(at) => plain(&format!("Breach {}", server(*at))),
        Effect::InsteadOfBreach => plain("You do not breach this server"),
        Effect::BreachInstead(at) => plain(&format!("Breach {} instead", server(*at))),
        Effect::EncounterIce(which) => plain(&format!("Encounter {}", that(*which))),
        Effect::EncounterAgain => plain("Encounter the ice again"),
        Effect::TrashEncountered => plain("Trash the ice"),
        Effect::GainSubroutine(which, times, effects) => (
            format!("{} gains \"{}\"", sentence(that(*which)), in_one(effects)),
            match times {
                Amount::Fixed(1) => "for the rest of this run".to_owned(),
                times => format!("{}, for the rest of this run", number(*times, "time")),
            },
        ),
        Effect::MoveRunner(to) => plain(&format!(
            "Move to the outermost position of {}",
            server(*to)
        )),
        Effect::ResolveOn { which, optional } => plain(&format!(
            "Corp {} a subroutine on {}",
            if *optional { "may resolve" } else { "resolves" },
            that(*which)
        )),
        Effect::TrashToResolve => plain("You may trash the ice to resolve one of its subroutines"),
        Effect::LimitBreaks => (
            "You can break only 1 printed subroutine on this ice each encounter".to_owned(),
            "for the rest of this run".to_owned(),
        ),
        Effect::IdentifyMark => plain("Identify your mark"),
        Effect::ChooseServer { .. } => plain("Choose a server"),
        Effect::TurnHostedUp => plain("Turn the cards hosted on it faceup"),
        Effect::IceGains(effects) => (
            format!("The ice gains \"{}\"", in_one(effects)),
            "for the rest of this encounter".to_owned(),
        ),
        Effect::Break { up_to, kind, .. } => {
            let on = kind.map_or("piece of ice", kind_of_ice);
            plain(&match up_to {
                1 => format!("Break 1 subroutine on a {on}"),
                &usize::MAX => format!("Break any number of subroutines on a {on}"),
                up_to => format!("Break up to {up_to} subroutines on a {on}"),
            })
        }
        Effect::BreakOnHost => plain("Break 1 subroutine on the ice it is on"),
        Effect::AfterRun(effects) => (in_one(effects), "when the run ends".to_owned()),
        Effect::WhenTurnEnds(effects) => (in_one(effects), "when the turn ends".to_owned()),
    });
    let (main, mut more) = parts.next().unwrap_or_default();
    for (next, detail) in parts {
        more = [more, within(&next), detail]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
    }
    (main, more)
}

/// Something with nothing more to say.
fn plain(main: &str) -> (String, String) {
    (main.to_owned(), String::new())
}

/// How another card is meant.
const fn that(which: Which) -> &'static str {
    match which {
        Which::This | Which::It | Which::Cause => "it",
        Which::Host => "the card it is on",
        Which::Encountered => "the ice",
    }
}

/// How long something lasts.
const fn during(duration: Duration) -> &'static str {
    match duration {
        Duration::Encounter => "for the rest of this encounter",
        Duration::Run => "for the rest of this run",
        Duration::Turn => "for the rest of this turn",
    }
}

/// A number that is different, such as "Its strength is 2 higher".
fn changed(change: &Change) -> String {
    let whose = match &change.of {
        Scope::This | Scope::Cause => "its".to_owned(),
        Scope::Opponent => "your opponent's".to_owned(),
        Scope::Host | Scope::EncounteredIce(_) => "the ice's".to_owned(),
        Scope::Every(like) | Scope::Here(like) | Scope::AroundHost(like) => {
            format!("each {}'s", bare(like))
        }
    };
    let what = match change.stat {
        Stat::MaximumHandSize => "maximum hand size",
        Stat::Memory => "memory",
        Stat::Strength => "strength",
        Stat::PlayCost => "play cost",
        Stat::InstallCost => "install cost",
        Stat::RezCost => "rez cost",
        Stat::TrashCost => "trash cost",
        Stat::Requirement => "advancement requirement",
        Stat::Clicks => "clicks each turn",
        Stat::PointsToWin => "agenda points to win",
        Stat::Link => "link",
    };
    let which_way = if change.less { "lower" } else { "higher" };
    let by = match change.by {
        Amount::Fixed(by) => by.to_string(),
        Amount::Each(each, of) => format!("{each} for each {}", each_of(of)),
        Amount::Plus(least, of) => format!("{least}, and 1 more for each {}", each_of(of)),
        Amount::AtMost(most, of) => format!("1 for each {}, up to {most}", each_of(of)),
    };
    sentence(&format!("{whose} {what} is {which_way} by {by}"))
}

/// What a card of this type is called.
pub(super) const fn type_of_card(kind: RigType) -> &'static str {
    match kind {
        RigType::Event => "event",
        RigType::Hardware => "piece of hardware",
        RigType::Program => "program",
        RigType::Resource => "resource",
    }
}

/// "programs", "pieces of hardware".
pub(super) const fn types_of_card(kind: RigType) -> &'static str {
    match kind {
        RigType::Event => "events",
        RigType::Hardware => "pieces of hardware",
        RigType::Program => "programs",
        RigType::Resource => "resources",
    }
}

pub(super) const fn kind_of_ice(kind: IceKind) -> &'static str {
    match kind {
        IceKind::Barrier => "barrier",
        IceKind::CodeGate => "code gate",
        IceKind::Sentry => "sentry",
        IceKind::Other => "piece of ice",
    }
}
