//! Learning the game by playing it: short positions with one new idea each, a
//! goal, and a word about whatever the player can do next.

use icebreach_engine::{Choice, Game, Side};

use crate::decks::{Matchup, Players};
use crate::script::{Move, follow};
use crate::session::Session;
use crate::show::{CardShown, Prompt, Scene, ServerShown, Standing};

mod bluff_and_defend;
mod build_and_score;
mod danger;
mod first_run;
mod ice;
mod right_breaker;
mod where_to_run;

/// One of the lessons, in the order they are best taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lesson {
    /// Stealing an agenda from an unprotected server.
    FirstRun,
    /// Getting past ice.
    Ice,
    /// Which icebreaker beats which ice.
    RightBreaker,
    /// What can hurt the Runner.
    Danger,
    /// Where agendas are likely to be.
    WhereToRun,
    /// Scoring as the Corp.
    BuildAndScore,
    /// Keeping the Runner out.
    BluffAndDefend,
}

/// What to say to the player now, and what it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// What it is about.
    pub beside: Beside,
    /// One under the other.
    pub hints: Vec<Hint>,
}

/// Something on the table that hints stand next to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Beside {
    /// The server with this name.
    Server(String),
    /// This card, by what names it on the table.
    Card(String),
    /// The player's own deck.
    Deck,
    /// The player's credits.
    Credits,
    /// The key that ends the turn.
    EndTurn,
}

/// A few words of help.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    /// What it says first. `[click]` stands for the symbol.
    pub title: String,
    /// The rest of it.
    pub text: String,
}

/// How a lesson went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Whether the player reached the goal.
    pub learned: bool,
    /// What there is to say about it.
    pub says: Hint,
}

/// What there is to say about a lesson.
struct Info {
    word: &'static str,
    title: &'static str,
    about: &'static str,
    more: &'static str,
    side: Side,
    goal: &'static str,
    /// What the player has to know before anything else.
    first: &'static str,
    /// Both decks, from the top.
    corp: &'static [&'static str],
    runner: &'static [&'static str],
    /// How the game goes until the player takes over.
    before: &'static [Move],
    /// What the other side does from then on.
    other: fn(&Game) -> Choice,
    /// What to say while the player can do something and it is not over.
    step: fn(&Scene, &Prompt) -> Option<Step>,
    /// What there is to say once it is over.
    outcome: fn(&Scene) -> Option<Outcome>,
}

impl Lesson {
    /// All of them.
    pub const ALL: [Self; 7] = [
        Self::FirstRun,
        Self::Ice,
        Self::RightBreaker,
        Self::Danger,
        Self::WhereToRun,
        Self::BuildAndScore,
        Self::BluffAndDefend,
    ];

