//! What things are called, and how amounts are written.

use std::sync::LazyLock;

use icebreach_engine::ability::{
    Amount, Change, Cost, Count, Counter, Do, Duration, Filter, Forbidden, Pick, Price, RigType,
    Scope, Stat, Where, Which, Zone,
};
use icebreach_engine::{
    CardDef, CardType, Condition, DamageKind, Deed, Effect, IceKind, Often, Refusal, ServerId,
    Servers, Side, Span, Subtype,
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
        CardType::Ice { kind, .. } => ice_kind(kind),
    }
}

/// What a kind of ice is called.
#[must_use]
pub const fn ice_kind(kind: IceKind) -> &'static str {
    match kind {
        IceKind::Barrier => "Barrier",
        IceKind::CodeGate => "Code gate",
        IceKind::Sentry => "Sentry",
        IceKind::Other => "Ice",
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

/// The same for an amount printed on a card, which may depend on something.
fn number(amount: Amount, one: &str) -> String {
    match amount {
        Amount::Fixed(amount) => count(amount as usize, one),
        Amount::Each(each, of) => format!("{} for each {}", count(each as usize, one), each_of(of)),
        Amount::Plus(least, of) => format!("{least} {one}s, and 1 more for each {}", each_of(of)),
        Amount::AtMost(most, of) => format!("1 {one} for each {}, up to {most}", each_of(of)),
    }
}

/// What an amount is counted by.
pub fn each_of(count: Count) -> String {
    let counted = match count {
        Count::Counters(kind) => return format!("{} on it", counter(kind)),
        Count::Icebreakers => "icebreaker",
        Count::InHeap(_) => "card like it in the heap",
        Count::ClicksLeft => "click left",
        Count::CostOfTrashed => "credit the card you gave up costs",
        Count::PointsScoredThisTurn => "agenda point scored this turn",
        Count::AccessedThisRun => "card accessed this run",
        Count::ExcessAdvancements => "advancement counter too many",
        Count::CreditsJustLost => "credit lost",
        Count::TagsJustRemoved => "tag removed",
        Count::Tags => "tag",
        Count::IceProtecting(_) => "piece of ice there",
        Count::GuardedRemotes => "remote server with ice",
        Count::OtherUnrezzedIce => "other unrezzed piece of ice",
        Count::TypesInArchives => "card type faceup in Archives",
        Count::JustPicked => "card picked",
        Count::CardsInHq => "card in HQ",
        Count::CostOfLookedAt => "credit that card costs",
        Count::HardwareInRig(subtype) => {
            return format!("installed piece of {} hardware", self::subtype(subtype));
        }
        Count::RezzedIce(subtype) => {
            return format!("rezzed piece of {} ice", self::subtype(subtype));
        }
        Count::UniqueResources(subtype) => {
            return format!("unique {} resource installed", self::subtype(subtype));
        }
        Count::CoreDamage => "core damage taken",
        Count::BadPublicity => "bad publicity",
        Count::AgendasPicked => "agenda picked",
        Count::CardsInGrip => "card in your grip",
        Count::IcePassed => "piece of ice you passed",
        Count::CostOfPicked => "credit that card costs",
        Count::CopiesAcross => "copy of it in the other score area",
        Count::RigAtCostPicked => "installed card that costs as much",
        Count::AboutToDraw => "card you would draw",
        Count::InGrip(kind) => {
            return format!("{} in your grip", type_of_card(kind));
        }
        Count::JustPaid => "credit paid",
    };
    counted.to_owned()
}

/// What a counter is called.
pub const fn counter(kind: Counter) -> &'static str {
    match kind {
        Counter::Credit => "credit",
        Counter::Virus => "virus counter",
        Counter::Advancement => "advancement counter",
        Counter::Power => "power counter",
        Counter::Agenda => "agenda counter",
        Counter::BadPublicity => "bad publicity",
    }
}

