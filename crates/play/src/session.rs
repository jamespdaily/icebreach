mod as_corp;
mod consequence;
mod offers;
mod options;
mod questions;
mod waiting;

use std::sync::Arc;

use icebreach_engine::{
    Card, CardDef, Choice, Counter, Event, Game, ObjectId, Replay, ReplayError, SeenCard, ServerId,
    Setup, Side, View, WinReason,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use self::offers::{look_ahead, offers, past_ice, plan_costs, spots};
use self::questions::question;
use self::waiting::{
    ends_the_corps_turn, is_between, is_open_question, nothing_to_do, obvious, own_cards,
};
use crate::corp;
use crate::decks::Matchup;
use crate::log::{Log, Writer};
use crate::net::Net;
use crate::plan::{self, Plan};
use crate::runner::Runner;
use crate::scoreboard::Player;
use crate::show::{self, Beat, BeatKind, CardShown, Ending, Prompt, Scene, Shown, Spot, TollShown};
use crate::story::Story;
use crate::text;
use crate::thinker::{Effort, Thinker};

/// A game against the computer, from either side.
#[derive(Clone, Debug)]
pub struct Session {
    game: Game,
    /// The side the player plays.
    you: Side,
    options: Vec<Offer>,
    /// What they are asked, and more about it. Working that out can take a while,
    /// so it is kept along with the options.
    asks: (String, String),
    opponent: Opponent,
    /// The window the player was last let pass by, for as long as nothing has
    /// happened since. What could be used there is offered along with whatever
    /// the player is asked next, so that nobody is stopped at every window.
    window: Option<Game>,
    /// The Corp's last turn in which a Runner was asked what to do before it
    /// ends.
    asked_in: u32,
    progress: Progress,
    log: Writer,
    /// Whether to stop wherever the player could use something.
    every_window: bool,
    /// Positions that may still be returned to, and what the opponent knew then.
    undo: Vec<Before>,
}

/// How far the game has come, as far as it matters to where the player is asked.
#[derive(Clone, Copy, Debug, Default)]
struct Progress {
    /// The last turn that has formally begun. Assets can be rezzed just before,
    /// in time to be of use in it.
    begun: u32,
    /// Whether a Corp has already let the Runner into the server they are at.
    let_in: bool,
    /// Whether a Corp wants to be left alone for the rest of the run.
    leave_run: bool,
}

/// Who plays the other side.
#[derive(Clone, Debug)]
enum Opponent {
    /// The Corp that goes by simple rules.
    Corp,
    /// The Runner that does.
    Runner(Runner),
    /// One that thinks ahead.
    Thinking(Box<Thinker>),
    /// One on this side that does what a lesson needs.
    Scripted(Side, fn(&Game) -> Choice),
}

impl Opponent {
    /// One that goes by simple rules, for a player on this side.
    fn simple(you: Side) -> Self {
        match you {
            Side::Runner => Self::Corp,
            Side::Corp => Self::Runner(Runner::default()),
        }
    }

    /// One that thinks this hard, and goes by what a network has learned.
    fn thinking(you: Side, effort: Effort) -> Self {
        Self::Thinking(Box::new(Thinker::ours(you.opponent(), effort)))
    }
}

impl Player for Opponent {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        match self {
            Self::Corp => corp::answer(game),
            Self::Runner(runner) => runner.answer(game),
            Self::Thinking(thinker) => thinker.answer(game),
            Self::Scripted(side, answer) => {
                let asked = game.decision().is_some_and(|it| it.side == *side);
                asked.then(|| answer(game))
            }
        }
    }

    fn saw(&mut self, event: &Event) {
        match self {
            Self::Corp | Self::Scripted(..) => {}
            Self::Runner(runner) => runner.saw(event),
            Self::Thinking(thinker) => thinker.saw(event),
        }
    }
}

/// A game that was left at one of the player's choices, to be put away and
/// picked up again later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    replay: Replay,
    /// Games saved before there was a choice were all played as the Runner.
    #[serde(default = "runner")]
    you: Side,
    /// How many choices there were at the window that was passed by.
    window: Option<usize>,
    asked_in: u32,
    /// How things stood, in case another version plays it back differently.
    stands: String,
}