    const fn info(self) -> &'static Info {
        match self {
            Self::FirstRun => &first_run::INFO,
            Self::Ice => &ice::INFO,
            Self::RightBreaker => &right_breaker::INFO,
            Self::Danger => &danger::INFO,
            Self::WhereToRun => &where_to_run::INFO,
            Self::BuildAndScore => &build_and_score::INFO,
            Self::BluffAndDefend => &bluff_and_defend::INFO,
        }
    }

    /// What it is called in files.
    #[must_use]
    pub const fn word(self) -> &'static str {
        self.info().word
    }

    /// The lesson that is called this.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|lesson| lesson.word() == word)
    }

    /// Which one it is, counted from 1.
    #[must_use]
    pub const fn number(self) -> usize {
        self as usize + 1
    }

    /// Its name.
    #[must_use]
    pub const fn title(self) -> &'static str {
        self.info().title
    }

    /// What it is about, in a few words.
    #[must_use]
    pub const fn about(self) -> &'static str {
        self.info().about
    }

    /// What the player will do in it.
    #[must_use]
    pub const fn more(self) -> &'static str {
        self.info().more
    }

    /// The side the player learns to play.
    #[must_use]
    pub const fn side(self) -> Side {
        self.info().side
    }

    /// The decks it is played with.
    #[must_use]
    pub fn players() -> Players {
        Matchup::STARTER.players()
    }

    /// The one after it.
    #[must_use]
    pub fn next(self) -> Option<Self> {
        Self::ALL.get(self.number()).copied()
    }

    /// Whether the player knows enough for a game of their own after it.
    #[must_use]
    pub const fn leads_to_a_game(self) -> bool {
        matches!(self, Self::WhereToRun | Self::BluffAndDefend)
    }

    /// Begins it.
    #[must_use]
    pub fn start(self) -> Session {
        let info = self.info();
        let game = info.deal().expect("a lesson's deal follows its script");
        Session::scripted(&game, info.side, info.other)
    }

    /// What the player has to do, and what they have to know for it.
    #[must_use]
    pub const fn goal(self) -> (&'static str, &'static str) {
        (self.info().goal, self.info().first)
    }

    /// What to say to the player now, if there is anything.
    #[must_use]
    pub fn step(self, scene: &Scene) -> Option<Step> {
        let prompt = scene.prompt.as_ref()?;
        if self.outcome(scene).is_some() {
            return None;
        }
        (self.info().step)(scene, prompt).or_else(|| {
            let mut options = prompt.options.iter();
            let ends = options.any(|option| option.standing == Some(Standing::EndTurn));
            ends.then(|| end_of_turn(scene))
        })
    }

    /// How it went, once it is over.
    #[must_use]
    pub fn outcome(self, scene: &Scene) -> Option<Outcome> {
        (self.info().outcome)(scene).or_else(|| {
            let ending = scene.ending.as_ref()?;
            Some(failed(ending.title, &ending.detail))
        })
    }
}

impl Info {
    fn deal(&self) -> Option<Game> {
        let mut setup = Matchup::STARTER.setup(1);
        setup.corp = setup.corp.topped(self.corp);
        setup.runner = setup.runner.topped(self.runner);
        let (mut game, _) = Game::new(setup).ok()?;
        follow(&mut game, self.before)?;
        Some(game)
    }
}

fn hint(title: impl Into<String>, text: impl Into<String>) -> Hint {
    Hint {
        title: title.into(),
        text: text.into(),
    }
}

fn learned(title: &str, text: impl Into<String>) -> Outcome {
    Outcome {
        learned: true,
        says: hint(title, text),
    }
}

fn failed(title: &str, text: &str) -> Outcome {
    Outcome {
        learned: false,
        says: hint(
            title,
            format!("{text} Take the lesson again to try something else."),
        ),
    }
}

fn end_of_turn(scene: &Scene) -> Step {
    let other = match scene.you {
        Side::Runner => "End your turn. You get four new ones when the Corp is done.",
        Side::Corp => "End your turn. You get three new ones when the Runner is done.",
    };
    tip(Beside::EndTurn, "You are out of clicks", other)
}

fn tip(beside: Beside, title: &str, text: impl Into<String>) -> Step {
    Step {
        beside,
        hints: vec![hint(title, text)],
    }
}

/// Says this about a server.
fn at(server: &str, title: &str, text: impl Into<String>) -> Option<Step> {
    Some(tip(Beside::Server(server.to_owned()), title, text))
}

/// Says this about a card in the player's hand, if they can use it now.
fn holding(scene: &Scene, card: &str, title: &str, text: impl Into<String>) -> Option<Step> {
    let options = &scene.prompt.as_ref()?.options;
    let usable = |held: &&CardShown| options.iter().any(|option| option.is_about(&held.id));
    let mut hand = scene.hand.iter().filter(usable);
    let card = hand.find(|held| held.name == card)?;
    Some(tip(Beside::Card(card.id.clone()), title, text))
}

/// Tells the player to take credits, for this.
fn earn(text: impl Into<String>) -> Option<Step> {
    Some(tip(Beside::Credits, "Take credits", text))
}

/// Tells the Runner to play Sure Gamble if they can, and to take credits if not.
fn raise(scene: &Scene, gamble: impl Into<String>, otherwise: impl Into<String>) -> Option<Step> {
    holding(scene, "sure_gamble", "Get money first", gamble).or_else(|| earn(otherwise))
}

