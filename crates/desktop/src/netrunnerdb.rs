//! Decks that people have published on NetrunnerDB. They are asked for a page
//! at a time, no faster than anyone could read them, and what was fetched is
//! kept so that it can be looked at again without the site.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use bevy::prelude::*;
use icebreach_engine::{CardDef, CardType, Deck, Faction, Side, cards};
use icebreach_play::show::Name;
use icebreach_play::{Decklist, Pasted, Source, simplified};
use serde_json::{Value, json};
use ureq::tls::{RootCerts, TlsConfig};

use crate::library::DeckId;
use crate::likes::{Likes, Order, Place, Sort, Stats, stats_in, today};
use crate::older;
use crate::saves::write_whole;

const DECKLISTS: &str = "https://api-preview.netrunnerdb.com/api/v3/public/decklists";
/// Everything about a deck that is shown. What its author wrote is left out, as
/// that is most of it.
const FIELDS: &str = "name,user_id,created_at,identity_card_id,card_slots";
const PER_PAGE: usize = 50;
/// How many of the most liked decks are fetched at once, and how many are gone
/// through for those that fit what was typed. More don't fit in an address.
const LIKED: usize = 30;
const LIKED_WITH_WORDS: usize = 200;
/// If no more decks than this fit what was typed, all of them are fetched.
const FEW: usize = 250;
/// At least this long between two questions.
const PAUSE: Duration = Duration::from_millis(500);
/// For this long the site is not asked the same thing again.
const FRESH: Duration = Duration::from_secs(600);
/// Nor for one deck from the older API, which stays as it is.
const FRESH_DECK: Duration = Duration::from_secs(24 * 60 * 60);
/// How many pages are kept.
const KEPT: usize = 400;
/// How long a page may be, in bytes.
const LONGEST: u64 = 4_000_000;
/// After this many pages with nothing to show, the player is asked whether to
/// go on.
const PATIENCE: usize = 4;
/// How many letters of a name are kept.
const LONGEST_NAME: usize = 80;
const LONGEST_BY: usize = 40;

/// A deck that somebody published.
#[derive(Clone, Debug, PartialEq)]
pub struct Published {
    /// Its number and when it was published are part of this.
    place: Place,
    /// Without the cards that are not in the game.
    pub list: Arc<Decklist>,
    /// Its cards that are not in the game, and how many there are of each.
    pub missing: Vec<(String, usize)>,
    pub stats: Stats,
}

impl Published {
    /// One that was pasted as a list, which nobody published as far as we know.
    fn pasted(Pasted { mut list, missing }: Pasted) -> Self {
        list.name = tidy(&list.name, LONGEST_NAME).unwrap_or_else(untitled);
        // Only a page that can be shown is worth remembering.
        let source = list.source.take();
        list.source = source.and_then(|source| {
            Some(source_of(
                linked(&source.page)?,
                tidy(&source.by, LONGEST_BY),
            ))
        });
        let missing = missing.into_iter().filter_map(|(card, copies)| {
            let card = tidy(&card, LONGEST_NAME)?;
            Some((card, copies))
        });
        Self {
            place: Place::default(),
            missing: missing.collect(),
            list: Arc::new(list),
            stats: Stats::default(),
        }
    }

    pub const fn id(&self) -> DeckId {
        DeckId::Published(self.place.number)
    }

    /// Who published it, if anybody did.
    pub fn by(&self) -> Option<&str> {
        self.list.source.as_ref().map(|source| &*source.by)
    }

    /// How many of its cards are not in the game.
    pub fn count_missing(&self) -> usize {
        self.missing.iter().map(|(_, copies)| copies).sum()
    }

    /// The day it was published.
    pub fn day(&self) -> String {
        self.date()
            .map(|(month, day, year)| format!("{month} {day}, {year}"))
            .unwrap_or_default()
    }

    /// About when that was, where there is little room.
    pub fn about_when(&self, this_year: usize) -> String {
        self.date()
            .map(|(month, day, year)| {
                let rest = if year == this_year { day } else { year };
                format!("{month} {rest}")
            })
            .unwrap_or_default()
    }

    fn date(&self) -> Option<(&'static str, usize, usize)> {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let day = self.place.at.split('T').next().unwrap_or_default();
        let parts: Vec<usize> = day.split('-').flat_map(str::parse).collect();
        match parts[..] {
            [year, month @ 1..=12, day] => Some((MONTHS[month - 1], day, year)),
            _ => None,
        }
    }
}

/// What is looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub side: Side,
    pub faction: Option<Faction>,
    /// Whoever it has to be for.
    pub identity: Option<Name>,
    /// Part of its name, who published it, or a card in it.
    pub words: String,
    /// Only decks that were played in one.
    pub tournament: bool,
    pub sort: Sort,
}

impl Search {
    /// Whether decks for this identity are looked for.
    pub fn is_for(&self, who: &CardDef) -> bool {
        who.side == self.side
            && self.faction.is_none_or(|faction| faction == who.faction)
            && self.identity.is_none_or(|identity| identity == who.id)
    }

    /// What has to be typed, if anything was.
    fn typed(&self) -> Option<String> {
        // These mean something to the site.
        let words = self.words.replace([',', '{', '}', '"'], " ");
        Some(words.trim().to_owned()).filter(|words| !words.is_empty())
    }

    /// The questions that find it. The site can't be asked for one thing or
    /// another at once.
    fn questions(&self) -> Vec<String> {
        let side = match self.side {
            Side::Runner => "runner",
            Side::Corp => "corp",
        };
        let mut all = format!("filter[side_id]={side}");
        if let Some(faction) = self.faction {
            all += &format!("&filter[faction_id]={}", id_of(faction));
        }
        if let Some(identity) = self.identity {
            all += &format!("&filter[identity_card_id]={identity}");
        }
        let Some(words) = self.typed() else {
            return vec![all];
        };
        let card = card_called(&words, self.side).map(|card| format!("card_id]={card}"));
        let words = encoded(&words);
        let ways = [format!("name][match]={words}"), format!("user_id]={words}")];
        let ways = ways.into_iter().chain(card);
        ways.map(|way| format!("{all}&filter[{way}")).collect()
    }
}

const fn id_of(faction: Faction) -> &'static str {
    match faction {
        Faction::Anarch => "anarch",
        Faction::Criminal => "criminal",
        Faction::Shaper => "shaper",
        Faction::NeutralRunner => "neutral_runner",
        Faction::HaasBioroid => "haas_bioroid",
        Faction::Jinteki => "jinteki",
        Faction::Nbn => "nbn",
        Faction::WeylandConsortium => "weyland_consortium",
        Faction::NeutralCorp => "neutral_corp",
    }
}

