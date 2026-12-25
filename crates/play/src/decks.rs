//! The decks to play with. Each is a text file in `decks`, written the way
//! NetrunnerDB exports them, so any list from there can be dropped in.

use std::fmt::{self, Write};
use std::sync::{Arc, LazyLock};

use icebreach_engine::{CardDef, CardType, Deck, Setup, Side, cards};
use serde::Deserialize;
use thiserror::Error;

/// A deck and what it is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decklist {
    /// The first line of its file.
    pub name: String,
    /// The cards.
    pub deck: Deck,
    /// Where it came from, if somebody else published it.
    pub source: Option<Source>,
}

/// A deck that somebody published, which another one began as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// Who published it.
    pub by: String,
    /// Its page.
    pub page: String,
}

impl Source {
    const MARK: &str = "Published by ";

    /// The line that says so in a list.
    fn read(line: &str) -> Option<Self> {
        let (by, page) = line.strip_prefix(Self::MARK)?.rsplit_once(" at ")?;
        Some(Self {
            by: by.to_owned(),
            page: page.to_owned(),
        })
    }
}

/// A deck that was written down somewhere else, and may have cards that are not
/// in the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pasted {
    /// All of it that is in the game.
    pub list: Decklist,
    /// What the other cards are called, and how many there are of each.
    pub missing: Vec<(String, usize)>,
}

/// Why a list could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DecklistError {
    /// No line is the title of an identity.
    #[error("it does not say which identity it is for")]
    NoIdentity,
    /// A line asks for a card that is not in the game.
    #[error("there is no card called `{0}`")]
    UnknownCard(String),
}

impl Decklist {
    /// Reads a list such as this, where only the names and numbers matter:
    ///
    /// ```text
    /// My first deck
    ///
    /// The Catalyst: Convention Breaker
    ///
    /// Event (3)
    /// 3x Sure Gamble (System Gateway)
    /// ```
    pub fn read(text: &str) -> Result<Self, DecklistError> {
        let Pasted { list, missing } = Self::understand(text)?;
        match missing.into_iter().next() {
            Some((card, _)) => Err(DecklistError::UnknownCard(card)),
            None => Ok(list),
        }
    }

    /// Reads a list from anywhere else: any of those that NetrunnerDB exports,
    /// or one that somebody typed. Cards that are not in the game are named.
    pub fn pasted(text: &str) -> Result<Pasted, DecklistError> {
        /// No deck is longer than this, whatever else was copied with it.
        const LINES: usize = 200;
        let lines = text.lines().filter(|line| !line.trim().is_empty());
        let lines = lines.take(LINES).filter_map(|line| {
            let line = line.trim();
            match line.strip_prefix(";;") {
                // What jinteki.net leaves out.
                Some(about) => about.trim().strip_prefix("title:").map(str::to_owned),
                None => Some(without_marks(line)),
            }
        });
        Self::understand(&lines.collect::<Vec<_>>().join("\n"))
    }

    fn understand(text: &str) -> Result<Pasted, DecklistError> {
        /// More copies than anyone would have of a card.
        const MOST: usize = 99;
        let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let name = lines.next().unwrap_or_default().to_owned();
        let mut identity = None;
        let mut deck = Vec::new();
        let mut missing = Vec::new();
        let mut source = None;
        for line in lines {
            let digits = line.bytes().take_while(u8::is_ascii_digit).count();
            // Anything else without a number is a heading or a comment.
            let Ok(copies) = line[..digits].parse::<usize>() else {
                let title = titled(line).filter(|def| is_identity(def));
                identity = identity.or(title);
                source = source.or_else(|| Source::read(line));
                continue;
            };
            let copies = copies.min(MOST);
            let rest = &line[digits..];
            let title = rest.strip_prefix('x').unwrap_or(rest).trim();
            match titled(title) {
                Some(card) if is_identity(card) => identity = identity.or(Some(card)),
                Some(card) => deck.push((card.id.to_owned(), copies)),
                None if is_total(title) => {}
                None => {
                    let end = title.rfind(" (").unwrap_or(title.len());
                    let title = title[..end].trim_end_matches(|c: char| !c.is_alphanumeric());
                    missing.push((title.to_owned(), copies));
                }
            }
        }
        // A deck without a name begins with who it is for.
        let first = || titled(&name).filter(|def| is_identity(def));
        let identity = identity.or_else(first).ok_or(DecklistError::NoIdentity)?;
        let list = Self {
            name,
            deck: Deck {
                identity: identity.id.to_owned(),
                cards: deck,
            },
            source,
        };
        Ok(Pasted { list, missing })
    }
}

/// Whether the rest of a line that begins with a number sums the deck up, such
/// as `47 cards (min 40)`.
fn is_total(rest: &str) -> bool {
    let rest = simplified(rest);
    ["cards", "influence", "agenda point"]
        .iter()
        .any(|total| rest.starts_with(total))
}

/// A line without what makes it bold or a link where it was written.
fn without_marks(line: &str) -> String {
    let mut plain = String::new();
    let mut rest = line.trim_start_matches(['#', '*', '-', ' ']);
    while let Some(at) = rest.find(['[', ']', '(']) {
        plain += &rest[..at];
        rest = &rest[at..];
        let is_mark = |open: &str| {
            let starts = ["[/", "[b]", "[i]", "[url", "[color", "(http"];
            starts.iter().any(|mark| open.starts_with(mark))
        };
        let end = if rest.starts_with('(') { ')' } else { ']' };
        let end = rest.find(end).filter(|_| is_mark(rest));
        // Other brackets are around a name, and what they are around stays.
        if end.is_none() && rest.starts_with('(') {
            plain.push('(');
        }
        rest = &rest[end.unwrap_or(0) + 1..];
    }
    plain += rest;
    let plain = plain.replace("_(", "(").replace(")_", ")");
    plain.trim_matches(['*', ' ']).to_owned()
}

