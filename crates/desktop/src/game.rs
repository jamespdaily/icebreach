//! The game being played, and playing out what each choice led to one step at a
//! time.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use bevy::prelude::*;
use icebreach_engine::{DamageKind, DecisionKind, Replay, ServerId, Side};
use icebreach_play::scoreboard::play_and_tell;
use icebreach_play::show::{
    Beat, BeatKind, CardShown, Name, RunShown, Scene, Shown, Standing, TollShown,
};
use icebreach_play::{
    Beside, Landing, Lesson, Level, Log, Outcome, Players, Runner, Scripted, Session, Step, Story,
};

use crate::damage;
use crate::decks::Act;
use crate::drag::Dropped;
use crate::layout::{Layout, Place, places, shown};
use crate::library::DeckId;
use crate::moment;
use crate::report;

/// What the player is doing at the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// Deciding what to do.
    Home,
    /// Picking both decks.
    Matchup,
    /// Looking through all the decks there are.
    Decks,
    /// Changing one of them.
    Editor,
    /// Having the computer try it out.
    Trial,
    /// Looking through the lessons.
    Learn,
    /// Seeing who made what.
    Credits,
    Game,
    /// How the last game went.
    Result,
}

impl Screen {
    /// Whether decks are looked at or changed here, away from any table.
    pub const fn is_among_decks(self) -> bool {
        matches!(self, Self::Decks | Self::Editor | Self::Trial)
    }
}

/// What the line on the result screen is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chart {
    #[default]
    Chance,
    Credits,
    /// Not a line, but everything that happened.
    Log,
}

/// What is on the table right now. While a choice plays out, this is behind
/// the rules engine and catches up one beat at a time.
#[derive(Resource)]
pub struct Table {
    pub on: Screen,
    pub players: Players,
    /// How good the opponent is.
    pub level: Level,
    /// The game, once there is one.
    session: Option<Session>,
    pub scene: Scene,
    /// What there is to say about the game, once it is over.
    pub story: Option<Story>,
    pub chart: Chart,
    /// What the player has seen happen.
    pub log: Log,
    /// A card held up for everyone to see.
    pub show: Option<Name>,
    /// What that card is called on the table, if it lies there otherwise.
    lifted: Option<String>,
    /// The agenda that was just stolen or scored, until something else is done.
    just_won: Option<Name>,
    /// The line saying what just happened.
    pub caption: String,
    /// The card whose several uses are being listed.
    pub menu: Option<String>,
    /// How the player means to break the ice, if they said so.
    way: Option<usize>,
    /// The icebreaker used last in this run.
    breaking: Option<String>,
    /// The lesson being taken, or the one picked from their list.
    pub lesson: Option<Lesson>,
    /// The computer played this game to try a deck out, and it is only shown.
    pub tried_out: bool,
}

/// What is still to be played out.
#[derive(Resource, Default)]
pub struct Playback {
    beats: VecDeque<Beat>,
    wait: f32,
    /// Whether the table has yet to catch up with the rules engine.
    behind: bool,
    /// What the rules engine and the Corp are still working out.
    coming: Option<Mutex<Receiver<Told>>>,
    /// The choice that they are working on.
    carried: Option<Carried>,
}

/// The number of an option, and the card it was used on.
pub type Carried = (usize, Option<String>);

/// Word from the thread that plays on after a choice.
enum Told {
    Beats(Vec<Beat>),
    /// Everything has happened, and this is where it left the game.
    Done(Box<Session>),
}

/// Something has just happened on the table.
#[derive(Message, Clone)]
pub struct Happened(pub Beat);

/// The game has just been played to its end.
#[derive(Message, Clone, Copy)]
pub struct Finished {
    /// Whether the player won it.
    pub won: bool,
}

/// The player picked one of the options, by its number.
#[derive(Message, Clone, Copy)]
pub enum Pick {
    Option(usize),
    /// Lists the ways a card can be used.
    Menu(usize),
    CloseMenu,
    /// Means to break the ice as this option does, or none of it.
    Way(Option<usize>),
    Undo,
    /// The same two decks again.
    Rematch,
    Go(Go),
    /// Something about the decks themselves.
    Deck(Act),
}

/// Something picked away from the game itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Home,
    /// To where decks are picked.
    Matchup,
    /// To all the decks there are.
    Decks,
    /// To the list of lessons.
    Learn,
    /// To who made what.
    Credits,
    /// Tells more about this lesson.
    Lesson(Lesson),
    /// Begins this lesson, or begins it again.
    Teach(Lesson),
    /// To where a first game after the lessons begins, playing this side.
    FirstGame(Side),
    /// To where this deck is changed.
    Edit(DeckId),
    /// To where decks are picked, with this one.
    Play(DeckId),
    /// This deck for the Corp, or a surprise if that is the opponent.
    Corp(Option<DeckId>),
    Runner(Option<DeckId>),
    /// An opponent this good.
    Level(Level),
    /// The player takes the other side.
    SwitchSides,
    /// A new game with the decks that were picked.
    Start,
    /// The table as it was when the game ended.
    Table,
    /// How that game went.
    Result,
    /// Back to the games a deck was tried out in.
    Trial,
    /// The same game, told by this line.
    Chart(Chart),
    /// Writes the game that is over to a file of its own.
    KeepGame,
    /// Shows an issue to send about the last crash, or puts that away.
    ReportCrash,
    ForgetCrash,
    /// Shows an issue to send about what is on the table.
    ReportProblem,
    /// On with the game that was left.
    Continue,
    Settings,
    Quit,
}

/// The option the player is pointing at.
#[derive(Resource, Default, PartialEq)]
pub struct Preview(pub Option<usize>);

impl Playback {
    /// Whether something is still playing out, so nothing can be picked.
    pub fn busy(&self) -> bool {
        self.behind
    }

    /// The choice that is still being carried out.
    pub fn carried(&self) -> Option<&Carried> {
        self.carried.as_ref()
    }

    /// Goes on to the next beat at once.
    pub fn hurry(&mut self) {
        self.wait = 0.0;
    }

