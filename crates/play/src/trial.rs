//! Trying out a deck: the computer plays it against several others, and what
//! came of the games shows how good it is and what gets in its way.

use std::collections::BTreeMap;
use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use icebreach_engine::{Event, IceKind, Replay, ServerId, Side, WinReason, cards};

use crate::scoreboard::{Played, Rate, play_and_tell};
use crate::show::Name;
use crate::{Decklist, Effort, Players, Thinker};

/// No other games have these numbers.
const FIRST_SEED: u64 = 1 << 50;

/// Less than this happened by chance.
const LEAST: u32 = 10;

/// How hard both sides think. Over 200 games this found the same things to be
/// wrong with a deck as thinking as hard as an opponent does at the table, in a
/// tenth of the time.
fn effort() -> Effort {
    Effort {
        games: 2,
        rounds: 2,
        threads: 1,
        finishes: 0,
        ..Effort::at_the_table()
    }
}

/// How often a piece of ice was encountered, and how often the run ended there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stopped {
    /// Encounters with it.
    pub met: u32,
    /// Those that ended the run.
    pub ended: u32,
}

impl Stopped {
    /// The part of the runs that ended there.
    #[must_use]
    pub fn share(self) -> f32 {
        self.ended as f32 / self.met.max(1) as f32
    }

    /// The same, or nothing if it was not met often enough to say.
    #[must_use]
    pub fn known_share(self) -> f32 {
        if self.met < LEAST { 0.0 } else { self.share() }
    }

    const fn add(&mut self, more: Self) {
        self.met += more.met;
        self.ended += more.ended;
    }
}

/// A game of a trial.
#[derive(Clone, Debug)]
pub struct Bout {
    /// Which one. The same number is dealt the same way each time.
    pub number: u64,
    /// How it went.
    pub played: Played,
    /// The ice that was encountered.
    pub ice: BTreeMap<Name, Stopped>,
    /// The agenda points that were stolen from each server. All remote servers
    /// count as one.
    pub stolen: BTreeMap<ServerId, u32>,
    /// The game itself.
    pub replay: Replay,
}

/// What has happened so far in a game.
#[derive(Default)]
struct Notes {
    ice: BTreeMap<Name, Stopped>,
    stolen: BTreeMap<ServerId, u32>,
    /// The ice that is in the way of the run.
    facing: Option<Name>,
    /// Where the Runner accessed a card last.
    place: Option<ServerId>,
}

impl Notes {
    fn take(&mut self, event: &Event) {
        match event {
            // They ended the run themselves.
            Event::RunBegan { .. } | Event::IcePassed { .. } | Event::JackedOut => {
                self.facing = None;
            }
            Event::IceEncountered { card } => {
                self.facing = Some(card.def.id);
                self.ice.entry(card.def.id).or_default().met += 1;
            }
            Event::RunEnded { successful, .. } => {
                if let Some(ice) = self.facing.take().filter(|_| !successful) {
                    self.ice.entry(ice).or_default().ended += 1;
                }
            }
            Event::Accessed { server, .. } => {
                self.place = Some(if server.is_remote() {
                    ServerId::Remote(1)
                } else {
                    *server
                });
            }
            Event::Stolen { points, .. } => {
                if let Some(place) = self.place {
                    *self.stolen.entry(place).or_default() += u32::try_from(*points).unwrap_or(0);
                }
            }
            _ => {}
        }
    }
}

/// Plays the games with these numbers, and tells of each as soon as it is over.
/// They take turns against the others. Leaves some of the computer to whoever
/// is using it, and begins no more games once it is not `going` on.
///
/// # Panics
///
/// If a game goes wrong, once the rest are over.
pub fn play(
    ours: &Arc<Decklist>,
    side: Side,
    others: &[Arc<Decklist>],
    numbers: &[u64],
    going: &AtomicBool,
    tell: impl Fn(Bout) + Sync,
) {
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let next = AtomicUsize::new(0);
    let some = || {
        while going.load(Ordering::Relaxed)
            && let Some(number) = numbers.get(next.fetch_add(1, Ordering::Relaxed))
        {
            let other = &others[against(*number, others.len())];
            tell(bout(ours, side, other, *number, others.len()));
        }
    };
    thread::scope(|scope| {
        for _ in 0..(cores - cores.div_ceil(8)).max(1) {
            scope.spawn(some);
        }
    });
}

