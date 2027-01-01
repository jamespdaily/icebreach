use icebreach_engine::ability::{
    Amount, Do, Duration, Filter, Forbidden, Pick, Price, Which, Zone,
};
use std::sync::Arc;

use icebreach_engine::{
    Ability, Card, CardDef, Choice, Condition, Cost, Counter, DamageKind, Decision, DecisionKind,
    Destination, Effect, Event, Game, InstalledView, ObjectId, Payment, Replay, ReplayError,
    RunCost, SeenCard, ServerId, ServerView, Setup, Side, View, WinReason,
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::corp;
use crate::decks::Matchup;
use crate::log::{Log, Writer};
use crate::net::Net;
use crate::plan::{self, Plan};
use crate::reading;
use crate::runner::Runner;
use crate::scoreboard::Player;
use crate::show::{
    self, Beat, BeatKind, CardShown, Ending, Prompt, RunShown, Scene, Shown, Spot, Standing,
    TollShown, Unit, short,
};
use crate::story::Story;
use crate::text::{self, count};
use crate::thinker::{Effort, Thinker};

mod as_corp;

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
    pub fn forecast(&self, server: &str) -> Vec<TollShown> {
        let view = self.game.view(Side::Runner);
        let Some(id) = server_named(&view, server) else {
            return Vec::new();
        };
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
        plan::tolls(&self.game, id).into_iter().map(shown).collect()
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
    pub fn why_no_run(&self, server: &str) -> Option<String> {
        let decision = self.game.decision()?;
        let runs = |offer: &Offer| offer.shown.server.as_deref() == Some(server);
        if self.you == Side::Corp || self.options.iter().any(runs) {
            return None;
        }
        if !is_open_question(decision) {
            return Some(ANSWER_FIRST.to_owned());
        }
        let view = self.game.view(self.you);
        let id = server_named(&view, server)?;
        let why = self.game.no_run_on(id)?;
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

/// The server with this name, if there is one.
fn server_named(view: &View, name: &str) -> Option<ServerId> {
    let mut servers = view.servers.iter().map(|server| server.id);
    servers.find(|id| text::server(*id) == name)
}

/// Whether the player is free to do what they like, rather than asked for one
/// thing.
const fn is_open_question(decision: &Decision) -> bool {
    matches!(
        decision.kind,
        DecisionKind::Action | DecisionKind::EndTurn | DecisionKind::Window | DecisionKind::JackOut
    )
}

/// What there is to say of a card that nothing can be done with, and that has
/// no better reason.
fn nothing_to_do(view: &View, id: ObjectId) -> &'static str {
    let by_itself = |ability: &Ability| {
        matches!(
            ability,
            Ability::When { .. } | Ability::Always(_) | Ability::Subroutine(_)
        )
    };
    match find(view, id) {
        Some(def) if def.abilities.iter().all(by_itself) => "It works by itself.",
        _ => "There is nothing to do with it now.",
    }
}

/// The player's cards that they may want to use.
fn own_cards(view: &View) -> Vec<ObjectId> {
    let known = |installed: &InstalledView| installed.card.known.map(|card| card.id);
    let installed: Vec<ObjectId> = match show::reader(view) {
        Side::Corp => view.in_servers().filter_map(known).collect(),
        Side::Runner => view.rig.iter().filter_map(known).collect(),
    };
    let hand = view.own.hand.iter().map(|card| card.id);
    hand.chain(installed).collect()
}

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
                if show::changes_board(event) {
                    beat.board = Some(show::board(&view));
                }
                if show::changes_score_area(event) {
                    beat.score_area = Some(show::score_area(&view));
                }
                if show::changes_rig(event) {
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

/// The answer when the player has nothing to decide. Ending the turn is
/// always left to them, because nothing can be taken back afterwards.
fn obvious(game: &Game) -> Option<Choice> {
    let options = &game.decision()?.options;
    // Credits on a card are gone after the run, so they are spent first.
    if let Some(most) = reading::most_from_card(options) {
        return Some(most);
    }
    match options.as_slice() {
        [Choice::EndTurn] => None,
        [only] => Some(*only),
        _ if options.contains(&Choice::Done) && !picks_more(game) => Some(Choice::Done),
        [first, ..] if copies_of_one_card(game, options) => Some(*first),
        [first @ Choice::Trigger(_), ..] if in_any_order(game, options) => Some(*first),
        [Choice::Trigger(card), Choice::Pass] if comes_to_nothing(game, *card) => {
            Some(Choice::Pass)
        }
        _ => None,
    }
}

/// Whether this is a window for the player to use abilities in, other than when
/// they encounter ice themselves.
fn is_between(game: &Game, you: Side) -> bool {
    let asked = game
        .decision()
        .is_some_and(|decision| decision.side == you && decision.kind == DecisionKind::Window);
    asked
        && (you == Side::Corp || {
            let run = game.view(you).run;
            run.is_none_or(|run| run.encounter.is_none())
        })
}

/// Whether this is such a window for the Runner once the Corp has no clicks left.
fn ends_the_corps_turn(game: &Game) -> bool {
    is_between(game, Side::Runner) && {
        let view = game.view(Side::Runner);
        view.active == Side::Corp && view.opponent.clicks == 0
    }
}

/// Whether the player is picking cards, and may well want to pick more.
fn picks_more(game: &Game) -> bool {
    let decision = game.decision();
    decision.is_some_and(|decision| decision.kind == DecisionKind::Target)
}

/// The card with this ability waiting.
fn waiting(game: &Game, id: ObjectId) -> Option<&'static CardDef> {
    let mut waiting = game.decision()?.waiting.iter();
    let found = waiting.find(|waiting| waiting.card.id == id);
    found.map(|waiting| waiting.card.def)
}

/// Whether the only question is which copy of the same card acts first.
fn copies_of_one_card(game: &Game, options: &[Choice]) -> bool {
    let name = |choice: &Choice| match choice {
        Choice::Trigger(card) => waiting(game, *card).map(|def| def.id),
        _ => None,
    };
    let first = options.first().and_then(name);
    first.is_some() && options.iter().all(|choice| name(choice) == first)
}

/// Whether using this card's ability now would do nothing at all.
fn comes_to_nothing(game: &Game, card: ObjectId) -> bool {
    let mut game = game.clone();
    let events = game.choose(Choice::Trigger(card)).unwrap_or_default();
    let asked = game.decision().and_then(|decision| decision.asked_by);
    let nothing = |event: &Event| matches!(event, Event::AbilityUsed { .. });
    events.iter().all(nothing) && asked.is_none_or(|asked| asked.card.id != card)
}

/// Whether every ability waiting only puts something on a card or takes it
/// off. They come to the same in any order, and the Runner has no reason to
/// decline one.
fn in_any_order(game: &Game, options: &[Choice]) -> bool {
    let small = |effect: &Effect| matches!(effect, Effect::Place(..) | Effect::TakeCredits(_));
    let only_small = |def: &CardDef| {
        def.abilities.iter().all(|ability| match ability {
            Ability::When { effects, .. } => effects.iter().all(small),
            _ => true,
        })
    };
    options.iter().all(|choice| match choice {
        Choice::Trigger(card) => waiting(game, *card).is_some_and(only_small),
        choice => *choice == Choice::Pass,
    })
}

/// Where the player would be asked to use a card once they have picked this.
/// Nothing is given away, because it looks no further than what could be undone.
fn look_ahead(game: &Game, you: Side, choice: Choice) -> Vec<(String, Choice, String)> {
    let mut game = game.clone();
    let mut next = choice;
    loop {
        let Ok(events) = game.choose(next) else {
            return Vec::new();
        };
        if events.iter().any(Event::prevents_undo) {
            return Vec::new();
        }
        if !is_between(&game, you) {
            return spots(&game, you);
        }
        next = Choice::Pass;
    }
}

/// The installed cards to pick from, if the player is to pick just one of those:
/// how each is picked, and what it is called.
fn spots(game: &Game, you: Side) -> Vec<(String, Choice, String)> {
    let asked = game.decision().filter(|decision| {
        decision.side == you
            && matches!(decision.kind, DecisionKind::Target | DecisionKind::Install)
    });
    let Some(decision) = asked else {
        return Vec::new();
    };
    let view = game.view(you);
    let installed = |id: &String| {
        let mut all = view.in_servers().chain(&view.rig);
        all.any(|installed| show::id(installed.card.id) == *id)
    };
    let real = decision.options.iter();
    let real = real.filter(|choice| !matches!(choice, Choice::Pass | Choice::Done));
    let spots = real.map(|&choice| {
        let shown = match you {
            Side::Runner => describe(&view, decision, choice),
            Side::Corp => as_corp::describe(&view, decision, choice),
        };
        let card = shown.onto.or(shown.card).filter(installed)?;
        Some((card, choice, text::within(&shown.label)))
    });
    spots.collect::<Option<Vec<_>>>().unwrap_or_default()
}

fn offers(game: &Game) -> Vec<Offer> {
    let Some(decision) = game.decision() else {
        return Vec::new();
    };
    let view = game.view(Side::Runner);
    let plans = plan::plans(game);
    if !plans.is_empty() {
        let about_ice = plans.into_iter().map(|plan| offer_plan(game, &view, plan));
        let others = decision.options.iter().filter(|choice| {
            matches!(choice, Choice::UsePaid { card, ability }
                if !plan::helps(&view, *card, *ability))
        });
        let others = others.map(|choice| Offer {
            shown: describe(&view, decision, *choice),
            choices: vec![*choice],
            in_window: false,
            leaves_run: false,
        });
        return about_ice.chain(others).collect();
    }
    // The price of the card being installed is not the price of making room.
    let priced = decision.kind != DecisionKind::MakeRoom;
    let offer = |choice: &Choice| Offer {
        shown: Shown {
            costs: if priced {
                costs(game, *choice)
            } else {
                Vec::new()
            },
            goes_on: goes_on(*choice),
            ..describe(&view, decision, *choice)
        },
        choices: vec![*choice],
        in_window: false,
        leaves_run: false,
    };
    decision.options.iter().map(offer).collect()
}

/// Whether a choice goes on, stops or declines, rather than picking one of
/// several things.
fn goes_on(choice: Choice) -> bool {
    matches!(
        choice,
        Choice::Keep
            | Choice::Mulligan
            | Choice::Continue
            | Choice::JackOut
            | Choice::Pass
            | Choice::Done
            | Choice::TrashAccessed
            | Choice::Steal
    )
}

fn offer_plan(game: &Game, view: &View, plan: Plan) -> Offer {
    let left = plan.broken.iter().filter(|broken| !**broken).count();
    let label = if plan.using.is_empty() {
        "Let them fire".to_owned()
    } else if left == 0 {
        match plan.broken.len() {
            1 => "Break the subroutine".to_owned(),
            2 => "Break both subroutines".to_owned(),
            3 => "Break all three subroutines".to_owned(),
            _ => "Break every subroutine".to_owned(),
        }
    } else if breaks_every_end(game, &plan.broken) {
        "Break only \"End the run\"".to_owned()
    } else {
        let broken = plan
            .broken
            .iter()
            .enumerate()
            .filter(|(_, broken)| **broken);
        let numbers: Vec<_> = broken.map(|(i, _)| ORDINALS[i.min(3)]).collect();
        let word = if numbers.len() == 1 {
            "subroutine"
        } else {
            "subroutines"
        };
        format!("Break the {} {word}", show::list(&numbers))
    };
    let tools: Vec<String> = plan
        .using
        .iter()
        .map(|(card, strength)| match (find(view, *card), strength) {
            (Some(def), _) if plan.trashed.contains(card) => format!("Trash {}.", def.title),
            (Some(def), Some(strength)) => format!("{} at strength {strength}.", def.title),
            // It spends virus counters, unless this is the ice's own way out.
            (Some(def), None) if view.rig.iter().any(|i| i.card.id == *card) => {
                let uses = plan.choices.iter().filter(
                    |choice| matches!(choice, Choice::UsePaid { card: used, .. } if used == card),
                );
                let counters = count(uses.count(), "virus counter");
                format!("{counters} from {}.", def.title)
            }
            _ if plan.clicks > 0 => {
                format!("Lose {} to break.", count(plan.clicks as usize, "click"))
            }
            _ => "Pay the ice itself to break.".to_owned(),
        })
        .collect();
    let costs = plan_costs(&plan);
    Offer {
        shown: Shown {
            label,
            detail: [tools.join(" "), consequence(game, view, &plan.broken)]
                .join(" ")
                .trim()
                .to_owned(),
            costs,
            goes_on: plan.using.is_empty(),
            // Not the ice itself, which some can be paid to let the Runner by.
            with: plan
                .using
                .iter()
                .filter(|(card, _)| view.rig.iter().any(|i| i.card.id == *card))
                .map(|(card, _)| show::id(*card))
                .collect(),
            breaks: Some(plan.broken),
            ..Shown::default()
        },
        choices: plan.choices,
        in_window: false,
        leaves_run: false,
    }
}

/// Ice stops being shown once it is passed, which is when the Runner is asked
/// whether to jack out.
fn past_ice(game: &Game, view: &View, mut run: RunShown) -> RunShown {
    let asked = game
        .decision()
        .is_some_and(|decision| decision.kind == DecisionKind::JackOut);
    let encountering = view.run.as_ref().is_some_and(|run| run.encounter.is_some());
    if asked && !encountering {
        run.at_ice = false;
        run.ice = None;
    }
    run
}

fn plan_costs(plan: &Plan) -> Vec<(u32, Unit)> {
    let mut costs = vec![
        (plan.credits, Unit::Credit),
        (plan.clicks, Unit::Click),
        (plan.virus, Unit::Virus),
        (plan.power, Unit::Power),
    ];
    costs.retain(|(amount, _)| *amount > 0);
    if costs.is_empty() && plan.trashed.is_empty() {
        costs.push((0, Unit::Credit));
    }
    costs
}

/// Whether these are exactly the subroutines that end the run.
fn breaks_every_end(game: &Game, broken: &[bool]) -> bool {
    let subroutines = plan::encountered(game);
    let ends = subroutines
        .iter()
        .map(|effects| effects.contains(&Effect::EndRun));
    ends.eq(broken.iter().copied())
}

const ORDINALS: [&str; 4] = ["first", "second", "third", "rest"];

/// What the subroutines left unbroken will do.
fn consequence(game: &Game, view: &View, broken: &[bool]) -> String {
    let subroutines = plan::encountered(game);
    let fires = subroutines
        .iter()
        .zip(broken)
        .filter(|(_, broken)| !**broken);
    let effects: Vec<&Effect> = fires.flat_map(|(effects, _)| effects.iter()).collect();
    let tags = effects.iter().map(|effect| match effect {
        Effect::GiveTags(amount) => reading::amount(view, *amount, None),
        _ => 0,
    });
    let tags: u32 = tags.sum();
    // What depends on something that will be true by then happens as well.
    let true_by_then = |condition: &Condition| match condition {
        Condition::TagsAtLeast(least) => view.tags + tags >= *least,
        Condition::Threat(_) => reading::holds(view, condition) == Some(true),
        _ => false,
    };
    let effects = effects.into_iter().flat_map(|effect| match effect {
        Effect::If {
            condition, then, ..
        } if true_by_then(condition) => then.iter().collect(),
        effect => vec![effect],
    });
    let effects: Vec<&Effect> = effects.collect();
    let damage_of = |wanted: DamageKind| {
        let amounts = effects.iter().map(|effect| match effect {
            Effect::Damage(kind, amount) if *kind == wanted => reading::amount(view, *amount, None),
            _ => 0,
        });
        amounts.sum::<u32>()
    };
    let kinds = [
        (damage_of(DamageKind::Net), "net"),
        (damage_of(DamageKind::Meat), "meat"),
        (damage_of(DamageKind::Core), "core"),
    ];
    let damage: u32 = kinds.iter().map(|(amount, _)| amount).sum();
    let kinds = kinds.iter().filter(|(amount, _)| *amount > 0);
    let kinds: Vec<String> = kinds
        .map(|(n, kind)| format!("{n} {kind} damage"))
        .collect();
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    let mut lines = Vec::new();
    if damage as usize > view.own.hand.len() {
        lines.push(format!("{} would flatline you.", show::list(&kinds)));
    } else if damage > 0 {
        lines.push(format!("You take {}.", show::list(&kinds)));
    }
    let (trashed, mut ends) = losses(&effects, |like| reading::in_rig(view, like));
    lines.extend(trashed);
    if tags > 0 {
        lines.push(format!("You take {}.", count(tags as usize, "tag")));
    }
    lines.extend(effects.iter().filter_map(|effect| match effect {
        Effect::UnlessRunnerPays { costs, effects } => {
            let costs: Vec<String> = costs.iter().map(|cost| text::cost(*cost)).collect();
            let otherwise = text::sentence(&outcome(effects));
            Some(format!("{otherwise} unless you {}.", costs.join(" or ")))
        }
        _ => None,
    }));
    let corp_acts = |effect: &&Effect| {
        let from_archives =
            |effect: &Effect| matches!(effect, Effect::Install(i) if i.from == [Zone::Discard]);
        matches!(effect, Effect::MayRez(..) | Effect::ResolveSubroutine(_)) || from_archives(effect)
    };
    if effects.iter().any(corp_acts) {
        lines.push("The Corp may install or rez ice, or resolve other subroutines.".to_owned());
    }
    if effects.iter().any(|e| reading::installs_inward(e)) {
        lines.push("The Corp may install ice in your path.".to_owned());
    }
    if view.tags > 0 {
        let tagged = |e: &&Effect| reading::ends_run_if(e) == Some(&Condition::Tagged);
        ends |= effects.iter().any(tagged);
    }
    if ends {
        lines.push("The run ends.".to_owned());
    }
    if !plan::plans(game).iter().any(|plan| !plan.using.is_empty()) {
        lines.push("You can't break it now.".to_owned());
    }
    lines.join(" ")
}

/// What the Corp trashes from the rig, given what there is in it, and whether the
/// run is sure to end.
fn losses(effects: &[&Effect], in_rig: impl Fn(&Filter) -> bool) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut ends = effects.contains(&&Effect::EndRun);
    let mut tell = |line: String| {
        if !lines.contains(&line) {
            lines.push(line);
        }
    };
    for effect in effects {
        if let Some(like) = reading::trashes_from_rig(effect).filter(|like| in_rig(like)) {
            tell(format!("The Corp trashes {}.", one_of_yours(like)));
        }
        let Effect::OneOf { options, .. } = effect else {
            continue;
        };
        let picked = || options.iter().flat_map(|option| &option.effects);
        let may_end = picked().any(|effect| *effect == Effect::EndRun);
        let mut trashed = picked().filter_map(reading::trashes_from_rig);
        match trashed.find(|like| in_rig(like)) {
            Some(like) if may_end => {
                let one = one_of_yours(like);
                tell(format!("The Corp trashes {one} or ends the run."));
            }
            Some(like) => tell(format!("The Corp may trash {}.", one_of_yours(like))),
            None => ends |= may_end,
        }
    }
    (lines, ends)
}

/// One of the Runner's installed cards, such as "one of your programs".
fn one_of_yours(like: &Filter) -> String {
    match like {
        Filter::Any => "one of your cards".to_owned(),
        Filter::Program => "one of your programs".to_owned(),
        Filter::Resource => "one of your resources".to_owned(),
        like => text::a(like),
    }
}

/// What a choice costs whoever makes it now, with every discount counted.
fn costs(game: &Game, choice: Choice) -> Vec<(u32, Unit)> {
    let you = game.decision().map(|decision| decision.side);
    let mut game = game.clone();
    let mut events = game.choose(choice).unwrap_or_default();
    // Installing asks about making room, and which credits to use, before it
    // takes the money.
    while let Some(decision) = game.decision() {
        let next = match decision.kind {
            DecisionKind::MakeRoom => Some(Choice::Done),
            DecisionKind::SplitPayment => reading::most_from_card(&decision.options),
            _ => None,
        };
        let Some(Ok(more)) = next.map(|next| game.choose(next)) else {
            break;
        };
        events.extend(more);
    }
    let (mut clicks, mut credits) = (0, 0);
    for event in &events {
        match event {
            Event::ClicksSpent { side, amount } if Some(*side) == you => clicks += amount,
            Event::CreditsSpent { side, amount, .. } if Some(*side) == you => credits += amount,
            Event::HostedCreditsSpent { amount, .. } => credits += amount,
            _ => {}
        }
    }
    let costs = [(clicks, Unit::Click), (credits, Unit::Credit)];
    costs
        .into_iter()
        .filter(|(amount, _)| *amount > 0)
        .collect()
}

fn plain(label: &str, detail: &str) -> Shown {
    Shown {
        label: label.to_owned(),
        detail: detail.to_owned(),
        ..Shown::default()
    }
}

fn standing(standing: Standing, label: &str) -> Shown {
    Shown {
        standing: Some(standing),
        ..plain(label, "")
    }
}

/// The question that picking cards for something comes down to, and how many.
fn pick_question(
    what: &str,
    pick: &Pick,
    decision: &Decision,
    from_asker: &str,
) -> (String, String) {
    let optional = decision.options.contains(&Choice::Pass);
    let mark = if optional { "?" } else { "" };
    let detail = match (pick.at_most, pick.at_least) {
        (1, _) => from_asker.to_owned(),
        (most, least) if most == least => format!("{from_asker} This happens {most} times."),
        (usize::MAX, _) => format!("{from_asker} You may pick any number."),
        (most, _) => format!("{from_asker} You may pick {most} of them."),
    };
    (format!("{what}{mark}"), detail.trim().to_owned())
}

fn describe(view: &View, decision: &Decision, choice: Choice) -> Shown {
    let kind = decision.kind;
    let def = |id| {
        let mut waiting = decision.waiting.iter();
        let waiting = waiting.find(|waiting| waiting.card.id == id);
        let waiting = waiting.map(|waiting| waiting.card.def);
        waiting.or_else(|| find(view, id))
    };
    let title = |card| {
        def(card)
            .map_or("a hidden card", |def| def.title)
            .to_owned()
    };
    // Of an identity, the name before the epithet is enough.
    let own = |card| {
        let title = def(card).map_or("a hidden card", |def| def.title);
        short(title)
    };
    let about = |card: ObjectId, label: String| Shown {
        label,
        card: Some(show::id(card)),
        ..Shown::default()
    };
    match choice {
        Choice::Keep => plain("Keep hand", "Start the game"),
        Choice::Mulligan => plain(
            "Mulligan",
            "Shuffle your grip into your stack and draw 5 new cards. You must keep them.",
        ),
        Choice::EndTurn => standing(Standing::EndTurn, "End turn"),
        Choice::GainCredit => standing(Standing::GainCredit, "Gain 1 credit"),
        Choice::Draw => standing(Standing::Draw, "Draw a card"),
        Choice::RemoveTag => standing(Standing::RemoveTag, "Remove 1 tag"),
        Choice::Play(card) => about(card, format!("Play {}", title(card))),
        Choice::Install {
            card,
            at: Destination::On(ice),
        } => Shown {
            onto: Some(show::id(ice)),
            detail: ice_place(view, ice)
                .map_or_else(String::new, |(ice, place)| format!("On {ice}, {place}")),
            ..about(card, format!("Install {}", title(card)))
        },
        Choice::Install { card, .. } => about(card, format!("Install {}", title(card))),
        Choice::Use { card, ability } => match def(card).and_then(|def| hosts(def, ability)) {
            Some(what) => about(card, format!("Host {what} on {}", title(card))),
            None => Shown {
                detail: def(card).map_or_else(String::new, |def| one_of_two(def, ability)),
                ..about(card, format!("Use {}", own(card)))
            },
        },
        Choice::Prevent(card) => {
            let what = match kind {
                DecisionKind::PreventDamage(kind, _) => {
                    format!("Prevent 1 {} damage", format!("{kind:?}").to_lowercase())
                }
                _ if matches!(threat(decision), Some(Effect::Trace { .. })) => {
                    "Reduce it to 0".to_owned()
                }
                _ => "Prevent it".to_owned(),
            };
            about(card, format!("{what} with {}", title(card)))
        }
        Choice::UsePaid { card, ability } => {
            match def(card).and_then(|def| installs_hosted(def, ability)) {
                Some((what, detail)) => Shown {
                    detail: detail.to_owned(),
                    ..about(card, format!("Install {what} from {}", title(card)))
                },
                None => Shown {
                    detail: def(card).map_or_else(String::new, |def| one_of_two(def, ability)),
                    ..about(card, format!("Use {}", title(card)))
                },
            }
        }
        Choice::Run(server) if kind == DecisionKind::Detour => Shown {
            server: Some(text::server(server)),
            ..plain(&format!("Breach {} instead", text::server(server)), "")
        },
        Choice::Run(server) => Shown {
            server: Some(text::server(server)),
            detail: defences(view, server),
            costs: run_cost(view, server),
            ..plain(&format!("Run {}", text::server(server)), "")
        },
        Choice::Continue => match view.run.as_ref() {
            Some(run) if run.encounter.is_some() => plain("Stay in the encounter", ""),
            Some(run) if run.ice_ahead > 0 => plain(
                "Continue",
                &format!(
                    "Approach the next ice. {} left.",
                    text::pieces(run.ice_ahead)
                ),
            ),
            _ => plain("Continue", "Approach the server and breach it."),
        },
        Choice::JackOut => plain("Jack out", "End the run now, before the next danger."),
        Choice::Pay(cost @ Cost::Suffer(_, damage)) if damage as usize > view.own.hand.len() => {
            let pay = text::sentence(&text::cost(cost));
            plain(&pay, "It would flatline you.")
        }
        Choice::Pay(cost) => plain(&text::sentence(&text::cost(cost)), ""),
        Choice::Access(candidate) => match candidate {
            icebreach_engine::Candidate::Card(card) if def(card).is_none() => Shown {
                detail: advanced(view, card),
                ..about(card, "Access an unrezzed card".to_owned())
            },
            icebreach_engine::Candidate::Card(card) => {
                about(card, format!("Access {}", title(card)))
            }
            icebreach_engine::Candidate::FromHand => {
                plain("Access a card in HQ", "Chosen at random.")
            }
            icebreach_engine::Candidate::FromDeck => plain("Access the next card of R&D", ""),
        },
        Choice::HostInstead { card, on } => Shown {
            detail: "You don't access it.".to_owned(),
            ..about(card, format!("Host {} on {}", title(card), title(on)))
        },
        Choice::Bid(0) => plain("Bid nothing", ""),
        Choice::Bid(credits) => {
            let credits = count(credits as usize, "credit");
            plain(&format!("Bid {credits}"), "")
        }
        Choice::TrashAccessed => plain("Trash it", ""),
        Choice::Steal => plain("Steal it", ""),
        Choice::TrashAccessedWith(card) => plain(
            &format!("Trash it with {}", title(card)),
            &price_of_trashing(def(card)),
        ),
        Choice::Discard(card) if kind == DecisionKind::TrashFromHand => {
            about(card, format!("Trash {}", title(card)))
        }
        Choice::Discard(card) => about(card, format!("Discard {}", title(card))),
        Choice::Option(index) => match decision.asked_by.map(|asked| asked.effect) {
            Some(Effect::OneOf { options, .. }) => {
                plain(&text::option(&options[index].effects, decision.side), "")
            }
            _ => plain(CARRY_ON, ""),
        },
        Choice::Server(server) if kind == DecisionKind::NameServer => Shown {
            server: Some(text::server(server)),
            ..plain(&text::server(server), "")
        },
        Choice::Pass if kind == DecisionKind::NameServer => plain("Choose no server", ""),
        Choice::Target(card) if is_ice(view, card) => {
            let (ice, place) = ice_place(view, card).unwrap_or_default();
            about(card, text::sentence(&format!("{ice}, {place}")))
        }
        Choice::Trigger(card) if decision.options.contains(&Choice::Pass) => {
            about(card, format!("Use {}", own(card)))
        }
        Choice::Trigger(card) => about(card, own(card).to_owned()),
        Choice::Target(card) if def(card).is_none() => {
            let mut servers = view.servers.iter();
            let holds = |server: &&ServerView| server.root.iter().any(|it| it.card.id == card);
            let place = servers.find(holds).map(|server| text::server(server.id));
            Shown {
                detail: advanced(view, card),
                ..about(
                    card,
                    place.map_or("An unrezzed card".to_owned(), |place| {
                        format!("The unrezzed card in {place}")
                    }),
                )
            }
        }
        Choice::Target(card) | Choice::Trash(card) => about(card, title(card)),
        Choice::Pass if kind == DecisionKind::Access => plain(
            "Access nothing more",
            "What is left was installed during this breach.",
        ),
        Choice::Pass if kind == DecisionKind::TrashAccessed && accessing_agenda(view) => {
            plain("Steal it", "")
        }
        Choice::Pass if kind == DecisionKind::TrashAccessed => {
            plain("Don't trash it", "It stays where it is.")
        }
        Choice::Pass if kind == DecisionKind::Pay => {
            let otherwise = otherwise(decision);
            plain("Don't pay", &format!("{}.", text::sentence(&otherwise)))
        }
        Choice::Pass if kind == DecisionKind::Steal => {
            plain("Don't steal it", "It stays where it is.")
        }
        Choice::Pass if kind == DecisionKind::Detour => {
            let server = view.run.as_ref().map(|run| text::server(run.server));
            let server = server.unwrap_or_default();
            plain(&format!("Carry on to {server}"), "")
        }
        Choice::Pass if matches!(kind, DecisionKind::PreventDamage(..)) => {
            plain("Take the damage", "")
        }
        Choice::Pass if kind == DecisionKind::PreventAbility => plain("Let it happen", ""),
        Choice::Pass if kind == DecisionKind::Server => plain("Don't run", ""),
        Choice::Pass if kind == DecisionKind::Play => plain("Don't play one", ""),
        Choice::Pass if kind == DecisionKind::Window => plain("Not now", ""),
        Choice::Pass if attaches(decision).is_some() => plain("Leave it where it is", ""),
        Choice::Pass if kind == DecisionKind::Target => plain("None of them", ""),
        Choice::Name(name) => {
            let named = icebreach_engine::cards::find(name.id());
            plain(named.map_or("", |def| def.title), "")
        }
        Choice::Done if saves_cards(decision) => plain("Save no more", ""),
        Choice::Done if kind == DecisionKind::Target => plain("That's all", ""),
        Choice::Pass if kind == DecisionKind::Trigger => plain("Don't use it", ""),
        Choice::Pass if kind == DecisionKind::Install => plain("Don't install", ""),
        Choice::Pass if looks_at_top(decision) => plain("Leave it there", ""),
        Choice::Pass if kind == DecisionKind::Search => plain("Find nothing", ""),
        _ => plain(CARRY_ON, ""),
    }
}

/// What an option is called that has no better name.
const CARRY_ON: &str = "Carry on";

/// The cards that this action puts on its own card, if it does.
fn hosts(def: &CardDef, ability: usize) -> Option<String> {
    def.abilities[ability].effects().iter().find_map(|effect| {
        let Effect::Pick(pick) = effect else {
            return None;
        };
        (pick.then == Do::Host).then(|| match pick.at_most {
            1 => text::a(&pick.like),
            _ => text::several(&pick.like),
        })
    })
}

/// The card that this ability installs from its own, if it does, and a word on
/// what that costs.
fn installs_hosted(def: &CardDef, ability: usize) -> Option<(String, &'static str)> {
    let effects = def.abilities[ability].effects().iter();
    let installs = effects
        .flat_map(Effect::all)
        .filter_map(|effect| match effect {
            Effect::Install(install) if install.from[..] == [Zone::OnThis] => Some(install),
            _ => None,
        });
    let installs: Vec<_> = installs.collect();
    let what = text::a(&installs.first()?.like);
    let full = installs.iter().all(|install| install.price == Price::Full);
    let detail = if full {
        "You pay its install cost."
    } else {
        "You pay its install cost, which this can lower."
    };
    Some((what, detail))
}

/// What it takes to trash the card being accessed with this one.
fn price_of_trashing(def: Option<&CardDef>) -> String {
    let mut abilities = def.into_iter().flat_map(|def| &def.abilities);
    let found = abilities.find_map(|ability| match ability {
        Ability::TrashAccessed { costs, then, .. } => Some((costs, then)),
        _ => None,
    });
    let Some((costs, then)) = found else {
        return String::new();
    };
    let cost = match costs[..] {
        [Cost::TrashThis] => "It is trashed as well.".to_owned(),
        [Cost::TrashFromHand(cards)] => format!("Trash {} from your grip.", count(cards, "card")),
        _ => {
            let costs: Vec<String> = costs.iter().map(|cost| text::cost(*cost)).collect();
            format!("{}.", text::sentence(&costs.join(" and ")))
        }
    };
    let then = then.iter().map(|effect| match effect {
        Effect::Draw(cards) => format!(" You draw {}.", count(cards.least() as usize, "card")),
        _ => String::new(),
    });
    cost + &then.collect::<String>()
}

fn is_ice(view: &View, id: ObjectId) -> bool {
    let mut ice = view.servers.iter().flat_map(|server| &server.ice);
    ice.any(|ice| ice.card.id == id)
}

/// What happens to a Runner who does not pay.
fn otherwise(decision: &Decision) -> String {
    match decision.asked_by.map(|asked| asked.effect) {
        Some(Effect::UnlessRunnerPays { effects, .. }) => outcome(effects),
        _ => outcome(&[]),
    }
}

/// What it costs to run a server besides the click.
fn run_cost(view: &View, server: ServerId) -> Vec<(u32, Unit)> {
    let mut servers = view.servers.iter();
    let cost = servers
        .find(|it| it.id == server)
        .map_or_else(RunCost::default, |it| it.run_cost);
    let costs = [(cost.clicks, Unit::Click), (cost.credits, Unit::Credit)];
    costs.into_iter().filter(|(cost, _)| *cost > 0).collect()
}

/// The same, or that nothing happens.
fn if_any(effects: &[Effect]) -> String {
    match effects {
        [] => "nothing happens".to_owned(),
        effects => outcome(effects),
    }
}

/// What these come to for the Runner, such as "the run ends".
fn outcome(effects: &[Effect]) -> String {
    match effects {
        [] | [Effect::EndRun] => "the run ends".to_owned(),
        [Effect::Forbid(Duration::Run, Forbidden::StealingAndTrashing)] => {
            "you can't steal or trash the Corp's cards this run".to_owned()
        }
        [Effect::GiveTags(Amount::Fixed(tags))] => {
            format!("you take {}", count(*tags as usize, "tag"))
        }
        [Effect::Damage(kind, Amount::Fixed(amount))] => {
            let kind = match kind {
                DamageKind::Net => "net",
                DamageKind::Meat => "meat",
                DamageKind::Core => "core",
            };
            format!("you take {amount} {kind} damage")
        }
        [effect] if let Some(like) = reading::trashes_from_rig(effect) => {
            format!("the Corp trashes {}", one_of_yours(like))
        }
        [Effect::RemoveBadPublicity(amount)] => {
            format!("the Corp removes {amount} bad publicity")
        }
        [Effect::ClicksNextTurn(Side::Corp, clicks)] => {
            let clicks = count(clicks.unsigned_abs() as usize, "more click");
            format!("the Corp gets {clicks} next turn")
        }
        effects => text::within(&text::subroutine(effects).0),
    }
}

/// Whether the Runner is only shown the top card of their stack.
fn looks_at_top(decision: &Decision) -> bool {
    let effect = decision.asked_by.map(|asked| asked.effect);
    matches!(effect, Some(Effect::TakeFromTop(_)))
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

/// What stands in front of a server, as far as the Runner can tell.
fn defences(view: &View, id: ServerId) -> String {
    let Some(server) = view.servers.iter().find(|server| server.id == id) else {
        return String::new();
    };
    let ServerView { ice, root, .. } = server;
    let ice = text::pieces(ice.len());
    let most = root
        .iter()
        .map(|card| card.counters[Counter::Advancement])
        .max();
    let inside = match most {
        None => String::new(),
        Some(0) => ", 1 card inside".to_owned(),
        Some(1) => ", 1 card advanced once".to_owned(),
        Some(2) => ", 1 card advanced twice".to_owned(),
        Some(times) => format!(", 1 card advanced {times} times"),
    };
    format!("{ice}{inside}")
}

/// How far a card in a server has been advanced, if it has.
fn advanced(view: &View, id: ObjectId) -> String {
    let mut root = view.servers.iter().flat_map(|server| &server.root);
    let counters = root
        .find(|card| card.card.id == id)
        .map_or(0, |card| card.counters[Counter::Advancement]);
    match counters {
        0 => String::new(),
        counters => format!(
            "It has {}.",
            count(counters as usize, "advancement counter")
        ),
    }
}

fn no_ice(view: &View, id: ServerId) -> bool {
    let mut servers = view.servers.iter();
    servers.any(|server| server.id == id && server.ice.is_empty())
}

/// The first part of the name of the card that asks for something.
fn asker(decision: &Decision) -> Option<&'static str> {
    let title = decision.asked_by?.card.def.title;
    title.split(':').next()
}

/// That name as a sentence of its own.
fn from_asker(decision: &Decision) -> String {
    asker(decision).map_or_else(String::new, |card| {
        format!("{}.", card.trim_end_matches(['!', '.']))
    })
}

fn question(game: &Game, view: &View) -> (String, String) {
    let Some(decision) = game.decision() else {
        return Default::default();
    };
    let ask = |title: &str, detail: String| (title.to_owned(), detail);
    let cards = count(view.own.hand.len(), "card");
    let from_asker = || from_asker(decision);
    if let Some(payment) = decision.paying {
        return pay_with_what(payment);
    }
    match decision.kind {
        DecisionKind::Action => (
            match view.own.clicks {
                1 => "Last click".to_owned(),
                clicks => format!("{clicks} clicks left"),
            },
            String::new(),
        ),
        DecisionKind::Mulligan => ask(
            "Your opening grip",
            "Keep it, or take your one mulligan.".to_owned(),
        ),
        DecisionKind::EndTurn => ask(
            "No clicks left",
            "Once you end your turn, nothing can be taken back.".to_owned(),
        ),
        DecisionKind::PreventDamage(kind, damage) => {
            let kind = format!("{kind:?}").to_lowercase();
            ask(
                &format!("Prevent {kind} damage?"),
                format!("You are about to suffer {damage}. Your grip holds {cards}."),
            )
        }
        DecisionKind::PreventAbility => match threat(decision) {
            Some(Effect::EndRun) => ask(
                "Keep the run going?",
                "The Corp is about to end it.".to_owned(),
            ),
            Some(Effect::Trace { base, .. }) => ask(
                "Weaken this trace?",
                format!("Its base strength of {base} would become 0."),
            ),
            _ => ask(
                "Prevent what this ice does?",
                "It has an ability for when you encounter it.".to_owned(),
            ),
        },
        DecisionKind::Name => ask("Name an agenda", from_asker()),
        DecisionKind::MakeRoom if view.installing.is_none() => ask(
            "Not enough memory",
            "Your programs no longer fit. Trash one.".to_owned(),
        ),
        DecisionKind::TrashFromHand => ask("Trash a card", "Choose it from your grip.".to_owned()),
        DecisionKind::MakeRoom => ask(
            "Not enough memory",
            "Trash a program to make room.".to_owned(),
        ),
        DecisionKind::Trigger if decision.options.contains(&Choice::Pass) => {
            ask("Use an ability?", String::new())
        }
        DecisionKind::Trigger => ask("Which ability resolves first?", String::new()),
        DecisionKind::Window if ends_the_corps_turn(game) => ask(
            "The Corp's turn is about to end",
            "You can still use an ability.".to_owned(),
        ),
        DecisionKind::Window if is_between(game, Side::Runner) => {
            ask("Use an ability?", String::new())
        }
        DecisionKind::Window => {
            let damage = plan::encountered(game)
                .iter()
                .flat_map(|effects| effects.iter())
                .any(|effect| matches!(effect, Effect::Damage(..)));
            if damage {
                ask(
                    "Break subroutines?",
                    format!("Your grip holds {cards}. Each point of damage trashes 1 at random."),
                )
            } else {
                ask("Break subroutines?", String::new())
            }
        }
        DecisionKind::JackOut => match view.run.as_ref() {
            Some(run) if run.encounter.is_some() => {
                ask("Jack out?", format!("Your grip holds {cards}."))
            }
            Some(run) if no_ice(view, run.server) => {
                ask("No ice on this server", format!("Your grip holds {cards}."))
            }
            _ => ask("Ice passed", format!("Your grip holds {cards}.")),
        },
        DecisionKind::Server if decision.options.contains(&Choice::Pass) => {
            ask("Make a run?", from_asker())
        }
        DecisionKind::Server => ask("Run which server?", from_asker()),
        DecisionKind::NameServer => ask("Choose a server", from_asker()),
        DecisionKind::Detour => ask(
            "Go to another server?",
            "You are past the ice. It is not too late to change your mind.".to_owned(),
        ),
        DecisionKind::Steal => {
            let agenda = view.accessing.and_then(|card| card.known);
            let title = agenda.map_or("the agenda", |card| card.def.title);
            ask(
                &format!("Steal {title}?"),
                "That comes at a price.".to_owned(),
            )
        }
        DecisionKind::Bid => {
            let detail = match decision.asked_by.map(|asked| asked.effect) {
                Some(Effect::Psi { differ, same }) => format!(
                    "If your bids match, {}. If they differ, {}.",
                    if_any(same),
                    if_any(differ)
                ),
                _ => String::new(),
            };
            ask("Bid credits in secret", detail)
        }
        DecisionKind::Trace { own, other } => {
            let detail = match decision.asked_by.map(|asked| asked.effect) {
                Some(Effect::Trace { then, .. }) => format!(
                    "The trace strength is {other} and your link is {own}. Spend {} to \
                     get away. If you don't, {}.",
                    count(other.saturating_sub(own) as usize, "credit"),
                    outcome(then)
                ),
                _ => String::new(),
            };
            ask("Spend credits on your link strength", detail)
        }
        DecisionKind::Play => ask("Play a card?", from_asker()),
        DecisionKind::Access => ask("Choose a card to access", String::new()),
        DecisionKind::TrashAccessed => {
            let title = view
                .accessing
                .and_then(|card| card.known)
                .map(|card| card.def.title);
            ask(
                title.unwrap_or("A card"),
                if decision.options.contains(&Choice::TrashAccessed) {
                    "Accessed. Pay its trash cost?".to_owned()
                } else {
                    "Accessed. Trash it?".to_owned()
                },
            )
        }
        DecisionKind::Discard => {
            // A Runner who could keep fewer than none has already lost.
            let keep = usize::try_from(view.own.maximum_hand_size).unwrap_or(0);
            ask(
                &format!("Discard down to {keep}"),
                format!(
                    "Choose {} more from your grip.",
                    decision.options.len().saturating_sub(keep)
                ),
            )
        }
        DecisionKind::Pay => {
            let cost = decision.options.iter().find_map(|choice| match choice {
                Choice::Pay(Cost::TakeTags(1)) => Some("Take a tag".to_owned()),
                Choice::Pay(cost @ (Cost::Clicks(1) | Cost::TakeTags(_) | Cost::Suffer(..))) => {
                    Some(text::sentence(&text::cost(*cost)))
                }
                _ => None,
            });
            let pay = cost.unwrap_or_else(|| "Pay".to_owned());
            let detail = match decision.options[..] {
                [Choice::Pay(Cost::Suffer(..)), ..] => {
                    format!("Your grip holds {cards}.")
                }
                _ => String::new(),
            };
            ask(&format!("{pay}, or {}", otherwise(decision)), detail)
        }
        DecisionKind::Install => ask(
            if decision.options.contains(&Choice::Pass) {
                "Install a card?"
            } else {
                "Install which card?"
            },
            asker(decision).map_or_else(String::new, |card| {
                format!("{card} lets you. {}", price_of_installing(decision))
            }),
        ),
        DecisionKind::Search if looks_at_top(decision) => ask(
            "The top card of your stack",
            "You may reveal it and add it to your grip.".to_owned(),
        ),
        DecisionKind::Search => ask(
            "Search your stack",
            "Choose a card to take. Your stack is then shuffled.".to_owned(),
        ),
        DecisionKind::Target if picks_to(decision, Do::Swap) => {
            ask("Swap two pieces of ice", "Choose both of them.".to_owned())
        }
        DecisionKind::Target if picks_to(decision, Do::Host) => {
            match decision.asked_by.map(|asked| asked.effect) {
                Some(Effect::Pick(pick)) if pick.from.contains(&Zone::Deck) => ask(
                    "Host which cards from your stack?",
                    format!("{} You may pick {} of them.", from_asker(), pick.at_most),
                ),
                Some(Effect::Pick(pick)) if matches!(pick.like, Filter::Called(_)) => {
                    ask("Host which copy?", from_asker())
                }
                Some(Effect::Pick(pick)) if pick.at_most == 1 => ask(
                    &format!("Host {}?", text::a(&pick.like)),
                    "It stays faceup there until you install it.".to_owned(),
                ),
                _ => ask(
                    "Host which programs?",
                    "They stay faceup there until you install them.".to_owned(),
                ),
            }
        }
        DecisionKind::Target if attaches(decision) == Some(Which::It) => {
            ask("Move it to which ice?", from_asker())
        }
        DecisionKind::Target if attaches(decision).is_some() && picks_ice(decision) => {
            ask("Move it to which ice?", from_asker())
        }
        DecisionKind::Target if attaches(decision).is_some() => ask(
            asker(decision).map_or("Host it", |_| "Host it on which icebreaker?"),
            asker(decision).map_or_else(String::new, |card| format!("{card} makes it stronger.")),
        ),
        DecisionKind::Target if picks_to(decision, Do::PutOnBottom) => {
            match decision.asked_by.map(|asked| asked.effect) {
                Some(Effect::Pick(pick)) if pick.from.contains(&Zone::LookedAt) => ask(
                    "Add one of these to the bottom of your stack?",
                    "They are the top cards of your stack.".to_owned(),
                ),
                Some(Effect::Pick(pick)) if pick.like == Filter::Program => ask(
                    "Add a program to the bottom of your stack?",
                    "Choose one from your heap.".to_owned(),
                ),
                _ => ask(
                    "Add which card to the bottom of your stack?",
                    "Choose one from your heap.".to_owned(),
                ),
            }
        }
        DecisionKind::Target if picks_to(decision, Do::Derez) => ask(
            "Derez a card",
            "The Corp has to pay for it again.".to_owned(),
        ),
        DecisionKind::Target => match decision.asked_by.map(|asked| asked.effect) {
            Some(Effect::Pick(pick)) => {
                let what = text::sentence(&text::picking(pick, Side::Runner));
                pick_question(&what, pick, decision, &from_asker())
            }
            Some(Effect::TrashUnlessPaid(_, price)) => ask(
                "Save which of these cards?",
                format!(
                    "Each costs you {} to keep.",
                    count(*price as usize, "credit")
                ),
            ),
            _ => ask("Choose a card", from_asker()),
        },
        _ => ask("Choose one", from_asker()),
    }
}

/// What one of the abilities that a player can use on a card does, if it has
/// others to tell it from.
fn one_of_two(def: &CardDef, ability: usize) -> String {
    let others = def.abilities.iter().enumerate();
    let mut others = others.filter(|(index, _)| *index != ability);
    let others =
        others.any(|(_, other)| matches!(other, Ability::Action { .. } | Ability::Paid { .. }));
    match def.abilities.get(ability) {
        Some(Ability::Action { costs, effects, .. } | Ability::Paid { costs, effects, .. })
            if others =>
        {
            let does = text::option(effects, def.side);
            let costs: Vec<String> = costs.iter().map(|cost| text::cost(*cost)).collect();
            if costs.is_empty() {
                format!("{does}.")
            } else {
                let costs = text::sentence(&costs.join(" and "));
                format!("{costs} to {}.", text::within(&does))
            }
        }
        _ => String::new(),
    }
}

/// What a player is asked when they pay with one of several cards.
fn pay_with_what(payment: Payment) -> (String, String) {
    let card = short(payment.card.def.title);
    let card = card.trim_end_matches(['!', '.']);
    let detail = match payment.cost {
        Cost::HostFacedown(_) => format!("It goes on {card} facedown, from your grip."),
        _ => format!("It is part of the price of {card}."),
    };
    (text::pick_to_pay(payment.cost).to_owned(), detail)
}

/// What a card allows the Runner to pay for the one they install.
fn price_of_installing(decision: &Decision) -> String {
    match decision.asked_by.map(|asked| asked.effect) {
        Some(Effect::Install(install)) => match install.price {
            Price::Full => "You pay its cost.".to_owned(),
            Price::Less(less) => format!("You pay {} less.", count(less as usize, "credit")),
            Price::More(more) => format!("You pay {} more.", count(more as usize, "credit")),
            Price::LessEach(of) => format!("You pay 1 credit less for each {}.", text::each_of(of)),
            Price::Free | Price::NoCredits => "You pay nothing.".to_owned(),
        },
        _ => String::new(),
    }
}

/// Which card ends up hosted on the one being picked, if one does.
fn attaches(decision: &Decision) -> Option<Which> {
    match decision.asked_by.map(|asked| asked.effect) {
        Some(Effect::Pick(pick)) => match pick.then {
            Do::Attach(which) => Some(which),
            _ => None,
        },
        _ => None,
    }
}

/// Whether the card being picked is ice.
fn picks_ice(decision: &Decision) -> bool {
    let effect = decision.asked_by.map(|asked| asked.effect);
    matches!(effect, Some(Effect::Pick(pick)) if pick.like == Filter::Ice)
}

/// Whether the Runner is paying to keep cards that are about to be trashed.
fn saves_cards(decision: &Decision) -> bool {
    let effect = decision.asked_by.map(|asked| asked.effect);
    matches!(effect, Some(Effect::TrashUnlessPaid(..)))
}

/// What the Runner is asked whether to prevent.
fn threat(decision: &Decision) -> Option<&'static Effect> {
    decision.waiting.last()?.effects.first()
}

