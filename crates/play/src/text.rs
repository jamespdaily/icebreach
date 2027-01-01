//! What things are called, and how amounts are written.

mod conditions;
mod effects;
mod told;

pub use self::conditions::refusal;
pub use self::effects::{option, subroutine};
pub use self::told::told_to;

use icebreach_engine::ability::{Amount, Cost, Count, Counter, Do, Filter, Pick, Zone};
use icebreach_engine::{CardDef, CardType, DamageKind, IceKind, ServerId, Side, Subtype};

use self::effects::{kinds, type_of_card};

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

/// "No ice", "1 piece of ice", "2 pieces of ice".
pub fn pieces(ice: usize) -> String {
    match ice {
        0 => "No ice".to_owned(),
        1 => "1 piece of ice".to_owned(),
        more => format!("{more} pieces of ice"),
    }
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

/// "programs", for any number of them.
pub fn several(like: &Filter) -> String {
    kinds(2, like).split_off(2)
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