impl Decklist {
    /// Writes it down the way [`Decklist::read`] reads it.
    #[must_use]
    pub fn written(&self) -> String {
        let mut text = self.contents();
        if let Some(Source { by, page }) = &self.source {
            let done = write!(text, "\n{}{by} at {page}\n", Source::MARK);
            done.expect("text can always be added to");
        }
        text
    }

    /// Whether it has the same name and the same cards, wherever it came from.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        self.name == other.name && self.contents() == other.contents()
    }

    fn contents(&self) -> String {
        let title = |id: &str| cards::find(id).map_or("", |def| def.title);
        let mut text = format!("{}\n\n{}\n", self.name, title(&self.deck.identity));
        for (kind, cards) in self.groups() {
            let count: usize = cards.iter().map(|(copies, _)| copies).sum();
            let done = write!(text, "\n{kind} ({count})\n");
            done.expect("text can always be added to");
            for (copies, card) in cards {
                let done = writeln!(text, "{copies}x {}", card.title);
                done.expect("text can always be added to");
            }
        }
        text
    }

    /// How many cards there are in it.
    #[must_use]
    pub fn size(&self) -> usize {
        self.deck.cards.iter().map(|(_, copies)| copies).sum()
    }

    /// How many copies of a card there are in it.
    #[must_use]
    pub fn copies_of(&self, card: &str) -> usize {
        let cards = self.deck.cards.iter().filter(|(id, _)| id == card);
        cards.map(|(_, copies)| copies).sum()
    }

    /// Has this many copies of a card from now on.
    pub fn set_copies(&mut self, card: &str, copies: usize) {
        let cards = &mut self.deck.cards;
        let at = cards.iter().position(|(id, _)| id == card);
        cards.retain(|(id, _)| id != card);
        if copies > 0 {
            let at = at.unwrap_or(cards.len()).min(cards.len());
            cards.insert(at, (card.to_owned(), copies));
        }
    }

    /// Its cards and how many there are of each, by kind and then by name, the
    /// way NetrunnerDB lists them.
    #[must_use]
    pub fn groups(&self) -> Vec<(&'static str, Vec<(usize, &'static CardDef)>)> {
        let mut all: Vec<(usize, &'static CardDef)> = Vec::new();
        for (id, copies) in &self.deck.cards {
            let Some(card) = cards::find(id) else {
                continue;
            };
            match all.iter_mut().find(|(_, other)| other.id == card.id) {
                Some((count, _)) => *count += copies,
                None => all.push((*copies, card)),
            }
        }
        all.sort_by_key(|(_, card)| plain(card.title));
        let groups = KINDS.map(|kind| {
            let ours = all.iter().filter(|(_, card)| kind_of(card) == kind);
            (kind, ours.copied().collect::<Vec<_>>())
        });
        let used = groups.into_iter().filter(|(_, cards)| !cards.is_empty());
        used.collect()
    }

    /// What one copy of a card costs this deck in influence.
    #[must_use]
    pub fn influence_of(&self, card: &CardDef) -> u32 {
        cards::find(&self.deck.identity).map_or(0, |identity| card.influence_in(identity.faction))
    }

    /// The influence it spends, and how much it may spend if there is a limit.
    #[must_use]
    pub fn influence(&self) -> (u32, Option<u32>) {
        let spent = self.deck.cards.iter().map(|(id, copies)| {
            let each = cards::find(id).map_or(0, |card| self.influence_of(card));
            each * u32::try_from(*copies).unwrap_or(u32::MAX)
        });
        let identity = cards::find(&self.deck.identity);
        (spent.sum(), identity.and_then(|def| def.influence_limit))
    }
}

/// The headings of a list, in their order.
pub const KINDS: [&str; 10] = [
    "Event",
    "Hardware",
    "Resource",
    "Icebreaker",
    "Program",
    "Agenda",
    "Asset",
    "Upgrade",
    "Operation",
    "ICE",
];

/// The heading a card is listed under.
#[must_use]
pub const fn kind_of(card: &CardDef) -> &'static str {
    match card.card_type {
        CardType::Identity { .. } => "Identity",
        CardType::Event => "Event",
        CardType::Hardware { .. } => "Hardware",
        CardType::Resource => "Resource",
        CardType::Program { .. } if card.is_icebreaker() => "Icebreaker",
        CardType::Program { .. } => "Program",
        CardType::Agenda { .. } => "Agenda",
        CardType::Asset { .. } => "Asset",
        CardType::Upgrade { .. } => "Upgrade",
        CardType::Operation { .. } => "Operation",
        CardType::Ice { .. } => "ICE",
    }
}

const fn is_identity(def: &CardDef) -> bool {
    matches!(def.card_type, CardType::Identity { .. })
}

/// The card with this title, however its accents and quotes are typed, and
/// whatever set or influence is noted after it.
fn titled(title: &str) -> Option<&'static CardDef> {
    let set = title.rfind(" (").map_or(title, |end| &title[..end]);
    let find = |title: &str| {
        let plain = plain(title);
        cards::all()
            .iter()
            .find(|def| self::plain(def.title) == plain)
    };
    find(title).or_else(|| find(set))
}

/// Only the letters and digits, without case or accents.
fn plain(title: &str) -> String {
    let mut plain = simplified(title);
    plain.retain(|letter| letter.is_ascii_alphanumeric());
    plain
}

/// Without case or accents, so that it can be found however it is typed.
#[must_use]
pub fn simplified(text: &str) -> String {
    let letters = text.chars().flat_map(char::to_lowercase);
    let letters = letters.map(|letter| match letter {
        'à'..='å' | 'ā' => 'a',
        'è'..='ë' | 'ē' => 'e',
        'ì'..='ï' | 'ī' | 'ı' => 'i',
        'ñ' => 'n',
        'ò'..='ö' | 'ø' | 'ō' => 'o',
        'ù'..='ü' | 'ū' => 'u',
        'ç' => 'c',
        '’' => '\'',
        '“' | '”' => '"',
        other => other,
    });
    letters.collect()
}

