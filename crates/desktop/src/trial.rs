//! Trying out the deck that is being changed: the computer plays it against
//! others while the player watches the results come in, and what gets in its way
//! is said with a way to do something about it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use bevy::prelude::*;
use icebreach_engine::{IceKind, ServerId, Side, WinReason, cards};
use icebreach_play::helper::Need;
use icebreach_play::show::{Name, title};
use icebreach_play::text::{count, ice_kind};
use icebreach_play::trial::{
    self, Bout, KINDS_OF_ICE, Losses, Stopped, against, better, by_kind, ice_in, likely, of_kind,
    stands_out, stolen_in,
};
use icebreach_play::{Decklist, Players};

use crate::choices::{BESIDE_BACK, Face, Look, Pen};
use crate::decks::{Act, Bench, PANEL_LEFT, link};
use crate::game::{Pick, Screen, Table};
use crate::grid::cut;
use crate::helper::{Topic, called};
use crate::hud::{
    HEIGHT, INK, LIME, Letters, PANEL, PINK, SOFT, Size, WARNING, light, side_by_side,
};
use crate::library::{DeckId, Library, Shelved, side_of};
use crate::likes::Sort;
use crate::menu::{Hexagon, Portraits, identity, page, portrait, spot};
use crate::netrunnerdb::{Search, Site, State};
use crate::table::TEAL;
use crate::theme::{Theme, accent};

/// How many decks one is tried out against.
const OTHERS: usize = 10;
/// How many games are played at a time.
const GAMES: u64 = 200;
/// Fewer games than this in common say nothing about a change.
const ENOUGH: usize = 50;

/// Something to do on this screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// Comes here with the deck that is being changed.
    Open,
    Against(Against),
    /// Plays the rest of the games, or more of them.
    GoOn,
    Stop,
    /// Shows how a game against this one of the others was lost.
    See(usize),
    /// Makes the deck what it was in the trial before.
    ChangeBack,
}

/// Which decks one is tried out against.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Against {
    /// Those from tournaments that people like lately.
    #[default]
    Liked,
    BuiltIn,
    Own,
}

/// A deck as it was, and its games.
struct Tested {
    list: Decklist,
    /// By their numbers.
    bouts: Vec<Bout>,
}

/// The games of a deck against some others.
struct Trial {
    deck: DeckId,
    side: Side,
    against: Against,
    others: Vec<Shelved>,
    now: Tested,
    /// Before the deck was changed.
    before: Option<Tested>,
    /// How many games there should be.
    goal: u64,
    /// The player stopped it, or it can't go on.
    stopped: bool,
}

/// Games that are being played. They stop when this is dropped.
struct Playing {
    told: Mutex<Receiver<Bout>>,
    going: Arc<AtomicBool>,
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.going.store(false, Ordering::Relaxed);
    }
}

/// Every deck that was tried out since the game was started.
#[derive(Resource)]
pub struct Trials {
    /// Apart from what is looked for on the shelf.
    site: Site,
    against: Against,
    /// The last is the one that is shown.
    all: Vec<Trial>,
    /// The deck there is no trial of yet, because its opponents are not known.
    waiting: Option<(DeckId, Decklist)>,
    playing: Option<Playing>,
}

/// Cards of a deck, whatever it is called.
fn same_cards(one: &Decklist, other: &Decklist) -> bool {
    one.deck.identity == other.deck.identity && one.changes_from(other).is_empty()
}

impl Trial {
    fn new(deck: DeckId, against: Against, list: Decklist, others: Vec<Shelved>) -> Self {
        let bouts = Vec::new();
        Self {
            deck,
            side: side_of(&list),
            against,
            others,
            now: Tested { list, bouts },
            before: None,
            goal: GAMES,
            stopped: false,
        }
    }

    /// The deck may have been changed since.
    fn heed(&mut self, list: &Decklist) {
        if same_cards(&self.now.list, list) {
            return;
        }
        if let Some(before) = &mut self.before
            && same_cards(&before.list, list)
        {
            std::mem::swap(&mut self.now, before);
            // Those of the change may have hardly begun.
            self.before.take_if(|before| before.bouts.len() < ENOUGH);
        } else {
            let list = list.clone();
            let bouts = Vec::new();
            let last = std::mem::replace(&mut self.now, Tested { list, bouts });
            // A trial that hardly began is nothing to compare with.
            if last.bouts.len() >= ENOUGH {
                self.before = Some(last);
            }
        }
        // As many as there were, to compare them all.
        let before = self.before.iter().chain([&self.now]);
        let most = before.map(|tested| tested.bouts.len() as u64).max();
        self.goal = most.unwrap_or(0).max(1).next_multiple_of(GAMES);
        self.stopped = false;
    }

    /// The games that are still to be played.
    fn missing(&self) -> Vec<u64> {
        let there = |number: &u64| {
            let bouts = &self.now.bouts;
            bouts
                .binary_search_by_key(number, |bout| bout.number)
                .is_ok()
        };
        (0..self.goal).filter(|number| !there(number)).collect()
    }

    fn take_in(&mut self, bout: Bout) {
        let bouts = &mut self.now.bouts;
        let place = bouts.partition_point(|other| other.number < bout.number);
        bouts.insert(place, bout);
    }

    fn start(&self) -> Option<Playing> {
        let numbers = self.missing();
        if numbers.is_empty() {
            return None;
        }
        let going = Arc::new(AtomicBool::new(true));
        let (tell, told) = channel();
        let ours = Arc::new(self.now.list.clone());
        let others: Vec<_> = self.others.iter().map(|(_, list)| list.clone()).collect();
        let (side, still) = (self.side, going.clone());
        thread::spawn(move || {
            // Nobody listens any more once it was stopped.
            let tell = |bout| drop(tell.send(bout));
            trial::play(&ours, side, &others, &numbers, &still, tell);
        });
        let told = Mutex::new(told);
        Some(Playing { told, going })
    }