    /// Carries out a choice on a thread of its own, so that the Corp can think
    /// about its next move while the last one is still being shown.
    fn start(&mut self, mut session: Session, number: usize, on: Option<String>) {
        let (tell, told) = channel();
        let carried = (number, on.clone());
        // It may go wrong before the next frame.
        report::carrying_out(carried.clone());
        thread::spawn(move || {
            // Nobody is listening once a new game has begun.
            let mut say = |beats| drop(tell.send(Told::Beats(beats)));
            session.choose_onto(number, on.as_deref(), &mut say);
            drop(tell.send(Told::Done(Box::new(session))));
        });
        *self = Self {
            behind: true,
            coming: Some(Mutex::new(told)),
            carried: Some(carried),
            ..Self::default()
        };
    }

    /// Takes in whatever has been worked out since. Returns where the game
    /// stands once that is everything.
    fn listen(&mut self) -> Option<Session> {
        let told = self.coming.as_mut()?.get_mut().ok()?;
        loop {
            match told.try_recv() {
                Ok(Told::Beats(beats)) => self.beats.extend(beats),
                Ok(Told::Done(session)) => {
                    self.coming = None;
                    self.carried = None;
                    return Some(*session);
                }
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    panic!("the thread playing on after a choice stopped halfway")
                }
            }
        }
    }
}

impl Table {
    /// A new game with the player on this side, against an opponent that thinks
    /// ahead and is this good.
    pub fn new(you: Side, players: Players, level: Level, seed: u64) -> Self {
        let session = Session::thinking(players.setup(seed), you, level.effort());
        Self::playing(players, level, session)
    }

    /// This game, in which any new opponent will be this good.
    pub fn playing(players: Players, level: Level, session: Session) -> Self {
        let mut table = Self::with(Screen::Game, session.scene(), players, level);
        table.log = session.log().clone();
        table.session = Some(session);
        table
    }

    /// The beginning of a lesson.
    pub fn teaching(lesson: Lesson) -> Self {
        Self {
            lesson: Some(lesson),
            ..Self::playing(Lesson::players(), Level::default(), lesson.start())
        }
    }

    /// The list of lessons, with one of them picked.
    pub fn learning(lesson: Lesson) -> Self {
        Self {
            lesson: Some(lesson),
            ..Self::empty(Screen::Learn, Side::Runner, Lesson::players(), false)
        }
    }

    /// How a game went that nobody watched, between the practice Runner and a
    /// Corp that does not think ahead.
    pub fn played_out(players: Players, level: Level, seed: u64) -> Self {
        let mut last = None;
        let (mut corp, mut runner) = (Scripted, Runner::default());
        play_and_tell(players.setup(seed), &mut corp, &mut runner, |game, _| {
            last = Some(game.replay());
        });
        let session = last.and_then(|replay| Session::resume(replay, Side::Runner));
        let mut table = Self::playing(players, level, session.expect("it was just played"));
        table.sum_up();
        table
    }

    /// How a game went that a deck was tried out in, from this side.
    pub fn tried_out(players: Players, you: Side, replay: Replay) -> Option<Self> {
        let session = Session::resume(replay, you)?;
        let mut table = Self::playing(players, Level::default(), session);
        table.tried_out = true;
        table.sum_up();
        Some(table)
    }

    /// A table without a game on it, only whoever would play. The opponent can
    /// be a surprise.
    pub fn empty(on: Screen, you: Side, players: Players, surprise: bool) -> Self {
        let who =
            |side: Side, list| (!surprise || side == you).then(|| crate::menu::identity(list));
        let runner = who(Side::Runner, &players.runner);
        let corp = who(Side::Corp, &players.corp);
        let scene = Scene::empty(you, runner, corp);
        Self::with(on, scene, players, Level::default())
    }

    fn with(on: Screen, scene: Scene, players: Players, level: Level) -> Self {
        Self {
            on,
            scene,
            players,
            level,
            session: None,
            story: None,
            chart: Chart::default(),
            log: Log::default(),
            show: None,
            lifted: None,
            just_won: None,
            caption: String::new(),
            menu: None,
            way: None,
            breaking: None,
            lesson: None,
            tried_out: false,
        }
    }

    /// The side the player plays.
    pub fn you(&self) -> Side {
        self.scene.you
    }

    /// Who is playing a side, or nothing if that is a surprise.
    pub fn identity(&self, side: Side) -> Name {
        match side {
            Side::Runner => self.scene.identity,
            Side::Corp => self.scene.board.identity,
        }
    }