/// What the Corp needs credits for once an agenda is installed.
fn earn_to_advance() -> Option<Step> {
    earn("Advancing costs a credit too. Click your credits to gain 1.")
}

/// Where the counters of Seamless Launch go.
fn onto_the_agenda(server: &str) -> Option<Step> {
    at(
        server,
        "Put them on the agenda",
        "Click Offworld Office. The counters do nothing for ice.",
    )
}

fn server<'a>(scene: &'a Scene, name: &str) -> Option<&'a ServerShown> {
    let mut servers = scene.board.servers.iter();
    servers.find(|server| server.name == name)
}

/// Whether the Runner has this installed.
fn installed(scene: &Scene, card: &str) -> bool {
    scene.rig.iter().any(|it| it.name == card)
}

/// Whether something that begins like this is on offer.
fn offers(prompt: &Prompt, start: &str) -> bool {
    let mut options = prompt.options.iter();
    options.any(|option| option.label.starts_with(start))
}

/// Whether the player can break any subroutine now.
fn can_break(prompt: &Prompt) -> bool {
    let mut breaks = prompt
        .options
        .iter()
        .filter_map(|option| option.breaks.as_ref());
    breaks.any(|broken| broken.contains(&true))
}

#[cfg(test)]
mod tests {
    use icebreach_engine::DecisionKind;

    use super::*;

    /// Picks the first option that begins like each of these, and returns how
    /// things stand after that.
    fn play(session: &mut Session, words: &[&str]) -> Scene {
        for start in words {
            let prompt = session.scene().prompt.expect("the player is asked");
            let mut options = prompt.options.iter();
            let number = options.position(|option| option.label.starts_with(start));
            session.choose(number.unwrap_or_else(|| panic!("no {start} in {:?}", prompt.options)));
        }
        session.scene()
    }

    /// The titles of what is said now.
    fn said(lesson: Lesson, scene: &Scene) -> Vec<String> {
        let hints = lesson.step(scene).map_or_else(Vec::new, |step| step.hints);
        hints.into_iter().map(|hint| hint.title).collect()
    }

    /// Plays a lesson through, checking what is said before each of these.
    fn follow(lesson: Lesson, path: &[(&str, &str)]) -> Outcome {
        let mut session = lesson.start();
        for (title, pick) in path {
            let scene = session.scene();
            assert_eq!(
                said(lesson, &scene).first().map_or("", String::as_str),
                *title
            );
            assert_eq!(lesson.outcome(&scene), None, "before {pick}");
            play(&mut session, &[pick]);
        }
        let scene = session.scene();
        assert_eq!(lesson.step(&scene), None);
        lesson.outcome(&scene).expect("it is over")
    }

    #[test]
    fn every_lesson_can_be_told_apart_and_begins() {
        for (i, lesson) in Lesson::ALL.into_iter().enumerate() {
            assert_eq!(lesson.number(), i + 1);
            assert_eq!(Lesson::named(lesson.word()), Some(lesson));
            let scene = lesson.start().scene();
            assert_eq!(scene.you, lesson.side());
            assert!(scene.yours() && lesson.step(&scene).is_some(), "{lesson:?}");
            assert_eq!(lesson.outcome(&scene), None);
        }
    }

    #[test]
    fn the_first_lesson_ends_with_the_agenda_stolen() {
        let path = [
            ("Run on this server", "Run Server 1"),
            ("Breach the server", "Continue"),
        ];
        assert!(follow(Lesson::FirstRun, &path).learned);
    }