    /// The games against one of the others, out of these.
    fn with<'a>(&self, number: usize, bouts: &'a [Bout]) -> impl Iterator<Item = &'a Bout> {
        let others = self.others.len();
        bouts
            .iter()
            .filter(move |bout| against(bout.number, others) == number)
    }

    /// How many of those were won, and how many there were.
    fn won(&self, number: usize, bouts: &[Bout]) -> (usize, usize) {
        let won = self
            .with(number, bouts)
            .filter(|bout| bout.won_by(self.side));
        (won.count(), self.with(number, bouts).count())
    }

    /// The others from the hardest, and those not played yet at the end.
    fn hardest(&self) -> Vec<usize> {
        let mut all: Vec<_> = (0..self.others.len()).collect();
        let share = |number: &usize| {
            let (won, of) = self.won(*number, &self.now.bouts);
            (of == 0, won * 1000 / of.max(1))
        };
        all.sort_by_key(share);
        all
    }

    /// The games before the change that were played again since.
    fn compared(&self) -> Option<&[Bout]> {
        let before = &self.before.as_ref()?.bouts;
        let last = self.now.bouts.last()?.number;
        Some(&before[..before.partition_point(|bout| bout.number <= last)])
    }

    /// How a game against one of the others was lost, rather by a flatline.
    fn lost(&self, number: usize) -> Option<&Bout> {
        let lost = self
            .with(number, &self.now.bouts)
            .filter(|bout| !bout.won_by(self.side));
        lost.max_by_key(|bout| bout.played.outcome.reason == WinReason::Flatlined)
    }
}

impl Trials {
    /// Keeps what it fetches in a folder in this one.
    pub fn new(folder: Option<std::path::PathBuf>) -> Self {
        Self {
            site: Site::new(folder),
            against: Against::default(),
            all: Vec::new(),
            waiting: None,
            playing: None,
        }
    }

    /// Shows the trial of a deck, or prepares a new one.
    fn open(&mut self, deck: DeckId, list: &Decklist, library: &Library) {
        self.playing = None;
        // The player's own decks may have been changed since as well.
        let own = own(library, side_of(list).opponent());
        self.all.retain(|trial| {
            trial.against != Against::Own || trial.deck != deck || trial.others == own
        });
        let there = |trial: &Trial| trial.deck == deck && trial.against == self.against;
        let Some(place) = self.all.iter().position(there) else {
            self.waiting = Some((deck, list.clone()));
            return;
        };
        self.waiting = None;
        let mut trial = self.all.remove(place);
        trial.heed(list);
        self.all.push(trial);
    }

    /// The trial that is shown.
    fn shown(&self) -> Option<&Trial> {
        self.all.last().filter(|_| self.waiting.is_none())
    }

    /// Finds opponents if there are none yet, and plays on. Returns whether
    /// anything is new.
    fn go_on(&mut self, library: &Library) -> bool {
        if let Some((deck, list)) = &self.waiting {
            let they = side_of(list).opponent();
            let (others, heard) = match self.against {
                Against::Liked => liked(&mut self.site, they),
                Against::BuiltIn => (Some(mixed(library.built_in(they))), false),
                Against::Own => (Some(own(library, they)), false),
            };
            let Some(others) = others.filter(|others| !others.is_empty()) else {
                return heard;
            };
            let trial = Trial::new(*deck, self.against, list.clone(), others);
            self.all.push(trial);
            self.waiting = None;
            return true;
        }
        let Some(trial) = self.all.last_mut() else {
            return false;
        };
        let Some(playing) = &mut self.playing else {
            if !trial.stopped {
                self.playing = trial.start();
            }
            return self.playing.is_some();
        };
        let told = playing.told.get_mut().expect("only used here");
        let mut new = false;
        loop {
            match told.try_recv() {
                Ok(bout) => trial.take_in(bout),
                Err(TryRecvError::Empty) => return new,
                Err(TryRecvError::Disconnected) => {
                    // A game that went wrong would do so again.
                    trial.stopped = true;
                    self.playing = None;
                    return true;
                }
            }
            new = true;
        }
    }
}

/// The best liked decks from tournaments that can be played, each with another
/// identity, once they are there. Also whether anything was heard.
fn liked(site: &mut Site, side: Side) -> (Option<Vec<Shelved>>, bool) {
    let search = Search {
        side,
        faction: None,
        identity: None,
        words: String::new(),
        tournament: true,
        sort: Sort::Lately,
    };
    let heard = site.look_for(&search) | site.hear();
    let fine = site.found().filter(|deck| {
        let whole = deck.missing.is_empty();
        whole && deck.list.deck.problems().is_empty()
    });
    let found = different(fine.map(|deck| (deck.id(), deck.list.clone())));
    if found.len() == OTHERS {
        return (Some(found), true);
    }
    match site.state() {
        State::Looking => (None, heard),
        State::More => {
            let shown = site.found().count();
            (None, site.want_more(shown) || heard)
        }
        State::Tired | State::All => (Some(found), heard),
        // The rest may come if it is tried again.
        State::Unreachable => (None, heard),
    }
}

/// The player's own decks that can be played.
fn own(library: &Library, side: Side) -> Vec<Shelved> {
    let own = library.playable(side).filter(|(id, _)| id.is_own());
    own.take(OTHERS).collect()
}

/// The first decks of these, no two with the same identity.
fn different(decks: impl Iterator<Item = Shelved>) -> Vec<Shelved> {
    let mut found: Vec<Shelved> = Vec::new();
    for deck in decks {
        let same = |other: &Shelved| other.1.deck.identity == deck.1.deck.identity;
        if !found.iter().any(same) {
            found.push(deck);
        }
        if found.len() == OTHERS {
            break;
        }
    }
    found
}