/// Which of so many others a game is against.
#[must_use]
pub const fn against(number: u64, others: usize) -> usize {
    (number % others as u64) as usize
}

fn bout(
    ours: &Arc<Decklist>,
    side: Side,
    other: &Arc<Decklist>,
    number: u64,
    others: usize,
) -> Bout {
    let players = Players::of(side, ours.clone(), other.clone());
    // Everyone is dealt the same luck.
    let setup = players.setup(FIRST_SEED + number / others as u64);
    let mut corp = Thinker::ours(Side::Corp, effort());
    let mut runner = Thinker::ours(Side::Runner, effort());
    let mut notes = Notes::default();
    let mut replay = None;
    let played = play_and_tell(setup, &mut corp, &mut runner, |game, events| {
        events.iter().for_each(|event| notes.take(event));
        if game.outcome().is_some() {
            replay = Some(game.replay());
        }
    });
    Bout {
        number,
        played,
        ice: notes.ice,
        stolen: notes.stolen,
        replay: replay.expect("it is over"),
    }
}

impl Bout {
    /// Whether this side won.
    #[must_use]
    pub fn won_by(&self, side: Side) -> bool {
        self.played.outcome.winner == side
    }
}

/// Between which shares of all games the player would win, 19 times out of 20,
/// having won this many of some.
#[must_use]
pub fn likely(won: usize, of: usize) -> (f32, f32) {
    // By Wilson, who does not claim to be sure after a few wins in a row.
    const Z: f32 = 1.96;
    if of == 0 {
        return (0.0, 1.0);
    }
    let of = of as f32;
    let share = won as f32 / of;
    let middle = share + Z * Z / (2.0 * of);
    let off = Z * (share * (1.0 - share) / of + Z * Z / (4.0 * of * of)).sqrt();
    let all = 1.0 + Z * Z / of;
    (
        ((middle - off) / all).max(0.0),
        ((middle + off) / all).min(1.0),
    )
}

/// How much more often this side won than in the same games before, or nothing
/// if there are none.
#[must_use]
pub fn better(now: &[Bout], before: &[Bout], side: Side) -> Option<Rate> {
    let before: BTreeMap<u64, bool> = before
        .iter()
        .map(|bout| (bout.number, bout.won_by(side)))
        .collect();
    let worth = |won: bool| f64::from(u8::from(won));
    let pairs = now.iter().filter_map(|bout| {
        let before = before.get(&bout.number)?;
        Some(worth(bout.won_by(side)) - worth(*before))
    });
    let pairs: Vec<_> = pairs.collect();
    (!pairs.is_empty()).then(|| Rate::of(&pairs))
}

/// The ways to lose, as often as each happened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Losses {
    /// The other side had enough agenda points.
    pub agendas: usize,
    /// The Runner had no cards left to lose.
    pub flatlined: usize,
    /// The Corp ran out of cards.
    pub decked: usize,
    /// Whatever else a card can say.
    pub other: usize,
}

impl Losses {
    /// Those of this side.
    #[must_use]
    pub fn of(bouts: &[Bout], side: Side) -> Self {
        let mut losses = Self::default();
        for bout in bouts.iter().filter(|bout| !bout.won_by(side)) {
            *match bout.played.outcome.reason {
                WinReason::AgendaPoints => &mut losses.agendas,
                WinReason::Flatlined => &mut losses.flatlined,
                WinReason::CorpDeckedOut => &mut losses.decked,
                WinReason::Assassinations | WinReason::BoreholeEmptied => &mut losses.other,
            } += 1;
        }
        losses
    }