/// One card of a kind, such as "a rezzed upgrade".
pub fn a(filter: &Filter) -> String {
    let (before, name, after) = parts(filter);
    let words = before
        .into_iter()
        .chain([name.unwrap_or("card".to_owned())]);
    let words = words.chain(after).collect::<Vec<_>>().join(" ");
    let vowel = words.starts_with(['a', 'e', 'i', 'o']) || words.starts_with("un");
    let uncounted = words.starts_with("hardware") || words.starts_with("uni");
    match (uncounted, vowel) {
        (true, _) if words.starts_with("uni") => format!("a {words}"),
        (true, _) => words,
        (_, true) => format!("an {words}"),
        (_, false) => format!("a {words}"),
    }
}

/// The words before the name of a kind of card, that name, and what follows.
fn parts(filter: &Filter) -> (Vec<String>, Option<String>, Vec<String>) {
    let name = |name: &str| (Vec::new(), Some(name.to_owned()), Vec::new());
    let before = |word: &str| (vec![word.to_owned()], None, Vec::new());
    match filter {
        Filter::Any => (Vec::new(), None, Vec::new()),
        Filter::CostAtLeast(least) => {
            let costly = vec![format!("that costs {least} or more")];
            (Vec::new(), None, costly)
        }
        Filter::Agenda => name("agenda"),
        Filter::Asset => name("asset"),
        Filter::Upgrade => name("upgrade"),
        Filter::Operation => name("operation"),
        Filter::Event => name("event"),
        Filter::Ice => name("piece of ice"),
        Filter::Program => name("program"),
        Filter::Hardware => name("hardware"),
        Filter::Resource => name("resource"),
        Filter::Is(subtype) => before(&self::subtype(*subtype)),
        Filter::Unique => before("unique"),
        Filter::Called(id) => name(&match icebreach_engine::cards::find(id) {
            Some(def) => format!("copy of {}", def.title),
            None => "copy of it".to_owned(),
        }),
        Filter::Rezzed => before("rezzed"),
        Filter::Unrezzed => before("unrezzed"),
        Filter::Advanceable => (Vec::new(), None, vec!["that can be advanced".to_owned()]),
        Filter::TrashesItself => (Vec::new(), None, vec!["that trashes itself".to_owned()]),
        Filter::NotInstalledThisTurn => (
            Vec::new(),
            None,
            vec!["that was not installed this turn".to_owned()],
        ),
        Filter::With(kind) => (
            Vec::new(),
            None,
            vec![match kind {
                Counter::Credit => "with credits on it".to_owned(),
                Counter::BadPublicity => "with bad publicity on it".to_owned(),
                kind => format!("with {}s on it", counter(*kind)),
            }],
        ),
        Filter::PointsAtMost(points) => (
            Vec::new(),
            None,
            vec![format!(
                "worth {} or fewer",
                count(*points as usize, "point")
            )],
        ),
        Filter::Not(other) => {
            let (before, name, after) = parts(other);
            let words: Vec<_> = before.into_iter().chain(name).chain(after).collect();
            let other = vec![format!("other than {}", words.join(" "))];
            (Vec::new(), None, other)
        }
        Filter::Either(filters) => {
            let words = filters.iter().map(|filter| {
                let (before, name, after) = parts(filter);
                let words: Vec<_> = before.into_iter().chain(name).chain(after).collect();
                words.join(" ")
            });
            name(&words.collect::<Vec<_>>().join(" or "))
        }
        Filter::Both(filters) => {
            let mut all = (Vec::new(), None, Vec::new());
            for (before, name, after) in filters.iter().map(parts) {
                all.0.extend(before);
                all.1 = all.1.or(name);
                all.2.extend(after);
            }
            all
        }
    }
}

/// A subtype as printed, but without its capitals: "gray ops".
#[must_use]
pub fn subtype(subtype: Subtype) -> String {
    let mut words = String::new();
    for letter in format!("{subtype:?}").chars() {
        if letter.is_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.extend(letter.to_lowercase());
    }
    match subtype {
        Subtype::Ai | Subtype::Ap => words.to_uppercase(),
        _ => words,
    }
}

/// What is printed between a card's name and its text: "ICE: Barrier, AP".
#[must_use]
pub fn type_line(def: &CardDef) -> String {
    let kind = match def.card_type {
        CardType::Ice { .. } => "ICE",
        CardType::Program { .. } => "Program",
        _ => kind(def),
    };
    let subtypes = def.subtypes.iter().map(|it| sentence(&subtype(*it)));
    let subtypes: Vec<String> = subtypes.collect();
    if subtypes.is_empty() {
        return kind.to_owned();
    }
    format!("{kind}: {}", subtypes.join(", "))
}