/// Decks of every faction in turn. The small ones for learning are left out.
fn mixed(decks: impl Iterator<Item = Shelved>) -> Vec<Shelved> {
    let mut seen = Vec::new();
    let mut decks: Vec<_> = decks
        .filter(|(_, list)| !list.is_starter())
        .filter_map(|deck| {
            let identity = cards::find(identity(&deck.1))?;
            if !seen.contains(&(identity.faction, identity.id)) {
                seen.push((identity.faction, identity.id));
            }
            let same = seen.iter().filter(|(it, _)| *it == identity.faction);
            Some((same.count(), deck))
        })
        .collect();
    decks.sort_by_key(|(turn, _)| *turn);
    different(decks.into_iter().map(|(_, deck)| deck))
}

/// Does what was picked here.
pub fn act(
    mut picks: MessageReader<Pick>,
    mut trials: ResMut<Trials>,
    mut bench: ResMut<Bench>,
    mut library: ResMut<Library>,
    mut table: ResMut<Table>,
) {
    for pick in picks.read() {
        let Pick::Deck(Act::Trial(what)) = *pick else {
            continue;
        };
        match what {
            Do::Open => {}
            Do::Against(against) => trials.against = against,
            Do::ChangeBack => {
                if let Some(before) = trials.shown().and_then(|trial| trial.before.as_ref()) {
                    bench.change_to(&before.list, &mut library);
                }
            }
            Do::GoOn => {
                trials.site.go_on();
                if trials.waiting.is_none()
                    && let Some(trial) = trials.all.last_mut()
                {
                    if trial.missing().is_empty() {
                        trial.goal += GAMES;
                    }
                    trial.stopped = false;
                }
                continue;
            }
            Do::Stop => {
                trials.playing = None;
                if let Some(trial) = trials.all.last_mut() {
                    trial.stopped = true;
                }
                continue;
            }
            Do::See(number) => {
                let Some(trial) = trials.shown() else {
                    continue;
                };
                let (Some(bout), Some((_, other))) = (trial.lost(number), trial.others.get(number))
                else {
                    continue;
                };
                let ours = Arc::new(trial.now.list.clone());
                let players = Players::of(trial.side, ours, other.clone());
                match Table::tried_out(players, trial.side, bout.replay.clone()) {
                    Some(shown) => *table = shown,
                    None => warn!("That game could not be played back"),
                }
                continue;
            }
        }
        if let Some((deck, list)) = bench.changing() {
            trials.open(deck, list, &library);
            table.on = Screen::Trial;
        }
    }
}

/// Plays on while the results are looked at, and only then: it takes most of
/// the computer.
pub fn go_on(table: Res<Table>, library: Res<Library>, mut trials: ResMut<Trials>) {
    let quietly = trials.bypass_change_detection();
    if table.on != Screen::Trial {
        quietly.playing = None;
    } else if quietly.go_on(&library) {
        trials.set_changed();
    }
}

/// What is drawn here: what can be picked while games are played, and what
/// changes with every game.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Keys,
    Results,
}

const LEFT: f32 = 44.0;
const WIDE: f32 = 1252.0;

pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    trials: Res<Trials>,
    assets: Res<AssetServer>,
    portraits: Res<Portraits>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    mut faces: ResMut<Assets<Face>>,
    mut hexagons: ResMut<Assets<Hexagon>>,
    old: Query<(Entity, &Part)>,
    mut keys: Local<Option<String>>,
    mut rested: Local<f32>,
    mut due: Local<bool>,
) {
    /// In seconds, as small games end several times a second.
    const REST: f32 = 0.5;
    if table.on != Screen::Trial {
        if keys.take().is_some() {
            for (entity, _) in &old {
                commands.entity(entity).despawn();
            }
        }
        return;
    }
    let mut clear = |part: Part| {
        for (entity, _) in old.iter().filter(|(_, it)| **it == part) {
            commands.entity(entity).despawn();
        }
        commands
            .spawn((part, page(Vec2::new(PANEL_LEFT, HEIGHT), 8)))
            .id()
    };
    let head = Head::of(&trials);
    let now = format!("{head:?} {:?}", trials.against);
    let new = theme.is_changed() || keys.as_ref() != Some(&now);
    let mut pen = Pen {
        letters: &letters,
        theme: *theme,
        faces: &mut faces,
    };
    let mut all = Vec::new();
    if new {
        *keys = Some(now);
        all.push((Part::Keys, clear(Part::Keys)));
    }
    *rested += time.delta_secs();
    *due |= new || trials.is_changed();
    if new || *due && *rested > REST {
        (*rested, *due) = (0.0, false);
        all.push((Part::Results, clear(Part::Results)));
    }
    for (part, entity) in all {
        let mut place = commands.entity(entity);
        place.with_children(|page| match (part, trials.shown()) {
            (Part::Keys, _) => over(page, &head, trials.against, &mut pen),
            (_, Some(trial)) => {
                let mut brush = Brush {
                    portraits: &portraits,
                    hexagons: &mut hexagons,
                    assets: &assets,
                    l: &letters,
                };
                brush.results(page, trial, trials.playing.is_some());
            }
            (_, None) => {}
        });
    }
}