/// The only card that could be meant.
fn card_called(words: &str, side: Side) -> Option<Name> {
    /// Fewer letters could mean anything.
    const LEAST: usize = 3;
    let words = simplified(words);
    if words.chars().count() < LEAST {
        return None;
    }
    let ours = || {
        cards::all()
            .iter()
            .filter(|def| def.side == side && !def.back)
    };
    if let Some(exactly) = ours().find(|def| simplified(def.title) == words) {
        return Some(exactly.id);
    }
    let mut found = ours().filter(|def| begins_word(&simplified(def.title), &words));
    let first = found.next()?;
    found.next().is_none().then_some(first.id)
}

/// Whether a word in the text begins like this.
pub fn begins_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        !before.is_some_and(char::is_alphanumeric)
    })
}

/// As it has to be written in an address.
pub fn encoded(words: &str) -> String {
    let bytes = words.bytes().map(|byte| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => char::from(byte).into(),
        _ => format!("%{byte:02X}"),
    });
    bytes.collect()
}

fn address(question: &str, size: usize, page: usize) -> String {
    let address = format!(
        "{DECKLISTS}?{question}&fields[decklists]={FIELDS}&sort=-created_at\
         &page[size]={size}&page[number]={page}"
    );
    address.replace('[', "%5B").replace(']', "%5D")
}

/// A deck's number the way the site writes it, which is only ever digits,
/// letters and dashes.
pub fn written(number: u128) -> String {
    let hex = format!("{number:032x}");
    let parts = [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ];
    parts.join("-")
}

/// The number that is written like this.
pub fn number_of(written: &str) -> Option<u128> {
    let hex = written.replace('-', "");
    let is_hex = hex.len() == 32 && hex.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_hex.then(|| u128::from_str_radix(&hex, 16).ok())?
}

/// Who a deck can be for, by the id of the card.
pub fn identity_called(id: &str) -> Option<&'static CardDef> {
    let is_identity = |def: &&CardDef| matches!(def.card_type, CardType::Identity { .. });
    cards::find(id).filter(|def| is_identity(def) && !def.back)
}

/// The published deck that a link in this text leads to.
fn linked(text: &str) -> Option<u128> {
    const WRITTEN: usize = 36;
    let mut links = text.split("/decklist/").skip(1);
    links.find_map(|link| number_of(link.get(..WRITTEN)?))
}

fn page_of(number: u128) -> String {
    format!("https://netrunnerdb.com/en/decklist/{}", written(number))
}

fn source_of(number: u128, by: Option<String>) -> Source {
    Source {
        by: by.unwrap_or_else(|| "Somebody".to_owned()),
        page: page_of(number),
    }
}

/// Shows the page that a deck came from in the browser. It may have been written
/// in a file by anyone, so nothing but a deck on the site is opened.
pub fn open_page(source: &Source) {
    let Some(page) = linked(&source.page).map(page_of) else {
        warn!("{} is not a deck on NetrunnerDB", source.page);
        return;
    };
    if let Err(error) = open::that_detached(page) {
        warn!("The browser could not be opened: {error}");
    }
}

/// How far one question has been followed.
#[derive(Debug)]
struct Way {
    question: String,
    /// What to fetch next, if there is more.
    next: Option<Step>,
    /// The place of the last deck that was gone through.
    reached: Option<Place>,
}

/// What to fetch for a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// All there are, in case they are few.
    Few,
    /// Those that come first in their order, from this one on.
    First(usize),
    /// This page of all of them, by when they were published.
    Page(usize),
}

/// What is being looked for, and in what order.
struct Looking {
    search: Search,
    typed: bool,
    order: Order,
    /// The decks that come first in that order.
    first: Vec<Place>,
}

impl Looking {
    fn new(search: &Search, likes: &Likes) -> Self {
        let order = Order::new(search.sort, today());
        Self {
            typed: search.typed().is_some(),
            first: order.first(likes, search),
            order,
            search: search.clone(),
        }
    }

    /// Whether a deck with these is wanted at all.
    const fn wants(&self, stats: Stats) -> bool {
        stats.tournament || !self.search.tournament
    }

    fn begin(&self) -> Option<Step> {
        if self.typed && !self.first.is_empty() {
            Some(Step::Few)
        } else {
            self.after(0)
        }
    }

    /// What there is after this many of those that come first.
    fn after(&self, from: usize) -> Option<Step> {
        if from < self.first.len() {
            return Some(Step::First(from));
        }
        // Those from tournaments are all known.
        let others = !self.search.tournament;
        others.then_some(Step::Page(match () {
            // The newest were fetched to see whether they are few.
            () if self.typed && from > 0 => FEW / PER_PAGE + 1,
            () => 1,
        }))
    }

    /// As many of those that come first as are fetched at once.
    fn some(&self, from: usize) -> &[Place] {
        let most = if self.typed { LIKED_WITH_WORDS } else { LIKED };
        let rest = self.first.get(from..).unwrap_or_default();
        &rest[..rest.len().min(most)]
    }

    /// What to ask to get further on the way.
    fn ask(&self, way: &Way) -> Option<Question> {
        let question = &way.question;
        let mut all = Vec::new();
        let address = match way.next? {
            Step::Few => address(question, FEW, 1),
            Step::Page(page) => address(question, PER_PAGE, page),
            Step::First(from) => {
                let some = self.some(from).iter().map(|place| place.number);
                let numbers: Vec<_> = some.clone().map(written).collect();
                if !self.typed {
                    all.extend(some);
                }
                let question = format!("{question}&filter[id]={}", numbers.join(","));
                address(&question, numbers.len(), 1)
            }
        };
        Some(Question { address, all })
    }

    /// Goes on to what comes after a page that was fetched.
    fn go_on(&self, way: &mut Way, page: &Page) {
        way.next = match way.next {
            Some(Step::Few) if page.size >= FEW => self.after(0),
            Some(Step::First(from)) => {
                let some = self.some(from);
                way.reached = some.last().cloned();
                self.after(from + some.len())
            }
            Some(Step::Page(number)) => {
                way.reached = page.last.clone().map(|at| Place {
                    at,
                    ..Place::default()
                });
                let more = page.size >= PER_PAGE && page.last.is_some();
                more.then_some(Step::Page(number + 1))
            }
            _ => None,
        };
    }

    /// Goes only to the first of the decks that are still being fetched.
    fn go_up_to(&self, way: &mut Way, lacking: &[u128]) {
        let there = |place: &&Place| !lacking.contains(&place.number);
        if let Some(Step::First(from)) = way.next
            && let Some(last) = self.some(from).iter().take_while(there).last()
        {
            way.reached = Some(last.clone());
        }
    }
}

/// How looking for decks is going.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Looking,
    /// There is more, once the player gets to the end.
    More,
    /// There may be more, but nothing was found for a while.
    Tired,
    All,
    /// The site did not answer. These are pages from before, if there are any.
    Unreachable,
}