/// Every deck that comes with the game, by the name of its file.
static DECKS: LazyLock<Vec<(&str, Decklist)>> = LazyLock::new(|| {
    let files = [
        ("a-teia", include_str!("../decks/a-teia.txt")),
        ("ampere", include_str!("../decks/ampere.txt")),
        ("arissana", include_str!("../decks/arissana.txt")),
        ("au-co", include_str!("../decks/au-co.txt")),
        ("az", include_str!("../decks/az.txt")),
        ("bangun", include_str!("../decks/bangun.txt")),
        ("baz", include_str!("../decks/baz.txt")),
        ("dewi", include_str!("../decks/dewi.txt")),
        ("earth-station", include_str!("../decks/earth-station.txt")),
        (
            "editorial-division",
            include_str!("../decks/editorial-division.txt"),
        ),
        ("epiphany", include_str!("../decks/epiphany.txt")),
        ("esa", include_str!("../decks/esa.txt")),
        ("gamenet", include_str!("../decks/gamenet.txt")),
        ("gamenet-loot", include_str!("../decks/gamenet-loot.txt")),
        ("haas-bioroid", include_str!("../decks/haas-bioroid.txt")),
        (
            "haas-fabricator",
            include_str!("../decks/haas-fabricator.txt"),
        ),
        ("haas-harmonic", include_str!("../decks/haas-harmonic.txt")),
        ("haas-overtime", include_str!("../decks/haas-overtime.txt")),
        ("hiram", include_str!("../decks/hiram.txt")),
        ("hoshiko", include_str!("../decks/hoshiko.txt")),
        ("humanity", include_str!("../decks/humanity.txt")),
        ("hyoubu", include_str!("../decks/hyoubu.txt")),
        ("issuaq", include_str!("../decks/issuaq.txt")),
        ("jinteki", include_str!("../decks/jinteki.txt")),
        (
            "jinteki-hidden",
            include_str!("../decks/jinteki-hidden.txt"),
        ),
        (
            "jinteki-mitosis",
            include_str!("../decks/jinteki-mitosis.txt"),
        ),
        ("lat", include_str!("../decks/lat.txt")),
        ("leo", include_str!("../decks/leo.txt")),
        ("leo-luxury", include_str!("../decks/leo-luxury.txt")),
        ("loup", include_str!("../decks/loup.txt")),
        (
            "loup-companions",
            include_str!("../decks/loup-companions.txt"),
        ),
        ("loup-wheels", include_str!("../decks/loup-wheels.txt")),
        ("magdalene", include_str!("../decks/magdalene.txt")),
        (
            "magdalene-doll",
            include_str!("../decks/magdalene-doll.txt"),
        ),
        ("melies-u", include_str!("../decks/melies-u.txt")),
        ("mercury", include_str!("../decks/mercury.txt")),
        ("mirrormorph", include_str!("../decks/mirrormorph.txt")),
        ("muslihat", include_str!("../decks/muslihat.txt")),
        ("nbn", include_str!("../decks/nbn.txt")),
        ("nebula", include_str!("../decks/nebula.txt")),
        ("nova", include_str!("../decks/nova.txt")),
        ("nuvem", include_str!("../decks/nuvem.txt")),
        ("nyusha", include_str!("../decks/nyusha.txt")),
        ("ob", include_str!("../decks/ob.txt")),
        ("padma", include_str!("../decks/padma.txt")),
        ("poetri", include_str!("../decks/poetri.txt")),
        ("pravdivost", include_str!("../decks/pravdivost.txt")),
        ("pt-untaian", include_str!("../decks/pt-untaian.txt")),
        ("reality-plus", include_str!("../decks/reality-plus.txt")),
        (
            "reality-plus-tags",
            include_str!("../decks/reality-plus-tags.txt"),
        ),
        ("ryo", include_str!("../decks/ryo.txt")),
        ("ryo-bomb", include_str!("../decks/ryo-bomb.txt")),
        ("ryo-dive", include_str!("../decks/ryo-dive.txt")),
        ("sebastiao", include_str!("../decks/sebastiao.txt")),
        ("starter-corp", include_str!("../decks/starter-corp.txt")),
        (
            "starter-runner",
            include_str!("../decks/starter-runner.txt"),
        ),
        ("synapse", include_str!("../decks/synapse.txt")),
        ("tao", include_str!("../decks/tao.txt")),
        ("tao-chips", include_str!("../decks/tao-chips.txt")),
        ("tao-spree", include_str!("../decks/tao-spree.txt")),
        ("thule", include_str!("../decks/thule.txt")),
        ("thunderbolt", include_str!("../decks/thunderbolt.txt")),
        ("topan", include_str!("../decks/topan.txt")),
        ("vic", include_str!("../decks/vic.txt")),
        ("weyland", include_str!("../decks/weyland.txt")),
        (
            "weyland-cerrado",
            include_str!("../decks/weyland-cerrado.txt"),
        ),
        (
            "weyland-drones",
            include_str!("../decks/weyland-drones.txt"),
        ),
        ("zahya", include_str!("../decks/zahya.txt")),
        (
            "zahya-little-knife",
            include_str!("../decks/zahya-little-knife.txt"),
        ),
        ("zahya-mark", include_str!("../decks/zahya-mark.txt")),
        ("zahya-stealth", include_str!("../decks/zahya-stealth.txt")),
        ("zwicky", include_str!("../decks/zwicky.txt")),
        (
            "zwicky-borehole",
            include_str!("../decks/zwicky-borehole.txt"),
        ),
        (
            "zwicky-liability",
            include_str!("../decks/zwicky-liability.txt"),
        ),
    ];
    let read = |(file, text)| {
        let deck = Decklist::read(text);
        (file, deck.unwrap_or_else(|error| panic!("{file}: {error}")))
    };
    files.into_iter().map(read).collect()
});