    /// All of them.
    #[must_use]
    pub const fn all(self) -> usize {
        self.agendas + self.flatlined + self.decked + self.other
    }

    /// Whether flatlines are worth doing something about.
    #[must_use]
    pub const fn has_many_flatlines(self) -> bool {
        self.flatlined >= 5 && self.flatlined * 4 >= self.all()
    }
}

/// The kinds of ice that a deck has to get past.
pub const KINDS_OF_ICE: [IceKind; 3] = [IceKind::Barrier, IceKind::CodeGate, IceKind::Sentry];

/// Every piece of ice that was encountered, and how that went over all games.
#[must_use]
pub fn ice_in(bouts: &[Bout]) -> BTreeMap<Name, Stopped> {
    let mut all = BTreeMap::<_, Stopped>::new();
    for (ice, stopped) in bouts.iter().flat_map(|bout| &bout.ice) {
        all.entry(*ice).or_default().add(*stopped);
    }
    all
}

/// How each kind of ice did, in the order of [`KINDS_OF_ICE`]. Some ice is of
/// more than one.
#[must_use]
pub fn by_kind(ice: &BTreeMap<Name, Stopped>) -> [Stopped; 3] {
    KINDS_OF_ICE.map(|kind| {
        let mut all = Stopped::default();
        for (_, stopped) in of_kind(ice, kind) {
            all.add(stopped);
        }
        all
    })
}

/// Whether each kind of ice stops the deck clearly more often than the others.
#[must_use]
pub fn stands_out(kinds: &[Stopped; 3]) -> [bool; 3] {
    std::array::from_fn(|number| {
        let others = (0..kinds.len()).filter(|other| *other != number);
        let next = others
            .map(|other| kinds[other].known_share())
            .fold(0.0, f32::max);
        kinds[number].ended >= LEAST && kinds[number].share() > next * 1.25
    })
}

/// The ice of this kind.
pub fn of_kind(
    ice: &BTreeMap<Name, Stopped>,
    kind: IceKind,
) -> impl Iterator<Item = (Name, Stopped)> + '_ {
    let is_one = move |name: &str| cards::find(name).is_some_and(|def| def.is_kind(kind));
    let ice = ice.iter().map(|(name, stopped)| (*name, *stopped));
    ice.filter(move |(name, _)| is_one(name))
}