/// The published decks that have been fetched.
#[derive(Resource)]
pub struct Site {
    folder: Option<PathBuf>,
    /// To the thread that asks, once there is one.
    line: Option<Line>,
    looking: Option<Looking>,
    ways: Vec<Way>,
    /// What was known of the likes when the search began, so that nothing moves
    /// while it is looked at. Read when they are first needed.
    likes: Option<Arc<Likes>>,
    /// From the thread that asks for the latest likes, if it was started.
    newer: Option<Mutex<Receiver<Likes>>>,
    /// In their order.
    found: Vec<Published>,
    /// The number of the last round of questions, and whether it is answered.
    round: u32,
    waiting: bool,
    failed: bool,
    /// How many were shown when more were asked for, and how often that was
    /// for nothing.
    shown: usize,
    vain: usize,
    /// The deck that was pasted last.
    pasted: Option<Published>,
    /// The one that is being fetched because its link was, and the thread that
    /// does, so that what is looked for goes on meanwhile.
    fetching: Option<u128>,
    aside: Option<Line>,
}

/// What came of pasting something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paste {
    /// This deck.
    Deck(DeckId),
    /// It is a link, and what it leads to is on its way.
    Coming,
    /// It is a link to a deck that only its owner can see.
    Private,
    /// The site did not have that deck, or did not answer.
    Lost,
    /// It is for somebody who is not in the game.
    Stranger,
    /// It is no deck.
    Nothing,
}

struct Line {
    asks: Sender<Ask>,
    answers: Mutex<Receiver<Answer>>,
}

struct Ask {
    round: u32,
    questions: Vec<Question>,
}

#[derive(Clone, Debug)]
struct Question {
    address: String,
    /// The decks that should be there. The older API is asked for the others.
    all: Vec<u128>,
}

/// What was at one address.
struct Answer {
    round: u32,
    address: String,
    fetched: Fetched,
    /// Decks that should have been there. They follow one by one, in answers
    /// with the same address, unless this is the last.
    lacking: Vec<u128>,
    /// Nothing else follows in this round.
    last: bool,
}

/// A page of decks, if there is one, and whether the site could not be reached.
struct Fetched {
    page: Option<Page>,
    failed: bool,
}

#[derive(Default)]
struct Page {
    decks: Vec<Published>,
    /// When its last deck was published.
    last: Option<String>,
    /// How many there were, with those for identities that are not in the game.
    size: usize,
}

impl Site {
    /// Keeps what it fetches in a folder in this one.
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder: folder.map(|folder| folder.join("netrunnerdb")),
            line: None,
            looking: None,
            ways: Vec::new(),
            likes: None,
            newer: None,
            found: Vec::new(),
            round: 0,
            waiting: false,
            failed: false,
            shown: 0,
            vain: 0,
            pasted: None,
            fetching: None,
            aside: None,
        }
    }

    pub fn state(&self) -> State {
        match () {
            () if self.waiting => State::Looking,
            () if self.failed => State::Unreachable,
            () if self.ways.iter().all(|way| way.next.is_none()) => State::All,
            () if self.vain >= PATIENCE => State::Tired,
            () => State::More,
        }
    }

    pub fn find(&self, id: DeckId) -> Option<&Published> {
        let mut decks = self.pasted.iter().chain(&self.found);
        decks.find(|deck| deck.id() == id)
    }

    /// Takes in a list, or fetches the deck that a link leads to.
    pub fn paste(&mut self, text: &str) -> Paste {
        self.fetching = None;
        if let Ok(pasted) = Decklist::pasted(text) {
            let deck = Published::pasted(pasted);
            let id = deck.id();
            self.pasted = Some(deck);
            return Paste::Deck(id);
        }
        let Some(number) = linked(text) else {
            return if text.contains("netrunnerdb.com/") && text.contains("/deck/view/") {
                Paste::Private
            } else {
                Paste::Nothing
            };
        };
        let ask = Ask {
            round: 0,
            questions: vec![Question {
                address: older::address_of(number),
                all: Vec::new(),
            }],
        };
        let line = self
            .aside
            .get_or_insert_with(|| connect(self.folder.clone()));
        let sent = line.asks.send(ask);
        sent.expect("the thread that asks NetrunnerDB stopped");
        self.fetching = Some(number);
        Paste::Coming
    }

    /// Takes in the deck that a link led to, once it is there.
    pub fn hear_pasted(&mut self) -> Option<Paste> {
        let wanted = older::address_of(self.fetching?);
        let answers = self.aside.as_mut()?.answers.get_mut();
        let answers = answers.expect("only used here");
        let answer = answers.try_iter().find(|answer| answer.address == wanted)?;
        self.fetching = None;
        let Some(page) = answer.fetched.page.filter(|page| page.size > 0) else {
            return Some(Paste::Lost);
        };
        let Some(deck) = page.decks.into_iter().next() else {
            return Some(Paste::Stranger);
        };
        let id = deck.id();
        self.pasted = Some(deck);
        Some(Paste::Deck(id))
    }

    /// The decks up to where every question has been followed, or others would
    /// turn up between them later.
    pub fn found(&self) -> impl Iterator<Item = &Published> {
        let unread = self.unread().map(|way| way.reached.as_ref());
        let there = move |deck: &&Published| match unread {
            // Nothing else will come for now.
            _ if self.failed => true,
            None => true,
            Some(None) => false,
            Some(Some(reached)) => deck.place >= *reached,
        };
        self.found.iter().filter(there)
    }

    /// Which question with more to it has got the least far.
    fn unread(&self) -> Option<&Way> {
        let more = self.ways.iter().filter(|way| way.next.is_some());
        more.max_by_key(|way| (way.reached.is_none(), way.reached.as_ref()))
    }

    /// What is known of the likes, from the player's own folder if that is
    /// newer than the game.
    fn likes(&mut self) -> Arc<Likes> {
        let read = || Arc::new(kept_likes(self.folder.as_deref()));
        self.likes.get_or_insert_with(read).clone()
    }

    /// Takes in the latest likes, and has them asked for once. Without a folder
    /// to keep them in, the site would be asked for the same every time.
    fn freshen(&mut self) -> Arc<Likes> {
        let likes = self.likes();
        if let (None, Some(folder)) = (&self.newer, self.folder.clone()) {
            let (done, newer) = channel();
            if !likes.days_to_ask(today()).is_empty() {
                thread::spawn(move || ask_for_likes(&folder, &done));
            }
            self.newer = Some(Mutex::new(newer));
        }
        let newer = self.newer.as_mut();
        let newer = newer.map(|line| line.get_mut().expect("only used here"));
        if let Some(latest) = newer.and_then(|line| line.try_iter().last()) {
            self.likes = Some(Arc::new(latest));
        }
        self.likes()
    }

    /// Begins looking for something else, unless that is what was looked for.
    pub fn look_for(&mut self, search: &Search) -> bool {
        let before = self.looking.as_ref().map(|looking| &looking.search);
        if before == Some(search) {
            return false;
        }
        let looking = Looking::new(search, &self.freshen());
        let way = |question| Way {
            question,
            next: looking.begin(),
            reached: None,
        };
        self.ways = search.questions().into_iter().map(way).collect();
        self.looking = Some(looking);
        self.found.clear();
        self.go_on();
        true
    }

    /// Tries again, or looks further than it did.
    pub fn go_on(&mut self) {
        self.failed = false;
        self.shown = 0;
        self.vain = 0;
        self.ask();
    }

    /// Fetches more if there is any, when this many of the decks are shown.
    pub fn want_more(&mut self, shown: usize) -> bool {
        if self.state() != State::More {
            return false;
        }
        self.vain = if shown > self.shown { 0 } else { self.vain + 1 };
        self.shown = shown;
        if self.vain < PATIENCE {
            self.ask();
        }
        true
    }

    fn ask(&mut self) {
        let Some(looking) = &self.looking else { return };
        // Every question once, and then whichever holds up the others.
        let new = self.ways.iter().filter(|way| way.reached.is_none());
        let mut questions: Vec<_> = new.filter_map(|way| looking.ask(way)).collect();
        if questions.is_empty() {
            questions.extend(self.unread().and_then(|way| looking.ask(way)));
        }
        // Whatever was asked before no longer matters, even if this is nothing.
        self.round += 1;
        self.waiting = !questions.is_empty();
        if questions.is_empty() {
            return;
        }
        let ask = Ask {
            round: self.round,
            questions,
        };
        let line = self
            .line
            .get_or_insert_with(|| connect(self.folder.clone()));
        let sent = line.asks.send(ask);
        sent.expect("the thread that asks NetrunnerDB stopped");
    }

    /// Takes in what was fetched, if anything was.
    pub fn hear(&mut self) -> bool {
        let Some(line) = &mut self.line else {
            return false;
        };
        let answers = line.answers.get_mut().expect("only used here");
        let round = self.round;
        let answers = answers.try_iter().filter(|answer| answer.round == round);
        let answers: Vec<_> = answers.collect();
        let heard = !answers.is_empty();
        for answer in answers {
            self.take_in(answer);
        }
        if heard {
            self.found.sort_by(|one, other| other.place.cmp(&one.place));
        }
        heard
    }

    fn take_in(&mut self, answer: Answer) {
        self.waiting = !answer.last;
        self.failed |= answer.fetched.failed;
        let Some(looking) = &self.looking else { return };
        let asked = |way: &&mut Way| {
            let question = looking.ask(way);
            question.is_some_and(|question| question.address == answer.address)
        };
        let way = self.ways.iter_mut().find(asked);
        let (Some(way), Some(page)) = (way, answer.fetched.page) else {
            return;
        };
        if answer.lacking.is_empty() {
            looking.go_on(way, &page);
        } else {
            looking.go_up_to(way, &answer.lacking);
        }
        let likes = self.likes();
        let Some(looking) = &self.looking else { return };
        for mut deck in page.decks {
            let Place { number, at, .. } = &deck.place;
            deck.stats = likes.of(*number);
            let there = |other: &Published| other.place.number == *number;
            if looking.wants(deck.stats) && !self.found.iter().any(there) {
                deck.place = looking.order.place(*number, at, deck.stats);
                self.found.push(deck);
            }
        }
    }
}