/// Decks that players who learn never get to practise with or against, which
/// shows how they do with new ones. There are some of every faction.
pub const HELD_OUT: [&str; 16] = [
    "haas-fabricator",
    "leo-luxury",
    "jinteki-mitosis",
    "pt-untaian",
    "reality-plus-tags",
    "nebula",
    "weyland-cerrado",
    "thule",
    "loup-wheels",
    "ryo-dive",
    "zahya-mark",
    "nyusha",
    "tao-spree",
    "magdalene-doll",
    "sebastiao",
    "padma",
];

/// Every deck of one side that comes with the game, by the name of its file.
pub fn all_decks(side: Side) -> impl Iterator<Item = (&'static str, &'static Decklist)> {
    let decks = DECKS.iter().map(|(file, list)| (*file, list));
    decks.filter(move |(_, list)| {
        cards::find(&list.deck.identity).is_some_and(|identity| identity.side == side)
    })
}

/// Decks to learn from, or to test what was learned with.
#[derive(Clone, Debug)]
pub struct DeckPool {
    corp: Vec<Deck>,
    runner: Vec<Deck>,
}

/// Why a pool of decks could not be read.
#[derive(Debug, Error)]
pub enum PoolError {
    /// It is not written the way `tools/pick_decks.py` does.
    #[error("it is not a list of decks: {0}")]
    Unreadable(#[from] serde_json::Error),
    /// One side has nothing to play.
    #[error("it has no deck for one of the sides")]
    OneSided,
}

impl DeckPool {
    /// The decks that come with the game: those of [`HELD_OUT`], or the others.
    #[must_use]
    pub fn built_in(unseen: bool) -> Self {
        let decks = |side| {
            let decks = all_decks(side).filter(|(file, _)| HELD_OUT.contains(file) == unseen);
            decks.map(|(_, list)| list.deck.clone()).collect()
        };
        Self {
            corp: decks(Side::Corp),
            runner: decks(Side::Runner),
        }
    }

    /// The decks in a file from `tools/pick_decks.py`: those to test with, or
    /// those to practise with. Leaves out any that break a rule here.
    pub fn read(file: &str, unseen: bool) -> Result<Self, PoolError> {
        #[derive(Deserialize)]
        struct Picked {
            practice: Vec<Deck>,
            unseen: Vec<Deck>,
        }
        let picked: Picked = serde_json::from_str(file)?;
        let decks = if unseen {
            picked.unseen
        } else {
            picked.practice
        };
        let valid = decks.into_iter().filter(|deck| deck.problems().is_empty());
        let is_corp = |deck: &Deck| {
            cards::find(&deck.identity).is_some_and(|identity| identity.side == Side::Corp)
        };
        let (corp, runner): (Vec<_>, Vec<_>) = valid.partition(is_corp);
        if corp.is_empty() || runner.is_empty() {
            return Err(PoolError::OneSided);
        }
        Ok(Self { corp, runner })
    }

    /// Every deck of one side. There is always one.
    #[must_use]
    pub fn of(&self, side: Side) -> &[Deck] {
        match side {
            Side::Corp => &self.corp,
            Side::Runner => &self.runner,
        }
    }

    /// The game of this number. Every deck comes up as often as any other,
    /// against another each time.
    #[must_use]
    pub fn deal(&self, number: u64, seed: u64) -> Setup {
        let (corps, runners) = (&self.corp, &self.runner);
        let number = number as usize;
        let number_of_runner = number + number / corps.len();
        Setup {
            seed,
            points_to_win: 7,
            corp: corps[number % corps.len()].clone(),
            runner: runners[number_of_runner % runners.len()].clone(),
        }
    }
}

/// The two decks of a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Players {
    /// The Corp's deck.
    pub corp: Arc<Decklist>,
    /// The Runner's deck.
    pub runner: Arc<Decklist>,
}

impl Players {
    /// Every card that can turn up, once each.
    #[must_use]
    pub fn cards(&self) -> Vec<&'static CardDef> {
        let decks = [&self.corp.deck, &self.runner.deck];
        let names = decks.into_iter().flat_map(|deck| {
            let cards = deck.cards.iter().map(|(card, _)| card);
            cards.chain([&deck.identity])
        });
        let found = names.filter_map(|name| cards::find(name));
        let with_backs = found.flat_map(|def| {
            let back = def.other_side.and_then(cards::find);
            [Some(def), back].into_iter().flatten()
        });
        with_backs.collect()
    }

    /// The decks, and the points that win a game between them: 6 for the
    /// starter decks, which are smaller, and otherwise 7 [1.17.2].
    #[must_use]
    pub fn setup(&self, seed: u64) -> Setup {
        let is_starter = |deck: &Deck| {
            let identity = cards::find(&deck.identity);
            identity.is_some_and(|identity| identity.influence_limit.is_none())
        };
        let (corp, runner) = (&self.corp.deck, &self.runner.deck);
        Setup {
            seed,
            points_to_win: if is_starter(corp) && is_starter(runner) {
                6
            } else {
                7
            },
            corp: corp.clone(),
            runner: runner.clone(),
        }
    }
}

/// Who plays whom, by the names of their decks' files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Matchup {
    corp: &'static str,
    runner: &'static str,
}