/// What is said and can be done over the results.
#[derive(Debug)]
struct Head {
    says: String,
    about: &'static str,
    key: Option<(&'static str, Do)>,
}

impl Head {
    fn of(trials: &Trials) -> Self {
        let Some(trial) = trials.shown() else {
            return Self::without(trials);
        };
        let others = trial.others.len();
        let whose = match trial.against {
            Against::Liked => format!("{} from tournaments", count(others, "deck")),
            Against::BuiltIn => format!("{} from Icebreach", count(others, "deck")),
            Against::Own => format!("{} of your own", count(others, "deck")),
        };
        let playing = trials.playing.is_some();
        let doing = if playing { "Testing" } else { "Tested" };
        Self {
            says: format!("{doing} against {whose}"),
            about: match (&trial.before, trial.against) {
                (Some(_), _) => "The same opponents and deals as before your changes.",
                (_, Against::Liked) => {
                    "The most liked of the last 90 days. The computer plays both sides."
                }
                _ => "The computer plays both sides.",
            },
            key: Some(if playing {
                ("Stop", Do::Stop)
            } else if trial.missing().is_empty() {
                ("200 more", Do::GoOn)
            } else {
                ("Go on", Do::GoOn)
            }),
        }
    }

    /// While there is nobody to play against.
    fn without(trials: &Trials) -> Self {
        let (says, about, key) = match (trials.against, trials.site.state()) {
            (Against::Liked, State::Unreachable) => (
                "NetrunnerDB did not answer",
                "The decks that come with Icebreach are always there.",
                Some(("Try again", Do::GoOn)),
            ),
            (Against::Liked, state @ (State::All | State::Tired)) => (
                "No tournament deck that can be played was found",
                "The decks that come with Icebreach are always there.",
                (state == State::Tired).then_some(("Look further", Do::GoOn)),
            ),
            (Against::Liked, _) => ("Looking for decks on NetrunnerDB\u{2026}", "", None),
            (Against::Own, _) => (
                "None of your own decks can play against it",
                "That takes a finished deck for the other side.",
                None,
            ),
            (Against::BuiltIn, _) => ("Nobody to play against", "", None),
        };
        Self {
            says: says.to_owned(),
            about,
            key,
        }
    }
}

fn words(
    page: &mut ChildSpawnerCommands,
    place: (f32, f32),
    words: &str,
    size: Size,
    colour: Color,
    l: &Letters,
) {
    page.spawn((spot(place.0, place.1), Pickable::IGNORE))
        .with_child((l.text(words, size, colour), TextLayout::no_wrap()));
}

fn over(page: &mut ChildSpawnerCommands, head: &Head, against: Against, pen: &mut Pen) {
    let l = pen.letters;
    words(page, (BESIDE_BACK, 18.0), &head.says, Size::Figure, INK, l);
    words(page, (BESIDE_BACK, 54.0), head.about, Size::Small, SOFT, l);
    page.spawn(side_by_side(12.0, spot(LEFT, 92.0)))
        .with_children(|tabs| {
            for (name, which, wide) in [
                ("Liked in tournaments", Against::Liked, 250.0),
                ("From Icebreach", Against::BuiltIn, 200.0),
                ("My decks", Against::Own, 150.0),
            ] {
                let pick = Pick::Deck(Act::Trial(Do::Against(which)));
                pen.choice(tabs, name, which == against, wide, pick);
            }
        });
    if let Some((name, what)) = head.key {
        let node = Node {
            width: px(300),
            justify_content: JustifyContent::End,
            ..spot(LEFT + WIDE - 300.0, 82.0)
        };
        page.spawn(side_by_side(0.0, node)).with_children(|keys| {
            let pick = Pick::Deck(Act::Trial(what));
            pen.key(keys, name, &[], Look::Dark, Some(pick));
        });
    }
}

struct Brush<'a> {
    portraits: &'a Portraits,
    hexagons: &'a mut Assets<Hexagon>,
    assets: &'a AssetServer,
    l: &'a Letters,
}

/// A bar with its name, how long it is from 0 to 1, what that says, and whether
/// it stands out.
struct Bar {
    name: &'static str,
    long: f32,
    says: String,
    /// How it was before the deck was changed.
    was: Option<String>,
    out: bool,
}

/// Where the boxes under the opponents are.
const BOXES: f32 = 668.0;
const BOX: Vec2 = Vec2::new(620.0, 388.0);
const SECOND: f32 = LEFT + WIDE - BOX.x;

fn percent_of(share: f32) -> String {
    format!("{:.0}%", share * 100.0)
}

fn block(page: &mut ChildSpawnerCommands, place: (f32, f32), size: Vec2, colour: Color) {
    page.spawn((
        Node {
            width: px(size.x),
            height: px(size.y),
            border_radius: BorderRadius::all(px(if size.y > 30.0 { 8.0 } else { 3.0 })),
            ..spot(place.0, place.1)
        },
        BackgroundColor(colour),
        Pickable::IGNORE,
    ));
}