const fn runner() -> Side {
    Side::Runner
}

/// Why a game could not be picked up again.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RestoreError {
    /// It cannot be played back.
    #[error(transparent)]
    Replay(#[from] ReplayError),
    /// It can, but it comes out differently.
    #[error("the cards or rules have changed since, so it plays out differently")]
    Changed,
}

/// A position that may be returned to.
#[derive(Clone, Debug)]
struct Before {
    game: Game,
    opponent: Opponent,
    window: Option<Game>,
    progress: Progress,
    log: Writer,
}

/// What the player can pick, and the engine choices it stands for.
#[derive(Clone, Debug)]
struct Offer {
    shown: Shown,
    choices: Vec<Choice>,
    /// Whether it goes back to the window that was passed by.
    in_window: bool,
    /// Whether it also passes by every other window of this run.
    leaves_run: bool,
}

/// A way to use a card by dragging it somewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    /// The number of the option this picks.
    pub option: usize,
    /// The installed card it has to be dropped on, if not just anywhere on the
    /// table.
    pub on: Option<String>,
    /// The place at a server it has to be dropped on.
    pub at: Option<Spot>,
    /// What dropping it there does.
    pub does: String,
}

impl Session {
    /// Deals a new game to the Runner and plays up to their first choice.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self::between(Matchup::STARTER, seed)
    }

    /// As [`Session::new`], with these decks.
    #[must_use]
    pub fn between(matchup: Matchup, seed: u64) -> Self {
        Self::simple(matchup.setup(seed), Side::Runner)
    }

    /// Deals a new game to this side, against an opponent that goes by simple
    /// rules.
    #[must_use]
    pub fn simple(setup: Setup, you: Side) -> Self {
        let (game, _) = Game::new(setup).expect("the decks can be played");
        Self::from_game(game, you, Opponent::simple(you))
    }

    /// As [`Session::simple`], against an opponent that thinks ahead and goes by
    /// what a network has learned. It can take a second over a choice, so
    /// [`Session::choose_and_tell`] belongs on a thread of its own.
    #[must_use]
    pub fn thinking(setup: Setup, you: Side, effort: Effort) -> Self {
        let (game, _) = Game::new(setup).expect("the decks can be played");
        Self::from_game(game, you, Opponent::thinking(you, effort))
    }

    /// As [`Session::between`], but the Corp has ice that tags the Runner and does
    /// core damage. The starter decks have neither.
    #[must_use]
    pub fn punishing(matchup: Matchup, seed: u64) -> Self {
        let mut setup = matchup.setup(seed);
        for (card, _) in &mut setup.corp.cards {
            match card.as_str() {
                "palisade" => *card = "ping".to_owned(),
                "tithe" => *card = "bumi_1_0".to_owned(),
                _ => {}
            }
        }
        let (game, _) = Game::new(setup).expect("only ice was swapped for ice");
        Self::from_game(game, Side::Runner, Opponent::Corp)
    }

    /// Picks up a saved game from this side, unless it was played under other
    /// rules.
    #[must_use]
    pub fn resume(replay: Replay, you: Side) -> Option<Self> {
        let session = Self::played_back(replay, you, Opponent::simple(you), None);
        Some(session.ok()?.begun())
    }

    /// Lets the player go on from this position, against an opponent that answers
    /// like this.
    pub(crate) fn scripted(game: &Game, you: Side, answer: fn(&Game) -> Choice) -> Self {
        let opponent = Opponent::Scripted(you.opponent(), answer);
        let session = Self::played_back(game.replay(), you, opponent, None);
        session.expect("it was just played").begun()
    }

    /// Everything it takes to go on from here another time. The one thing that is
    /// left out is what could be taken back.
    #[must_use]
    pub fn save(&self) -> Saved {
        Saved {
            replay: self.game.replay(),
            you: self.you,
            window: self.window.as_ref().map(Game::choices_made),
            asked_in: self.asked_in,
            stands: stands(&self.game),
        }
    }

    /// Goes on with a game from [`Session::save`], against an opponent that
    /// thinks ahead and still knows whatever it knew.
    pub fn restore(saved: Saved, effort: Effort) -> Result<Self, RestoreError> {
        let you = saved.you;
        let opponent = Opponent::thinking(you, effort);
        let session = Self::played_back(saved.replay, you, opponent, saved.window)?;
        let mut session = Self {
            asked_in: saved.asked_in,
            ..session
        };
        session.ask();
        let stuck = session.options.is_empty() && !session.is_over();
        if stands(&session.game) != saved.stands || stuck {
            return Err(RestoreError::Changed);
        }
        Ok(session)
    }

    /// Where a game had come to, before anybody is asked anything. The player had
    /// passed by the window with that many choices before it.
    fn played_back(
        replay: Replay,
        you: Side,
        mut opponent: Opponent,
        passed: Option<usize>,
    ) -> Result<Self, ReplayError> {
        let mut window = None;
        let mut progress = Progress::default();
        let log = Writer::new(you);
        let (game, log) = log.play_back(replay, |game, events| {
            for event in events {
                opponent.saw(&event.seen_by(you.opponent()));
                if let Event::TurnBegan { turn, .. } = event {
                    progress.begun = *turn;
                }
            }
            if let Opponent::Thinking(thinker) = &mut opponent {
                thinker.looked(game);
            }
            if passed == Some(game.choices_made()) {
                window = Some(game.clone());
            }
        })?;
        Ok(Self {
            window,
            progress,
            log,
            ..Self::unasked(game, you, opponent)
        })
    }

    /// Sets whether to stop wherever the player could use something, and not only
    /// where they most likely want to.
    pub const fn stop_at_every_window(&mut self, stop: bool) {
        self.every_window = stop;
    }

    /// Whether somebody has won.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.game.outcome().is_some()
    }

    /// The game so far.
    #[must_use]
    pub fn replay(&self) -> Replay {
        self.game.replay()
    }

    /// Everything the player has seen happen.
    #[must_use]
    pub fn log(&self) -> &Log {
        self.log.log()
    }

    /// What there is to say about the game, once it is over.
    #[must_use]
    pub fn story(&self) -> Option<Story> {
        self.game.outcome()?;
        Story::of(self.game.replay(), self.you, &Net::ours())
    }

    /// A session before anybody has been asked anything.
    fn unasked(game: Game, you: Side, opponent: Opponent) -> Self {
        Self {
            game,
            you,
            options: Vec::new(),
            asks: Default::default(),
            opponent,
            window: None,
            asked_in: 0,
            progress: Progress::default(),
            log: Writer::new(you),
            every_window: false,
            undo: Vec::new(),
        }
    }

    fn from_game(game: Game, you: Side, opponent: Opponent) -> Self {
        Self::unasked(game, you, opponent).begun()
    }

    /// Plays on to the first thing the player is asked.
    fn begun(mut self) -> Self {
        let mut unseen = |_| ();
        let mut step = Step::new(&self.game, self.you, &mut unseen);
        self.play_on(&mut step);
        self.ask();
        self
    }

    /// What it would take to break everything on the way into a server now.
    /// Ice the Runner cannot see is left out.
    #[must_use]
    pub fn forecast(&self, server: ServerId) -> Vec<TollShown> {
        let view = self.game.view(Side::Runner);
        let shown = |(ice, plan): (ObjectId, Option<Plan>)| TollShown {
            id: show::id(ice),
            with: plan
                .iter()
                .flat_map(|plan| &plan.using)
                .filter_map(|(card, _)| find(&view, *card))
                .map(|def| def.id)
                .collect(),
            costs: plan.map(|plan| plan_costs(&plan)),
        };
        plan::tolls(&self.game, server)
            .into_iter()
            .map(shown)
            .collect()
    }

    /// What to draw now.
    #[must_use]
    pub fn scene(&self) -> Scene {
        let view = self.game.view(self.you);
        let (title, detail) = self.asks.clone();
        let score_area = show::score_area(&view);
        let runner = show::seat(&view, Side::Runner);
        Scene {
            you: self.you,
            runners_turn: view.active == Side::Runner,
            identity: runner.identity.def.id,
            identity_id: show::id(runner.identity.id),
            credits: runner.credits,
            clicks: runner.clicks,
            deck: runner.deck_size,
            grip: runner.hand_size,
            heap: show::names(&runner.discard),
            points: score_area.points,
            stolen: score_area.agendas,
            on_stolen: score_area.counters,
            points_to_win: runner.points_to_win,
            memory: (view.memory_used, view.memory_limit),
            tags: view.tags,
            core_damage: view.core_damage,
            maximum_hand_size: view.own.maximum_hand_size,
            hand: show::hand(&view),
            rig: show::rig(&view),
            run_credits: view
                .play_area
                .iter()
                .map(|played| played.counters[Counter::Credit])
                .sum::<u32>()
                + view.run.as_ref().map_or(0, |run| run.fund),
            board: show::board(&view),
            run: show::run(&view).map(|run| past_ice(&self.game, &view, run)),
            prompt: self.game.decision().map(|decision| Prompt {
                kind: decision.kind,
                title,
                detail,
                options: self.options.iter().map(|o| o.shown.clone()).collect(),
            }),
            can_undo: !self.undo.is_empty(),
            ending: match self.you {
                Side::Runner => ending(&self.game),
                Side::Corp => as_corp::ending(&self.game),
            },
        }
    }

    /// What the player is asked, and more about it.
    fn question(&self) -> (String, String) {
        let view = self.game.view(self.you);
        match self.you {
            Side::Runner => question(&self.game, &view),
            Side::Corp => as_corp::question(&self.game, &view, self.progress.begun),
        }
    }

    /// Picks an option by its number and plays on to the player's next real
    /// choice. A number that is not on offer does nothing.
    pub fn choose(&mut self, option: usize) -> Vec<Beat> {
        let mut beats = Vec::new();
        self.choose_and_tell(option, &mut |more| beats.extend(more));
        beats
    }

    /// As [`Session::choose`], but tells what happened as soon as it has, which
    /// can be long before the Corp has decided what comes next.
    pub fn choose_and_tell(&mut self, option: usize, tell: &mut dyn FnMut(Vec<Beat>)) {
        self.choose_onto(option, None, tell);
    }

    /// As [`Session::choose_and_tell`], for a card that was dropped on this
    /// installed card. If the option asks what the card goes on, that is the
    /// answer.
    pub fn choose_onto(
        &mut self,
        option: usize,
        on: Option<&str>,
        tell: &mut dyn FnMut(Vec<Beat>),
    ) {
        let Some(offer) = self.options.get(option).cloned() else {
            return;
        };
        let before = Before {
            game: self.game.clone(),
            opponent: self.opponent.clone(),
            window: self.window.take(),
            progress: self.progress,
            log: self.log.clone(),
        };
        if let Some(window) = before.window.as_ref().filter(|_| offer.in_window) {
            self.game = window.clone();
        }
        if ends_the_corps_turn(&self.game) {
            self.asked_in = self.game.turn();
        }
        self.progress.leave_run |= offer.leaves_run;
        self.progress.let_in |=
            offer.choices == [Choice::Pass] && as_corp::is_letting_in(&self.game);
        let mut step = Step::new(&self.game, self.you, tell);
        for choice in offer.choices {
            self.take(&mut step, choice);
        }
        if let Some(on) = on {
            while is_between(&self.game, self.you) {
                self.take(&mut step, Choice::Pass);
            }
            let mut spots = spots(&self.game, self.you).into_iter();
            if let Some((_, choice, _)) = spots.find(|(card, ..)| card == on) {
                self.take(&mut step, choice);
            }
        }
        self.play_on(&mut step);
        if step.settled {
            self.undo.clear();
        } else {
            self.undo.push(before);
        }
        self.ask();
    }

    /// Why nothing can be done with this card now, in a sentence. Nothing if
    /// something can, or if it is a card of the opponent's that there is never
    /// anything to do with.
    #[must_use]
    pub fn why_not(&self, card: &str) -> Option<String> {
        let decision = self.game.decision()?;
        if self.options.iter().any(|offer| offer.shown.is_about(card)) {
            return None;
        }
        let view = self.game.view(self.you);
        let own = own_cards(&view);
        let installed = view.in_servers().chain(&view.rig);
        let installed = installed.filter_map(|it| Some(it.card.known?.id));
        let mut all = own.iter().copied().chain(installed);
        let id = all.find(|id| show::id(*id) == card)?;
        let own = own.contains(&id);
        if !is_open_question(decision) {
            return own.then(|| ANSWER_FIRST.to_owned());
        }
        let why = self.game.refusals(self.you, id);
        let why = why.first().map(|why| text::refusal(self.you, why));
        why.or_else(|| own.then(|| nothing_to_do(&view, id).to_owned()))
    }

    /// Why this server cannot be run on now, in a sentence. Nothing if it can.
    #[must_use]
    pub fn why_no_run(&self, server: ServerId) -> Option<String> {
        let decision = self.game.decision()?;
        let runs = |offer: &Offer| offer.shown.server == Some(server);
        if self.you == Side::Corp || self.options.iter().any(runs) {
            return None;
        }
        if !is_open_question(decision) {
            return Some(ANSWER_FIRST.to_owned());
        }
        let why = self.game.no_run_on(server)?;
        Some(text::refusal(self.you, &why))
    }

    /// Everywhere this card can be dropped to use it. A card that runs a server
    /// goes anywhere, and asks which server afterwards.
    pub fn landings(&self, card: &str) -> Vec<Landing> {
        let options = self.options.iter().enumerate();
        let about = options.filter(|(_, offer)| offer.shown.card.as_deref() == Some(card));
        let mut landings = Vec::new();
        for (option, offer) in about {
            let label = &offer.shown.label;
            if let Some(spot) = &offer.shown.at {
                landings.push(Landing {
                    option,
                    on: None,
                    at: Some(spot.clone()),
                    does: match offer.shown.detail.as_str() {
                        "" => label.clone(),
                        more => format!("{label}. {more}"),
                    },
                });
                continue;
            }
            if let Some(ice) = &offer.shown.onto {
                landings.push(Landing {
                    option,
                    on: Some(ice.clone()),
                    at: None,
                    does: format!("{label} {}", text::within(&offer.shown.detail)),
                });
                continue;
            }
            let spots = match offer.choices[..] {
                [choice] if !offer.in_window => look_ahead(&self.game, self.you, choice),
                _ => Vec::new(),
            };
            if spots.is_empty() {
                landings.push(Landing {
                    option,
                    on: None,
                    at: None,
                    does: label.clone(),
                });
            }
            landings.extend(spots.into_iter().map(|(card, _, there)| Landing {
                option,
                on: Some(card),
                at: None,
                does: format!("{label}: {there}"),
            }));
        }
        landings
    }

    /// Answers for the opponent, and for the player where there is nothing to
    /// decide.
    fn play_on(&mut self, step: &mut Step) {
        loop {
            if let Some(choice) = self.opponent.answer(&self.game) {
                // What they do is out in the open, so it cannot be taken back by
                // a player who has yet to answer it.
                step.settled |= self.you == Side::Corp && choice != Choice::Pass;
                self.take(step, choice);
                continue;
            }
            if is_between(&self.game, self.you) {
                if self.stops_here() {
                    break;
                }
                let window = self.game.clone();
                if self.take(step, Choice::Pass) {
                    self.window = Some(window);
                }
                continue;
            }
            let Some(choice) = obvious(&self.game) else {
                break;
            };
            self.take(step, choice);
        }
    }

    /// Whether to ask the player what to use in this window. Mostly they are not
    /// asked, and find it among what they can do next.
    fn stops_here(&self) -> bool {
        match self.you {
            _ if self.progress.leave_run => false,
            _ if self.every_window => true,
            Side::Runner => ends_the_corps_turn(&self.game) && self.asked_in != self.game.turn(),
            Side::Corp => as_corp::stops_at(&self.game, self.progress),
        }
    }

    /// Makes a choice and returns whether nothing happened.
    fn take(&mut self, step: &mut Step, choice: Choice) -> bool {
        let events = step.take(&mut self.game, &mut self.log, choice);
        for event in &events {
            self.opponent.saw(&event.seen_by(self.you.opponent()));
            match event {
                Event::TurnBegan { turn, .. } => self.progress.begun = *turn,
                Event::RunEnded { .. } => {
                    self.progress.let_in = false;
                    self.progress.leave_run = false;
                }
                Event::RunMoved { .. } => self.progress.let_in = false,
                _ => {}
            }
        }
        if !events.is_empty() {
            self.window = None;
        }
        events.is_empty()
    }

    /// Works out what the player can pick now, and what to ask them.
    fn ask(&mut self) {
        self.options = self.offers();
        self.asks = self.question();
    }

    fn offers(&self) -> Vec<Offer> {
        let offers = |game: &Game| match self.you {
            Side::Runner => offers(game),
            Side::Corp => as_corp::offers(game, self.progress.begun),
        };
        let mut offers_now = offers(&self.game);
        let window = self.window.as_ref().filter(|_| !offers_now.is_empty());
        let in_window = window.into_iter().flat_map(|window| {
            let more = offers(window).into_iter();
            more.filter(|offer| offer.choices != [Choice::Pass])
        });
        offers_now.extend(in_window.map(|offer| Offer {
            in_window: true,
            ..offer
        }));
        offers_now
    }

    /// Takes back the last choice, unless something was revealed or left to
    /// chance since. Returns whether it did.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop() else {
            return false;
        };
        self.game = before.game;
        self.opponent = before.opponent;
        self.window = before.window;
        self.progress = before.progress;
        self.log = before.log;
        self.ask();
        true
    }
}