impl Matchup {
    /// The two System Gateway starter decks, which belong to no faction.
    pub const STARTER: Self = Self {
        corp: "starter-corp",
        runner: "starter-runner",
    };
    /// Loup against Weyland.
    pub const ANARCH_AGAINST_WEYLAND: Self = Self {
        corp: "weyland",
        runner: "loup",
    };
    /// Zahya against NBN.
    pub const CRIMINAL_AGAINST_NBN: Self = Self {
        corp: "nbn",
        runner: "zahya",
    };
    /// Tāo against Haas-Bioroid.
    pub const SHAPER_AGAINST_HAAS_BIOROID: Self = Self {
        corp: "haas-bioroid",
        runner: "tao",
    };
    /// Loup against Jinteki.
    pub const ANARCH_AGAINST_JINTEKI: Self = Self {
        corp: "jinteki",
        runner: "loup",
    };
    /// Baz against BANGUN.
    pub const BAZ_AGAINST_BANGUN: Self = Self {
        corp: "bangun",
        runner: "baz",
    };
    /// MuslihaT against the Zwicky Group.
    pub const MUSLIHAT_AGAINST_ZWICKY: Self = Self {
        corp: "zwicky",
        runner: "muslihat",
    };
    /// Ryō against Weyland.
    pub const RYO_AGAINST_WEYLAND: Self = Self {
        corp: "weyland",
        runner: "ryo",
    };
    /// Topan against Haas-Bioroid.
    pub const TOPAN_AGAINST_HAAS_BIOROID: Self = Self {
        corp: "haas-bioroid",
        runner: "topan",
    };
    /// Dewi against NBN.
    pub const DEWI_AGAINST_NBN: Self = Self {
        corp: "nbn",
        runner: "dewi",
    };
    /// Magdalene against BANGUN.
    pub const MAGDALENE_AGAINST_BANGUN: Self = Self {
        corp: "bangun",
        runner: "magdalene",
    };
    /// Baz against LEO Construction.
    pub const BAZ_AGAINST_LEO: Self = Self {
        corp: "leo",
        runner: "baz",
    };
    /// Topan against Poétrï Luxury Brands.
    pub const TOPAN_AGAINST_POETRI: Self = Self {
        corp: "poetri",
        runner: "topan",
    };
    /// Zahya against AU Co..
    pub const ZAHYA_AGAINST_AU_CO: Self = Self {
        corp: "au-co",
        runner: "zahya",
    };
    /// Ryō against PT Untaian.
    pub const RYO_AGAINST_PT_UNTAIAN: Self = Self {
        corp: "pt-untaian",
        runner: "ryo",
    };
    /// MuslihaT against Nebula Talent Management.
    pub const MUSLIHAT_AGAINST_NEBULA: Self = Self {
        corp: "nebula",
        runner: "muslihat",
    };
    /// Magdalene against Synapse Global.
    pub const MAGDALENE_AGAINST_SYNAPSE: Self = Self {
        corp: "synapse",
        runner: "magdalene",
    };
    /// Vic against Méliès U.
    pub const VIC_AGAINST_MELIES_U: Self = Self {
        corp: "melies-u",
        runner: "vic",
    };
    /// Hiram against Editorial Division.
    pub const HIRAM_AGAINST_EDITORIAL_DIVISION: Self = Self {
        corp: "editorial-division",
        runner: "hiram",
    };
    /// Ryō against the Zwicky Group.
    pub const RYO_AGAINST_ZWICKY: Self = Self {
        corp: "zwicky-liability",
        runner: "ryo-dive",
    };
    /// Vic against LEO Construction.
    pub const VIC_AGAINST_LEO: Self = Self {
        corp: "leo-luxury",
        runner: "vic",
    };
    /// Sebastião against Reality Plus.
    pub const SEBASTIAO_AGAINST_REALITY_PLUS: Self = Self {
        corp: "reality-plus",
        runner: "sebastiao",
    };
    /// Zahya against Nuvem SA.
    pub const ZAHYA_AGAINST_NUVEM: Self = Self {
        corp: "nuvem",
        runner: "zahya-little-knife",
    };
    /// Tao against Thunderbolt Armaments.
    pub const TAO_AGAINST_THUNDERBOLT: Self = Self {
        corp: "thunderbolt",
        runner: "tao-spree",
    };
    /// Sebastião against Restoring Humanity.
    pub const SEBASTIAO_AGAINST_HUMANITY: Self = Self {
        corp: "humanity",
        runner: "sebastiao",
    };
    /// Arissana against A Teia.
    pub const ARISSANA_AGAINST_A_TEIA: Self = Self {
        corp: "a-teia",
        runner: "arissana",
    };
    /// Mercury against Weyland.
    pub const MERCURY_AGAINST_WEYLAND: Self = Self {
        corp: "weyland-cerrado",
        runner: "mercury",
    };
    /// Loup against Epiphany Analytica.
    pub const LOUP_AGAINST_EPIPHANY: Self = Self {
        corp: "epiphany",
        runner: "loup-wheels",
    };
    /// Loup against Haas-Bioroid.
    pub const LOUP_AGAINST_HAAS_BIOROID: Self = Self {
        corp: "haas-overtime",
        runner: "loup-wheels",
    };
    /// Nova against Ampère.
    pub const NOVA_AGAINST_AMPERE: Self = Self {
        corp: "ampere",
        runner: "nova",
    };
    /// Ryō against Thule Subsea.
    pub const RYO_AGAINST_THULE: Self = Self {
        corp: "thule",
        runner: "ryo-bomb",
    };
    /// Zahya against Reality Plus.
    pub const ZAHYA_AGAINST_REALITY_PLUS: Self = Self {
        corp: "reality-plus-tags",
        runner: "zahya-mark",
    };
    /// Magdalene against Issuaq Adaptics.
    pub const MAGDALENE_AGAINST_ISSUAQ: Self = Self {
        corp: "issuaq",
        runner: "magdalene-doll",
    };
    /// Zahya against the Zwicky Group.
    pub const ZAHYA_AGAINST_ZWICKY: Self = Self {
        corp: "zwicky-borehole",
        runner: "zahya-mark",
    };
    /// Esâ against Jinteki.
    pub const ESA_AGAINST_JINTEKI: Self = Self {
        corp: "jinteki-mitosis",
        runner: "esa",
    };
    /// Nyusha against Pravdivost Consulting.
    pub const NYUSHA_AGAINST_PRAVDIVOST: Self = Self {
        corp: "pravdivost",
        runner: "nyusha",
    };
    /// Padma against Ob Superheavy Logistics.
    pub const PADMA_AGAINST_OB: Self = Self {
        corp: "ob",
        runner: "padma",
    };
    /// Nyusha against Haas-Bioroid.
    pub const NYUSHA_AGAINST_HAAS_BIOROID: Self = Self {
        corp: "haas-harmonic",
        runner: "nyusha",
    };
    /// Esâ against Ob Superheavy Logistics.
    pub const ESA_AGAINST_OB: Self = Self {
        corp: "ob",
        runner: "esa",
    };
    /// Hoshiko Shiro against Earth Station.
    pub const HOSHIKO_AGAINST_EARTH_STATION: Self = Self {
        corp: "earth-station",
        runner: "hoshiko",
    };
    /// Zahya against GameNET.
    pub const ZAHYA_AGAINST_GAMENET: Self = Self {
        corp: "gamenet",
        runner: "zahya-stealth",
    };
    /// Tāo against Haas-Bioroid.
    pub const TAO_AGAINST_FABRICATOR: Self = Self {
        corp: "haas-fabricator",
        runner: "tao-chips",
    };
    /// Hoshiko Shiro against Jinteki.
    pub const HOSHIKO_AGAINST_JINTEKI: Self = Self {
        corp: "jinteki-hidden",
        runner: "hoshiko",
    };
    /// Zahya against Earth Station.
    pub const ZAHYA_AGAINST_EARTH_STATION: Self = Self {
        corp: "earth-station",
        runner: "zahya-stealth",
    };
    /// Az McCaffrey against Weyland.
    pub const AZ_AGAINST_WEYLAND: Self = Self {
        corp: "weyland-drones",
        runner: "az",
    };
    /// Lat against MirrorMorph.
    pub const LAT_AGAINST_MIRRORMORPH: Self = Self {
        corp: "mirrormorph",
        runner: "lat",
    };
    /// Loup against the Hyoubu Institute.
    pub const LOUP_AGAINST_HYOUBU: Self = Self {
        corp: "hyoubu",
        runner: "loup-companions",
    };
    /// Loup against GameNET.
    pub const LOUP_AGAINST_GAMENET: Self = Self {
        corp: "gamenet-loot",
        runner: "loup-companions",
    };
    /// Lat against the Hyoubu Institute.
    pub const LAT_AGAINST_HYOUBU: Self = Self {
        corp: "hyoubu",
        runner: "lat",
    };
    /// Every one there is, in the order they are offered.
    pub const ALL: [Self; 49] = [
        Self::STARTER,
        Self::ANARCH_AGAINST_WEYLAND,
        Self::CRIMINAL_AGAINST_NBN,
        Self::SHAPER_AGAINST_HAAS_BIOROID,
        Self::ANARCH_AGAINST_JINTEKI,
        Self::BAZ_AGAINST_BANGUN,
        Self::MUSLIHAT_AGAINST_ZWICKY,
        Self::RYO_AGAINST_WEYLAND,
        Self::TOPAN_AGAINST_HAAS_BIOROID,
        Self::DEWI_AGAINST_NBN,
        Self::MAGDALENE_AGAINST_BANGUN,
        Self::BAZ_AGAINST_LEO,
        Self::TOPAN_AGAINST_POETRI,
        Self::ZAHYA_AGAINST_AU_CO,
        Self::RYO_AGAINST_PT_UNTAIAN,
        Self::MUSLIHAT_AGAINST_NEBULA,
        Self::MAGDALENE_AGAINST_SYNAPSE,
        Self::VIC_AGAINST_MELIES_U,
        Self::HIRAM_AGAINST_EDITORIAL_DIVISION,
        Self::RYO_AGAINST_ZWICKY,
        Self::VIC_AGAINST_LEO,
        Self::SEBASTIAO_AGAINST_REALITY_PLUS,
        Self::ZAHYA_AGAINST_NUVEM,
        Self::TAO_AGAINST_THUNDERBOLT,
        Self::SEBASTIAO_AGAINST_HUMANITY,
        Self::ARISSANA_AGAINST_A_TEIA,
        Self::MERCURY_AGAINST_WEYLAND,
        Self::LOUP_AGAINST_EPIPHANY,
        Self::LOUP_AGAINST_HAAS_BIOROID,
        Self::NOVA_AGAINST_AMPERE,
        Self::RYO_AGAINST_THULE,
        Self::ZAHYA_AGAINST_REALITY_PLUS,
        Self::MAGDALENE_AGAINST_ISSUAQ,
        Self::ZAHYA_AGAINST_ZWICKY,
        Self::ESA_AGAINST_JINTEKI,
        Self::NYUSHA_AGAINST_PRAVDIVOST,
        Self::PADMA_AGAINST_OB,
        Self::NYUSHA_AGAINST_HAAS_BIOROID,
        Self::ESA_AGAINST_OB,
        Self::HOSHIKO_AGAINST_EARTH_STATION,
        Self::ZAHYA_AGAINST_GAMENET,
        Self::TAO_AGAINST_FABRICATOR,
        Self::HOSHIKO_AGAINST_JINTEKI,
        Self::ZAHYA_AGAINST_EARTH_STATION,
        Self::AZ_AGAINST_WEYLAND,
        Self::LAT_AGAINST_MIRRORMORPH,
        Self::LOUP_AGAINST_HYOUBU,
        Self::LOUP_AGAINST_GAMENET,
        Self::LAT_AGAINST_HYOUBU,
    ];

