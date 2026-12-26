//! Learning the game by playing it: short positions with one new idea each, a
//! goal, and a word about whatever the player can do next.

use icebreach_engine::{DecisionKind, Destination, Game, ServerId, Side, cards};

use crate::decks::{Matchup, Players};
use crate::script::{Move, follow};
use crate::session::Session;
use crate::show::{Scene, Shown, Standing};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beside {
    /// The server with this name.
    Server(&'static str),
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

/// What there is to say about a lesson.
struct Info {
    word: &'static str,
    title: &'static str,
    about: &'static str,
    more: &'static str,
    cards: [&'static str; 3],
    side: Side,
    /// How it goes, if it can be taken yet.
    plan: Option<Plan>,
}

/// What there is to a lesson that can be taken.
struct Plan {
    goal: &'static str,
    /// What the player has to know before anything else.
    about: &'static str,
    /// Where it begins.
    start: fn() -> Option<Game>,
    /// What to say, for as long as the goal has not been reached.
    step: fn(&Scene) -> Option<Step>,
    /// What the player has learned, once it has.
    learned: fn(&Scene) -> Option<Hint>,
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
            Self::FirstRun => &FIRST_RUN,
            Self::Ice => &ICE,
            Self::RightBreaker => &RIGHT_BREAKER,
            Self::Danger => &DANGER,
            Self::WhereToRun => &WHERE_TO_RUN,
            Self::BuildAndScore => &BUILD_AND_SCORE,
            Self::BluffAndDefend => &BLUFF_AND_DEFEND,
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

    /// A few of the cards it is about.
    #[must_use]
    pub const fn cards(self) -> [&'static str; 3] {
        self.info().cards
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

    const fn plan(self) -> Option<&'static Plan> {
        self.info().plan.as_ref()
    }

    /// Whether it can be taken yet.
    #[must_use]
    pub const fn is_ready(self) -> bool {
        self.plan().is_some()
    }

    /// The one after it, if that can be taken yet.
    #[must_use]
    pub fn next(self) -> Option<Self> {
        let next = Self::ALL.get(self.number()).copied();
        next.filter(|lesson| lesson.is_ready())
    }

    /// Begins it, if it can be taken yet.
    #[must_use]
    pub fn start(self) -> Option<Session> {
        let game = (self.plan()?.start)().expect("a lesson's deal follows its script");
        Some(Session::against_nobody(&game, self.side()))
    }

    /// What the player has to do, and what they have to know for it.
    #[must_use]
    pub fn goal(self) -> Option<(&'static str, &'static str)> {
        self.plan().map(|plan| (plan.goal, plan.about))
    }

    /// What to say to the player now, if there is anything.
    #[must_use]
    pub fn step(self, scene: &Scene) -> Option<Step> {
        if self.learned(scene).is_some() {
            return None;
        }
        (self.plan()?.step)(scene)
    }

    /// What the player has learned, once they have reached the goal.
    #[must_use]
    pub fn learned(self, scene: &Scene) -> Option<Hint> {
        (self.plan()?.learned)(scene)
    }
}

fn hint(title: impl Into<String>, text: impl Into<String>) -> Hint {
    Hint {
        title: title.into(),
        text: text.into(),
    }
}

static FIRST_RUN: Info = Info {
    word: "first-run",
    title: "Your first run",
    about: "Run a server, access a card, steal an agenda",
    more: "The Corp has installed an agenda and left it unprotected. Run on it \
           and steal it before anyone notices.",
    cards: ["superconducting_hub", "offworld_office", "send_a_message"],
    side: Side::Runner,
    plan: Some(STEAL_IT),
};

static ICE: Info = Info {
    word: "ice",
    title: "Ice",
    about: "Rezzing, subroutines and your first icebreaker",
    more: "The Corp protects its servers with ice. See what it does to you, then \
           install an icebreaker and pay your way through.",
    cards: ["palisade", "cleaver", "whitespace"],
    side: Side::Runner,
    plan: None,
};

static RIGHT_BREAKER: Info = Info {
    word: "right-breaker",
    title: "The right breaker",
    about: "Barriers, code gates and sentries",
    more: "Most icebreakers beat one kind of ice. Look at what protects the server, \
           install the one that matches and raise its strength.",
    cards: ["cleaver", "unity", "carmen"],
    side: Side::Runner,
    plan: None,
};

static DANGER: Info = Info {
    word: "danger",
    title: "Danger",
    about: "Damage, traps and when to jack out",
    more: "Some cards hurt you. Your grip is all that keeps you alive, so learn \
           what to be afraid of and when to jack out.",
    cards: ["urtica_cipher", "karuna", "diviner"],
    side: Side::Runner,
    plan: None,
};

static WHERE_TO_RUN: Info = Info {
    word: "where-to-run",
    title: "Where to run",
    about: "HQ, R&D or a remote server: win a short game",
    more: "Agendas can be in HQ, in R&D or in a remote server. Work out where they \
           are and win from two points away.",
    cards: ["jailbreak", "red_team", "overclock"],
    side: Side::Runner,
    plan: None,
};

static BUILD_AND_SCORE: Info = Info {
    word: "build-and-score",
    title: "Build and score",
    about: "Install, advance and score an agenda",
    more: "Take the other side. Build a remote server, protect it, and advance an \
           agenda in it until you can score.",
    cards: ["offworld_office", "seamless_launch", "hedge_fund"],
    side: Side::Corp,
    plan: None,
};

static BLUFF_AND_DEFEND: Info = Info {
    word: "bluff-and-defend",
    title: "Bluff and defend",
    about: "Place ice, set a trap, stop the Runner",
    more: "The Runner can\u{2019}t see what you install. Make them pay for the wrong \
           guess.",
    cards: ["urtica_cipher", "manegarm_skunkworks", "tithe"],
    side: Side::Corp,
    plan: None,
};

/// The agenda to steal in the first lesson, and where it is.
const PRIZE: &str = "superconducting_hub";
const REMOTE: &str = "Server 1";

const STEAL_IT: Plan = Plan {
    goal: "Steal the agenda in Server 1",
    about: "The Corp wins by scoring agendas. You win by stealing them.",
    start: || {
        let mut setup = Matchup::STARTER.setup(1);
        // Nothing but the one agenda can be stolen for a long time.
        setup.corp = setup.corp.topped(&[
            "palisade",
            "whitespace",
            PRIZE,
            "hedge_fund",
            "government_subsidy",
            "hedge_fund",
            "seamless_launch",
            "tithe",
            "hedge_fund",
            "karuna",
            "government_subsidy",
            "diviner",
            "palisade",
        ]);
        setup.runner = setup.runner.topped(&[
            "sure_gamble",
            "cleaver",
            "smartware_distributor",
            "creative_commission",
            "telework_contract",
        ]);
        let (mut game, _) = Game::new(setup).ok()?;
        follow(
            &mut game,
            &[
                Move::Install("palisade", Destination::Server(ServerId::Hq)),
                Move::Install("whitespace", Destination::Server(ServerId::Rd)),
                Move::Install(PRIZE, Destination::NewRemote),
            ],
        )?;
        Some(game)
    },
    step: |scene| {
        let prompt = scene.prompt.as_ref()?;
        if let Some(run) = &scene.run {
            if prompt.kind != DecisionKind::JackOut {
                return None;
            }
            let hint = if run.server == REMOTE {
                hint(
                    "Breach the server",
                    "Nothing is in your way. Continue to get in and access the card there. \
                     If it is an agenda, you steal it.",
                )
            } else {
                hint(
                    "The agenda is here",
                    format!(
                        "You are running on {}. Have a look, or jack out and run on {REMOTE}.",
                        run.server
                    ),
                )
            };
            return Some(Step {
                beside: Beside::Server(REMOTE),
                hints: vec![hint],
            });
        }
        let can_run = |option: &Shown| option.server.as_deref() == Some(REMOTE);
        if prompt.options.iter().any(can_run) {
            return Some(Step {
                beside: Beside::Server(REMOTE),
                hints: vec![
                    hint(
                        "Run on this server",
                        "The Corp hides its agendas in servers. It left no ice in front of \
                         this one. Click it to run.",
                    ),
                    hint(
                        "A run costs 1 [click]",
                        "You get four clicks each turn, for runs and everything else.",
                    ),
                ],
            });
        }
        let mut options = prompt.options.iter();
        let ends = options.any(|option| option.standing == Some(Standing::EndTurn));
        (ends && scene.clicks == 0).then(|| Step {
            beside: Beside::EndTurn,
            hints: vec![hint(
                "You are out of clicks",
                "End your turn. You get four new ones when the Corp is done.",
            )],
        })
    },
    learned: |scene| {
        let stolen = scene.stolen.iter().find(|name| **name == PRIZE)?;
        let title = cards::find(stolen)?.title;
        Some(hint(
            "You stole an agenda",
            format!(
                "{title} is worth 1 agenda point. Get to {} before the Corp does and you win.",
                scene.points_to_win
            ),
        ))
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(session: &Session) -> Vec<String> {
        let prompt = session.scene().prompt;
        let options = prompt.map_or_else(Vec::new, |prompt| prompt.options);
        options.into_iter().map(|option| option.label).collect()
    }

    fn pick(session: &mut Session, label: &str) {
        let all = labels(session);
        let number = all.iter().position(|other| other == label);
        session.choose(number.unwrap_or_else(|| panic!("{label} is not in {all:?}")));
    }

    #[test]
    fn every_lesson_can_be_told_apart_and_has_real_cards() {
        for (i, lesson) in Lesson::ALL.into_iter().enumerate() {
            assert_eq!(lesson.number(), i + 1);
            assert_eq!(Lesson::named(lesson.word()), Some(lesson));
            assert!(
                lesson
                    .cards()
                    .iter()
                    .all(|card| cards::find(card).is_some())
            );
            assert_eq!(lesson.start().is_some(), lesson.is_ready());
            assert_eq!(lesson.goal().is_some(), lesson.is_ready());
        }
    }

    #[test]
    fn the_first_lesson_ends_with_the_agenda_stolen() {
        let lesson = Lesson::FirstRun;
        let mut session = lesson.start().expect("it can be taken");
        let scene = session.scene();
        assert!(scene.yours() && scene.clicks == 4 && scene.credits == 5);
        assert_eq!(scene.hand.len(), 5);
        assert!(
            session.log().shown().next().is_some(),
            "the Corp's turn is told"
        );
        let step = lesson.step(&scene).expect("there is something to say");
        assert_eq!((step.beside, step.hints.len()), (Beside::Server(REMOTE), 2));
        assert!(lesson.learned(&scene).is_none());
        pick(&mut session, "Run Server 1");
        let step = lesson.step(&session.scene()).expect("there still is");
        assert_eq!(step.hints[0].title, "Breach the server");
        pick(&mut session, "Continue");
        let scene = session.scene();
        assert!(lesson.step(&scene).is_none());
        let learned = lesson.learned(&scene).expect("the agenda was stolen");
        assert!(
            learned
                .text
                .contains("Superconducting Hub is worth 1 agenda point")
        );
        assert_eq!((scene.points, scene.points_to_win), (1, 6));
    }

    #[test]
    fn the_first_lesson_waits_for_a_player_who_does_something_else() {
        let lesson = Lesson::FirstRun;
        let mut session = lesson.start().expect("it can be taken");
        for _ in 0..4 {
            pick(&mut session, "Gain 1 credit");
        }
        let step = lesson
            .step(&session.scene())
            .expect("there is something to say");
        assert_eq!(step.beside, Beside::EndTurn);
        pick(&mut session, "End turn");
        // Running on the wrong servers steals nothing and says where to go.
        for (server, credits) in [("Run HQ", 9), ("Run R&D", 9), ("Run Archives", 9)] {
            pick(&mut session, server);
            let step = lesson
                .step(&session.scene())
                .expect("there is something to say");
            assert_eq!(step.hints[0].title, "The agenda is here", "{server}");
            while session.scene().run.is_some() {
                session.choose(0);
            }
            let scene = session.scene();
            assert_eq!((scene.points, scene.credits), (0, credits), "{server}");
        }
        for _ in 0..5 {
            while !labels(&session).iter().any(|label| label == "End turn") {
                session.choose(0);
            }
            pick(&mut session, "End turn");
        }
        let scene = session.scene();
        assert!(scene.board.points == 0 && lesson.step(&scene).is_some());
        pick(&mut session, "Run Server 1");
        pick(&mut session, "Continue");
        assert!(lesson.learned(&session.scene()).is_some());
    }

    #[test]
    fn a_player_who_must_discard_is_not_told_to_end_the_turn() {
        let lesson = Lesson::FirstRun;
        let mut session = lesson.start().expect("it can be taken");
        for _ in 0..4 {
            pick(&mut session, "Draw a card");
        }
        pick(&mut session, "End turn");
        let scene = session.scene();
        let asked = scene.prompt.as_ref().map(|prompt| prompt.kind);
        assert_eq!(asked, Some(DecisionKind::Discard));
        assert_eq!(lesson.step(&scene), None);
    }
}