    /// The table as they see it.
    pub fn layout(&self) -> &'static Layout {
        Layout::of(self.you())
    }

    /// Whether the game is over and the player won.
    pub fn won(&self) -> bool {
        self.scene.ending.as_ref().is_some_and(|ending| ending.won)
    }

    /// The game, once there is one.
    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    /// Whether there is a game that is not over yet. Lessons are short enough to
    /// begin again.
    pub fn unfinished(&self) -> bool {
        self.on == Screen::Game && self.scene.ending.is_none() && self.lesson.is_none()
    }

    /// The lesson being taken.
    pub fn taking(&self) -> Option<Lesson> {
        self.lesson.filter(|_| self.on == Screen::Game)
    }

    /// What to tell the player about what they can do now.
    pub fn hints(&self) -> Option<Step> {
        self.taking()?.step(&self.scene)
    }

    /// What hints stand next to. Then nothing else lights up unless the pointer
    /// is on it, so that nothing draws the eye away from them.
    pub fn told(&self) -> Option<Beside> {
        self.hints().map(|step| step.beside)
    }

    /// How the lesson being taken went, once it is over.
    pub fn outcome(&self) -> Option<Outcome> {
        self.taking()?.outcome(&self.scene)
    }

    /// Plays on for some choices without showing them: it builds up a rig and
    /// otherwise takes credits.
    pub fn skip(&mut self, choices: usize) {
        for _ in 0..choices {
            let wanted = [
                "Score",
                "Rez",
                "Advance",
                "Install",
                "Play Sure",
                "Use",
                "Keep",
                "End turn",
                "Gain",
                "Don't",
            ];
            let options = self.options();
            let find = |start: &&str| options.iter().position(|o| o.label.starts_with(start));
            let pick = wanted.iter().find_map(find).unwrap_or(0);
            if let Some(session) = &mut self.session {
                session.choose(pick);
            }
            self.catch_up();
        }
        self.sum_up();
    }

    /// Clears the table and shows how the game went, if it is over.
    pub fn sum_up(&mut self) {
        let Some(session) = &self.session else { return };
        if self.scene.ending.is_none() || self.lesson.is_some() {
            return;
        }
        if self.story.is_none() {
            self.story = session.story();
        }
        let scene = &self.scene;
        self.scene = Scene {
            ending: scene.ending.clone(),
            ..Scene::empty(scene.you, Some(scene.identity), Some(scene.board.identity))
        };
        self.show = None;
        self.on = Screen::Result;
    }

    /// Shows the table as it was when the game ended.
    pub fn look_back(&mut self) {
        self.on = Screen::Game;
        self.catch_up();
    }

    pub fn options(&self) -> &[Shown] {
        self.scene
            .prompt
            .as_ref()
            .map_or(&[], |prompt| &prompt.options)
    }

    /// The kind of decision the player is asked for, if any.
    pub fn asking(&self) -> Option<DecisionKind> {
        self.scene.prompt.as_ref().map(|prompt| prompt.kind)
    }

    /// The numbers of the options about a card. While the player is choosing
    /// what a card goes on, that includes picking the thing it would go on.
    pub fn about_card(&self, id: &str) -> Vec<usize> {
        let onto = |option: &Shown| {
            self.menu.is_some() && option.card == self.menu && option.onto.as_deref() == Some(id)
        };
        let options = self.options().iter().enumerate();
        options
            .filter(|(_, option)| option.card.as_deref() == Some(id) || onto(option))
            .map(|(number, _)| number)
            .collect()
    }

    /// The number of the option that breaks the subroutines the player has marked,
    /// if they have marked any.
    pub fn marked(&self) -> Option<usize> {
        self.way
    }

    /// The number of the option that breaks subroutines the way the player means
    /// to, which is the best one until they mark some.
    pub fn way(&self) -> Option<usize> {
        let prompt = self.scene.prompt.as_ref()?;
        self.way.or(prompt.ways().next().map(|(number, _)| number))
    }

    /// The number of the option that breaks subroutines with a card: the way the
    /// player means to, or else the best.
    pub fn breaks_with(&self, id: &str) -> Option<usize> {
        let with = |option: &Shown| option.with.iter().any(|with| with == id);
        let way = self.way().filter(|way| with(&self.options()[*way]));
        way.or_else(|| self.options().iter().position(with))
    }

    /// Whether clicking a card does anything now.
    pub fn usable(&self, id: &str) -> bool {
        !self.about_card(id).is_empty() || self.breaks_with(id).is_some()
    }

    /// The icebreaker for the ice being faced: the one just used, or else the
    /// best there is.
    pub fn breaker(&self) -> Option<&str> {
        self.scene.run.as_ref().filter(|run| run.at_ice)?;
        let way = self.way().map(|way| &self.options()[way].with);
        way.and_then(|with| with.first())
            .or(self.breaking.as_ref())
            .map(String::as_str)
    }

    /// Everywhere a card in the grip can be dropped to use it.
    pub fn landings(&self, card: &str) -> Vec<Landing> {
        let session = self.session.as_ref();
        session.map_or_else(Vec::new, |session| session.landings(card))
    }

    /// Why nothing can be done with a card now, if nothing can.
    pub fn why_not(&self, card: &str) -> Option<String> {
        self.session.as_ref()?.why_not(card)
    }

    /// Why a server can't be run on now, if it can't.
    pub fn why_no_run(&self, server: ServerId) -> Option<String> {
        self.session.as_ref()?.why_no_run(server)
    }

    /// Whether the player has to pick a server before anything else.
    pub fn asks_for_a_server(&self) -> bool {
        let kinds = [DecisionKind::Server, DecisionKind::NameServer];
        self.asking().is_some_and(|kind| kinds.contains(&kind))
    }

    /// The number of the option to pick a server.
    pub fn about_server(&self, server: ServerId) -> Option<usize> {
        self.options()
            .iter()
            .position(|option| option.server == Some(server))
    }

    /// The number of the only option of its kind, such as ending the turn.
    pub fn standing(&self, standing: Standing) -> Option<usize> {
        let mut options = self.options().iter();
        options.position(|option| option.standing == Some(standing))
    }

    /// What it would take to break everything on the way into a server.
    pub fn forecast(&self, server: ServerId) -> Vec<TollShown> {
        let session = self.session.as_ref();
        session.map_or_else(Vec::new, |session| session.forecast(server))
    }

    /// Sets whether to stop wherever the player could use something.
    pub fn stop_at_every_window(&mut self, stop: bool) {
        if let Some(session) = &mut self.session {
            session.stop_at_every_window(stop);
        }
    }

    /// Whether options are picked on the table itself, not from a list.
    pub fn picked_in_place(&self) -> bool {
        matches!(
            self.asking(),
            Some(
                DecisionKind::Action
                    | DecisionKind::EndTurn
                    | DecisionKind::Discard
                    | DecisionKind::Server
                    | DecisionKind::NameServer
                    | DecisionKind::TrashFromHand
            )
        )
    }

    /// Changes the table to show a beat, and returns how many seconds to leave
    /// it before the next.
    pub fn play(&mut self, beat: &Beat) -> f32 {
        let known = self.just_won.is_some() && self.just_won == beat.cards.first().copied();
        let takes = self.change(beat);
        if beat.kind == BeatKind::Used && known {
            // It was held up for everyone to see a moment ago.
            self.show = None;
            return 0.0;
        }
        takes.max(time_to_read(beat, &self.scene))
    }

    /// Changes the table to show a beat, and returns how many seconds that
    /// takes to look right.
    fn change(&mut self, beat: &Beat) -> f32 {
        let before = (self.show, places(&self.scene));
        // What was held up as it was installed has been seen, and comes down.
        let mut lie = before.1.iter().filter(|place| place.zone.is_installed());
        if lie.any(|place| self.lifted.as_ref() == Some(&place.key)) {
            self.show = None;
        }
        self.log.clone_from(&beat.log);
        let takes = self.change_most(beat);
        if let Some(held) = &beat.cards_held {
            self.scene.hand.clone_from(&held.hand);
            self.scene.grip = held.grip;
            self.scene.deck = held.deck;
            self.scene.heap.clone_from(&held.heap);
        }
        self.lift(beat, before);
        takes
    }

    /// Has the card that is held up be the one that lies on the table, if it just
    /// got there, was turned over or did something. It is put down there after.
    fn lift(&mut self, beat: &Beat, (last, before): (Option<Name>, Vec<Place>)) {
        if self.show.is_none() {
            self.lifted = None;
            return;
        }
        let after = places(&self.scene);
        let is_it = |place: &&Place| {
            let mut before = before.iter();
            let was_seen = before.any(|old| old.key == place.key && !old.is_unseen());
            let used = place.zone.is_installed() && beat.used.as_ref() == Some(&place.key);
            place.name == self.show && !place.hidden && (!was_seen || used)
        };
        let lifted = after.iter().find(is_it).map(|place| place.key.clone());
        let still = self.lifted.take().filter(|_| last == self.show);
        self.lifted = lifted.or(still);
    }

    /// Where every card goes, with one held up if there is one.
    pub fn places(&self) -> Vec<Place> {
        let mut places = places(&self.scene);
        if let Some(name) = self.show {
            let lifted = self.lifted.as_deref();
            places.retain(|place| Some(place.key.as_str()) != lifted);
            places.push(shown(&self.scene, name, lifted));
        }
        places
    }

    /// The same, but for the cards nobody can see come and go.
    fn change_most(&mut self, beat: &Beat) -> f32 {
        // The player knows what they did themselves.
        let mine = beat.is_by(self.scene.you);
        if let Some(board) = &beat.board {
            self.scene.board = board.clone();
        }
        if let Some(rig) = &beat.rig {
            self.scene.rig.clone_from(rig);
        }
        if let Some(area) = &beat.score_area {
            self.scene.points = area.points;
            self.scene.stolen.clone_from(&area.agendas);
            self.scene.on_stolen.clone_from(&area.counters);
        }
        self.scene.maximum_hand_size = beat.maximum_hand_size;
        if !beat.say.is_empty() {
            self.caption.clone_from(&beat.say);
        }
        let first = beat.cards.first().copied();
        let scene = &mut self.scene;
        match (beat.kind, beat.runner) {
            (BeatKind::CreditsGained, true) => {
                scene.credits += beat.amount;
                0.25
            }
            (BeatKind::CreditsGained, false) => {
                if beat.board.is_none() {
                    scene.board.credits += beat.amount;
                }
                0.2
            }
            (BeatKind::CreditsSpent, true) => {
                scene.credits = scene.credits.saturating_sub(beat.amount);
                0.14
            }
            (BeatKind::CreditsSpent, false) => {
                scene.board.credits = scene.board.credits.saturating_sub(beat.amount);
                0.06
            }
            (BeatKind::ClicksGained, true) => {
                scene.clicks += beat.amount;
                0.0
            }
            (BeatKind::ClicksSpent, true) => {
                scene.clicks = scene.clicks.saturating_sub(beat.amount);
                0.08
            }
            (BeatKind::ClicksGained, false) => {
                scene.board.clicks += beat.amount;
                0.0
            }
            (BeatKind::ClicksSpent, false) => {
                scene.board.clicks = scene.board.clicks.saturating_sub(beat.amount);
                // Whatever it did before is over.
                self.show = None;
                self.just_won = None;
                0.0
            }
            (BeatKind::Used, _) => {
                self.show = first;
                1.2
            }
            (BeatKind::Mulliganed, true) => {
                scene.hand.clear();
                0.7
            }
            (BeatKind::Played, runner) => {
                if runner && beat.from_hand {
                    self.leave_hand(first);
                }
                self.show = first;
                if mine { 0.95 } else { 1.7 }
            }
            (BeatKind::Installed, false) if first.is_none() => 1.05,
            (BeatKind::Installed, runner) => {
                if runner && beat.from_hand {
                    self.leave_hand(first);
                }
                self.show = first.filter(|_| !mine);
                if mine { 0.55 } else { 1.5 }
            }
            (BeatKind::Advanced, _) if mine => 0.3,
            (BeatKind::Advanced, _) => 0.95,
            (BeatKind::Drew, true) => {
                self.leave_stack(&beat.cards);
                0.5
            }
            (BeatKind::Drew, false) if mine => 0.5,
            (BeatKind::Drew, false) => 0.2,
            (BeatKind::Discarded | BeatKind::Damage(_), true) => {
                for &name in &beat.cards {
                    self.leave_hand(Some(name));
                    self.scene.heap.push(name);
                }
                if beat.kind == BeatKind::Damage(DamageKind::Core) {
                    self.scene.core_damage += beat.amount;
                }
                if beat.kind == BeatKind::Discarded {
                    0.5
                } else {
                    damage::lasts(beat)
                }
            }
            (BeatKind::TagsTaken, _) => {
                scene.tags += beat.amount;
                1.2
            }
            (BeatKind::TagsRemoved, _) => {
                scene.tags = scene.tags.saturating_sub(beat.amount);
                0.4
            }
            (BeatKind::Discarded, false) => 0.7,
            (BeatKind::RunBegan, _) => {
                let servers = scene.board.servers.iter();
                let ice = |server| {
                    let mut here = servers.filter(|it| it.id == server);
                    here.next().map_or(0, |it| it.ice.len())
                };
                scene.run = beat.server.map(|server| RunShown {
                    server,
                    ice: None,
                    faceup: false,
                    at_ice: false,
                    encountering: false,
                    broken: Vec::new(),
                    ahead: ice(server),
                    successful: false,
                });
                self.show = None;
                1.0
            }
            (BeatKind::IceApproached, _) => {
                if let Some(run) = &mut scene.run {
                    run.ahead = run.ahead.saturating_sub(1);
                    run.at_ice = true;
                    run.broken.clear();
                    run.ice.clone_from(&beat.ice);
                    // It is the first of those that were still ahead.
                    let mut servers = scene.board.servers.iter();
                    let server = servers.find(|server| server.id == run.server);
                    let ice = server.and_then(|server| server.ice.get(run.ahead));
                    run.faceup = ice.is_some_and(|ice| ice.faceup);
                }
                0.7
            }
            (BeatKind::Rezzed, _) => match (&mut scene.run, &beat.ice) {
                (Some(run), Some(ice)) if run.at_ice => {
                    run.ice = Some(ice.clone());
                    run.faceup = true;
                    1.5
                }
                _ => {
                    self.show = first.filter(|_| !mine);
                    if mine { 0.7 } else { 1.6 }
                }
            },
            (BeatKind::IceEncountered, _) => {
                if let Some(run) = &mut scene.run {
                    run.ice.clone_from(&beat.ice);
                    run.faceup = true;
                    run.encountering = true;
                }
                0.0
            }
            (BeatKind::StrengthGained, _) => 0.2,
            (BeatKind::StrengthLost, _) => {
                if let Some(run) = &mut scene.run
                    && beat.ice.is_some()
                {
                    run.ice.clone_from(&beat.ice);
                }
                0.3
            }
            (BeatKind::Loaded, _) => {
                if beat.from_hand {
                    self.leave_hand(first);
                } else {
                    scene.deck = scene.deck.saturating_sub(1);
                }
                self.show = first;
                0.9
            }
            (BeatKind::Attached, _) => 0.6,
            (BeatKind::Flipped, true) => {
                scene.identity = first.unwrap_or(scene.identity);
                self.show = first;
                1.4
            }
            // The Corp's side came along with the beat.
            (BeatKind::Flipped, false) => {
                self.show = first;
                1.4
            }
            (BeatKind::Revealed | BeatKind::Named, _) => {
                self.show = first;
                (1.0 + 0.5 * beat.amount as f32).min(3.0)
            }
            (BeatKind::Removed | BeatKind::Derezzed, _) => 0.8,
            (BeatKind::ShuffledIn, false) => {
                self.show = first;
                1.2
            }
            (BeatKind::ShuffledIn, true) => {
                scene.deck += 1;
                self.leave_hand(first);
                0.8
            }
            (BeatKind::LookedUp, _) => {
                self.leave_stack(&beat.cards);
                0.8
            }
            (BeatKind::Recovered, _) => {
                let heap = &mut self.scene.heap;
                if let Some(at) = heap.iter().position(|card| Some(*card) == first) {
                    heap.remove(at);
                }
                self.join_hand(&beat.cards);
                0.8
            }
            (BeatKind::PutOnTop, runner) => {
                if runner {
                    scene.deck += 1;
                }
                0.8
            }
            (BeatKind::TakenBack, true) => {
                if beat.amount == 0 {
                    self.join_hand(&beat.cards);
                } else {
                    scene.deck += 1;
                }
                1.0
            }
            (BeatKind::TakenBack, false) => 1.0,
            (BeatKind::MadeAgenda, _) => {
                self.show = first;
                1.8
            }
            (BeatKind::BadPublicityTaken | BeatKind::BadPublicityRemoved, _) => 1.0,
            (BeatKind::Arranged, _) => 0.9,
            (BeatKind::Bids, _) => 1.8,
            (BeatKind::LookedAtRd, _) => {
                self.show = first;
                1.6
            }
            (BeatKind::SubroutineGained, _) => {
                if let Some(run) = &mut scene.run {
                    run.ice.clone_from(&beat.ice);
                }
                1.2
            }
            (BeatKind::Moved | BeatKind::SwappedIn, _) => {
                self.show = first;
                1.2
            }
            (BeatKind::TrashedFromDeck, _) => 1.2,
            (BeatKind::PutOnBottom, true) => {
                scene.deck += 1;
                0.8
            }
            (BeatKind::VirusPlaced | BeatKind::CountersPlaced, _) => 0.3,
            (BeatKind::VirusSpent | BeatKind::CountersSpent, _) => 0.1,
            (BeatKind::Purged, _) => {
                self.show = None;
                1.3
            }
            (BeatKind::Found, runner) => {
                if runner {
                    self.leave_stack(&beat.cards);
                }
                self.show = first;
                1.7
            }
            (BeatKind::SubroutineBroken, _) => {
                if let Some(run) = &mut scene.run {
                    let broken = beat.index + 1;
                    if run.broken.len() < broken {
                        run.broken.resize(broken, false);
                    }
                    run.broken[beat.index] = true;
                }
                0.38
            }
            (BeatKind::SubroutineFired, _) => 1.0,
            (BeatKind::IcePassed, _) => {
                if let Some(run) = &mut scene.run {
                    run.at_ice = false;
                    run.encountering = false;
                    run.ice = None;
                }
                if beat.amount == 0 { 0.9 } else { 0.35 }
            }
            (BeatKind::ServerApproached, _) => {
                if let Some(run) = &mut scene.run {
                    run.at_ice = false;
                    run.ahead = 0;
                }
                0.7
            }
            (BeatKind::RunSucceeded, _) => {
                if let Some(run) = &mut scene.run {
                    run.successful = true;
                }
                1.1
            }
            (BeatKind::Archives, _) => 1.1,
            (BeatKind::Accessed, _) => {
                self.show = first;
                1.3
            }
            (BeatKind::Stolen | BeatKind::Scored, _) => {
                self.show = None;
                self.just_won = first;
                moment::LASTS
            }
            (BeatKind::RunMoved, _) => {
                if let (Some(run), Some(server)) = (&mut scene.run, beat.server) {
                    run.server = server;
                    run.at_ice = false;
                    run.ahead = 0;
                }
                1.2
            }
            (BeatKind::Forfeited | BeatKind::Hosted, _) => {
                self.show = first;
                1.5
            }
            (BeatKind::JackedOut, _) => 0.6,
            (BeatKind::RunEnded, _) => {
                scene.run = None;
                self.show = None;
                0.9
            }
            (BeatKind::Trashed, _) => {
                self.show = None;
                0.5
            }
            (BeatKind::Turn, runner) => {
                scene.runners_turn = runner;
                self.show = None;
                1.0
            }
            (BeatKind::Mulliganed | BeatKind::PutOnBottom | BeatKind::Damage(_), false)
            | (
                BeatKind::Trace
                | BeatKind::Traced
                | BeatKind::Marked
                | BeatKind::ServerChosen
                | BeatKind::CardChosen
                | BeatKind::HostedTurned,
                _,
            ) => 0.0,
        }
    }

    /// Moves cards from the stack to the grip. They get their real ids once the
    /// table catches up.
    fn leave_stack(&mut self, names: &[Name]) {
        self.scene.deck = self.scene.deck.saturating_sub(names.len());
        self.join_hand(names);
    }

    fn join_hand(&mut self, names: &[Name]) {
        let scene = &mut self.scene;
        for &name in names {
            scene.hand.push(CardShown {
                id: format!("drawn {}", scene.hand.len()),
                name,
                kind: "",
                credits: 0,
                virus: 0,
                power: 0,
                host: None,
                hosted: Vec::new(),
                strength: None,
                note: String::new(),
            });
        }
    }

    fn leave_hand(&mut self, name: Option<Name>) {
        let hand = &mut self.scene.hand;
        if let Some(at) = hand.iter().position(|card| Some(card.name) == name) {
            hand.remove(at);
        }
    }

    /// Catches up with the rules engine.
    fn catch_up(&mut self) {
        // Whatever is asked now has other answers.
        self.way = None;
        self.just_won = None;
        if let Some(session) = &self.session {
            self.scene = session.scene();
            self.log = session.log().clone();
        }
        // There is nothing left to do but go on to something else.
        if self.outcome().is_some() {
            self.session = None;
            self.scene.prompt = None;
            self.scene.can_undo = false;
        }
        let looking = matches!(
            self.asking(),
            Some(DecisionKind::Access | DecisionKind::TrashAccessed)
        );
        if !looking {
            self.show = None;
        }
    }
}