/// Starts the thread that asks the site.
fn connect(folder: Option<PathBuf>) -> Line {
    let (asks, asked) = channel::<Ask>();
    let (done, answers) = channel();
    thread::spawn(move || {
        let agent = agent();
        while let Ok(mut ask) = asked.recv() {
            while let Err(newer) = follow(&agent, folder.as_deref(), &ask, &asked, &done) {
                ask = newer;
            }
        }
    });
    Line {
        asks,
        answers: Mutex::new(answers),
    }
}

/// Fetches what was asked for, unless something else is by now.
fn follow(
    agent: &ureq::Agent,
    folder: Option<&Path>,
    ask: &Ask,
    asked: &Receiver<Ask>,
    done: &Sender<Answer>,
) -> Result<(), Ask> {
    let get = |address: &str| {
        let (fetched, asked_site) = fetch(agent, folder, address);
        if asked_site {
            thread::sleep(PAUSE);
        }
        asked.try_iter().last().map_or(Ok(fetched), Err)
    };
    for (number, Question { address, all }) in ask.questions.iter().enumerate() {
        let is_last = number + 1 == ask.questions.len();
        let say = |fetched: Fetched, lacking: &[u128]| {
            let last = is_last && (lacking.is_empty() || fetched.failed);
            // If nobody listens, there will be no more questions either.
            let _ = done.send(Answer {
                round: ask.round,
                address: address.clone(),
                fetched,
                lacking: lacking.to_vec(),
                last,
            });
        };
        let mut fetched = get(address)?;
        if fetched.page.is_none() && !all.is_empty() {
            fetched.page = folder.and_then(|folder| from_before(folder, all));
        }
        let page = fetched.page.as_ref();
        let there = |deck: &u128| {
            page.is_some_and(|page| page.decks.iter().any(|it| it.place.number == *deck))
        };
        let mut lacking = all.clone();
        lacking.retain(|deck| !there(deck));
        let failed = fetched.failed;
        say(fetched, &lacking);
        while !failed && let Some(deck) = lacking.first() {
            let page = get(&older::address_of(*deck))?.page;
            let failed = page.is_none();
            if !failed {
                lacking.remove(0);
            }
            say(Fetched { page, failed }, &lacking);
            if failed {
                break;
            }
        }
    }
    Ok(())
}

/// These decks from whatever pages were kept, for when the site can't be
/// reached. There may be no page with just these on it.
fn from_before(folder: &Path, wanted: &[u128]) -> Option<Page> {
    let files = fs::read_dir(folder).ok()?.flatten();
    let pages = files.filter_map(|file| {
        let kept: Value = serde_json::from_str(&fs::read_to_string(file.path()).ok()?).ok()?;
        read_page(kept["text"].as_str()?)
    });
    let decks = pages.flat_map(|page| page.decks);
    let mut decks: Vec<_> = decks
        .filter(|deck| wanted.contains(&deck.place.number))
        .collect();
    decks.sort_by_key(|deck| deck.place.number);
    decks.dedup_by_key(|deck| deck.place.number);
    (!decks.is_empty()).then_some(Page {
        size: decks.len(),
        last: None,
        decks,
    })
}

/// The file that the likes are kept in.
const LIKES: &str = "likes.txt";

fn kept_likes(folder: Option<&Path>) -> Likes {
    let kept = folder.and_then(|folder| fs::read_to_string(folder.join(LIKES)).ok());
    Likes::latest(kept.as_deref(), today())
}