/// Why nothing else can be done while the player is asked for one thing.
const ANSWER_FIRST: &str = "Answer the question first.";

/// Everything that is easy to tell apart about a game, in words.
fn stands(game: &Game) -> String {
    let of = |side| {
        let own = game.view(side).own;
        format!(
            "{} points, {} credits, {} clicks, {} in the deck, holding {}, discarded {}",
            own.points,
            own.credits,
            own.clicks,
            own.deck_size,
            show::names(&own.hand).join(" "),
            show::names(&own.discard).join(" "),
        )
    };
    let (corp, runner) = (of(Side::Corp), of(Side::Runner));
    format!("Turn {}. Corp: {corp}. Runner: {runner}.", game.turn())
}

struct Step<'a> {
    tell: &'a mut dyn FnMut(Vec<Beat>),
    /// Whether anything happened that cannot be taken back.
    settled: bool,
    /// The side the player plays.
    you: Side,
    /// The cards that were shown in their hand, with those that joined them.
    held: Vec<CardShown>,
}

impl<'a> Step<'a> {
    fn new(game: &Game, you: Side, tell: &'a mut dyn FnMut(Vec<Beat>)) -> Self {
        Self {
            tell,
            settled: false,
            you,
            held: show::hand(&game.view(you)),
        }
    }