impl Brush<'_> {
    fn results(&mut self, page: &mut ChildSpawnerCommands, trial: &Trial, playing: bool) {
        self.summary(page, trial, playing);
        let order = if playing {
            (0..trial.others.len()).collect()
        } else {
            trial.hardest()
        };
        let compared = trial.compared();
        for (place, number) in order.into_iter().enumerate() {
            self.opponent(page, trial, number, place, compared);
        }
        if playing || trial.now.bouts.is_empty() {
            block(page, (LEFT, BOXES), Vec2::new(WIDE, 62.0), PANEL);
            let says = "What gets in its way is said here once the games are over.";
            let place = (LEFT + 22.0, BOXES + 18.0);
            words(page, place, says, Size::Words, SOFT, self.l);
            return;
        }
        for left in [LEFT, SECOND] {
            block(page, (left, BOXES), BOX, PANEL);
        }
        if let (Some(before), Some(compared)) = (&trial.before, compared) {
            self.changes(page, trial, before);
            self.effects(page, trial, compared);
        } else {
            self.weakness(page, trial);
            self.losses(page, trial);
        }
    }

    /// How many games were won, and how the others were lost.
    fn summary(&self, page: &mut ChildSpawnerCommands, trial: &Trial, playing: bool) {
        const BAR: (f32, f32) = (310.0, 962.0);
        let l = self.l;
        let bouts = &trial.now.bouts;
        let losses = Losses::of(bouts, trial.side);
        let (all, won) = (bouts.len(), bouts.len() - losses.all());
        block(page, (LEFT, 168.0), Vec2::new(WIDE, 132.0), PANEL);
        let share = won as f32 / all.max(1) as f32;
        let (says, range) = if all == 0 {
            ("\u{2026}".to_owned(), String::new())
        } else {
            let (least, most) = likely(won, all);
            let range = format!("Between {} and {}", percent_of(least), percent_of(most));
            (percent_of(share), range)
        };
        words(page, (68.0, 180.0), &says, Size::Headline, INK, l);
        words(page, (70.0, 264.0), &range, Size::Small, SOFT, l);
        let says = if playing {
            format!("{all} of {} games", trial.goal)
        } else {
            trial
                .verdict()
                .unwrap_or_else(|| format!("Won {won} of {}", count(all, "game")))
        };
        words(page, (BAR.0, 184.0), &says, Size::Strong, INK, l);
        let stolen = match trial.side {
            Side::Runner => "lost to agendas scored",
            Side::Corp => "lost to agendas stolen",
        };
        let parts = [
            (won, "won", INK),
            (losses.agendas, stolen, light(TEAL).mix(&PANEL, 0.35)),
            (losses.flatlined, "flatlined", PINK),
            (losses.decked, "ran out of cards", WARNING),
            (losses.other, "lost another way", SOFT),
        ];
        let mut along = BAR.0;
        for (some, name, colour) in parts.into_iter().filter(|(some, ..)| *some > 0) {
            let wide = some as f32 / all as f32 * BAR.1;
            let size = Vec2::new((wide - 3.0).max(3.0), 18.0);
            block(page, (along, 228.0), size, colour);
            // The narrow ones have no room for words.
            let place = (along, 254.0);
            if wide > 190.0 {
                words(page, place, &format!("{some} {name}"), Size::Small, INK, l);
            } else {
                words(page, place, &some.to_string(), Size::Small, INK, l);
                if wide > 90.0 {
                    let short = name.trim_start_matches("lost to ");
                    words(page, (along, 274.0), short, Size::Small, SOFT, l);
                }
            }
            along += wide;
        }
    }

    fn portrait(&mut self, page: &mut ChildSpawnerCommands, who: Name, middle: (f32, f32)) {
        portrait(page, who, middle, 34.0, self.portraits, self.hexagons);
    }

    fn opponent(
        &mut self,
        page: &mut ChildSpawnerCommands,
        trial: &Trial,
        number: usize,
        place: usize,
        compared: Option<&[Bout]>,
    ) {
        const SIZE: Vec2 = Vec2::new(241.0, 160.0);
        /// As many games as each fits a mark.
        const MARKS: usize = 20;
        let l = self.l;
        let left = LEFT + (place % 5) as f32 * 252.6;
        let top = 314.0 + (place / 5) as f32 * 172.0;
        let (_, list) = &trial.others[number];
        let who = identity(list);
        let colour = accent(who);
        block(page, (left, top), SIZE, PANEL);
        block(page, (left, top), Vec2::new(4.0, SIZE.y), colour.into());
        self.portrait(page, who, (left + 46.0, top + 46.0));
        let (name, about) = names(who);
        words(
            page,
            (left + 86.0, top + 14.0),
            &cut(name, 16),
            Size::Small,
            INK,
            l,
        );
        page.spawn((
            Node {
                width: px(SIZE.x - 92.0),
                ..spot(left + 86.0, top + 36.0)
            },
            Pickable::IGNORE,
        ))
        .with_child(l.text(&cut(about, 34), Size::Small, SOFT));
        let (won, of) = trial.won(number, &trial.now.bouts);
        page.spawn(side_by_side(6.0, spot(left + 14.0, top + 88.0)))
            .with_children(|line| {
                line.spawn(l.text(&won.to_string(), Size::Strong, INK));
                line.spawn(l.text(&format!("of {of} won"), Size::Small, SOFT));
            });
        if let Some(before) = compared {
            let (was, all) = trial.won(number, before);
            let says = if all == of {
                format!("was {was}")
            } else {
                format!("was {was} of {all}")
            };
            let node = Node {
                width: px(100),
                justify_content: JustifyContent::End,
                ..spot(left + SIZE.x - 114.0, top + 92.0)
            };
            page.spawn(side_by_side(0.0, node))
                .with_child(l.text(&says, Size::Small, SOFT));
        }
        let each = (trial.goal as usize).div_ceil(trial.others.len());
        let full = SIZE.x - 28.0;
        let place = |along: f32| (left + 14.0 + along, top + 126.0);
        if each <= MARKS {
            let step = full / each as f32;
            for mark in 0..each {
                let colour = match mark {
                    _ if mark < won => INK,
                    _ if mark < of => SOFT.with_alpha(0.3),
                    _ => SOFT.with_alpha(0.1),
                };
                let size = Vec2::new((step - 3.0).min(14.0), 18.0);
                block(page, place(mark as f32 * step), size, colour);
            }
        } else {
            for (some, colour) in [
                (each, SOFT.with_alpha(0.1)),
                (of, SOFT.with_alpha(0.25)),
                (won, INK),
            ] {
                let size = Vec2::new(full * some as f32 / each as f32, 18.0);
                block(page, place(0.0), size, colour);
            }
        }
    }

    fn bars(&self, page: &mut ChildSpawnerCommands, place: (f32, f32), bars: &[Bar]) {
        const LONG: f32 = 220.0;
        for (number, bar) in bars.iter().enumerate() {
            let (left, top) = (place.0, place.1 + number as f32 * 33.0);
            let colour = if bar.out { WARNING } else { INK };
            words(page, (left, top), bar.name, Size::Small, colour, self.l);
            let along = (left + 110.0, top + 6.0);
            block(page, along, Vec2::new(LONG, 9.0), SOFT.with_alpha(0.16));
            let filled = if bar.out {
                WARNING
            } else {
                SOFT.with_alpha(0.55)
            };
            let long = LONG * bar.long.clamp(0.0, 1.0);
            block(page, along, Vec2::new(long, 9.0), filled);
            words(
                page,
                (left + 346.0, top),
                &bar.says,
                Size::Small,
                colour,
                self.l,
            );
            if let Some(was) = &bar.was {
                words(page, (left + 410.0, top), was, Size::Small, SOFT, self.l);
            }
        }
    }

    fn heading(&self, page: &mut ChildSpawnerCommands, left: f32, says: &str, about: &str) {
        let left = left + 22.0;
        words(page, (left, BOXES + 14.0), says, Size::Strong, INK, self.l);
        words(page, (left, BOXES + 46.0), about, Size::Small, SOFT, self.l);
    }

    fn link(&self, page: &mut ChildSpawnerCommands, place: (f32, f32), says: &str, act: Act) {
        page.spawn((spot(place.0, place.1), Pickable::IGNORE))
            .with_children(|place| link(place, says, act, (INK, light(TEAL)), self.l));
    }

    fn card(&self, page: &mut ChildSpawnerCommands, name: Name, place: (f32, f32), wide: f32) {
        page.spawn((
            ImageNode::new(self.assets.load(format!("fronts/{name}.jpg"))),
            Node {
                width: px(wide),
                height: px(wide * 1.4),
                border_radius: BorderRadius::all(px(7)),
                ..spot(place.0, place.1)
            },
            Pickable::IGNORE,
        ));
    }

    /// What gets in its way most: a kind of ice, or a server that is open.
    fn weakness(&self, page: &mut ChildSpawnerCommands, trial: &Trial) {
        let bouts = &trial.now.bouts;
        let left = LEFT + 22.0;
        let below = (left, BOXES + 82.0);
        if trial.side == Side::Corp {
            let bars = places(&stolen_in(bouts), None);
            let says = match bars.iter().find(|bar| bar.out) {
                Some(bar) => format!("Most agendas are stolen from {}", bar.name),
                None => "Where agendas are stolen".to_owned(),
            };
            self.heading(
                page,
                LEFT,
                &says,
                "Share of the agenda points that were stolen",
            );
            self.bars(page, below, &bars);
            let act = Act::Suggest(Topic::More(Need::EndsRuns));
            self.link(
                page,
                (left, BOXES + 344.0),
                "Find ICE that ends the run",
                act,
            );
            return;
        }
        let ice = ice_in(bouts);
        let kinds = by_kind(&ice);
        let worst = (0..3).max_by(|one, other| {
            kinds[*one]
                .known_share()
                .total_cmp(&kinds[*other].known_share())
        });
        let worst = worst.expect("there are three");
        let bars = kinds_of_ice(&kinds, None);
        let kind = KINDS_OF_ICE[worst];
        let says = match kind {
            _ if !bars[worst].out => "What stops its runs",
            IceKind::Barrier => "Barriers stop it",
            IceKind::CodeGate => "Code gates stop it",
            _ => "Sentries stop it",
        };
        self.heading(
            page,
            LEFT,
            says,
            "How often each kind of ice ended a run that met it",
        );
        self.bars(page, below, &bars);
        let mut most: Vec<_> = of_kind(&ice, kind).collect();
        most.sort_by_key(|(_, stopped)| std::cmp::Reverse(stopped.ended));
        for (number, (name, stopped)) in most.into_iter().take(2).enumerate() {
            let (left, top) = (left + number as f32 * 290.0, BOXES + 194.0);
            self.card(page, name, (left, top), 98.0);
            let left = left + 112.0;
            let called = cut(title(name), 20);
            words(page, (left, top + 42.0), &called, Size::Small, INK, self.l);
            let says = format!("ended {}", count(stopped.ended as usize, "run"));
            words(page, (left, top + 64.0), &says, Size::Small, SOFT, self.l);
        }
        let act = Act::Suggest(Topic::More(Need::Breaks(kind)));
        self.link(page, (left, BOXES + 344.0), "Find breakers", act);
    }

    /// Who it loses to, or who flatlines it if that happens a lot.
    fn losses(&mut self, page: &mut ChildSpawnerCommands, trial: &Trial) {
        let bouts = &trial.now.bouts;
        let losses = Losses::of(bouts, trial.side);
        let flat = trial.side == Side::Runner && losses.has_many_flatlines();
        let lost = |number: &usize| {
            let lost = trial.with(*number, bouts);
            let lost = lost.filter(|bout| {
                let reason = bout.played.outcome.reason;
                !bout.won_by(trial.side) && (!flat || reason == WinReason::Flatlined)
            });
            lost.count()
        };
        let mut most: Vec<_> = (0..trial.others.len()).filter(|it| lost(it) > 0).collect();
        most.sort_by_key(|number| std::cmp::Reverse(lost(number)));
        let (says, about) = if flat {
            let about = format!(
                "{} of its {} losses. Most often by:",
                losses.flatlined,
                losses.all()
            );
            ("It gets flatlined", about)
        } else if most.is_empty() {
            ("Nobody beat it", String::new())
        } else {
            ("Hardest to beat", "Who won most often:".to_owned())
        };
        self.heading(page, SECOND, says, &about);
        for (place, number) in most.into_iter().take(3).enumerate() {
            let top = BOXES + 122.0 + place as f32 * 80.0;
            let who = identity(&trial.others[number].1);
            let left = SECOND + 22.0;
            self.portrait(page, who, (left + 32.0, top));
            words(
                page,
                (left + 80.0, top - 24.0),
                names(who).0,
                Size::Words,
                INK,
                self.l,
            );
            let of = trial.with(number, bouts).count();
            let says = format!("{} of {}", lost(&number), count(of, "game"));
            words(
                page,
                (left + 80.0, top + 3.0),
                &says,
                Size::Small,
                SOFT,
                self.l,
            );
            let act = Act::Trial(Do::See(number));
            self.link(page, (SECOND + 480.0, top - 12.0), "See how", act);
        }
        if flat {
            let act = Act::Suggest(Topic::More(Need::Safety));
            let place = (SECOND + 22.0, BOXES + 344.0);
            self.link(page, place, "Find protection", act);
        }
    }

    /// What is different about the deck.
    fn changes(&self, page: &mut ChildSpawnerCommands, trial: &Trial, before: &Tested) {
        let l = self.l;
        let changes = trial.now.list.changes_from(&before.list);
        self.heading(page, LEFT, "What you changed", "Since the last test");
        let left = LEFT + 22.0;
        let signed = |more: i32| {
            let sign = if more > 0 { '+' } else { '\u{2212}' };
            format!("{sign}{}", more.abs())
        };
        const SHOWN: usize = 4;
        for (number, (def, more)) in changes.iter().take(SHOWN).enumerate() {
            let left = left + number as f32 * 146.0;
            self.card(page, def.id, (left, BOXES + 82.0), 134.0);
            let colour = if *more > 0 { LIME } else { SOFT };
            words(
                page,
                (left, BOXES + 276.0),
                &signed(*more),
                Size::Strong,
                colour,
                l,
            );
        }
        let rest = changes.iter().skip(SHOWN);
        let rest: Vec<_> = rest
            .map(|(def, more)| format!("{} {}", signed(*more), def.title))
            .collect();
        if !rest.is_empty() {
            let says = cut(&format!("Also {}", rest.join(", ")), 70);
            words(page, (left, BOXES + 310.0), &says, Size::Small, SOFT, l);
        }
        let act = Act::Trial(Do::ChangeBack);
        self.link(page, (left, BOXES + 344.0), "Change it back", act);
    }

    /// What that did, besides winning more or less.
    fn effects(&self, page: &mut ChildSpawnerCommands, trial: &Trial, before: &[Bout]) {
        let bouts = &trial.now.bouts;
        let below = (SECOND + 22.0, BOXES + 82.0);
        let (bars, about) = match trial.side {
            Side::Runner => {
                let kinds = |bouts| by_kind(&ice_in(bouts));
                let bars = kinds_of_ice(&kinds(bouts), Some(&kinds(before)));
                (bars, "How often each kind of ice ended a run that met it")
            }
            Side::Corp => {
                let bars = places(&stolen_in(bouts), Some(&stolen_in(before)));
                (bars, "Share of the agenda points that were stolen")
            }
        };
        self.heading(page, SECOND, "What it did", about);
        self.bars(page, below, &bars);
        if trial.side == Side::Runner {
            let flat = |bouts: &[Bout]| {
                let flatlined = Losses::of(bouts, trial.side).flatlined;
                percent_of(flatlined as f32 / bouts.len().max(1) as f32)
            };
            let top = below.1 + 126.0;
            words(page, (below.0, top), "Flatlined", Size::Small, INK, self.l);
            let now = format!("in {} of the games", flat(bouts));
            words(page, (below.0 + 110.0, top), &now, Size::Small, INK, self.l);
            let was = format!("was {}", flat(before));
            words(
                page,
                (below.0 + 410.0, top),
                &was,
                Size::Small,
                SOFT,
                self.l,
            );
        }
    }
}