/// The strength of ice or an icebreaker, or what an agenda is worth and how many
/// advancements it needs. `now` is the strength or the advancements at the
/// moment, if they can be other than printed.
#[must_use]
pub fn numbers_line(def: &CardDef, now: Option<u32>) -> Option<String> {
    let printed = match def.card_type {
        CardType::Agenda { requirement, .. } => requirement,
        _ => def.strength()?,
    };
    let now = now.unwrap_or(printed);
    let mut line = match def.card_type {
        CardType::Agenda { points, .. } => {
            let points = count(points as usize, "point");
            format!("{points} for {}", count(now as usize, "advancement"))
        }
        _ => format!("Strength {now}"),
    };
    if now != printed {
        line += &format!(", printed {printed}");
    }
    Some(line)
}

/// Where a player picks cards from. Nothing if it is plain to see.
fn place_of(zones: &[Zone], by: Side) -> String {
    let places = zones.iter().map(|zone| match (zone, by) {
        (Zone::Hand, Side::Corp) => "HQ",
        (Zone::Deck | Zone::DeckJustBelow, Side::Corp) => "R&D",
        (Zone::Deck | Zone::DeckJustBelow, Side::Runner) => "your stack",
        (Zone::OtherRoots, _) => "another server",
        (Zone::FacedownArchives, _) => "Archives",
        (Zone::Discard | Zone::JustDiscarded, Side::Corp) => "Archives",
        (Zone::Grip, _) | (Zone::Hand, Side::Runner) => "your grip",
        (Zone::Heap, _) | (Zone::Discard | Zone::JustDiscarded, Side::Runner) => "your heap",
        (Zone::StolenForTags, _) => "your score area",
        (Zone::ReplaceableWhereRun, _) => "the attacked server",
        (
            Zone::OnThis
            | Zone::LookedAt
            | Zone::Installed(_)
            | Zone::RigWithinTrashed
            | Zone::IceWhereRun
            | Zone::IceElsewhere
            | Zone::IceHere
            | Zone::IceWhereChosen
            | Zone::RootHere
            | Zone::Revealed
            | Zone::CopiesOfAccessed,
            _,
        ) => "",
    });
    let places: Vec<&str> = places.filter(|place| !place.is_empty()).collect();
    places.join(" or ")
}

/// What a player does with a card they pick, such as "trash a program", in
/// words for the Runner.
pub fn picking(pick: &Pick, by: Side) -> String {
    let is_from = |side| pick.from.contains(&Zone::Installed(side));
    let one = match pick.like {
        Filter::Any if is_from(Side::Runner) => "one of your cards".to_owned(),
        Filter::Any if is_from(Side::Corp) || pick.from.contains(&Zone::CopiesOfAccessed) => {
            "one of the Corp's cards".to_owned()
        }
        ref like => a(like),
    };
    let from = match place_of(&pick.from, by) {
        place if place.is_empty() => String::new(),
        place => format!(" from {place}"),
    };
    let yours = !is_from(Side::Corp)
        && (by == Side::Runner || is_from(Side::Runner) || pick.from.contains(&Zone::Heap));
    let (hand, deck) = if yours {
        ("your grip", "your stack")
    } else {
        ("HQ", "R&D")
    };
    match pick.then {
        Do::Choose | Do::Remember => format!("choose {one}{from}"),
        Do::Access { .. } => format!("access {one}{from}"),
        Do::Trash => format!("trash {one}{from}"),
        Do::Remove => format!("remove {one}{from} from the game"),
        Do::Rez => format!("rez {one}"),
        Do::Derez | Do::DerezForCost => format!("derez {one}"),
        Do::Place(kind, amount) => format!("place {} on {one}", number(amount, counter(kind))),
        Do::Uncount(kind, _) => format!("remove {}s from {one}", counter(kind)),
        Do::MoveCounter(kind, _) => format!("move 1 {} to {one}", counter(kind)),
        Do::TurnUp => format!("turn {one}{from} faceup"),
        Do::Claim => format!("add {one}{from} to the score area"),
        Do::AddToHand if from.is_empty() && pick.like == Filter::Any => {
            format!("return {one} to {hand}")
        }
        Do::AddToHand => format!("add {one}{from} to {hand}"),
        Do::ShuffleIntoDeck => format!("shuffle {one}{from} into {deck}"),
        Do::PutOnBottom => format!("put {one}{from} on the bottom of {deck}"),
        Do::KeepOnly => {
            format!("shuffle {one}{from} into {deck}, as the rest leave the game")
        }
        Do::PutOnTop => format!("put {one}{from} on top of {deck}"),
        Do::Reveal | Do::RevealOthers => format!("reveal {one}{from}"),
        Do::Swap => "swap two pieces of ice".to_owned(),
        Do::SwapWithApproached | Do::SwapWith(_) => "swap it with another piece of ice".to_owned(),
        Do::SwapInFor(_) => format!("swap this ice with {one}{from}"),
        Do::Host | Do::Attach(_) => format!("host {one}{from}"),
        Do::InstallInward => format!("install {one}{from} directly inward"),
        Do::Arrange => format!("arrange the top cards of {deck}"),
        Do::MoveToAnotherRoot => format!("move {one} to another server"),
        Do::Protect => format!("protect {one}{from}"),
        Do::Blank => format!("silence {one}"),
        Do::CannotBreak => format!("keep {one} from breaking subroutines"),
    }
}