/// How many seconds it takes to notice and read a beat. The player knows what
/// they did themselves, but not what their opponent is up to.
fn time_to_read(beat: &Beat, scene: &Scene) -> f32 {
    let mine = beat.is_by(scene.you);
    let theirs = !mine || !scene.yours();
    match beat.kind {
        BeatKind::Turn if mine => 1.2,
        BeatKind::Turn => 2.0,
        BeatKind::Drew if theirs => 1.2,
        _ if theirs && !beat.say.is_empty() => 1.7,
        _ => 0.0,
    }
}

/// Uses the card the player dropped somewhere.
pub fn land(
    mut dropped: MessageReader<Dropped>,
    table: Res<Table>,
    mut playback: ResMut<Playback>,
) {
    for Dropped(landing) in dropped.read() {
        if let Some(session) = table.session.clone().filter(|_| !playback.busy()) {
            playback.start(session, landing.option, landing.on.clone());
        }
    }
}

/// Acts on what the player picked.
pub fn pick(
    mut picks: MessageReader<Pick>,
    mut table: ResMut<Table>,
    mut playback: ResMut<Playback>,
    mut preview: ResMut<Preview>,
) {
    for &pick in picks.read() {
        if playback.busy() {
            continue;
        }
        preview.0 = None;
        match pick {
            Pick::Option(number) => {
                let Some(session) = table.session.clone() else {
                    continue;
                };
                let Some(option) = table.options().get(number) else {
                    continue;
                };
                let breaking = option.with.first().cloned();
                table.menu = None;
                table.breaking = breaking;
                // It has been answered.
                table.scene.prompt = None;
                playback.start(session, number, None);
            }
            Pick::Menu(number) => {
                let option = table.options().get(number);
                table.menu = option.and_then(|option| option.card.clone());
            }
            Pick::CloseMenu => table.menu = None,
            Pick::Way(way) => table.way = way,
            // A game that is over has been written down by then.
            Pick::Undo => {
                if table.on == Screen::Game && table.session.as_mut().is_some_and(Session::undo) {
                    table.story = None;
                    table.menu = None;
                    table.show = None;
                    table.caption = "Taken back".to_owned();
                    table.catch_up();
                }
            }
            Pick::Rematch => {
                *table = Table::new(
                    table.you(),
                    table.players.clone(),
                    table.level,
                    seed_from_clock(),
                );
            }
            // The lobby sees to it.
            Pick::Go(_) | Pick::Deck(_) => {}
        }
    }
}