    #[test]
    fn the_first_lesson_waits_for_a_player_who_does_something_else() {
        let lesson = Lesson::FirstRun;
        let mut session = lesson.start();
        let scene = play(&mut session, &["Gain 1 credit"; 4]);
        assert_eq!(said(lesson, &scene), ["You are out of clicks"]);
        play(&mut session, &["End turn"]);
        // Running on the wrong servers steals nothing and says where to go.
        for server in ["Run HQ", "Run R&D", "Run Archives"] {
            let scene = play(&mut session, &[server]);
            assert_eq!(said(lesson, &scene), ["The agenda is here"], "{server}");
            while session.scene().run.is_some() {
                session.choose(0);
            }
            let scene = session.scene();
            assert_eq!((scene.points, scene.credits), (0, 9), "{server}");
        }
        play(&mut session, &["Gain 1 credit", "End turn"]);
        for _ in 0..4 {
            play(&mut session, &["Gain 1 credit"; 4]);
            play(&mut session, &["End turn"]);
        }
        let scene = play(&mut session, &["Run Server 1", "Continue"]);
        assert!(
            lesson
                .outcome(&scene)
                .is_some_and(|outcome| outcome.learned)
        );
    }

    #[test]
    fn a_player_who_must_discard_is_not_told_to_end_the_turn() {
        let lesson = Lesson::FirstRun;
        let mut session = lesson.start();
        play(&mut session, &["Draw a card"; 4]);
        let scene = play(&mut session, &["End turn"]);
        let asked = scene.prompt.as_ref().map(|prompt| prompt.kind);
        assert_eq!(asked, Some(DecisionKind::Discard));
        assert_eq!(lesson.step(&scene), None);
    }

    #[test]
    fn ice_stops_the_runner_until_they_have_an_icebreaker() {
        let path = [
            ("Something protects this server", "Run Server 1"),
            ("Get money first", "Play Sure Gamble"),
            ("Install an icebreaker", "Install Cleaver"),
            ("Run again", "Run Server 1"),
            ("Break the subroutine", "Break the subroutine"),
            ("You are past the ice", "Continue"),
        ];
        assert!(follow(Lesson::Ice, &path).learned);
    }

    #[test]
    fn a_runner_with_too_few_credits_is_told_to_take_some() {
        let lesson = Lesson::Ice;
        let mut session = lesson.start();
        let scene = play(&mut session, &["Install Cleaver"]);
        assert_eq!(said(lesson, &scene), ["Something protects this server"]);
        let scene = play(&mut session, &["Run Server 1"]);
        assert_eq!(said(lesson, &scene), ["You can\u{2019}t pay for it"]);
        let scene = play(&mut session, &["Let"]);
        assert_eq!(said(lesson, &scene), ["Take credits"]);
        let scene = play(&mut session, &["Gain 1 credit"]);
        assert_eq!(said(lesson, &scene), ["Run again"]);
    }

    #[test]
    fn each_kind_of_ice_takes_its_own_icebreaker() {
        let path = [
            ("Which one breaks a code gate?", "Install Unity"),
            ("Run on it", "Run Server 1"),
            ("Break the code gate", "Break both"),
            ("One more piece of ice", "Continue"),
            ("This one is a barrier", "Break"),
            ("You are past the ice", "Continue"),
        ];
        assert!(follow(Lesson::RightBreaker, &path).learned);
    }

    const INTO_THE_TRAP: [(&str, &str); 3] = [
        ("Agenda or trap?", "Run Server 1"),
        ("Can you afford to look?", "Continue"),
        ("", "Don"),
    ];

    #[test]
    fn a_careful_runner_survives_the_trap_and_the_sentry() {
        let mut path = INTO_THE_TRAP.to_vec();
        path.extend([
            ("Draw before you run", "Draw a card"),
            ("Draw before you run", "Draw a card"),
            ("Draw before you run", "Draw a card"),
            ("You are out of clicks", "End turn"),
            ("Now try this one", "Run Server 2"),
            ("You can take 2 more", "Stay"),
            ("You are past the ice", "Continue"),
        ]);
        assert!(follow(Lesson::Danger, &path).learned);
    }

    #[test]
    fn a_careless_one_is_flatlined() {
        let mut path = INTO_THE_TRAP.to_vec();
        path.extend([
            ("Draw before you run", "Run Server 2"),
            ("Jack out!", "Stay"),
        ]);
        let outcome = follow(Lesson::Danger, &path);
        assert!(!outcome.learned);
        assert_eq!(outcome.says.title, "You were flatlined");
    }