/// "net", "meat" or "core".
pub const fn kind_of_damage(kind: DamageKind) -> &'static str {
    match kind {
        DamageKind::Net => "net",
        DamageKind::Meat => "meat",
        DamageKind::Core => "core",
    }
}

/// "3 net damage".
pub fn damage(kind: DamageKind, amount: u32) -> String {
    format!("{amount} {} damage", kind_of_damage(kind))
}

/// What paying something is, such as "pay 2 credits".
pub fn cost(cost: Cost) -> String {
    match cost {
        Cost::Credits(credits) => format!("pay {}", count(credits as usize, "credit")),
        Cost::StealthCredits(credits) => {
            format!("pay {}", count(credits as usize, "stealth credit"))
        }
        Cost::StealthForAccessed => "pay its cost in stealth credits".to_owned(),
        Cost::Clicks(clicks) | Cost::LoseClicks(clicks) => {
            format!("spend {}", count(clicks as usize, "click"))
        }
        Cost::Counters(_, counters) => {
            format!("spend {}", count(counters as usize, "counter"))
        }
        Cost::CreditPerSubroutine => "pay 1 credit for each subroutine on it".to_owned(),
        Cost::TrashThis => "trash it".to_owned(),
        Cost::DerezThis => "derez it".to_owned(),
        Cost::AddThisToHand => "add it to hand".to_owned(),
        Cost::TrashTopOfDeck => "trash the top card of R&D".to_owned(),
        Cost::TakeBadPublicity(amount) => format!("take {amount} bad publicity"),
        Cost::TrashAnother => "trash another of your cards".to_owned(),
        Cost::TrashResource => "trash a resource".to_owned(),
        Cost::TrashProgram => "trash an installed program".to_owned(),
        Cost::TrashWhileAccessed => "trash it".to_owned(),
        Cost::CreditsPerAdvancedIce(each) => format!(
            "pay {} for each advanced piece of ice there",
            count(each as usize, "credit")
        ),
        Cost::TrashHardwareFromHand => "trash hardware from your grip".to_owned(),
        Cost::RevealAndTrashThis => "reveal and trash it".to_owned(),
        Cost::HostFacedown(_) => "host a card from your grip facedown".to_owned(),
        Cost::HostBadPublicity => "host a bad publicity on it".to_owned(),
        Cost::JackOut => "jack out".to_owned(),
        Cost::RemoveThis => "remove it from the game".to_owned(),
        Cost::ForfeitThis => "forfeit it".to_owned(),
        Cost::TrashFromHand(cards) => format!("trash {} from hand", count(cards, "card")),
        Cost::TakeTags(tags) => format!("take {}", count(tags as usize, "tag")),
        Cost::Forfeit => "forfeit an agenda".to_owned(),
        Cost::RevealAndTrash(cards) => {
            format!("reveal and trash {} from HQ", count(cards, "card"))
        }
        Cost::TrashAtRandom(cards) => {
            format!("trash {} from your grip at random", count(cards, "card"))
        }
        Cost::TakeBackGear => {
            "add an installed program or piece of hardware to your grip".to_owned()
        }
        Cost::VirusCounters(counters) => format!(
            "remove {} from your cards",
            count(counters as usize, "virus counter")
        ),
        Cost::ReturnHosted(cards) => format!("return {} to HQ", count(cards, "card")),
        Cost::BottomAtRandom(cards) => format!(
            "add {} from your grip at random to the bottom of your stack",
            count(cards, "card")
        ),
        Cost::RemoveTags(tags) => format!("remove {}", count(tags as usize, "tag")),
        Cost::TagsForStolen => "remove as many tags as the agenda is worth".to_owned(),
        Cost::Suffer(kind, damage) => format!("suffer {damage} {} damage", kind_of_damage(kind)),
        Cost::TurnHostedDown => "turn a hosted card facedown".to_owned(),
        Cost::DerezOther(subtype) => {
            format!("derez another piece of {} ice", self::subtype(subtype))
        }
        Cost::TrashWhereAttacked(_) => "trash a rezzed card there".to_owned(),
    }
}