/// A seed nobody chose.
pub fn seed_from_clock() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |now| now.as_micros() as u64)
}

/// Plays out the next beats once the last has been seen.
pub fn play(
    time: Res<Time>,
    mut table: ResMut<Table>,
    mut playback: ResMut<Playback>,
    mut happened: MessageWriter<Happened>,
    mut finished: MessageWriter<Finished>,
) {
    if !playback.behind {
        return;
    }
    if let Some(session) = playback.listen() {
        table.session = Some(session);
    }
    playback.wait -= time.delta_secs();
    while playback.wait <= 0.0 {
        let Some(beat) = playback.beats.pop_front() else {
            if playback.coming.is_some() {
                // The Corp is thinking.
                playback.wait = 0.0;
                return;
            }
            playback.behind = false;
            table.catch_up();
            if table.scene.ending.is_some() {
                finished.write(Finished { won: table.won() });
            }
            table.sum_up();
            return;
        };
        playback.wait = table.play(&beat);
        happened.write(Happened(beat));
    }
}

#[cfg(test)]
mod tests {
    use icebreach_play::Matchup;
    use icebreach_play::show::RootShown;

    use super::*;

    #[test]
    fn the_last_choice_of_a_game_leads_to_its_result() {
        let matchup = Matchup::STARTER;
        let mut session = Session::between(matchup, 3);
        let last = loop {
            let before = session.clone();
            session.choose(0);
            if session.scene().ending.is_some() {
                break before;
            }
        };
        let table = Table::playing(matchup.players(), Level::Hard, last.clone());
        let mut playback = Playback::default();
        playback.start(last, 0, None);
        let mut app = App::new();
        app.insert_resource(table)
            .insert_resource(playback)
            .init_resource::<Time>()
            .add_message::<Happened>()
            .add_message::<Finished>()
            .add_systems(Update, play);
        while app.world().resource::<Playback>().busy() {
            let on = app.world().resource::<Table>().on;
            assert_eq!(on, Screen::Game, "nothing is given away before it is seen");
            let mut time = app.world_mut().resource_mut::<Time>();
            time.advance_by(std::time::Duration::from_secs(1));
            app.update();
        }
        let table = app.world().resource::<Table>();
        assert!(table.on == Screen::Result && table.story.is_some());
        let won = table.won();
        // Looking at the table again does not end the game once more.
        app.world_mut().resource_mut::<Table>().look_back();
        app.update();
        let mut finished = app.world_mut().resource_mut::<Messages<Finished>>();
        let finished: Vec<bool> = finished.drain().map(|it| it.won).collect();
        assert_eq!(finished, [won]);
    }

