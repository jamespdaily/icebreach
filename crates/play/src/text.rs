//! What things are called, and how amounts are written.

use icebreach_engine::ability::{
    Amount, Change, Cost, Count, Counter, Do, Duration, Filter, Forbidden, Pick, Price, RigType,
    Scope, Stat, Where, Which, Zone,
};
use icebreach_engine::{
    CardDef, CardType, Condition, DamageKind, Effect, Faction, IceKind, ServerId, Servers, Side,
    Subtype,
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
            IceKind::Other => "Ice",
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
        IceKind::CodeGate | IceKind::Other => "arch",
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
            let kind = match kind {
                RigType::Event => "event",
                RigType::Hardware => "piece of hardware",
                RigType::Program => "program",
                RigType::Resource => "resource",
            };
            return format!("{kind} in your grip");
        }
        Count::JustPaid => "credit paid",
    };
    counted.to_owned()
}

/// What a counter is called.
const fn counter(kind: Counter) -> &'static str {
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
fn subtype(subtype: Subtype) -> String {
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
const fn kind_of_damage(kind: DamageKind) -> &'static str {
    match kind {
        DamageKind::Net => "net",
        DamageKind::Meat => "meat",
        DamageKind::Core => "core",
    }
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

/// What picking one of the Runner's options does.
pub fn option(effects: &[Effect]) -> String {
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
            let from = place_of(&install.from, Side::Runner);
            format!("install {} from {from}{price}", a(&install.like))
        }
        Effect::Draw(cards) => format!("draw {}", number(*cards, "card")),
        Effect::RemoveTags(1) => "remove 1 tag".to_owned(),
        Effect::RemoveTags(tags) => format!("remove up to {tags} tags"),
        Effect::RemoveBadPublicity(amount) => {
            format!("the Corp removes {amount} bad publicity")
        }
        Effect::Pick(pick) => picking(pick, Side::Runner),
        Effect::AccessHq => "access a card in HQ at random".to_owned(),
        Effect::GainCredits(amount) => format!("gain {}", number(*amount, "credit")),
        Effect::Dig { like, cards, .. } => format!(
            "turn over your stack until {} turn up, and install 1 of them for free",
            kinds(*cards, like)
        ),
        Effect::Shuffle => "shuffle your stack".to_owned(),
        Effect::Search(like) => format!("search your stack for {}", a(like)),
        Effect::EncounteredBecomes(kind) => format!("make it a {}", kind_of_ice(*kind)),
        Effect::BecomeKind(kind) => format!("become a {}", kind_of_ice(*kind)),
        Effect::As(Side::Runner, effects) => within(&option(effects)),
        Effect::AddToScoreArea(points) => {
            let unit = if points.abs() == 1 { "point" } else { "points" };
            format!("add it to your score area as an agenda worth {points} {unit}")
        }
        Effect::ShuffleThisIn => "shuffle it into your stack".to_owned(),
        Effect::RemoveThis => "it is removed from the game".to_owned(),
        Effect::Trash(Which::This) => "trash it".to_owned(),
        Effect::Pay { costs, then } => {
            let costs: Vec<String> = costs.iter().map(|cost| self::cost(*cost)).collect();
            if then.is_empty() {
                costs.join(" and ")
            } else {
                format!("{} to {}", costs.join(" and "), within(&option(then)))
            }
        }
        other => subroutine(std::slice::from_ref(other)).0,
    });
    let all: Vec<String> = all.collect();
    if all.is_empty() {
        "Decline".to_owned()
    } else {
        sentence(&all.join(", then "))
    }
}

/// "card of R&D", "3 cards of your stack".
fn top_of(cards: Amount, deck: Side) -> String {
    let deck = match deck {
        Side::Corp => "R&D",
        Side::Runner => "your stack",
    };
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
        like => {
            let one = a(like);
            count(cards, one.split_once(' ').map_or(&*one, |(_, name)| name))
        }
    }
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
                "Corp may trash a card of the type it chose".to_owned(),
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
        } => (
            in_one(then),
            match condition {
                Condition::RunnerCreditsAtMost(credits) => {
                    format!("if you have {credits} credits or fewer")
                }
                Condition::Tagged => "if you are tagged".to_owned(),
                Condition::Counters(kind, least) => {
                    format!("with {least} or more {}s", counter(*kind))
                }
                Condition::CorpRicher => "if the Corp has more credits than you".to_owned(),
                Condition::DamageTrashedOddCost => "if the trashed card has an odd cost".to_owned(),
                Condition::Threat(level) => format!("if the threat level is {level} or greater"),
                Condition::TagsAtLeast(tags) => format!("if you have {tags} or more tags"),
                Condition::IsKind(kind) => format!("while this is a {}", kind_of_ice(*kind)),
                Condition::MoreInHqThanGrip => "if HQ holds more cards than your grip".to_owned(),
                other => format!("{other:?}"),
            },
        ),
        Effect::Damage(kind, Amount::Each(each, of)) => {
            let kind = kind_of_damage(*kind);
            let of = each_of(*of);
            (format!("{each} {kind} damage for each {of}"), String::new())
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
            "on any card it can advance".to_owned(),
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
            deck: Side::Runner,
            ..
        } => (
            format!("Reveal the top {}", top_of(*cards, Side::Runner)),
            "the Corp adds 1 of them to your grip and gains its cost".to_owned(),
        ),
        Effect::Place(kind, amount, Which::This) => (
            format!("Place {} on this ice", number(*amount, counter(*kind))),
            String::new(),
        ),
        Effect::Trash(Which::This) => ("Trash this ice".to_owned(), String::new()),
        Effect::LoseClicks(u32::MAX) => ("Lose all your clicks".to_owned(), String::new()),
        Effect::LoseClicks(clicks) => (
            format!("Lose {}", count(*clicks as usize, "click")),
            String::new(),
        ),
        Effect::As(_, effects) if effects.len() == 1 => match &effects[0] {
            Effect::Draw(cards) => (format!("Draw {}", number(*cards, "card")), String::new()),
            effect => subroutine(std::slice::from_ref(effect)),
        },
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
        other => (format!("{other:?}"), String::new()),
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
                let all = format!("{main}: {more}");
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