    #[test]
    fn the_short_game_can_be_won() {
        let lesson = Lesson::WhereToRun;
        let mut session = lesson.start();
        let scene = session.scene();
        assert_eq!((scene.points, scene.points_to_win), (4, 6));
        assert_eq!(said(lesson, &scene), ["Where are the agendas?"]);
        // The agenda is one of two cards in HQ. Trashing the other leaves it.
        let through = ["Run HQ", "Break", "Continue"];
        let scene = play(&mut session, &through);
        assert!(scene.prompt.is_some_and(|it| it.title == "Nico Campaign"));
        play(&mut session, &["Trash it"]);
        let scene = play(&mut session, &through);
        let outcome = lesson.outcome(&scene).expect("it is over");
        assert!(outcome.learned && scene.points >= 6);
    }

    #[test]
    fn an_agenda_is_scored_behind_ice() {
        let path = [
            ("Start with money", "Play Hedge Fund"),
            (
                "Build a remote server",
                "Install Palisade protecting a new server",
            ),
            (
                "Install the agenda behind it",
                "Install Offworld Office in Server 1",
            ),
            ("You are out of clicks", "End turn"),
            ("The Runner is here. Rez your ice", "Rez Palisade"),
            ("Two for the price of one", "Play Seamless Launch"),
            ("Put them on the agenda", "Offworld Office"),
            ("Advance the agenda", "Advance Offworld Office"),
            ("Advance the agenda", "Advance Offworld Office"),
            ("Score it", "Score Offworld Office"),
        ];
        assert!(follow(Lesson::BuildAndScore, &path).learned);
    }

    #[test]
    fn an_agenda_without_ice_is_stolen() {
        let mut session = Lesson::BuildAndScore.start();
        let bare = "Install Offworld Office in a new server";
        let scene = play(&mut session, &["Play Hedge Fund", bare]);
        assert_eq!(said(Lesson::BuildAndScore, &scene), ["Protect the server"]);
        let mut session = Lesson::BuildAndScore.start();
        let mut scene = play(
            &mut session,
            &[bare, "Gain 1 credit", "Gain 1 credit", "End turn"],
        );
        if scene.run.is_some() {
            scene = play(&mut session, &["Let them in"]);
        }
        let outcome = Lesson::BuildAndScore.outcome(&scene).expect("it is over");
        assert_eq!((outcome.learned, scene.points), (false, 2));
    }

    #[test]
    fn a_trap_draws_the_runner_away_from_the_agenda() {
        let path = [
            ("Install the agenda", "Install Offworld Office in Server 1"),
            ("Set a trap", "Install Urtica Cipher in a new server"),
            ("Make it look like an agenda", "Advance Urtica Cipher"),
            ("You are out of clicks", "End turn"),
            ("They took the bait", "Let them in"),
            ("Now finish it", "Play Seamless Launch"),
            ("Put them on the agenda", "Offworld Office"),
            ("Advance the agenda", "Advance Offworld Office"),
            ("Advance the agenda", "Advance Offworld Office"),
            ("Score it", "Score Offworld Office"),
        ];
        assert!(follow(Lesson::BluffAndDefend, &path).learned);
    }

    #[test]
    fn an_agenda_that_looks_like_one_is_stolen() {
        let lesson = Lesson::BluffAndDefend;
        let mut session = lesson.start();
        let advance = "Advance Offworld Office";
        let mut scene = play(
            &mut session,
            &[
                "Install Offworld Office in Server 1",
                advance,
                advance,
                "End turn",
            ],
        );
        while lesson.outcome(&scene).is_none() && scene.run.is_some() {
            assert_eq!(said(lesson, &scene).len(), 1);
            scene = play(&mut session, &["Let them"]);
        }
        let outcome = lesson.outcome(&scene).expect("it is over");
        assert_eq!(outcome.says.title, "The Runner stole it");
    }
}