    /// The Corp's deck.
    #[must_use]
    pub fn corp(self) -> &'static Decklist {
        deck(self.corp)
    }

    /// The Runner's deck.
    #[must_use]
    pub fn runner(self) -> &'static Decklist {
        deck(self.runner)
    }

    /// The one that is written like this, such as `loup-against-weyland`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let (runner, corp) = name.split_once("-against-")?;
        let file = |side, wanted| {
            let mut files = all_decks(side).map(|(file, _)| file);
            files.find(|file| *file == wanted)
        };
        Some(Self {
            corp: file(Side::Corp, corp)?,
            runner: file(Side::Runner, runner)?,
        })
    }

    /// The name of one side's file.
    #[must_use]
    pub const fn file(self, side: Side) -> &'static str {
        match side {
            Side::Corp => self.corp,
            Side::Runner => self.runner,
        }
    }

    /// The decks themselves.
    #[must_use]
    pub fn players(self) -> Players {
        Players {
            corp: Arc::new(self.corp().clone()),
            runner: Arc::new(self.runner().clone()),
        }
    }

    /// Every card that can turn up, once each.
    #[must_use]
    pub fn cards(self) -> Vec<&'static CardDef> {
        self.players().cards()
    }

    /// As [`Players::setup`].
    #[must_use]
    pub fn setup(self, seed: u64) -> Setup {
        self.players().setup(seed)
    }
}