/// Asks for the likes that are not known yet, a day at a time while the player
/// does something else, and keeps them.
fn ask_for_likes(folder: &Path, done: &Sender<Likes>) {
    /// In days, in case the game is closed before the end.
    const KEEP_AFTER: usize = 10;
    let agent = agent();
    // Decks are looked for in more than one place, and the second is told what
    // the first found out.
    static ASKING: Mutex<()> = Mutex::new(());
    let _alone = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut likes = kept_likes(Some(folder));
    let days = likes.days_to_ask(today());
    if days.is_empty() {
        drop(done.send(likes));
        return;
    }
    for some in days.chunks(KEEP_AFTER) {
        let mut answered = true;
        for day in some {
            let page = get(&agent, &older::address_of_day(day), None);
            let taken_in = page.map(|page| page.and_then(|(text, _)| likes.take_in(day, &text)));
            answered = matches!(taken_in, Ok(Some(())));
            if !answered {
                // The game does without, and asks another time.
                warn!("NetrunnerDB did not say what is liked: {taken_in:?}");
                break;
            }
            thread::sleep(PAUSE);
        }
        if let Err(error) = write_whole(&folder.join(LIKES), &likes.written()) {
            warn!("What is liked could not be kept: {error}");
        }
        if done.send(likes.clone()).is_err() || !answered {
            return;
        }
    }
}

fn agent() -> ureq::Agent {
    // The certificates that the rest of the computer trusts.
    let certificates = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier);
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .user_agent("deck-browser/1.0")
        .timeout_global(Some(Duration::from_secs(20)))
        .tls_config(certificates.build());
    agent.build().new_agent()
}

/// Fetches a page, or takes it from those that were kept. Says as well whether
/// the site was asked for it.
fn fetch(agent: &ureq::Agent, folder: Option<&Path>, address: &str) -> (Fetched, bool) {
    let file = folder.map(|folder| folder.join(file_for(address)));
    let kept = file.as_deref().and_then(|file| Kept::read(file, address));
    let fetched = |page, failed| Fetched { page, failed };
    let fresh = if address.starts_with(older::SITE) {
        FRESH_DECK
    } else {
        FRESH
    };
    if let Some(kept) = kept.as_ref().filter(|kept| kept.age < fresh) {
        return (fetched(read_page(&kept.text), false), false);
    }
    let answer = get(agent, address, kept.as_ref().map(|kept| &*kept.tag));
    let answer = answer.map(|new| match (new, &kept) {
        (Some((text, tag)), _) => (text, tag),
        (None, Some(kept)) => (kept.text.clone(), kept.tag.clone()),
        (None, None) => Default::default(),
    });
    let read = |(text, tag): (String, String)| {
        let page = read_page(&text).ok_or("this is not a page of decks")?;
        Ok::<_, Box<dyn std::error::Error>>((page, text, tag))
    };
    match answer.and_then(read) {
        Ok((page, text, tag)) => {
            // The older API may lack a deck only for now.
            let is_worth_it = page.size > 0 || fresh == FRESH;
            if let (Some(folder), Some(file), true) = (folder, &file, is_worth_it) {
                let kept = json!({ "address": address, "tag": tag, "text": text });
                let done = write_whole(file, &kept.to_string()).and_then(|()| tidy_up(folder));
                if let Err(error) = done {
                    warn!("Decks from NetrunnerDB could not be kept: {error}");
                }
            }
            (fetched(Some(page), false), true)
        }
        Err(error) => {
            warn!("NetrunnerDB did not answer: {error}");
            let page = kept.and_then(|kept| read_page(&kept.text));
            (fetched(page, true), true)
        }
    }
}

/// What is there now and its tag, or nothing if it still has the tag it had.
fn get(
    agent: &ureq::Agent,
    address: &str,
    tag: Option<&str>,
) -> Result<Option<(String, String)>, Box<dyn std::error::Error>> {
    let mut ask = agent.get(address);
    if let Some(tag) = tag.filter(|tag| !tag.is_empty()) {
        ask = ask.header("If-None-Match", tag);
    }
    let mut answer = ask.call()?;
    if answer.status() == ureq::http::StatusCode::NOT_MODIFIED {
        return Ok(None);
    }
    let tag = answer
        .headers()
        .get("etag")
        .and_then(|tag| tag.to_str().ok());
    let tag = tag.unwrap_or_default().to_owned();
    let text = answer.body_mut().with_config().limit(LONGEST);
    Ok(Some((text.read_to_string()?, tag)))
}

/// A page that was kept.
struct Kept {
    text: String,
    /// How the site calls this state of it.
    tag: String,
    age: Duration,
}

impl Kept {
    fn read(file: &Path, address: &str) -> Option<Self> {
        let written = fs::metadata(file).and_then(|about| about.modified()).ok()?;
        let kept: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
        // Two addresses may have the same file.
        (kept["address"] == address).then_some(())?;
        Some(Self {
            text: kept["text"].as_str()?.to_owned(),
            tag: kept["tag"].as_str()?.to_owned(),
            // One from the future is as good as any old one.
            age: SystemTime::now()
                .duration_since(written)
                .unwrap_or(Duration::MAX),
        })
    }
}

fn file_for(address: &str) -> String {
    let mut hasher = DefaultHasher::new();
    address.hash(&mut hasher);
    format!("{:016x}.json", hasher.finish())
}

/// Throws away the oldest pages when there are too many.
fn tidy_up(folder: &Path) -> std::io::Result<()> {
    let mut all = Vec::new();
    for file in fs::read_dir(folder)? {
        let file = file?;
        if file.path().extension().is_some_and(|kind| kind == "json") {
            all.push((file.metadata()?.modified()?, file.path()));
        }
    }
    all.sort();
    let extra = all.len().saturating_sub(KEPT);
    all[..extra]
        .iter()
        .try_for_each(|(_, file)| fs::remove_file(file))
}

fn read_page(text: &str) -> Option<Page> {
    let page: Value = serde_json::from_str(text).ok()?;
    let decks = match &page["data"] {
        Value::Array(decks) => decks.as_slice(),
        deck @ Value::Object(_) => std::slice::from_ref(deck),
        _ => return None,
    };
    let last = decks
        .last()
        .and_then(|deck| deck["attributes"]["created_at"].as_str());
    // Only the older API calls it this.
    let read = |deck: &Value| {
        if deck["uuid"].is_string() {
            read_deck(&older::renewed(deck)).map(|read| Published {
                stats: stats_in(deck),
                ..read
            })
        } else {
            read_deck(deck)
        }
    };
    Some(Page {
        last: last.map(str::to_owned),
        size: decks.len(),
        decks: decks.iter().filter_map(read).collect(),
    })
}

/// A deck the way the site describes it, unless it is for somebody who is not
/// in the game.
fn read_deck(deck: &Value) -> Option<Published> {
    /// More copies than anyone would have of a card.
    const MOST: u64 = 99;
    let number = number_of(deck["id"].as_str()?)?;
    let about = &deck["attributes"];
    let who = identity_called(about["identity_card_id"].as_str()?)?;
    let mut missing = Vec::new();
    let by = about["user_id"].as_str();
    let by = by.and_then(|name| tidy(name, LONGEST_BY));
    let mut list = Decklist {
        name: about["name"]
            .as_str()
            .and_then(|name| tidy(name, LONGEST_NAME))
            .unwrap_or_else(untitled),
        deck: Deck::new(who.id),
        source: Some(source_of(number, by)),
    };
    for (card, copies) in about["card_slots"].as_object()? {
        let copies = usize::try_from(copies.as_u64()?.min(MOST)).ok()?;
        match cards::find(card) {
            Some(card) if identity_called(card.id).is_some() => {}
            Some(card) => list.set_copies(card.id, copies),
            None => missing.push((title_from(card), copies)),
        }
    }
    Some(Published {
        place: Place {
            at: about["created_at"].as_str()?.to_owned(),
            number,
            ..Place::default()
        },
        list: Arc::new(list),
        missing,
        stats: Stats::default(),
    })
}