impl Trial {
    /// Whether the change made it better, if it was changed.
    fn verdict(&self) -> Option<String> {
        let before = self.compared().filter(|bouts| !bouts.is_empty())?;
        let better = better(&self.now.bouts, before, self.side)?;
        let won = before.iter().filter(|bout| bout.won_by(self.side)).count();
        let was = percent_of(won as f32 / before.len() as f32);
        let clear = self.now.bouts.len() >= ENOUGH && better.is_clear();
        Some(match (clear, better.percent > 0.0) {
            (true, true) => format!("Better than before, when it won {was}"),
            (true, false) => format!("Worse than before, when it won {was}"),
            (false, _) => format!("Too close to call. It won {was} before"),
        })
    }
}

/// What somebody is called, and the rest of it.
fn names(who: Name) -> (&'static str, &'static str) {
    let about = title(who).split_once(": ").map_or("", |(_, about)| about);
    (cards::find(who).map_or("", called), about)
}

fn kinds_of_ice(kinds: &[Stopped; 3], before: Option<&[Stopped; 3]>) -> Vec<Bar> {
    /// Longer than any deck should need.
    const LONGEST: f32 = 0.5;
    let out = stands_out(kinds);
    let bars = KINDS_OF_ICE.into_iter().enumerate();
    bars.map(|(number, kind)| Bar {
        name: ice_kind(kind),
        long: kinds[number].share() / LONGEST,
        says: percent_of(kinds[number].share()),
        was: before.map(|kinds| format!("was {}", percent_of(kinds[number].share()))),
        out: out[number],
    })
    .collect()
}