impl Default for Matchup {
    fn default() -> Self {
        Self::STARTER
    }
}

impl fmt::Display for Matchup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-against-{}", self.runner, self.corp)
    }
}

fn deck(file: &str) -> &'static Decklist {
    let mut decks = DECKS.iter();
    let found = decks.find(|(name, _)| *name == file);
    &found.expect("every matchup has its decks").1
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use icebreach_engine::Side;

    use super::*;

    #[test]
    fn every_deck_keeps_to_the_rules() {
        for (file, Decklist { name, deck, .. }) in DECKS.iter() {
            assert_eq!(deck.problems(), [], "{file}");
            assert!(!name.is_empty() && cards::find(name).is_none());
        }
        for matchup in Matchup::ALL {
            let side = |deck: &Decklist| cards::find(&deck.deck.identity).map(|def| def.side);
            assert_eq!(side(matchup.corp()), Some(Side::Corp));
            assert_eq!(side(matchup.runner()), Some(Side::Runner));
        }
    }

    #[test]
    fn any_two_decks_can_meet_and_be_remembered() {
        for (corp, _) in all_decks(Side::Corp) {
            for (runner, _) in all_decks(Side::Runner) {
                let matchup = Matchup { corp, runner };
                assert_eq!(matchup.file(Side::Corp), corp);
                assert_eq!(matchup.file(Side::Runner), runner);
                assert_eq!(Matchup::named(&matchup.to_string()), Some(matchup));
            }
        }
        for name in ["", "loup", "weyland-against-loup", "loup-against-nobody"] {
            assert_eq!(Matchup::named(name), None, "{name:?}");
        }
    }

    #[test]
    fn a_list_has_every_card_and_spends_no_more_influence_than_it_may() {
        for (file, list) in [Side::Corp, Side::Runner].into_iter().flat_map(all_decks) {
            let listed = list.groups().into_iter().flat_map(|(_, cards)| cards);
            let listed: usize = listed.map(|(copies, _)| copies).sum();
            let held: usize = list.deck.cards.iter().map(|(_, copies)| copies).sum();
            assert_eq!(listed, held, "{file}");
            let (spent, limit) = list.influence();
            assert!(limit.is_none_or(|limit| spent <= limit), "{file}");
        }
    }

    /// The same deck in every way that NetrunnerDB exports one.
    #[test]
    fn whatever_netrunnerdb_exports_can_be_read() {
        let plain = "Loup it\n\nRen\u{e9} \u{201c}Loup\u{201d} Arcemont: Party Animal\n\n\
             Event (5)\n3x Sure Gamble\n2x Bravado  \u{25cf}\u{25cf}\n\nHardware (2)\n\
             2x Maglectric Rapid (748 Mod)\n\nIcebreaker (1)\n1x Gordian Blade  \u{25cf}\u{25cf}\u{25cf}\n\n\
             7 influence spent (maximum 15, available 8)\n8 cards (min 40)\n\
             Cards up to Elevation\n\nDecklist published on https://netrunnerdb.com.";
        let markdown = "## Loup it\n\n\
             [Ren\u{e9} \u{201c}Loup\u{201d} Arcemont: Party Animal](https://netrunnerdb.com/en/card/33001) _(Midnight Sun)_\n\n\
             ###Event (5)\n* 3x [Sure Gamble](https://netrunnerdb.com/en/card/30030) _(System Gateway)_ \n\
             * 2x [Bravado](https://netrunnerdb.com/en/card/1) _(Downfall)_ \u{25cf}\u{25cf}\n\
             * 2x [Maglectric Rapid (748 Mod)](https://netrunnerdb.com/en/card/2) _(Elevation)_ \n\
             * 1x [Gordian Blade](https://netrunnerdb.com/en/card/3) _(Core Set)_ \u{25cf}\n\n\
             7 influence spent (maximum 15, available 8)  \n8 cards (min 40)  \n\n\
             Deck built on [NetrunnerDB](https://netrunnerdb.com).";
        let bbcode = "[b]Loup it[/b]\n\n\
             [url=https://netrunnerdb.com/en/card/33001]Ren\u{e9} \u{201c}Loup\u{201d} Arcemont: Party Animal[/url] (Midnight Sun)\n\n\
             [b]Event (5)[/b]\n3x [url=https://netrunnerdb.com/en/card/1]Sure Gamble[/url] [i](System Gateway)[/i] \n\
             2x [url=https://netrunnerdb.com/en/card/1]Bravado[/url] [i](Downfall)[/i] [color=#1]\u{25cf}\u{25cf}[/color]\n\
             2x [url=https://netrunnerdb.com/en/card/1]Maglectric Rapid (748 Mod)[/url] [i](Elevation)[/i] \n\
             1x [url=https://netrunnerdb.com/en/card/1]Gordian Blade[/url] [i](Core Set)[/i] \n\
             8 cards (min 40)";
        for text in [plain, markdown, bbcode] {
            let read = Decklist::pasted(text).expect("it is a deck");
            assert_eq!(read.list.name, "Loup it");
            assert_eq!(read.list.deck.identity, "rene_loup_arcemont_party_animal");
            let cards = [
                ("sure_gamble", 3),
                ("bravado", 2),
                ("maglectric_rapid_748_mod", 2),
            ];
            let cards = cards.map(|(card, copies)| (card.to_owned(), copies));
            assert_eq!(read.list.deck.cards, cards);
            assert_eq!(read.missing, [("Gordian Blade".to_owned(), 1)]);
        }
        // This one does not say who it is for.
        let jinteki_net = ";; identity-code: 33001\n;; title: Loup it\n\n3 Sure Gamble";
        let read = Decklist::pasted(jinteki_net);
        assert_eq!(read, Err(DecklistError::NoIdentity));
    }

    #[test]
    fn what_we_write_can_be_pasted_again() {
        for (file, list) in [Side::Corp, Side::Runner].into_iter().flat_map(all_decks) {
            let read = Decklist::pasted(&list.written()).expect("it is a deck");
            assert_eq!(read.list.written(), list.written(), "{file}");
            assert_eq!(read.missing, [], "{file}");
        }
    }

    #[test]
    fn a_deck_remembers_who_published_it() {
        let mut list = Matchup::STARTER.runner().clone();
        let before = list.clone();
        list.source = Some(Source {
            by: "Look at me".to_owned(),
            page: "https://example.com/1".to_owned(),
        });
        let text = list.written();
        for read in [
            Decklist::read(&text).expect("it is a deck"),
            Decklist::pasted(&text).expect("it is a deck").list,
        ] {
            assert_eq!(read.source, list.source);
            assert_eq!(read.size(), list.size());
        }
        assert!(list.is_same(&before));
    }

    #[test]
    fn anything_else_that_was_copied_is_no_deck() {
        for text in [
            "",
            "hello",
            "3x Sure Gamble",
            "[](((",
            "] [url= (http",
            "99999999999999999999 x",
        ] {
            assert!(Decklist::pasted(text).is_err(), "{text:?}");
        }
        // Whoever a deck is for is enough.
        let list = Decklist::pasted("Mine\n1x Topan: Ormas Leader\n999999x Sure Gamble")
            .expect("it is one");
        assert_eq!(list.list.copies_of("sure_gamble"), 99);
    }

    #[test]
    fn every_file_is_used() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("decks");
        for file in fs::read_dir(folder).expect("there are decks") {
            let path = file.expect("it can be read").path();
            let name = path.file_stem().and_then(|name| name.to_str());
            assert!(
                DECKS.iter().any(|(deck, _)| Some(*deck) == name),
                "{name:?}"
            );
        }
    }

    #[test]
    fn a_list_from_netrunnerdb_can_be_read() {
        let text = "Trash day\r\n\r\nRene \"Loup\" Arcemont: Party Animal\n\nEvent (3)\n\
                    3x Sure Gamble (System Gateway) \n\nICE\n1 Bran 1.0 (System Gateway) \u{25cf}\u{25cf}\n";
        let list = Decklist::read(text).expect("it is a deck");
        let expected = Deck::new("rene_loup_arcemont_party_animal")
            .with("sure_gamble", 3)
            .with("bran_1_0", 1);
        assert_eq!((list.name.as_str(), list.deck), ("Trash day", expected));
    }

    #[test]
    fn a_list_is_read_back_as_it_was_written() {
        for (file, list) in [Side::Corp, Side::Runner].into_iter().flat_map(all_decks) {
            let back = Decklist::read(&list.written()).expect(file);
            let held = |list: &Decklist| {
                let mut cards = list.deck.cards.clone();
                cards.sort();
                (list.name.clone(), list.deck.identity.clone(), cards)
            };
            assert_eq!(held(&back), held(list));
        }
        // No card is mistaken for another.
        for def in cards::all().iter().filter(|def| !def.back) {
            assert_eq!(titled(def.title).map(|def| def.id), Some(def.id));
        }
    }

    #[test]
    fn copies_come_and_go() {
        let mut list = Matchup::STARTER.runner().clone();
        let before = list.clone();
        let (first, copies) = list.deck.cards[0].clone();
        list.set_copies(&first, 1);
        assert_eq!(list.copies_of(&first), 1);
        assert_eq!(list.size(), before.size() + 1 - copies);
        list.set_copies(&first, copies);
        assert_eq!(list, before);
        list.set_copies(&first, 0);
        assert_eq!(list.copies_of(&first), 0);
        assert_eq!(list.deck.cards.len(), before.deck.cards.len() - 1);
    }

    #[test]
    fn a_list_that_makes_no_sense_says_why() {
        assert_eq!(Decklist::read("A deck\n"), Err(DecklistError::NoIdentity));
        let unknown = Decklist::read("A deck\n\nTopan: Ormas Leader\n\n2x Black Lotus\n");
        assert_eq!(
            unknown,
            Err(DecklistError::UnknownCard("Black Lotus".to_owned()))
        );
    }

    #[test]
    fn a_pool_has_only_decks_that_can_be_played() {
        let of = |name: &str| {
            let (_, list) = DECKS
                .iter()
                .find(|(file, _)| *file == name)
                .expect("it is there");
            &list.deck
        };
        let mut broken = of("nebula").clone();
        broken.cards.truncate(1);
        let file = |practice: &[&Deck]| {
            serde_json::json!({ "practice": practice, "unseen": [of("nebula"), of("padma")] })
                .to_string()
        };
        let pool = DeckPool::read(&file(&[of("a-teia"), &broken, of("tao-spree")]), false);
        let pool = pool.expect("two are fine");
        assert_eq!(pool.of(Side::Corp), [of("a-teia").clone()]);
        assert_eq!(pool.of(Side::Runner), [of("tao-spree").clone()]);
        let pool = DeckPool::read(&file(&[]), true).expect("others are to test with");
        assert_eq!(pool.of(Side::Corp), [of("nebula").clone()]);
        let one_sided = DeckPool::read(&file(&[of("a-teia")]), false);
        assert!(matches!(one_sided, Err(PoolError::OneSided)));
    }

    /// Nothing kept apart is ever practised with.
    #[test]
    fn the_built_in_pools_share_no_deck() {
        let (practice, unseen) = (DeckPool::built_in(false), DeckPool::built_in(true));
        for side in [Side::Corp, Side::Runner] {
            assert_eq!(unseen.of(side).len(), HELD_OUT.len() / 2);
            assert!(
                unseen
                    .of(side)
                    .iter()
                    .all(|deck| !practice.of(side).contains(deck))
            );
        }
    }
}