fn untitled() -> String {
    "Untitled".to_owned()
}

/// About what a card is called that the site only names by its id.
fn title_from(id: &str) -> String {
    let words = id.split('_').map(|word| {
        let mut letters = word.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    });
    let title = words.collect::<Vec<_>>().join(" ");
    tidy(&title, LONGEST_NAME).unwrap_or_else(untitled)
}

/// What somebody wrote, on one line and without what can't be shown.
fn tidy(words: &str, most: usize) -> Option<String> {
    let shown = |letter: &char| {
        // Arrows and other signs, pictures, and marks that turn text around.
        !letter.is_control()
            && !matches!(letter,
                '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
                | '\u{2190}'..='\u{2bff}' | '\u{e000}'..='\u{f8ff}' | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}' | '\u{1f000}'..)
    };
    let words = words.replace(char::is_whitespace, " ");
    let words: String = words.chars().filter(shown).collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let words: String = words.chars().take(most).collect();
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::likes::tests::{LOUP, a_day, likes};
    use crate::saves::tests::Folder;

    fn deck(number: u32, at: &str) -> Value {
        json!({
            "id": format!("e4894b0d-5552-4444-a829-{number:012x}"),
            "type": "decklists",
            "attributes": {
                "name": format!("Deck {number}"),
                "user_id": "Someone",
                "created_at": at,
                "identity_card_id": LOUP,
                "card_slots": { LOUP: 1, "sure_gamble": 3, "a_card_from_long_ago": 2 },
            },
        })
    }

    /// A page of decks published on these days.
    fn page(days: impl IntoIterator<Item = (u32, String)>) -> String {
        let decks = days.into_iter().map(|(number, at)| deck(number, &at));
        json!({ "data": decks.collect::<Vec<_>>() }).to_string()
    }

    fn search(words: &str) -> Search {
        Search {
            side: Side::Runner,
            faction: None,
            identity: None,
            words: words.to_owned(),
            tournament: false,
            sort: Sort::Newest,
        }
    }

    /// A site that only answers what a test makes it answer.
    fn silent() -> (Site, Receiver<Ask>, Sender<Answer>) {
        let (asks, asked) = channel();
        let (done, answers) = channel();
        let line = Line {
            asks,
            answers: Mutex::new(answers),
        };
        let site = Site {
            line: Some(line),
            ..Site::new(None)
        };
        (site, asked, done)
    }

    /// One with this deck on it, for tests of what is done with it.
    pub fn with_a_deck(list: &Decklist, missing: &[(&str, usize)]) -> (Site, DeckId) {
        let missing = missing
            .iter()
            .map(|(card, copies)| ((*card).to_owned(), *copies));
        let mut list = list.clone();
        list.source = Some(source_of(7, Some("Someone".to_owned())));
        let deck = Published {
            place: Place {
                at: "2026-12-23T15:16:57+00:00".to_owned(),
                number: 7,
                ..Place::default()
            },
            list: Arc::new(list),
            missing: missing.collect(),
            stats: Stats::default(),
        };
        let id = deck.id();
        let site = Site {
            found: vec![deck],
            ..Site::new(None)
        };
        (site, id)
    }

    #[test]
    fn a_deck_is_read_without_what_is_not_in_the_game() {
        let found = read_deck(&deck(3, "2026-12-03T15:16:57+00:00")).expect("it is a deck");
        assert_eq!(found.list.deck.identity, LOUP);
        assert_eq!(found.list.deck.cards, [("sure_gamble".to_owned(), 3)]);
        assert_eq!(found.missing, [("A Card From Long Ago".to_owned(), 2)]);
        assert_eq!(found.day(), "Dec 3, 2026");
        assert_eq!(found.about_when(2026), "Dec 3");
        assert_eq!(found.about_when(2027), "Dec 2026");
        let mut other = deck(4, "2026-12-03T15:16:57+00:00");
        other["attributes"]["identity_card_id"] = json!("somebody_from_long_ago");
        assert_eq!(read_deck(&other), None);
        // Something that is no page at all.
        assert!(read_page("<html>").is_none());
        assert!(read_page(r#"{"errors":[]}"#).is_none());
    }

    #[test]
    fn names_are_shown_plainly() {
        let tidied = |words: &str| tidy(words, 12);
        assert_eq!(tidied(" 🎨 Tāo\n tricks 🪃"), Some("Tāo tricks".to_owned()));
        assert_eq!(tidied("🎨\u{202e}"), None);
        assert_eq!(tidied("A very long name"), Some("A very long ".to_owned()));
    }

    #[test]
    fn words_look_for_names_players_and_cards() {
        assert_eq!(search(" ").questions(), ["filter[side_id]=runner"]);
        let questions = search("Loup").questions();
        assert_eq!(questions.len(), 3);
        assert!(questions[2].ends_with(&format!("filter[card_id]={LOUP}")));
        // Nothing gets out of its place in the address.
        let questions = search("a&b=ü, {c}").questions();
        assert!(questions[0].ends_with("filter[name][match]=a%26b%3D%C3%BC%20%20%20c"));
        let anarchs = Search {
            faction: Some(Faction::Anarch),
            ..search("")
        };
        assert!(anarchs.questions()[0].ends_with("&filter[faction_id]=anarch"));
        // It could be any of them.
        assert_eq!(card_called("the", Side::Runner), None);
        assert_eq!(card_called("sure gam", Side::Runner), Some("sure_gamble"));
        assert_eq!(card_called("sure gam", Side::Corp), None);
    }

    #[test]
    fn decks_with_the_same_identity_can_be_looked_for() {
        let alike = Search {
            identity: Some(LOUP),
            ..search("")
        };
        let question = format!("filter[side_id]=runner&filter[identity_card_id]={LOUP}");
        assert_eq!(alike.questions(), [question]);
    }

    /// Answers a question with these pages, and says what had been asked.
    fn answer(asked: &Receiver<Ask>, done: &Sender<Answer>, pages: &[&str]) -> Vec<String> {
        let ask = asked.try_recv().expect("something was asked");
        let addresses = ask.questions.into_iter().map(|question| question.address);
        let addresses: Vec<_> = addresses.collect();
        assert_eq!(addresses.len(), pages.len());
        for (number, (text, address)) in pages.iter().zip(&addresses).enumerate() {
            let sent = done.send(Answer {
                round: ask.round,
                address: address.clone(),
                fetched: Fetched {
                    page: read_page(text),
                    failed: text.is_empty(),
                },
                lacking: Vec::new(),
                last: number + 1 == pages.len(),
            });
            sent.expect("the test is listening");
        }
        addresses
    }

    #[test]
    fn decks_come_newest_first_from_every_question() {
        let (mut site, asked, done) = silent();
        assert!(site.look_for(&search("someone")));
        assert!(!site.look_for(&search("someone")));
        assert_eq!(site.state(), State::Looking);
        // There are fifty more by name, and only one from the player.
        let day = |number: u32| (number, format!("2026-12-01T12:{:02}:00+00:00", 59 - number));
        let old = page([(90, "2025-01-01T00:00:00+00:00".to_owned()), day(0)]);
        answer(&asked, &done, &[&page((0..50).map(day)), &old]);
        assert!(site.hear());
        // The old one waits until everything between has been found.
        assert_eq!(site.found().count(), 50);
        assert_eq!(site.state(), State::More);
        assert!(site.want_more(50));
        let next = answer(&asked, &done, &[&page([])]);
        assert!(next[0].contains("match") && next[0].ends_with("page%5Bnumber%5D=2"));
        assert!(site.hear());
        assert_eq!(site.found().count(), 51);
        assert_eq!(site.state(), State::All);
        assert!(!site.want_more(51));
    }

    fn shown(site: &Site) -> Vec<u128> {
        site.found()
            .map(|deck| deck.place.number & 0xffff)
            .collect()
    }

    #[test]
    fn the_most_liked_come_before_the_newest() {
        let (mut site, asked, done) = silent();
        let at = |number: u32| format!("2026-01-01T12:{number:02}:00+00:00");
        // More than are fetched at once.
        let days: Vec<_> = (1..=31).map(|number| (number, at(number))).collect();
        let liked: Vec<_> = days
            .iter()
            .map(|(number, at)| (*number, &**at, 100 - number, *number == 9))
            .collect();
        site.likes = Some(Arc::new(likes(&liked)));
        let most_liked = Search {
            sort: Sort::MostLiked,
            ..search("")
        };
        site.look_for(&most_liked);
        // They are answered newest first.
        let some = days[..LIKED].iter().rev().cloned();
        let from = answer(&asked, &done, &[&page(some)]);
        assert!(from[0].contains("filter%5Bid%5D=e4894b0d-5552-4444-a829-000000000001,"));
        assert!(site.hear());
        assert_eq!(shown(&site), (1..=30).collect::<Vec<_>>());
        assert_eq!(site.found().next().map(|deck| deck.stats.likes), Some(99));
        assert!(site.want_more(30));
        answer(&asked, &done, &[&page([days[30].clone()])]);
        assert!(site.hear() && site.want_more(31));
        // Then come all the others, and those from before only once.
        let others = [(99, at(59)), days[4].clone()];
        let from = answer(&asked, &done, &[&page(others)]);
        assert!(!from[0].contains("filter%5Bid"));
        assert!(site.hear());
        assert_eq!(shown(&site)[30..], [31, 99]);
        assert_eq!(site.state(), State::All);

        // There is only one from a tournament.
        site.look_for(&Search {
            tournament: true,
            ..most_liked
        });
        answer(&asked, &done, &[&page([days[8].clone()])]);
        assert!(site.hear());
        assert_eq!(shown(&site), [9]);
        assert_eq!(site.state(), State::All);
    }

    #[test]
    fn decks_that_come_later_have_their_place_kept() {
        let (mut site, asked, done) = silent();
        let at = "2026-01-01T12:00:00+00:00";
        site.likes = Some(Arc::new(likes(&[
            (1, at, 9, false),
            (2, at, 8, false),
            (3, at, 7, false),
        ])));
        site.look_for(&Search {
            sort: Sort::MostLiked,
            ..search("")
        });
        let ask = asked.try_recv().expect("something was asked");
        let [Question { address, all }] = &ask.questions[..] else {
            panic!("it is one question");
        };
        let say = |decks: &[u32], lacking: &[u128]| {
            let decks = decks.iter().map(|number| (*number, at.to_owned()));
            let sent = done.send(Answer {
                round: ask.round,
                address: address.clone(),
                fetched: Fetched {
                    page: read_page(&page(decks)),
                    failed: false,
                },
                lacking: lacking.to_vec(),
                last: lacking.is_empty(),
            });
            sent.expect("the test is listening");
        };
        say(&[1, 3], &all[1..2]);
        assert!(site.hear());
        assert_eq!(shown(&site), [1]);
        assert_eq!(site.state(), State::Looking);
        say(&[2], &[]);
        assert!(site.hear());
        assert_eq!(shown(&site), [1, 2, 3]);
        assert_eq!(site.state(), State::More);
    }

    #[test]
    fn what_did_not_come_can_be_tried_again() {
        let (mut site, asked, done) = silent();
        let at = "2026-01-01T12:00:00+00:00";
        site.likes = Some(Arc::new(likes(&[(1, at, 9, false), (2, at, 8, false)])));
        site.look_for(&Search {
            sort: Sort::MostLiked,
            ..search("")
        });
        let ask = asked.try_recv().expect("something was asked");
        let Question { address, all } = &ask.questions[0];
        let sent = done.send(Answer {
            round: ask.round,
            address: address.clone(),
            fetched: Fetched {
                page: read_page(&page([(2, at.to_owned())])),
                failed: true,
            },
            lacking: all[..1].to_vec(),
            last: true,
        });
        sent.expect("the test is listening");
        assert!(site.hear());
        assert_eq!(site.state(), State::Unreachable);
        // What there is can be looked at meanwhile.
        assert_eq!(shown(&site), [2]);
        site.go_on();
        let both = [(1, at.to_owned()), (2, at.to_owned())];
        let from = answer(&asked, &done, &[&page(both)]);
        assert_eq!(from[0], *address);
        assert!(site.hear());
        assert_eq!(shown(&site), [1, 2]);
    }

    #[test]
    fn decks_are_found_on_any_page_that_was_kept() {
        let folder = Folder::new("from_before");
        let days = (1..4).map(|number| (number, "2026-12-01".to_owned()));
        let decks = read_page(&page(days.clone())).expect("it is a page").decks;
        let wanted: Vec<_> = decks[1..].iter().map(|deck| deck.place.number).collect();
        assert!(from_before(&folder.0, &wanted).is_none());
        for file in ["one.json", "other.json"] {
            let kept = json!({ "address": file, "tag": "", "text": page(days.clone()) });
            let file = folder.0.join(file);
            write_whole(&file, &kept.to_string()).expect("it can be written");
        }
        let found = from_before(&folder.0, &wanted).expect("they were kept");
        assert_eq!(found.decks, decks[1..]);
    }

    #[test]
    fn few_decks_are_all_fetched_and_put_in_order() {
        let (mut site, asked, done) = silent();
        let old = "2025-01-01T00:00:00+00:00";
        site.likes = Some(Arc::new(likes(&[(1, old, 5, false), (2, old, 0, true)])));
        let named = Search {
            sort: Sort::MostLiked,
            ..search("someone")
        };
        site.look_for(&named);
        let new = |number: u32| (number, "2026-12-01T00:00:00+00:00".to_owned());
        let many = page((100..100 + u32::try_from(FEW).expect("it is small")).map(new));
        let liked = (1, old.to_owned());
        answer(&asked, &done, &[&page([new(3), liked.clone()]), &many]);
        assert!(site.hear());
        // The most liked of the many may still come.
        assert_eq!(site.found().count(), 0);
        assert!(site.want_more(0));
        let from = answer(&asked, &done, &[&page([liked])]);
        assert!(from[0].contains("user_id") && from[0].contains("filter%5Bid"));
        assert!(site.hear());
        assert_eq!(shown(&site), [1]);
        assert!(site.want_more(1));
        answer(&asked, &done, &[&page([new(3)])]);
        assert!(site.hear());
        assert_eq!(shown(&site)[0], 1);
        assert_eq!(site.state(), State::All);

        // What is not from a tournament is left out.
        site.look_for(&Search {
            tournament: true,
            ..named
        });
        let both = page([(2, old.to_owned()), (1, old.to_owned())]);
        answer(&asked, &done, &[&both, &page([])]);
        assert!(site.hear());
        assert_eq!(shown(&site), [2]);
    }

    #[test]
    fn decks_from_the_older_site_are_read_like_the_others() {
        let page = read_page(&a_day(3)).expect("it is a page");
        let deck = &page.decks[0];
        assert_eq!(deck.list.deck.identity, LOUP);
        assert_eq!((&*deck.list.name, deck.by()), ("Mine", Some("Someone")));
        assert_eq!(deck.missing, [("Card 99999".to_owned(), 2)]);
        assert_eq!(deck.day(), "Dec 19, 2026");
        assert_eq!(deck.stats.likes, 3);
        let none = read_page(r#"{"data":[],"success":false}"#);
        assert_eq!(none.map(|page| page.size), Some(0));
    }

    #[test]
    fn an_answer_to_an_older_question_is_ignored() {
        let (mut site, asked, done) = silent();
        site.look_for(&search(""));
        answer(&asked, &done, &[&page([(1, "2026-12-01".to_owned())])]);
        site.look_for(&search("x"));
        assert!(!site.hear());
        assert_eq!(site.found().count(), 0);
    }

    #[test]
    fn a_link_leads_to_its_deck() {
        let (_, asked, done) = silent();
        let (mut site, ..) = silent();
        // The thread aside is the test's, too.
        let (aside, aside_asked, aside_done) = silent();
        site.aside = aside.line;
        let link =
            "https://netrunnerdb.com/en/decklist/e4894b0d-5552-4444-a829-00000000000c/a-name";
        assert_eq!(site.paste(link), Paste::Coming);
        assert_eq!(site.hear_pasted(), None);
        let one = json!({ "data": deck(12, "2026-12-01T00:00:00+00:00") }).to_string();
        let from = answer(&aside_asked, &aside_done, &[&one]);
        assert!(from[0].ends_with("/decklist/e4894b0d-5552-4444-a829-00000000000c"));
        let Some(Paste::Deck(id)) = site.hear_pasted() else {
            panic!("the deck is there");
        };
        let found = site.find(id).expect("it was taken in");
        assert!(found.by().is_some() && found.list.name == "Deck 12");

        site.paste(link);
        answer(&aside_asked, &aside_done, &[""]);
        assert_eq!(site.hear_pasted(), Some(Paste::Lost));
        // Whatever was pasted since is what counts.
        site.paste(link);
        answer(&aside_asked, &aside_done, &[&one]);
        assert_eq!(site.paste("nothing"), Paste::Nothing);
        assert_eq!(site.hear_pasted(), None);
        drop((asked, done));
    }

    #[test]
    fn a_list_or_a_link_is_told_from_anything_else() {
        let mut site = Site::new(None);
        let Paste::Deck(id) = site.paste("\n\u{202e}Mine\n1 Topan: Ormas Leader\n2 Black Lotus")
        else {
            panic!("it is a deck");
        };
        let deck = site.find(id).expect("it was taken in");
        assert_eq!(deck.list.name, "Mine");
        assert_eq!(deck.missing, [("Black Lotus".to_owned(), 2)]);
        assert!(deck.by().is_none());
        let private = "https://netrunnerdb.com/en/deck/view/e4894b0d-5552-4444-a829-00000000000c";
        assert_eq!(site.paste(private), Paste::Private);
        for text in [
            "",
            "/decklist/",
            "/decklist/1234",
            "/decklist/\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
        ] {
            assert_eq!(site.paste(text), Paste::Nothing, "{text}");
        }
    }

    #[test]
    fn it_can_be_tried_again() {
        let (mut site, asked, done) = silent();
        site.look_for(&search(""));
        answer(&asked, &done, &[""]);
        assert!(site.hear());
        assert_eq!(site.state(), State::Unreachable);
        // Only when the player asks for it.
        assert!(!site.want_more(0));
        site.go_on();
        answer(&asked, &done, &[&page([(1, "2026-12-01".to_owned())])]);
        assert!(site.hear());
        assert_eq!(site.state(), State::All);
        assert_eq!(site.found().count(), 1);
    }

    #[test]
    fn it_does_not_look_for_ever_when_there_is_nothing_to_show() {
        let (mut site, asked, done) = silent();
        site.look_for(&search(""));
        let full = |round: u32| page((0..50).map(|n| (round * 50 + n, format!("{}", 9 - round))));
        let mut rounds = 0;
        loop {
            answer(&asked, &done, &[&full(rounds)]);
            assert!(site.hear());
            rounds += 1;
            site.want_more(0);
            if site.state() == State::Tired {
                break;
            }
            assert!(rounds < 9);
        }
        site.go_on();
        assert_eq!(site.state(), State::Looking);
        assert!(asked.try_recv().is_ok());
    }

    #[test]
    fn pages_are_kept_and_the_oldest_are_thrown_away() {
        let folder = Folder::new("netrunnerdb");
        let address = address("filter[side_id]=runner", PER_PAGE, 1);
        let file = folder.0.join(file_for(&address));
        assert!(Kept::read(&file, &address).is_none());
        let kept = json!({ "address": address, "tag": "W/\"1\"", "text": page([]) });
        write_whole(&file, &kept.to_string()).expect("it can be written");
        let there = Kept::read(&file, &address).expect("it was kept");
        assert!(there.age < FRESH);
        assert!(Kept::read(&file, "somewhere else").is_none());
        // So nobody needs to be asked.
        let (fetched, asked) = fetch(&agent(), Some(&folder.0), &address);
        assert!(!asked && !fetched.failed && fetched.page.is_some());

        for number in 0..KEPT {
            fs::write(folder.0.join(format!("{number}.json")), "").expect("it can be written");
        }
        tidy_up(&folder.0).expect("they can be removed");
        let left = fs::read_dir(&folder.0).expect("it is there").count();
        assert_eq!(left, KEPT);
    }
}