    #[test]
    fn a_game_that_is_over_is_summed_up_and_can_be_looked_back_at() {
        let mut won = [false; 2];
        for seed in 0..12 {
            let mut table =
                Table::played_out(Matchup::ALL[seed].players(), Level::Hard, seed as u64);
            won[usize::from(table.won())] = true;
            let story = table.story.clone().expect("it is over");
            assert_eq!(story.won, table.won());
            assert!(table.on == Screen::Result && table.scene.board.servers.is_empty());
            assert!(!table.unfinished());
            table.look_back();
            assert!(table.on == Screen::Game && !table.scene.board.servers.is_empty());
            assert_eq!(table.scene.points, story.points.0);
            table.sum_up();
            assert!(table.on == Screen::Result && table.won() == story.won);
        }
        assert_eq!(won, [true, true]);
    }

    #[test]
    fn how_to_break_ice_is_forgotten_once_something_else_is_asked() {
        let matchup = Matchup::STARTER;
        let session = Session::between(matchup, 1);
        let mut table = Table::playing(matchup.players(), Level::Hard, session);
        table.way = Some(table.options().len());
        table.catch_up();
        assert_eq!(table.way(), None);
        assert_eq!(table.breaks_with("anything"), None);
    }

    fn names(scene: &Scene) -> Vec<Name> {
        let mut names: Vec<Name> = scene.hand.iter().map(|card| card.name).collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn a_choice_is_worked_out_in_the_background() {
        let session = Session::between(Matchup::STARTER, 3);
        let mut expected = session.clone();
        let beats = expected.choose(0);
        let mut playback = Playback::default();
        playback.start(session, 0, None);
        let ended = loop {
            if let Some(session) = playback.listen() {
                break session;
            }
            thread::yield_now();
        };
        assert!(playback.busy() && playback.coming.is_none());
        assert_eq!(playback.beats.len(), beats.len());
        assert_eq!(ended.replay(), expected.replay());
    }

    /// Whatever the Corp does with a click is said, and stays long enough to be
    /// read.
    #[test]
    fn the_corps_turn_can_be_followed() {
        let kinds = |beats: &[Beat]| -> Vec<_> { beats.iter().map(|beat| beat.kind).collect() };
        let mut clicks = 0;
        for (seed, matchup) in Matchup::ALL.into_iter().enumerate() {
            let mut table = Table::playing(
                matchup.players(),
                Level::Hard,
                Session::between(matchup, seed as u64),
            );
            for turn in 0..60 {
                let count = table.options().len();
                if count == 0 {
                    break;
                }
                let beats = table
                    .session
                    .as_mut()
                    .expect("a game")
                    .choose(turn * 31 % count);
                let mut since: Option<(bool, f32)> = None;
                for beat in &beats {
                    let time = table.play(beat);
                    let spent = beat.kind == BeatKind::ClicksSpent && !beat.runner;
                    if spent && since == Some((false, 0.0)) {
                        // One action that takes several clicks.
                        continue;
                    }
                    let over = spent || beat.kind == BeatKind::Turn;
                    if over && let Some((said, seen)) = since.take() {
                        assert!(
                            said,
                            "nothing said before {:?}: {:?}",
                            beat.kind,
                            kinds(&beats)
                        );
                        assert!(
                            seen >= 1.2,
                            "{seen} s before {:?}: {:?}",
                            beat.kind,
                            kinds(&beats)
                        );
                    }
                    if spent {
                        clicks += 1;
                        since = Some((false, 0.0));
                    }
                    if let Some((said, seen)) = &mut since {
                        *said |= !beat.say.is_empty();
                        *seen += time;
                    }
                }
                table.catch_up();
            }
        }
        assert!(clicks > 200, "{clicks} clicks");
    }

    #[test]
    fn a_scored_agenda_is_not_held_up_again_for_what_it_does() {
        let matchup = Matchup::STARTER;
        for you in [Side::Runner, Side::Corp] {
            let session = Session::simple(matchup.setup(3), you);
            let mut table = Table::playing(matchup.players(), Level::Hard, session);
            let beat = |kind, card| Beat {
                kind,
                cards: vec![card],
                say: "The Corp did it".to_owned(),
                ..Beat::default()
            };
            let (agenda, other) = ("offworld_office", "nico_campaign");
            assert!(table.play(&beat(BeatKind::Scored, agenda)) >= moment::LASTS);
            assert_eq!(table.play(&beat(BeatKind::Used, agenda)), 0.0);
            assert_eq!(table.show, None);
            // Another card that does something then has not been seen yet.
            assert!(table.play(&beat(BeatKind::Used, other)) > 1.0);
            assert_eq!(table.show, Some(other));
            // Nor is it the same once the Corp goes on to something else.
            table.play(&beat(BeatKind::ClicksSpent, agenda));
            assert!(table.play(&beat(BeatKind::Used, agenda)) > 1.0);
            assert_eq!(table.show, Some(agenda));
        }
    }

    #[test]
    fn of_two_copies_the_one_that_was_used_is_held_up() {
        let matchup = Matchup::STARTER;
        let session = Session::simple(matchup.setup(3), Side::Runner);
        let mut table = Table::playing(matchup.players(), Level::Hard, session);
        let copy = |id: &str| RootShown {
            id: id.to_owned(),
            name: Some("nico_campaign"),
            faceup: true,
            rez: None,
            requirement: None,
            credits: 0,
            power: 0,
            virus: 0,
            advancement: 0,
            bad_publicity: 0,
        };
        table.scene.board.servers[0].root = vec![copy("first"), copy("second")];
        for used in ["second", "first"] {
            table.play(&Beat {
                kind: BeatKind::Used,
                cards: vec!["nico_campaign"],
                used: Some(used.to_owned()),
                ..Beat::default()
            });
            assert_eq!(table.lifted.as_deref(), Some(used));
            table.show = None;
        }
    }

    /// It must be one card that is held up and then put down, not two.
    #[test]
    fn what_is_held_up_is_missing_from_the_table() {
        let matchup = Matchup::STARTER;
        let mut lifted = [0, 0];
        for (i, you) in [Side::Runner, Side::Corp].into_iter().enumerate() {
            let mut session = Session::simple(matchup.setup(3), you);
            let mut table = Table::playing(matchup.players(), Level::Hard, session.clone());
            for choice in 0..200 {
                if session.scene().ending.is_some() {
                    break;
                }
                let options = session
                    .scene()
                    .prompt
                    .map_or(1, |prompt| prompt.options.len());
                for beat in session.choose(choice * 7 % options) {
                    table.play(&beat);
                    let places = table.places();
                    let mut keys: Vec<_> = places.iter().map(|place| &place.key).collect();
                    keys.sort();
                    keys.dedup();
                    assert_eq!(keys.len(), places.len(), "a card is there twice");
                    let installs = matches!(beat.kind, BeatKind::Installed | BeatKind::Rezzed);
                    if installs && table.show.is_some() {
                        assert!(table.lifted.is_some(), "{:?}", beat.cards);
                        lifted[i] += 1;
                    }
                    let theirs = !beat.is_by(you);
                    assert!(theirs || !installs || table.show.is_none());
                }
            }
        }
        assert!(lifted.iter().all(|&times| times > 0), "{lifted:?}");
    }

    /// What the player sees change one beat at a time has to end up where the
    /// rules engine already is, or numbers would jump at the end.
    #[test]
    fn playing_out_every_beat_ends_where_the_rules_engine_is() {
        for seed in 0..510 {
            let place = usize::try_from(seed / 3).expect("small") % Matchup::ALL.len();
            let matchup = Matchup::ALL[place];
            let session = match seed % 3 {
                0 => Session::between(matchup, seed),
                1 => Session::punishing(matchup, seed),
                _ => Session::simple(matchup.setup(seed), Side::Corp),
            };
            let mut table = Table::playing(matchup.players(), Level::Hard, session);
            for turn in 0..160 {
                let count = table.options().len();
                if count == 0 {
                    break;
                }
                let pick = (turn * 31 + seed as usize * 17) % count;
                let label = table.options()[pick].label.clone();
                let beats = table.session.as_mut().expect("a game").choose(pick);
                for beat in &beats {
                    assert!(table.play(beat) >= 0.0);
                }
                let (shown, real) = (
                    &table.scene,
                    table.session.as_ref().expect("a game").scene(),
                );
                let about = format!("seed {seed}, choice {turn}: {label}");
                assert_eq!(shown.credits, real.credits, "credits, {about}");
                assert_eq!(
                    shown.board.credits, real.board.credits,
                    "Corp credits, {about}"
                );
                assert_eq!(shown.clicks, real.clicks, "clicks, {about}");
                assert_eq!(
                    shown.board.clicks, real.board.clicks,
                    "Corp clicks, {about}"
                );
                let harm = |scene: &Scene| (scene.tags, scene.core_damage, scene.maximum_hand_size);
                assert_eq!(harm(shown), harm(&real), "harm, {about}");
                let stolen =
                    |scene: &Scene| (scene.points, scene.stolen.clone(), scene.on_stolen.clone());
                assert_eq!(stolen(shown), stolen(&real), "stolen agendas, {about}");
                assert_eq!(
                    shown.board.on_identity, real.board.on_identity,
                    "counters on the Corp's identity, {about}"
                );
                // A card from elsewhere waits in the grip for room to be made.
                if real
                    .prompt
                    .as_ref()
                    .is_none_or(|prompt| prompt.kind != DecisionKind::MakeRoom)
                {
                    assert_eq!(names(shown), names(&real), "grip, {about}");
                }
                assert_eq!(shown.identity, real.identity, "identity, {about}");
                let rig = |scene: &Scene| -> Vec<_> {
                    let cards = scene.rig.iter();
                    cards
                        .map(|card| (card.id.clone(), card.virus, card.power))
                        .collect()
                };
                assert_eq!(rig(shown), rig(&real), "rig, {about}");
                table.catch_up();
            }
        }
    }

    #[test]
    fn a_lesson_ends_with_its_goal_and_not_with_a_result() {
        let mut table = Table::teaching(Lesson::FirstRun);
        assert!(!table.unfinished() && table.hints().is_some());
        for words in ["Run Server 1", "Continue"] {
            let options = table.options();
            let number = options.iter().position(|option| option.label == words);
            let session = table.session.as_mut().expect("there is a game");
            session.choose(number.expect("it is on offer"));
            table.catch_up();
        }
        table.sum_up();
        assert_eq!(table.on, Screen::Game);
        assert!(table.outcome().is_some_and(|it| it.learned) && table.hints().is_none());
        assert!(table.options().is_empty() && !table.scene.can_undo);
        // Nor can anything be dragged onto the table.
        let mut hand = table.scene.hand.iter();
        assert!(hand.all(|card| table.landings(&card.id).is_empty()));
    }
}