/// The agenda points that were stolen from each server in all games.
#[must_use]
pub fn stolen_in(bouts: &[Bout]) -> BTreeMap<ServerId, u32> {
    let mut all = BTreeMap::<_, u32>::new();
    for (server, points) in bouts.iter().flat_map(|bout| &bout.stolen) {
        *all.entry(*server).or_default() += points;
    }
    all
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::Matchup;

    fn some_bouts(numbers: &[u64]) -> Vec<Bout> {
        let players = Matchup::STARTER.players();
        let others = [players.corp, Matchup::ANARCH_AGAINST_WEYLAND.players().corp];
        let told = Mutex::new(Vec::new());
        let tell = |bout| told.lock().expect("nothing went wrong").push(bout);
        let going = AtomicBool::new(true);
        play(
            &players.runner,
            Side::Runner,
            &others,
            numbers,
            &going,
            tell,
        );
        let mut bouts = told.into_inner().expect("nothing went wrong");
        bouts.sort_by_key(|bout: &Bout| bout.number);
        bouts
    }

    #[test]
    fn the_same_numbers_are_the_same_games() {
        let bouts = some_bouts(&[0, 1, 2]);
        let numbers: Vec<_> = bouts.iter().map(|bout| bout.number).collect();
        assert_eq!(numbers, [0, 1, 2]);
        let again = some_bouts(&[1]);
        assert_eq!(again[0].played, bouts[1].played);
        assert_eq!(again[0].replay, bouts[1].replay);
        // One against each, with the same luck, and then the next.
        let [first, second, third] = [0, 1, 2].map(|number| &bouts[number].replay.setup);
        assert_eq!(first.seed, second.seed);
        assert_ne!(first.corp, second.corp);
        assert_eq!(first.corp, third.corp);
        assert_ne!(first.seed, third.seed);
        let same = better(&bouts, &bouts, Side::Runner).expect("there are games");
        assert!(same.percent == 0.0 && !same.is_clear());
        assert_eq!(better(&bouts, &[], Side::Runner), None);
        let won = bouts.iter().filter(|bout| bout.won_by(Side::Runner));
        assert_eq!(won.count() + Losses::of(&bouts, Side::Runner).all(), 3);
        for bout in &bouts {
            let stolen: u32 = bout.stolen.values().sum();
            // Agenda points can also be lost again.
            assert!(stolen >= bout.played.points.1, "{bout:?}");
        }
    }

    #[test]
    fn nothing_is_played_once_it_was_stopped() {
        let players = Matchup::STARTER.players();
        let going = AtomicBool::new(false);
        let tell = |_| panic!("it was stopped");
        let others = [players.corp];
        play(
            &players.runner,
            Side::Runner,
            &others,
            &[0, 1],
            &going,
            tell,
        );
    }

    #[test]
    fn runs_end_at_the_ice_that_was_faced_last() {
        let server = ServerId::Hq;
        let began = Event::RunBegan { server, fund: 0 };
        let over = |successful| Event::RunEnded { server, successful };
        let passed = Event::IcePassed { rezzed: true };
        let replay = &some_bouts(&[0])[0].replay;
        let (game, _) = icebreach_engine::Game::new(replay.setup.clone()).expect("a real game");
        let mut card = game.view(Side::Corp).own.hand[0];
        card.def = cards::find("palisade").expect("it is a card");
        let met = Event::IceEncountered { card };
        let ended = |events: &[&Event]| {
            let mut notes = Notes::default();
            events.iter().for_each(|event| notes.take(event));
            notes.ice.get("palisade").copied().unwrap_or_default()
        };
        let one = |ended| Stopped { met: 1, ended };
        assert_eq!(ended(&[&began, &met, &over(false)]), one(1));
        assert_eq!(ended(&[&began, &met, &passed, &over(false)]), one(0));
        assert_eq!(ended(&[&began, &met, &passed, &over(true)]), one(0));
        assert_eq!(
            ended(&[&began, &met, &Event::JackedOut, &over(false)]),
            one(0)
        );
        let ice = BTreeMap::from([("palisade", Stopped { met: 4, ended: 1 })]);
        assert_eq!(by_kind(&ice).map(|kind| kind.met), [4, 0, 0]);
        assert_eq!(by_kind(&ice)[0].share(), 0.25);
    }

    #[test]
    fn a_few_games_leave_much_open() {
        assert_eq!(likely(0, 0), (0.0, 1.0));
        let (least, most) = likely(0, 20);
        assert!(least == 0.0 && (0.1..0.2).contains(&most), "{most}");
        let (least, most) = likely(79, 200);
        assert!((least - 0.33).abs() < 0.01 && (most - 0.464).abs() < 0.01);
        assert!(likely(20, 20).1 == 1.0);
    }

    #[test]
    fn only_what_is_clearly_worse_stands_out() {
        let out = |kinds: [u32; 3]| stands_out(&kinds.map(|ended| Stopped { met: 100, ended }));
        assert_eq!(out([16, 27, 16]), [false, true, false]);
        assert_eq!(out([16, 18, 16]), [false, false, false]);
        assert_eq!(out([1, 5, 1]), [false, false, false]);
        // One that was hardly met says nothing about the others.
        let once = Stopped { met: 1, ended: 1 };
        let [many, few] = [90, 30].map(|ended| Stopped { met: 300, ended });
        assert_eq!(stands_out(&[many, few, once]), [true, false, false]);
    }
}