type Stolen = BTreeMap<ServerId, u32>;

fn places(stolen: &Stolen, before: Option<&Stolen>) -> Vec<Bar> {
    let share = |stolen: &Stolen, server| {
        let all: u32 = stolen.values().sum();
        stolen.get(&server).copied().unwrap_or(0) as f32 / all.max(1) as f32
    };
    let servers = [
        ("HQ", ServerId::Hq),
        ("R&D", ServerId::Rd),
        ("Archives", ServerId::Archives),
        ("Remotes", ServerId::Remote(1)),
    ];
    let bars = servers.into_iter().map(|(name, server)| {
        let there = share(stolen, server);
        Bar {
            name,
            long: there,
            says: percent_of(there),
            was: before.map(|before| format!("was {}", percent_of(share(before, server)))),
            out: there > 0.5,
        }
    });
    bars.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn trials() -> (Trials, Library) {
        let mut trials = Trials::new(None);
        trials.against = Against::BuiltIn;
        (trials, Library::new(None))
    }

    /// Any deck that comes with the game.
    fn some(library: &Library, side: Side) -> Shelved {
        let mut all = mixed(library.built_in(side));
        all.swap_remove(0)
    }

    /// The same deck with one card more of a kind it has.
    fn changed(list: &Decklist) -> Decklist {
        let mut list = list.clone();
        list.deck.cards[0].1 += 1;
        list
    }

    fn wait(trials: &mut Trials, library: &Library, done: impl Fn(&Trials) -> bool) {
        let begun = Instant::now();
        while !done(trials) {
            trials.go_on(library);
            assert!(
                begun.elapsed() < Duration::from_secs(300),
                "it takes forever"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn it_is_played_against_ten_different_identities() {
        let library = Library::new(None);
        for side in [Side::Runner, Side::Corp] {
            let others = mixed(library.built_in(side));
            assert_eq!(others.len(), OTHERS);
            assert_eq!(different(others.iter().cloned()).len(), OTHERS);
            // Those without a limit to their influence are not left out.
            let unlimited = library
                .built_in(side)
                .filter(|(_, list)| list.name.starts_with("Nova") || list.name.starts_with("Amp"));
            assert_eq!(mixed(unlimited).len(), 1);
            assert!(
                others
                    .iter()
                    .all(|(_, list)| list.deck.problems().is_empty())
            );
        }
    }

    #[test]
    fn games_are_played_stopped_and_shown() {
        let (mut trials, library) = trials();
        let (deck, list) = some(&library, Side::Runner);
        trials.open(deck, &list, &library);
        assert!(trials.shown().is_none());
        let some_games = |trials: &Trials| {
            let lost = |trial: &Trial| (0..OTHERS).any(|number| trial.lost(number).is_some());
            trials.shown().is_some_and(lost)
        };
        wait(&mut trials, &library, some_games);
        trials.playing = None;
        let trial = trials.shown().expect("it was begun");
        let missing = trial.missing().len();
        assert_eq!(missing + trial.now.bouts.len(), GAMES as usize);
        let number = trial.hardest()[0];
        let bout = trial.lost(number).expect("the hardest won one");
        let players = Players::of(Side::Runner, list, trial.others[number].1.clone());
        let table = Table::tried_out(players, Side::Runner, bout.replay.clone());
        let table = table.expect("it can be played back");
        assert!(table.on == Screen::Result && !table.won());
    }

    #[test]
    fn own_decks_are_the_ones_there_are_now() {
        let (mut trials, mut library) = trials();
        trials.against = Against::Own;
        let (deck, list) = some(&library, Side::Runner);
        let others = |trials: &Trials| trials.shown().map(|trial| trial.others.len());
        trials.open(deck, &list, &library);
        assert!(!trials.go_on(&library) && others(&trials).is_none());
        for number in 1..3 {
            library.add(Decklist::clone(&some(&library, Side::Corp).1));
            trials.open(deck, &list, &library);
            trials.go_on(&library);
            assert_eq!(others(&trials), Some(number));
        }
    }

    #[test]
    fn a_change_is_compared_and_can_be_taken_back() {
        let (_, library) = trials();
        let (deck, list) = some(&library, Side::Runner);
        let others = mixed(library.built_in(Side::Corp));
        let few: Vec<_> = others.iter().map(|(_, list)| list.clone()).collect();
        let bouts = Mutex::new(Vec::new());
        let going = AtomicBool::new(true);
        let tell = |bout| bouts.lock().expect("nobody fell over").push(bout);
        trial::play(&list, Side::Runner, &few, &[0, 1], &going, tell);
        let bouts = bouts.into_inner().expect("nobody fell over");
        let mut trial = Trial::new(deck, Against::BuiltIn, Decklist::clone(&list), others);
        // Two games are not enough to go by.
        for bout in bouts.clone() {
            trial.take_in(bout);
        }
        trial.heed(&changed(&list));
        assert!(trial.before.is_none() && trial.now.bouts.is_empty());
        trial.heed(&list);
        for number in 0..GAMES {
            let bout = bouts[number as usize % 2].clone();
            trial.take_in(Bout { number, ..bout });
        }
        assert!(trial.missing().is_empty());
        // A change that was hardly tried is forgotten when it is taken back.
        trial.heed(&changed(&list));
        trial.take_in(bouts[0].clone());
        trial.heed(&list);
        assert!(trial.before.is_none() && trial.missing().is_empty());
        trial.goal = 2 * GAMES;
        trial.heed(&changed(&list));
        assert_eq!(trial.missing().len(), GAMES as usize);
        assert!(trial.verdict().is_none());
        for number in (0..60).rev() {
            let bout = bouts[number as usize % 2].clone();
            trial.take_in(Bout { number, ..bout });
        }
        assert_eq!(trial.compared().expect("there were some").len(), 60);
        let verdict = trial.verdict().expect("there are enough");
        assert!(verdict.starts_with("Too close to call"), "{verdict}");
        // As it was: what is known about it is still there.
        trial.heed(&list);
        assert_eq!(trial.now.bouts.len(), GAMES as usize);
        assert!(trial.missing().is_empty());
    }
}