/// Whether this is what happens to the cards being picked.
fn picks_to(decision: &Decision, then: Do) -> bool {
    let effect = decision.asked_by.map(|asked| asked.effect);
    matches!(effect, Some(Effect::Pick(pick)) if pick.then == then)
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
mod tests {
    use std::collections::BTreeMap;
    use std::thread;

    use icebreach_engine::CardType;

    use crate::show::Name;

    use super::*;
    use crate::scenario;
    use icebreach_engine::ability::Constant;
    use icebreach_engine::{Deck, Setup, cards};

    #[test]
    fn what_unbroken_ice_does_is_told_as_it_is_printed() {
        let told = |id: &str, rig: &[Filter]| {
            let def = cards::find(id).expect("it exists");
            let effects: Vec<&Effect> = def.subroutines().flatten().collect();
            losses(&effects, |like| rig.contains(like) || *like == Filter::Any)
        };
        let line = |line: &str| vec![line.to_owned()];
        assert_eq!(
            told("ansel_1_0", &[]),
            (line("The Corp trashes one of your cards."), false)
        );
        assert_eq!(
            told("ballista", &[Filter::Program]),
            (
                line("The Corp trashes one of your programs or ends the run."),
                false
            )
        );
        assert_eq!(told("ballista", &[]), (vec![], true));
        // The Corp picks how much to draw, which ends nothing.
        assert_eq!(told("vampyronassa", &[]), (vec![], false));
        // Two that do the same are told once.
        assert_eq!(
            told("bloop", &[Filter::Program]).0.len(),
            1,
            "both of its trashes are of programs"
        );
    }

    #[test]
    fn what_happens_otherwise_is_told_as_it_is_printed() {
        let run = Effect::Forbid(Duration::Run, Forbidden::StealingAndTrashing);
        assert!(outcome(&[run]).contains("steal or trash"));
        let scoring = outcome(&[Effect::Forbid(Duration::Turn, Forbidden::Scoring)]);
        assert!(!scoring.contains("steal"), "{scoring}");
        let kind = DamageKind::Net;
        let two = Effect::Damage(kind, Amount::Fixed(2));
        assert_eq!(outcome(&[two]), "you take 2 net damage");
        let each = Amount::Each(1, icebreach_engine::ability::Count::Icebreakers);
        let each = outcome(&[Effect::Damage(kind, each)]);
        assert!(!each.contains('0'), "{each}");
    }

    #[test]
    fn a_region_takes_the_place_of_another_and_of_nothing_else() {
        let def = |id: &str| cards::find(id).expect("it exists");
        let mut view = scenario::start().view(Side::Corp);
        let hq = view.servers.iter_mut().find(|it| it.id == ServerId::Hq);
        let hq = hq.expect("there is always an HQ");
        let ice = hq.ice.first().copied();
        let ice = ice.or_else(|| view.servers.iter().flat_map(|it| &it.ice).next().copied());
        let mut there = ice.expect("something is installed");
        there.card = SeenCard::from(Card {
            def: def("mahkota_langit_grid"),
            ..view.own.identity
        });
        view.servers[0].root.push(there);
        let at = view.servers[0].id;
        let gone = |id| as_corp::replaced(&view, at, def(id)).map(|old| old.id);
        assert_eq!(gone("tranquility_home_grid"), Some("mahkota_langit_grid"));
        assert_eq!(gone("manegarm_skunkworks"), None);
    }

    /// A turn with ice to run at: Brân 1.0 behind Karunā on Server 1.
    fn midgame() -> Session {
        Session::from_game(scenario::start(), Side::Runner, Opponent::Corp)
    }

    fn position(session: &Session, label: &str) -> usize {
        let mut options = session.options.iter();
        let found = options.position(|o| o.shown.label == label);
        found.unwrap_or_else(|| panic!("{label} is not on offer"))
    }

    fn pick(session: &mut Session, label: &str) -> Vec<Beat> {
        session.choose(position(session, label))
    }

    /// Plays to the end with random picks, and checks every option on the way.
    fn play(session: &mut Session, random: u64) -> WinReason {
        play_telling(session, random, &mut |_| ())
    }

    fn play_telling(
        session: &mut Session,
        mut random: u64,
        tell: &mut dyn FnMut(&Session),
    ) -> WinReason {
        let mut picks = 0;
        while !session.options.is_empty() {
            tell(session);
            for offer in &session.options {
                let Shown { label, detail, .. } = &offer.shown;
                let raw = |text: &str| {
                    let named = cards::all().iter().map(|def| def.title);
                    let odd = named.filter(|title| title.contains(['{', '(']));
                    let text = odd.fold(text.to_owned(), |text, title| text.replace(title, ""));
                    // The Corp is never told about itself as someone else.
                    let wrong = [
                        "the Corp",
                        "The Corp",
                        "your grip",
                        "your stack",
                        "your heap",
                    ];
                    let wrong = |text: &str| wrong.iter().any(|wrong| text.contains(wrong));
                    text.contains(['{', '('])
                        || text.contains("hidden card")
                        || session.you == Side::Corp && wrong(&text)
                };
                assert!(
                    label != CARRY_ON && !raw(label) && !raw(detail),
                    "{:?} reads as {label:?}, {detail:?} at {:?}",
                    offer.choices,
                    session.game.decision()
                );
            }
            for (index, offer) in session.options.iter().enumerate() {
                let looks = |offer: &Offer| format!("{:?}", offer.shown);
                let mut before = session.options[..index].iter();
                if let Some(twin) = before.find(|twin| looks(twin) == looks(offer)) {
                    assert!(
                        is_about_copies(&twin.choices, &offer.choices),
                        "{:?} and {:?} both read as {:?}",
                        twin.choices,
                        offer.choices,
                        offer.shown
                    );
                }
            }
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            let option = usize::try_from(random % session.options.len() as u64).expect("small");
            session.choose(option);
            picks += 1;
            assert!(picks < 6_000, "the game goes on for ever");
        }
        session.game.outcome().expect("nothing left to do").reason
    }

    /// Whether these do the same, but for which copy of a card it is with.
    fn is_about_copies(one: &[Choice], other: &[Choice]) -> bool {
        let without_ids = |choices: &[Choice]| {
            let text = format!("{choices:?}");
            let parts = text.split("ObjectId(").map(|part| {
                let id = part.find(|letter: char| !letter.is_ascii_digit());
                part[id.unwrap_or(0)..].to_owned()
            });
            parts.collect::<Vec<_>>()
        };
        without_ids(one) == without_ids(other)
    }

    #[test]
    fn every_game_ends_and_every_option_reads_as_words() {
        thread::scope(|scope| {
            for matchups in Matchup::ALL.chunks(10) {
                scope.spawn(move || {
                    for matchup in matchups {
                        for seed in 1..=30 {
                            for you in [Side::Runner, Side::Corp] {
                                let setup = matchup.setup(seed);
                                play(&mut Session::simple(setup, you), seed * 7_919);
                            }
                        }
                    }
                });
            }
        });
    }

    /// Any cards at all, so that every one of them gets to be read.
    fn anything(random: &mut u64) -> Setup {
        let mut next = |among: usize| {
            *random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
            usize::try_from((*random >> 33) % among as u64).expect("small")
        };
        let mut deck = |side: Side| {
            let is_identity = |def: &CardDef| matches!(def.card_type, CardType::Identity { .. });
            let all = || cards::all().iter().filter(move |def| def.side == side);
            let identities: Vec<_> = all().filter(|c| is_identity(c) && !c.back).collect();
            let others: Vec<_> = all().filter(|def| !is_identity(def)).collect();
            let deck = Deck::new(identities[next(identities.len())].id);
            (0..18).fold(deck, |deck, _| deck.with(others[next(others.len())].id, 3))
        };
        Setup {
            corp: deck(Side::Corp),
            runner: deck(Side::Runner),
            points_to_win: 7,
            seed: 1,
        }
    }

    #[test]
    fn whatever_cannot_be_used_says_why() {
        let mut told = BTreeMap::new();
        for seed in 1..=300 {
            let mut random = seed * 7_919;
            let (game, _) = Game::new(anything(&mut random)).expect("they can be played");
            let you = if seed % 2 == 0 {
                Side::Corp
            } else {
                Side::Runner
            };
            let mut session = Session::from_game(game, you, Opponent::simple(you));
            play_telling(&mut session, random, &mut |session| {
                let view = session.game.view(you);
                for id in own_cards(&view) {
                    let card = show::id(id);
                    let offered = session.options.iter().any(|it| it.shown.is_about(&card));
                    let why = session.why_not(&card);
                    assert_eq!(why.is_none(), offered, "{:?}", find(&view, id));
                    if let Some(why) = why {
                        let name = find(&view, id).expect("theirs").id;
                        told.entry((format!("{you:?}"), why)).or_insert(name);
                    }
                }
                let theirs = view.in_servers().chain(&view.rig);
                for card in theirs.filter_map(|it| it.card.known) {
                    if let Some(why) = session.why_not(&show::id(card.id)) {
                        told.entry((format!("{you:?}"), why)).or_insert(card.def.id);
                    }
                }
                for server in &view.servers {
                    if let Some(why) = session.why_no_run(&text::server(server.id)) {
                        told.entry((format!("{you:?}"), why)).or_insert("a run");
                    }
                }
            });
        }
        for ((you, why), name) in told {
            println!("{you} {name}: {why}");
        }
    }

    #[test]
    fn every_card_reads_as_words() {
        let mut prompts = std::collections::BTreeSet::new();
        for seed in 1..=800 {
            let mut random = seed * 7_919;
            let (game, _) = Game::new(anything(&mut random)).expect("they can be played");
            let you = if seed % 2 == 0 {
                Side::Corp
            } else {
                Side::Runner
            };
            let mut session = Session::from_game(game, you, Opponent::simple(you));
            play_telling(&mut session, random, &mut |session| {
                let decision = session.game.decision().expect("something to pick");
                let (title, detail) = session.asks.clone();
                let labels = session.options.iter().take(3);
                let labels: Vec<_> = labels.map(|offer| offer.shown.label.clone()).collect();
                let asker = decision.asked_by.map(|asked| asked.card.def.id);
                if prompts.insert((format!("{you:?} {:?}", decision.kind), asker, title.clone())) {
                    println!(
                        "{you:?} {:?} {asker:?} | {title} | {detail} | {labels:?}",
                        decision.kind
                    );
                }
            });
        }
    }

    /// Being allowed to stop is no reason to stop for them: Game Over asks which
    /// cards to save.
    #[test]
    fn nobody_stops_picking_cards_for_the_player() {
        let mut asked = std::collections::BTreeSet::new();
        for seed in 1..=200 {
            let mut random = seed * 7_919;
            let (mut game, _) = Game::new(anything(&mut random)).expect("they can be played");
            while let Some(decision) = game.decision() {
                let may_stop = decision.kind == DecisionKind::Target
                    && decision.options.len() > 1
                    && decision.options.contains(&Choice::Done);
                if may_stop {
                    assert_ne!(
                        obvious(&game),
                        Some(Choice::Done),
                        "{:?}",
                        decision.asked_by
                    );
                    asked.insert(format!("{:?}", decision.side));
                }
                random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
                let option = (random >> 33) % decision.options.len() as u64;
                let choice = decision.options[usize::try_from(option).expect("small")];
                game.choose(choice).expect("on offer");
            }
        }
        assert_eq!(asked.len(), 2);
    }

    #[test]
    fn a_runner_who_never_runs_loses_to_scored_agendas() {
        let scored = (1..=10).filter(|seed| {
            let mut session = Session::new(*seed);
            while !session.options.is_empty() {
                let mut options = session.options.iter();
                let calm = ["Gain 1 credit", "End turn"];
                let calm = options.position(|o| calm.contains(&&*o.shown.label));
                session.choose(calm.unwrap_or(0));
            }
            let outcome = session.game.outcome().expect("it ended");
            (outcome.winner, outcome.reason) == (Side::Corp, WinReason::AgendaPoints)
        });
        assert!(scored.count() >= 9);
    }

    /// Plays a game with random picks and returns what each beat was about:
    /// its kind and first card, and what it said.
    fn random_game(matchup: Matchup, seed: u64) -> Vec<(BeatKind, Name, String)> {
        let mut session = Session::between(matchup, seed);
        let mut random = seed * 7_919;
        let mut log = Vec::new();
        while !session.options.is_empty() {
            random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
            let option = usize::try_from((random >> 33) % session.options.len() as u64);
            for beat in session.choose(option.expect("small")) {
                let card = beat.cards.first().unwrap_or(&"");
                log.push((beat.kind, *card, beat.say));
            }
        }
        log
    }

    fn needs_every_central(def: &CardDef) -> bool {
        let needs =
            |constant: &Constant| matches!(constant, Constant::PlayOnlyIf(Condition::All(_)));
        def.constants().any(needs)
    }

    /// A card the Corp never gets to use, whatever the deck, is one it does not
    /// know how to play.
    #[test]
    fn both_sides_get_to_use_all_their_cards() {
        let mut uses = BTreeMap::new();
        let logs = thread::scope(|scope| {
            let games = Matchup::ALL.chunks(9).map(|matchups| {
                scope.spawn(move || {
                    let log = |matchup| (1..=60).flat_map(move |seed| random_game(matchup, seed));
                    let logs = matchups.iter().map(|m| (*m, log(*m).collect::<Vec<_>>()));
                    logs.collect::<Vec<_>>()
                })
            });
            let games: Vec<_> = games.collect();
            let logs = games
                .into_iter()
                .map(|games| games.join().expect("they are played"));
            logs.flatten().collect::<Vec<_>>()
        });
        for (matchup, log) in logs {
            for def in matchup.cards() {
                let wanted = match def.card_type {
                    CardType::Identity { .. } => continue,
                    // It does its work face down.
                    _ if reading::is_trap(def) => continue,
                    // Nobody gets into all three central servers in one turn
                    // by picking at random.
                    _ if needs_every_central(def) => continue,
                    CardType::Agenda { .. } => BeatKind::Scored,
                    CardType::Asset { .. } | CardType::Upgrade { .. } | CardType::Ice { .. } => {
                        BeatKind::Rezzed
                    }
                    CardType::Event | CardType::Operation { .. } => BeatKind::Played,
                    _ => BeatKind::Installed,
                };
                let used = |(kind, card, _): &&(BeatKind, Name, String)| {
                    *kind == wanted && *card == def.id
                };
                let times = log.iter().filter(used).count();
                println!("{matchup} {} {times}", def.id);
                *uses.entry(def.id).or_insert(0) += times;
            }
        }
        let unused = uses.into_iter().filter(|(_, times)| *times == 0);
        let unused: Vec<_> = unused.map(|(card, _)| card).collect();
        assert!(unused.is_empty(), "never used: {unused:?}");
    }

    /// Counters, purges and searches reach the player too.
    #[test]
    fn what_cards_do_is_told() {
        let games = |matchup| (1..=60).flat_map(move |seed| random_game(matchup, seed));
        let log: Vec<_> = games(Matchup::ANARCH_AGAINST_WEYLAND)
            .chain(games(Matchup::CRIMINAL_AGAINST_NBN))
            .chain(games(Matchup::SHAPER_AGAINST_HAAS_BIOROID))
            .collect();
        for wanted in [
            (BeatKind::Found, "hedge_fund"),
            (BeatKind::Purged, ""),
            (BeatKind::VirusPlaced, "botulus"),
            (BeatKind::VirusSpent, "botulus"),
            (BeatKind::VirusPlaced, "fermenter"),
            (BeatKind::VirusPlaced, "leech"),
            (BeatKind::VirusSpent, "leech"),
            (BeatKind::VirusPlaced, "conduit"),
            (BeatKind::VirusPlaced, "tranquilizer"),
            (BeatKind::StrengthLost, ""),
        ] {
            let times = log
                .iter()
                .filter(|(kind, card, _)| (*kind, *card) == wanted);
            let times = times.count();
            assert!(times > 0, "{wanted:?} never happened");
        }
        assert!(log.iter().any(|(_, _, say)| say.contains("meat damage")));
    }

    #[test]
    fn central_servers_lie_in_the_order_players_know() {
        let servers = midgame().scene().board.servers;
        let names: Vec<_> = servers.iter().map(|server| &*server.name).collect();
        assert_eq!(names[..3], ["Archives", "R&D", "HQ"]);
        assert!(servers[3..].iter().all(|server| server.remote));
    }

    /// Once nothing is left to spend the encounter is over at once, and that
    /// must not hide the option.
    #[test]
    fn whatever_breaks_the_last_subroutine_is_offered() {
        let mut met = 0;
        for seed in 1..=120 {
            let mut session = Session::between(Matchup::ANARCH_AGAINST_WEYLAND, seed);
            let mut random = seed * 7_919;
            while !session.options.is_empty() {
                if breaks_all_at_once(&session.game) {
                    let mut offers = session.options.iter();
                    let all = |o: &Offer| {
                        o.shown
                            .breaks
                            .as_ref()
                            .is_some_and(|b| b.iter().all(|b| *b))
                    };
                    assert!(offers.any(all), "seed {seed}: {:?}", session.options);
                    met += 1;
                }
                random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
                let len = session.options.len() as u64;
                session.choose(usize::try_from((random >> 33) % len).expect("small"));
            }
        }
        assert!(met > 20, "only met {met} times");
    }

    /// Whether using one ability now would break all that is unbroken.
    fn breaks_all_at_once(game: &Game) -> bool {
        let run = game.view(Side::Runner).run;
        let Some(encounter) = run.and_then(|run| run.encounter) else {
            return false;
        };
        let left = encounter.broken.iter().filter(|broken| !**broken).count();
        let options = game.decision().map_or(&[][..], |d| &d.options);
        let mut paid = options
            .iter()
            .filter(|c| matches!(c, Choice::UsePaid { .. }));
        paid.any(|choice| {
            let events = game.clone().choose(*choice).expect("on offer");
            let broken = |e: &&Event| matches!(e, Event::SubroutineBroken { .. });
            left > 0 && events.iter().filter(broken).count() == left
        })
    }

    #[test]
    fn a_saved_game_carries_on_from_the_same_place() {
        let mut session = Session::new(5);
        for _ in 0..12 {
            session.choose(0);
        }
        let saved = serde_json::to_string(&session.replay()).expect("plain data");
        let resumed = Session::resume(
            serde_json::from_str(&saved).expect("just saved"),
            Side::Runner,
        );
        let scene = |session: &Session| {
            let mut scene = session.scene();
            // Only choices made since resuming can be taken back.
            scene.can_undo = false;
            serde_json::to_string(&scene).expect("plain data")
        };
        assert_eq!(scene(&session), scene(&resumed.expect("same rules")));
    }

    #[test]
    fn the_turn_waits_for_the_player_to_end_it() {
        let mut session = midgame();
        for _ in 0..4 {
            pick(&mut session, "Gain 1 credit");
        }
        assert_eq!(session.options.len(), 1);
        assert!(session.scene().yours() && session.scene().can_undo);
        let beats = pick(&mut session, "End turn");
        assert!(
            beats
                .iter()
                .any(|beat| beat.kind == BeatKind::Turn && !beat.runner)
        );
        assert!(!session.scene().can_undo);
    }

    /// [5.6.1b]: the window before the turn formally begins.
    #[test]
    fn the_corp_rezzes_assets_in_time_to_be_paid_that_turn() {
        let rezzed_first = (1..200).find_map(|seed| {
            let mut session = Session::new(seed);
            pick(&mut session, "Keep hand");
            for _ in 0..30 {
                let calm = ["Gain 1 credit", "End turn"];
                let option = session
                    .options
                    .iter()
                    .position(|o| calm.contains(&&*o.shown.label))
                    .unwrap_or(0);
                let beats = session.choose(option);
                let at = |wanted: &dyn Fn(&Beat) -> bool| beats.iter().position(wanted);
                let nico = |beat: &Beat| beat.cards == ["nico_campaign"];
                let rezzed = at(&|beat| beat.kind == BeatKind::Rezzed && nico(beat));
                if let Some(rezzed) = rezzed {
                    let turn = at(&|beat| beat.kind == BeatKind::Turn && !beat.runner);
                    let paid = at(&|beat| beat.kind == BeatKind::CreditsGained && nico(beat));
                    return Some((rezzed, turn, paid));
                }
            }
            None
        });
        let (rezzed, turn, paid) = rezzed_first.expect("some game has Nico Campaign");
        assert!(Some(rezzed) < turn && turn < paid);
    }

    #[test]
    fn the_corp_is_told_what_its_ice_would_cost_the_runner() {
        let mut told = Vec::new();
        for seed in 1..=40 {
            let mut session = Session::simple(Matchup::STARTER.setup(seed), Side::Corp);
            play_telling(&mut session, seed * 7_919, &mut |session| {
                let (title, detail) = session.asks.clone();
                let decision = session.game.decision();
                let window = decision.is_some_and(|it| it.kind == DecisionKind::Window);
                if window && title.starts_with("Rez ") {
                    told.push(detail);
                }
            });
        }
        assert!(told.iter().all(|detail| detail.contains("The Runner has ")));
        for some in [
            "Cleaver can break it for ",
            "They can\u{2019}t break all of it now.",
        ] {
            assert!(
                told.iter().any(|detail| detail.starts_with(some)),
                "{told:?}"
            );
        }
    }

    /// Plays a game at random that stops at every window, and looks at each.
    fn at_every_window(matchup: Matchup, seed: u64, you: Side, look: &mut dyn FnMut(&Session)) {
        let mut session = Session::simple(matchup.setup(seed), you);
        session.stop_at_every_window(true);
        play_telling(&mut session, seed * 7_919, &mut |session| {
            let mut decision = session.game.decision().into_iter();
            if decision.any(|it| it.kind == DecisionKind::Window) {
                look(session);
            }
        });
    }

    #[test]
    fn the_price_on_a_card_is_what_it_costs_to_rez_now() {
        let (mut seen, mut changed) = (0, 0);
        for (seed, matchup) in (1..).zip(Matchup::ALL) {
            at_every_window(matchup, seed, Side::Corp, &mut |session| {
                let view = session.game.view(Side::Corp);
                let board = show::board(&view);
                let pieces = board.servers.iter().flat_map(|server| {
                    let ice = server.ice.iter().map(|ice| (&ice.id, ice.rez));
                    ice.chain(server.root.iter().map(|card| (&card.id, card.rez)))
                });
                let prices: BTreeMap<_, _> = pieces.collect();
                for offer in &session.options {
                    let [Choice::Rez(card)] = offer.choices[..] else {
                        continue;
                    };
                    let mut costs = offer.shown.costs.iter();
                    let paid = costs.find(|(_, unit)| *unit == Unit::Credit);
                    let paid = paid.map_or(0, |(credits, _)| *credits);
                    let title = &offer.shown.label;
                    assert_eq!(prices[&show::id(card)], Some(paid), "{title} in {matchup}");
                    seen += 1;
                    changed += u32::from(find(&view, card).is_some_and(|def| def.cost != paid));
                }
            });
        }
        assert!(seen > 0 && changed > 0, "{changed} of {seen}");
    }

    #[test]
    fn a_question_about_a_window_fits_what_can_be_done_in_it() {
        let mut asked = BTreeMap::new();
        for (seed, matchup) in (1..).zip(Matchup::ALL) {
            at_every_window(matchup, seed, Side::Runner, &mut |session| {
                let view = session.game.view(Side::Runner);
                let (title, _) = session.asks.clone();
                *asked.entry(title.clone()).or_insert(0) += 1;
                if title == "The Corp's turn is about to end" {
                    assert_eq!((view.active, view.opponent.clicks), (Side::Corp, 0));
                }
            });
            at_every_window(matchup, seed, Side::Corp, &mut |session| {
                let (title, _) = session.asks.clone();
                if title.starts_with("Rez ") {
                    let mut labels = session.options.iter().map(|offer| &offer.shown.label);
                    let wanted = title.trim_end_matches('?');
                    assert!(labels.any(|label| label == wanted), "{title}");
                }
            });
        }
        assert!(asked.contains_key("Use an ability?"), "{asked:?}");
    }

    #[test]
    fn the_forecast_prices_only_ice_the_runner_can_see() {
        let mut session = midgame();
        assert!(session.forecast("Server 1").is_empty());
        for label in ["Run Server 1", "Let them fire", "Jack out"] {
            pick(&mut session, label);
        }
        // Karunā is face up now, and nothing in the rig breaks a sentry.
        let tolls = session.forecast("Server 1");
        assert_eq!(tolls.len(), 1);
        assert!(tolls[0].costs.is_none());
    }

    #[test]
    fn a_way_to_break_ice_says_which_cards_it_uses() {
        let mut session = midgame();
        for label in [
            "Run Server 1",
            "Let them fire",
            "Stay in the encounter",
            "Continue",
        ] {
            pick(&mut session, label);
        }
        let scene = session.scene();
        let cleaver = scene.rig.iter().find(|card| card.name == "cleaver");
        let cleaver = &cleaver.expect("it is installed").id;
        let options = scene.prompt.expect("the ice can be broken").options;
        let going_on: Vec<_> = options.iter().filter(|option| option.goes_on).collect();
        assert_eq!(going_on.len(), 1);
        assert_eq!(going_on[0].label, "Let them fire");
        assert!(options.iter().any(|option| option.with.contains(cleaver)));
        for option in &options {
            // This ice can also be broken with clicks, which uses no card.
            let uses = option.detail.contains("Cleaver");
            assert_eq!(option.with.contains(cleaver), uses, "{option:?}");
            let in_rig = |id: &String| scene.rig.iter().any(|card| card.id == *id);
            assert!(option.with.iter().all(in_rig), "{option:?}");
        }
    }

    #[test]
    fn a_saved_game_goes_on_as_if_it_had_never_been_away() {
        let effort = Effort {
            games: 1,
            rounds: 1,
            turns: 1,
            threads: 1,
            misjudges: 0.0,
            narrows: true,
        };
        for (number, matchup) in Matchup::ALL.into_iter().enumerate().step_by(5) {
            let mut session = Session::thinking(matchup.setup(number as u64), Side::Runner, effort);
            let mut random = number as u64 + 1;
            let mut choose = |sessions: &mut [&mut Session]| {
                random = random
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1);
                let options = sessions[0].options.len().max(1);
                for session in sessions {
                    session.choose((random >> 33) as usize % options);
                }
            };
            for _ in 0..40 {
                let before = session.clone();
                choose(&mut [&mut session]);
                if session.is_over() {
                    session = before;
                    break;
                }
            }
            let looks = |session: &Session| {
                let scene = Scene {
                    can_undo: false,
                    ..session.scene()
                };
                serde_json::to_string(&scene).expect("plain data")
            };
            // What the opponent knows of the player's deck.
            let remembers = |session: &Session| {
                let Opponent::Thinking(thinker) = &session.opponent else {
                    unreachable!("it thinks ahead");
                };
                let all = icebreach_engine::cards::all().iter();
                let seen = all.map(|def| (def.id, thinker.memory().most_seen(def)));
                seen.filter(|(_, copies)| *copies > 0).collect::<Vec<_>>()
            };
            let text = serde_json::to_string(&session.save()).expect("plain data");
            let saved = serde_json::from_str(&text).expect("it was just written");
            let mut restored = Session::restore(saved, effort).expect("nothing has changed");
            assert_eq!(restored.save(), session.save(), "{matchup}");
            assert_eq!(remembers(&restored), remembers(&session), "{matchup}");
            assert!(!remembers(&session).is_empty(), "{matchup}");
            for _ in 0..6 {
                assert_eq!(looks(&restored), looks(&session), "{matchup}");
                choose(&mut [&mut session, &mut restored]);
            }
        }
    }

    #[test]
    fn a_game_that_plays_out_differently_is_not_picked_up() {
        let saved = Session::between(Matchup::STARTER, 4).save();
        let effort = Effort::default();
        let other_seed = Saved {
            stands: Session::between(Matchup::STARTER, 5).save().stands,
            ..saved.clone()
        };
        let refused = Session::restore(other_seed, effort).map(|_| ());
        assert_eq!(refused, Err(RestoreError::Changed));
        let mut old = saved;
        old.replay.rules = "old".to_owned();
        let refused = Session::restore(old, effort).map(|_| ());
        assert!(matches!(refused, Err(RestoreError::Replay(_))));
    }

    #[test]
    fn undo_goes_back_to_the_same_choices() {
        let mut session = midgame();
        let before = serde_json::to_string(&session.scene().prompt).expect("plain data");
        pick(&mut session, "Gain 1 credit");
        assert!(session.undo() && !session.undo());
        let after = serde_json::to_string(&session.scene().prompt).expect("plain data");
        assert_eq!(before, after);
    }

    #[test]
    fn a_run_shows_only_ice_still_faced_and_says_what_breaking_costs() {
        let (mut passed, mut lost) = (0, 0);
        for (number, matchup) in Matchup::ALL.into_iter().take(8).enumerate() {
            let mut session = Session::between(matchup, number as u64);
            play_telling(&mut session, 11 * number as u64 + 5, &mut |session| {
                let scene = session.scene();
                if scene
                    .prompt
                    .is_some_and(|prompt| prompt.title == "Ice passed")
                {
                    passed += 1;
                    assert!(
                        scene
                            .run
                            .is_some_and(|run| !run.at_ice && run.ice.is_none())
                    );
                }
                for offer in &session.options {
                    let shown = &offer.shown;
                    if shown.breaks.is_some()
                        && shown.costs.iter().any(|cost| cost.1 == Unit::Click)
                    {
                        lost += 1;
                        assert!(shown.detail.contains("Lose "), "{}", shown.detail);
                    }
                }
            });
        }
        assert!(passed > 0 && lost > 0, "{passed} passed, {lost} lost");
    }

    /// Every way to drop every card, in random games, does what it says without
    /// asking where, and is a single step to take back.
    #[test]
    fn dropping_a_card_answers_where_it_goes() {
        let (mut on_cards, mut anywhere, mut runs) = (0, 0, 0);
        for (number, matchup) in Matchup::ALL.into_iter().enumerate() {
            let mut session = Session::between(matchup, number as u64);
            let mut random = 7 * number as u64 + 1;
            for _ in 0..60 {
                let held = show::hand(&session.game.view(Side::Runner));
                for landing in held.iter().flat_map(|card| session.landings(&card.id)) {
                    let mut after = session.clone();
                    let steps = after.undo.len();
                    after.choose_onto(landing.option, landing.on.as_deref(), &mut |_| ());
                    assert!(after.undo.is_empty() || after.undo.len() == steps + 1);
                    if landing.on.is_some() {
                        on_cards += 1;
                        continue;
                    }
                    anywhere += 1;
                    // One that makes a run asks for the server on the table.
                    let asked = after.scene().prompt;
                    if let Some(asked) = asked.filter(|asked| asked.kind == DecisionKind::Server) {
                        runs += 1;
                        let servers = asked.options.iter().filter(|o| o.server.is_some());
                        assert!(servers.count() > 0, "{} runs nowhere", landing.does);
                    }
                }
                if session.options.is_empty() {
                    break;
                }
                random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
                let option = (random >> 33) % session.options.len() as u64;
                session.choose(usize::try_from(option).expect("small"));
            }
        }
        assert!(
            on_cards > 20 && anywhere > 100 && runs > 50,
            "{on_cards} on cards, {anywhere} anywhere, {runs} to make a run"
        );
    }

    #[test]
    fn cards_in_hand_show_what_they_cost_now() {
        let session = midgame();
        let cost = |label: &str| {
            session.options[position(&session, label)]
                .shown
                .costs
                .clone()
        };
        assert_eq!(
            cost("Install Carmen"),
            [(1, Unit::Click), (5, Unit::Credit)]
        );
        assert_eq!(
            cost("Play Overclock"),
            [(1, Unit::Click), (1, Unit::Credit)]
        );
        assert_eq!(cost("Run Server 1"), [(1, Unit::Click)]);
    }

    #[test]
    fn a_successful_run_makes_carmen_cheaper() {
        let mut session = midgame();
        pick(&mut session, "Run Archives");
        while !session
            .options
            .iter()
            .any(|o| o.shown.label == "Install Carmen")
        {
            session.choose(0);
        }
        let carmen = position(&session, "Install Carmen");
        let costs = &session.options[carmen].shown.costs;
        assert_eq!(costs, &[(1, Unit::Click), (3, Unit::Credit)]);
    }
}