/// What a player who pays this with one of several cards is asked.
pub fn pick_to_pay(cost: Cost) -> &'static str {
    match cost {
        Cost::TrashResource => "Trash which resource?",
        Cost::TrashProgram => "Trash which program?",
        Cost::TrashAnother => "Trash which of your cards?",
        Cost::TakeBackGear => "Add which card to your grip?",
        Cost::VirusCounters(_) => "Remove a virus counter from which card?",
        Cost::HostFacedown(_) => "Host which card?",
        Cost::ReturnHosted(_) => "Return which card to HQ?",
        Cost::DerezOther(_) => "Derez which piece of ice?",
        Cost::TrashWhereAttacked(_) => "Trash which rezzed card?",
        _ => "Pay with which card?",
    }
}

/// The same text with a capital letter to begin with.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// The same text as part of a longer sentence.
pub fn within(text: &str) -> String {
    if text.starts_with("Corp ") {
        return format!("the {text}");
    }
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_lowercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// What was written to the Runner, in words for this reader.
///
/// Everything on the table is written once, with the Runner as "you". For the
/// Corp this turns it round: "The Corp trashes one of your programs" becomes
/// "You trash one of the Runner's programs".
pub fn told_to(reader: Side, text: &str) -> String {
    match reader {
        Side::Runner => text.to_owned(),
        Side::Corp => {
            let mut named = MISTAKEN.iter().filter(|title| text.contains(**title));
            match named
                .next()
                .and_then(|title| text.split_once(title).map(|it| (it, title)))
            {
                Some(((before, after), title)) => {
                    format!(
                        "{}{title}{}",
                        told_to(reader, before),
                        told_to(reader, after)
                    )
                }
                None => turned_round(text),
            }
        }
    }
}

/// Titles that say "you" or "lose", but do not talk to anyone.
static MISTAKEN: LazyLock<Vec<&str>> = LazyLock::new(|| {
    let titles = icebreach_engine::cards::all().iter().map(|def| def.title);
    titles
        .filter(|title| turned_round(title) != *title)
        .collect()
});

/// Who the word before was, which tells what form a verb takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Subject {
    /// It was "the Corp", and is "you" now.
    Corp,
    /// It was "you", and is "the Runner" now.
    Runner,
    None,
}

impl Subject {
    /// Nobody, if the sentence stops there.
    const fn unless(self, mark: &str) -> Self {
        if mark.is_empty() { self } else { Self::None }
    }
}