    fn take(&mut self, game: &mut Game, log: &mut Writer, choice: Choice) -> Vec<Event> {
        let Ok(events) = game.choose(choice) else {
            unreachable!("only choices on offer are taken")
        };
        let view = Arc::new(game.view(self.you));
        self.settled |= events.iter().any(Event::prevents_undo);
        let hand: Vec<_> = view.own.hand.iter().copied().map(show::card).collect();
        let mut beats = Vec::new();
        log.begin(vec![Arc::clone(&view)], choice);
        for event in &events {
            log.take(event);
            if let Some(mut beat) = show::beat(&event.seen_by(self.you), &view) {
                if let Event::Played { card, .. }
                | Event::Installed {
                    card:
                        SeenCard {
                            known: Some(card), ..
                        },
                    ..
                } = event
                {
                    let left = self.held.iter().position(|held| {
                        held.name == card.def.id && hand.iter().all(|kept| kept.id != held.id)
                    });
                    beat.from_hand = left.is_some();
                    left.map(|at| self.held.remove(at));
                }
                beat.maximum_hand_size = view.own.maximum_hand_size;
                beat.log = log.log().clone();
                // Nothing says where every card of the Corp's comes from or goes.
                // What something costs is paid while the card is still in hand.
                let pays = matches!(beat.kind, BeatKind::ClicksSpent | BeatKind::CreditsSpent);
                if self.you == Side::Corp && !pays {
                    beat.cards_held = Some(show::cards_held(&view));
                }
                let changes = show::changes(event);
                if changes.board {
                    beat.board = Some(show::board(&view));
                }
                if changes.score_area {
                    beat.score_area = Some(show::score_area(&view));
                }
                if changes.rig {
                    beat.rig = Some(show::rig(&view));
                }
                beats.push(beat);
            }
        }
        // Some cards change places without a word, such as one taken from Archives.
        if beats.is_empty() && !events.is_empty() {
            beats.push(Beat {
                kind: BeatKind::Moved,
                maximum_hand_size: view.own.maximum_hand_size,
                board: Some(show::board(&view)),
                rig: Some(show::rig(&view)),
                ..Beat::default()
            });
        }
        if let Some(last) = beats.last_mut() {
            last.cards_held = Some(show::cards_held(&view));
            last.log = log.log().clone();
        }
        for card in hand {
            if self.held.iter().all(|held| held.id != card.id) {
                self.held.push(card);
            }
        }
        show::count_back(&mut beats);
        (self.tell)(beats);
        events
    }
}