fn turned_round(text: &str) -> String {
    let mut words = text.split(' ').peekable();
    let mut all: Vec<String> = Vec::new();
    let mut subject = Subject::None;
    while let Some(word) = words.next() {
        let next = words.peek().copied().unwrap_or_default();
        // A name is not to be mistaken for the player: "the Corp" is only ever
        // followed by what it does.
        let bare = word.trim_end_matches(['.', ',', '?', '!', ':', ';']);
        let mark = &word[bare.len()..];
        let capital = word.starts_with(char::is_uppercase);
        let as_before = |said: &str| {
            let said = if capital {
                sentence(said)
            } else {
                said.to_owned()
            };
            format!("{said}{mark}")
        };
        let (said, then) = match bare {
            "the" | "The" if next.starts_with("Corp") => {
                let corp = words.next().unwrap_or_default();
                let mark = corp.trim_start_matches("Corp");
                let said = match mark.strip_prefix("'s") {
                    Some(mark) => format!("your{mark}"),
                    None => format!("you{mark}"),
                };
                (as_before(&said), Subject::Corp.unless(mark))
            }
            "Corp" if !next.starts_with("card") => (as_before("you"), Subject::Corp.unless(mark)),
            "you" | "You" => (as_before("the Runner"), Subject::Runner.unless(mark)),
            "your" | "Your" => {
                let one_of_a_kind = ["grip", "stack", "heap", "rig"];
                let next = next.trim_end_matches(['.', ',', '?', '!', ':']);
                if one_of_a_kind.contains(&next) {
                    (as_before("the"), Subject::None)
                } else {
                    (as_before("the Runner's"), Subject::None)
                }
            }
            verb if subject == Subject::Corp => (as_before(&with_you(verb)), Subject::None),
            verb if subject == Subject::Runner => (as_before(&with_them(verb)), Subject::None),
            // What a card tells the Runner to do, it lets the Corp do to them.
            "take" | "Take" if text.contains(" tag") => {
                (as_before("give the Runner"), Subject::None)
            }
            "lose" | "Lose" => (as_before("make the Runner lose"), Subject::None),
            _ => (word.to_owned(), Subject::None),
        };
        subject = then;
        all.push(said);
    }
    all.join(" ")
}

/// A verb that followed "the Corp", as it follows "you".
fn with_you(verb: &str) -> String {
    match verb {
        "has" => "have".to_owned(),
        "is" => "are".to_owned(),
        "was" => "were".to_owned(),
        "does" => "do".to_owned(),
        verb if ["shes", "ches", "sses", "xes"]
            .iter()
            .any(|end| verb.ends_with(end)) =>
        {
            verb[..verb.len() - 2].to_owned()
        }
        verb => verb.strip_suffix('s').unwrap_or(verb).to_owned(),
    }
}

/// A verb that followed "you", as it follows "the Runner".
fn with_them(verb: &str) -> String {
    const SAME: [&str; 26] = [
        "may", "can", "can't", "could", "would", "must", "had", "took", "drew", "lost", "found",
        "put", "got", "chose", "beat", "spent", "stole", "made", "broke", "ran", "didn't", "bid",
        "won", "back", "out", "to",
    ];
    match verb {
        "have" => "has".to_owned(),
        "are" => "is".to_owned(),
        "were" => "was".to_owned(),
        "do" => "does".to_owned(),
        verb if verb.is_empty() || SAME.contains(&verb) || verb.ends_with("ed") => verb.to_owned(),
        verb if ["sh", "ch", "ss", "x"]
            .iter()
            .any(|end| verb.ends_with(end)) =>
        {
            format!("{verb}es")
        }
        verb => format!("{verb}s"),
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

/// What this side draws from, as the Runner would say it.
pub const fn deck_of(side: Side) -> &'static str {
    match side {
        Side::Corp => "R&D",
        Side::Runner => "your stack",
    }
}

/// What the Runner calls this player's hand.
pub const fn hand_of(side: Side) -> &'static str {
    match side {
        Side::Corp => "HQ",
        Side::Runner => "your grip",
    }
}

/// What the Runner calls this player's discard pile.
pub const fn discard_of(side: Side) -> &'static str {
    match side {
        Side::Corp => "Archives",
        Side::Runner => "your heap",
    }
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
fn servers(servers: Servers) -> &'static str {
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
fn kinds(cards: usize, like: &Filter) -> String {
    match like {
        Filter::Hardware => format!("{cards} pieces of hardware"),
        like => count(cards, &bare(like)),
    }
}

/// "programs", for any number of them.
pub fn several(like: &Filter) -> String {
    kinds(2, like).split_off(2)
}

const fn kind_of_ice(kind: IceKind) -> &'static str {
    match kind {
        IceKind::Barrier => "barrier",
        IceKind::CodeGate => "code gate",
        IceKind::Sentry => "sentry",
        IceKind::Other => "piece of ice",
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
const fn type_of_card(kind: RigType) -> &'static str {
    match kind {
        RigType::Event => "event",
        RigType::Hardware => "piece of hardware",
        RigType::Program => "program",
        RigType::Resource => "resource",
    }
}

/// "programs", "pieces of hardware".
const fn types_of_card(kind: RigType) -> &'static str {
    match kind {
        RigType::Event => "events",
        RigType::Hardware => "pieces of hardware",
        RigType::Program => "programs",
        RigType::Resource => "resources",
    }
}

/// What has to be true, such as "if you are tagged", in words for the Runner.
fn when(condition: &Condition) -> String {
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
const fn then(span: Span) -> &'static str {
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

const fn whose(side: Side) -> &'static str {
    match side {
        Side::Corp => "the Corp's",
        Side::Runner => "your",
    }
}

/// A kind of card without an article, such as "rezzed upgrade".
fn bare(like: &Filter) -> String {
    let one = a(like);
    let name = one.strip_prefix("an ").or_else(|| one.strip_prefix("a "));
    name.unwrap_or(&one).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use icebreach_engine::cards;

    #[test]
    fn a_card_says_what_kind_it_is_as_it_is_printed() {
        for (card, line) in [
            ("bran_1_0", "ICE: Barrier, Bioroid"),
            ("whitespace", "ICE: Code gate"),
            ("mayfly", "Program: Icebreaker, AI"),
            ("nico_campaign", "Asset: Advertisement"),
            ("sure_gamble", "Event"),
        ] {
            assert_eq!(type_line(cards::find(card).expect("a card")), line);
        }
    }

    #[test]
    fn a_card_says_its_strength_or_its_points() {
        for (card, now, line) in [
            ("bran_1_0", None, Some("Strength 6")),
            ("bran_1_0", Some(4), Some("Strength 4, printed 6")),
            ("offworld_office", None, Some("2 points for 4 advancements")),
            (
                "offworld_office",
                Some(5),
                Some("2 points for 5 advancements, printed 4"),
            ),
            ("nico_campaign", None, None),
        ] {
            let def = cards::find(card).expect("a card");
            assert_eq!(numbers_line(def, now).as_deref(), line);
        }
    }

    #[test]
    fn what_is_written_to_the_runner_can_be_told_to_the_corp() {
        for (runner, corp) in [
            (
                "The Corp trashes one of your programs.",
                "You trash one of the Runner's programs.",
            ),
            (
                "You take 2 tags. The run ends.",
                "The Runner takes 2 tags. The run ends.",
            ),
            ("Take 1 tag", "Give the Runner 1 tag"),
            ("Lose 1 click", "Make the Runner lose 1 click"),
            ("Corp may rez ice", "You may rez ice"),
            (
                "if the Corp has more credits than you",
                "if you have more credits than the Runner",
            ),
            (
                "unless you pay 3 credits",
                "unless the Runner pays 3 credits",
            ),
            (
                "3 net damage would flatline you.",
                "3 net damage would flatline the Runner.",
            ),
            (
                "The Corp took 3 credits from Nico Campaign",
                "You took 3 credits from Nico Campaign",
            ),
            (
                "Shuffle your grip into your stack",
                "Shuffle the grip into the stack",
            ),
            ("The Corp's turn", "Your turn"),
            ("Your turn", "The Runner's turn"),
            (
                "You lost Your Digital Life",
                "The Runner lost Your Digital Life",
            ),
        ] {
            assert_eq!(told_to(Side::Corp, runner), corp);
            assert_eq!(told_to(Side::Runner, runner), runner);
        }
    }

    #[test]
    fn every_subroutine_reads_as_words() {
        for def in cards::all() {
            for effects in def.subroutines() {
                let (main, more) = subroutine(effects);
                let all = format!("{main}: {more}");
                let all = format!("{all} / {}", told_to(Side::Corp, &all));
                println!("{}: {all}", def.id);
                assert!(
                    !main.is_empty() && !all.contains(['(', '{']),
                    "{}: {all}",
                    def.id
                );
            }
        }
    }
}