fn is_ice(view: &View, id: ObjectId) -> bool {
    let mut ice = view.servers.iter().flat_map(|server| &server.ice);
    ice.any(|ice| ice.card.id == id)
}

fn accessing_agenda(view: &View) -> bool {
    let known = view.accessing.and_then(|card| card.known);
    known.is_some_and(|card| card.def.is_agenda())
}

/// Which piece of ice this is, such as "Palisade" and "outermost on HQ".
fn ice_place(view: &View, id: ObjectId) -> Option<(&'static str, String)> {
    let mut servers = view.servers.iter();
    let (server, position) = servers.find_map(|server| {
        let position = server.ice.iter().position(|ice| ice.card.id == id)?;
        Some((server, position))
    })?;
    let known = server.ice[position].card.known;
    let name = known.map_or("unrezzed ice", |card| card.def.title);
    let which = match (position, server.ice.len()) {
        (_, 1) => "protecting",
        (0, _) => "innermost on",
        (last, ice) if last + 1 == ice => "outermost on",
        _ => "between others on",
    };
    Some((name, format!("{which} {}", text::server(server.id))))
}

fn ending(game: &Game) -> Option<Ending> {
    let outcome = game.outcome()?;
    let won = outcome.winner == Side::Runner;
    let view = game.view(Side::Runner);
    let taken = |cards: &[Card]| show::list(&show::titles(cards));
    let (title, detail) = match (won, outcome.reason) {
        (true, WinReason::CorpDeckedOut) => (
            "R&D is empty",
            "The Corp had to draw a card and had none left. You win.".to_owned(),
        ),
        (true, WinReason::Assassinations) => (
            "You win",
            "Three times you got to someone the Corp could not do without.".to_owned(),
        ),
        (true, _) => (
            "You win",
            format!("You stole {}.", taken(&view.own.score_area)),
        ),
        (false, WinReason::Flatlined) if view.own.maximum_hand_size < 0 => (
            "Flatlined",
            "You took too much core damage to go on.".to_owned(),
        ),
        (false, WinReason::Flatlined) => (
            "Flatlined",
            "You took more damage than you had cards in your grip.".to_owned(),
        ),
        (false, WinReason::BoreholeEmptied) => (
            "The Corp wins",
            "Superdeep Borehole broke through before anyone could stop it.".to_owned(),
        ),
        (false, _) => (
            "The Corp wins",
            format!("It scored {}.", taken(&view.opponent.score_area)),
        ),
    };
    Some(Ending { won, title, detail })
}

fn find(view: &View, id: ObjectId) -> Option<&'static CardDef> {
    let known = view
        .in_servers()
        .chain(&view.rig)
        .filter_map(|i| i.card.known);
    known
        .chain(view.own.hand.iter().chain(&view.own.searching).copied())
        .chain(view.own.discard.iter().copied())
        .chain(view.own.removed.iter().copied())
        .chain(view.accessing.and_then(|accessing| accessing.known))
        .chain([view.own.identity, view.opponent.identity])
        .chain(view.play_area.iter().map(|played| played.card))
        .chain(view.opponent.discard.iter().copied())
        .chain(view.opponent.score_area.iter().copied())
        .chain(view.own.score_area.iter().copied())
        .chain(view.revealed.iter().copied())
        .chain(view.hosted.iter().filter_map(|hosted| hosted.card.known))
        .find(|card| card.id == id)
        .map(|card| card.def)
}

#[cfg(test)]
mod tests;
