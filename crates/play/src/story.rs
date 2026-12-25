//! What there is to say about a game once it is over: how likely the player was
//! to win after every turn, who got which agendas, which turn decided it, and
//! what became of everyone's credits.

use icebreach_engine::{Card, DamageKind, Event, Game, Replay, Side, WinReason};

use crate::log::Log;
use crate::money::{Ledger, Money};
use crate::net::{self, Net, Position};
use crate::show::list;
use crate::text::{self, count};

/// A finished game, turn by turn.
#[derive(Clone, Debug, PartialEq)]
pub struct Story {
    /// Whether the player won.
    pub won: bool,
    /// How it was won, in a sentence, if there is more to say than
    /// [`Ending`](crate::show::Ending) does.
    pub how: Option<String>,
    /// How likely the player was to win when the first turn began, from 0 to 1.
    pub start: f32,
    /// Every turn. The Corp's and the Runner's after it count as one, because
    /// things always look better for whoever just had theirs.
    pub turns: Vec<Turn>,
    /// Which of those did the most for whoever won.
    pub decided: usize,
    /// The player's agenda points and their opponent's.
    pub points: (u32, u32),
    /// How many each of them needed.
    pub points_to_win: (u32, u32),
    /// The player's credits over the whole game, and their opponent's.
    pub money: (Money, Money),
    /// Everything that happened, with every card named.
    pub log: Log,
}

/// A turn of the Corp, and the Runner's that came after it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Turn {
    /// How likely the player was to win once it was over, from 0 to 1.
    pub chance: f32,
    /// Agenda points the player got during it, and their opponent.
    pub points: (i32, i32),
    /// How many credits the player had once it was over, and their opponent.
    pub credits: (u32, u32),
    /// The most important things that happened, in words.
    pub what: String,
}

impl Story {
    /// Plays a finished game again and takes note of every turn. `None` if it is
    /// not over, or was played under other rules.
    ///
    /// How likely someone was to win is what the network the Corp goes by makes
    /// of it, with every card on the table for it to see.
    #[must_use]
    pub fn of(replay: Replay, you: Side, net: &Net) -> Option<Self> {
        let log = Log::revealed(replay.clone(), you).ok()?;
        let story = Self::of_runner(replay, net)?;
        let story = match you {
            Side::Runner => story,
            Side::Corp => story.turned_round(),
        };
        Some(Self { log, ..story })
    }

    /// The same game as the Corp would tell it.
    fn turned_round(self) -> Self {
        let told = |text: &str| text::told_to(Side::Corp, text);
        let other_way = |(yours, theirs)| (theirs, yours);
        let turn = |turn: Turn| Turn {
            chance: 1.0 - turn.chance,
            points: (turn.points.1, turn.points.0),
            credits: other_way(turn.credits),
            what: told(&turn.what),
        };
        Self {
            won: !self.won,
            how: self.how.map(|how| told(&how)),
            start: 1.0 - self.start,
            turns: self.turns.into_iter().map(turn).collect(),
            decided: self.decided,
            points: other_way(self.points),
            points_to_win: other_way(self.points_to_win),
            money: (self.money.1, self.money.0),
            log: self.log,
        }
    }

    /// The game as the Runner would tell it.
    fn of_runner(replay: Replay, net: &Net) -> Option<Self> {
        let decks = net::decks(&replay.setup);
        let chance = |game: &Game| 1.0 - net.chance(&Position::new(game), &decks);
        let (game, _) = Game::new(replay.setup).ok()?;
        // Nothing here has to be taken back.
        let mut game = game.clone();
        let view = game.view(Side::Runner);
        let mut ledger = Ledger::new(view.own.credits, view.opponent.credits);
        let mut start = None;
        let mut turns: Vec<Turn> = Vec::new();
        let mut now = Notes::default();
        let mut last_damage = None;
        for choice in replay.choices {
            for event in game.choose(choice).ok()? {
                ledger.take(&event);
                match &event {
                    Event::TurnBegan { side, .. } => {
                        now.yours = *side == Side::Runner;
                        if now.yours {
                            continue;
                        }
                        let chance = chance(&game);
                        if start.is_none() {
                            start = Some(chance);
                        } else {
                            turns.push(std::mem::take(&mut now).end(chance, ledger.left()));
                        }
                    }
                    Event::Damaged {
                        kind,
                        amount,
                        cards,
                    } => {
                        last_damage = Some((damage(*kind, *amount), cards.len()));
                        now.take(&event);
                    }
                    _ => now.take(&event),
                }
            }
        }
        let outcome = game.outcome()?;
        let won = outcome.winner == Side::Runner;
        turns.push(now.end(if won { 1.0 } else { 0.0 }, ledger.left()));
        let start = start?;
        let view = game.view(Side::Runner);
        let points = (view.own.points, view.opponent.points);
        let how = match outcome.reason {
            WinReason::AgendaPoints => {
                let (who, points) = if won {
                    ("You", points.0)
                } else {
                    ("The Corp", points.1)
                };
                let turns = count(turns.len(), "turn");
                Some(format!("{who} got {points} agenda points in {turns}."))
            }
            WinReason::Flatlined if view.own.maximum_hand_size >= 0 => {
                last_damage.map(|(damage, held)| {
                    let held = match held {
                        0 => "no cards".to_owned(),
                        held => count(held, "card"),
                    };
                    format!("You took {damage} with {held} in your grip.")
                })
            }
            _ => None,
        };
        Some(Self {
            won,
            how,
            start,
            decided: decided(start, &turns, won),
            turns,
            points,
            points_to_win: (view.own.points_to_win, view.opponent.points_to_win),
            money: ledger.end(),
            log: Log::default(),
        })
    }

    /// How likely the player was to win at the start and after every turn.
    pub fn chances(&self) -> impl Iterator<Item = f32> {
        std::iter::once(self.start).chain(self.turns.iter().map(|turn| turn.chance))
    }

    /// How many credits the player and their opponent had at the start and after every
    /// turn.
    pub fn credits(&self) -> impl Iterator<Item = (u32, u32)> {
        let start = (self.money.0.start, self.money.1.start);
        std::iter::once(start).chain(self.turns.iter().map(|turn| turn.credits))
    }
}

/// The turn that moved things furthest towards whoever won.
fn decided(start: f32, turns: &[Turn], won: bool) -> usize {
    let before = std::iter::once(start).chain(turns.iter().map(|turn| turn.chance));
    let gained = before.zip(turns).map(|(before, turn)| {
        let more = turn.chance - before;
        if won { more } else { -more }
    });
    let most = gained.enumerate().max_by(|(_, a), (_, b)| a.total_cmp(b));
    most.map_or(0, |(number, _)| number)
}

/// "3 net damage".
fn damage(kind: DamageKind, amount: u32) -> String {
    format!("{amount} {} damage", text::kind_of_damage(kind))
}

/// What is worth telling about a turn, as it goes on.
#[derive(Default)]
struct Notes {
    /// Whether it is the Runner's part of the turn.
    yours: bool,
    points: (i32, i32),
    stolen: Vec<&'static str>,
    scored: Vec<&'static str>,
    damage: Vec<(DamageKind, u32)>,
    tags: u32,
    /// Cards that the Runner lost while it was the Corp's turn, and the other way
    /// round.
    lost: (Vec<&'static str>, Vec<&'static str>),
    /// The ice being encountered.
    facing: Option<&'static str>,
    entered: Vec<String>,
    stopped: Vec<String>,
    played: (Vec<&'static str>, Vec<&'static str>),
    installed: (Vec<&'static str>, usize),
}

impl Notes {
    fn take(&mut self, event: &Event) {
        let titled = |card: &Card| card.def.title;
        match event {
            Event::Stolen { card, points } => {
                self.points.0 += points;
                self.stolen.push(titled(card));
            }
            Event::Scored { card, points } => {
                self.points.1 += points;
                self.scored.push(titled(card));
            }
            Event::MadeAgenda { side, points, .. } => match side {
                Side::Runner => self.points.0 += points,
                Side::Corp => self.points.1 += points,
            },
            Event::Damaged { kind, amount, .. } if *amount > 0 => {
                match self.damage.iter_mut().find(|(other, _)| other == kind) {
                    Some((_, more)) => *more += amount,
                    None => self.damage.push((*kind, *amount)),
                }
            }
            Event::TagsTaken { amount } => self.tags += amount,
            Event::Trashed { side, card, .. } => {
                let title = card.known.as_ref().map(titled);
                match side {
                    Side::Runner if !self.yours => self.lost.0.extend(title),
                    Side::Corp if self.yours => self.lost.1.extend(title),
                    _ => {}
                }
            }
            Event::IceEncountered { card } => self.facing = Some(titled(card)),
            Event::IcePassed { .. } | Event::JackedOut => self.facing = None,
            Event::RunSucceeded { server } => {
                let name = text::server(*server);
                if !self.entered.contains(&name) {
                    self.entered.push(name);
                }
            }
            Event::RunEnded { server, .. } => {
                if let Some(ice) = self.facing.take() {
                    let server = text::server(*server);
                    self.stopped.push(format!("{ice} kept you out of {server}"));
                }
            }
            Event::Played { side, card } => match side {
                Side::Runner => self.played.0.push(titled(card)),
                Side::Corp => self.played.1.push(titled(card)),
            },
            Event::Installed { side, card, .. } => match side {
                Side::Runner => self.installed.0.extend(card.known.as_ref().map(titled)),
                Side::Corp => self.installed.1 += 1,
            },
            _ => {}
        }
    }

    fn end(self, chance: f32, credits: (u32, u32)) -> Turn {
        Turn {
            chance,
            credits,
            points: self.points,
            what: self.words(),
        }
    }

    /// The two most important things that happened.
    fn words(&self) -> String {
        const MOST: usize = 2;
        let some = |begins: &str, titles: &[&'static str]| {
            (!titles.is_empty()).then(|| format!("{begins} {}", each_once(titles)))
        };
        let all = |begins: &str, items: &[String]| {
            let items: Vec<&str> = items.iter().map(String::as_str).collect();
            (!items.is_empty()).then(|| format!("{begins} {}", list(&items)))
        };
        let number = |begins: &str, amount: usize, one| {
            (amount > 0).then(|| format!("{begins} {}", count(amount, one)))
        };
        let damage: Vec<String> = self
            .damage
            .iter()
            .map(|(kind, amount)| damage(*kind, *amount))
            .collect();
        let important = [
            some("you stole", &self.stolen),
            some("the Corp scored", &self.scored),
            all("you took", &damage),
            number("you took", self.tags as usize, "tag"),
            some("you lost", &self.lost.0),
            some("the Corp lost", &self.lost.1),
            // Whoever stole something was in there.
            all("you got into", &self.entered).filter(|_| self.stolen.is_empty()),
            self.stopped.first().cloned(),
        ];
        let ordinary = [
            some("you installed", &self.installed.0),
            some("you played", &self.played.0),
            some("the Corp played", &self.played.1),
            number("the Corp installed", self.installed.1, "card"),
        ];
        let mut said: Vec<String> = important.into_iter().flatten().take(MOST).collect();
        if said.is_empty() {
            said.extend(ordinary.into_iter().flatten().take(MOST));
        }
        if said.is_empty() {
            return "nothing much seemed to happen".to_owned();
        }
        said.join(", and ")
    }
}

/// These titles, without saying any of them twice, and not too many.
fn each_once(titles: &[&'static str]) -> String {
    const MOST: usize = 3;
    let mut all: Vec<&str> = Vec::new();
    for title in titles {
        if !all.contains(title) {
            all.push(title);
        }
    }
    let more = all.len().saturating_sub(MOST);
    all.truncate(MOST);
    let more = (more > 0).then(|| format!("{more} more"));
    all.extend(more.as_deref());
    list(&all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoreboard::play_and_tell;
    use crate::{Matchup, Runner, Scripted};

    fn told(matchup: Matchup, seed: u64) -> (Story, Game) {
        let mut last = None;
        let mut runner = Runner::default();
        play_and_tell(
            matchup.setup(seed),
            &mut Scripted,
            &mut runner,
            |game, _| {
                last = Some(game.clone());
            },
        );
        let game = last.expect("it was played");
        let story = Story::of(game.replay(), Side::Runner, &Net::ours()).expect("it is over");
        (story, game)
    }

    #[test]
    fn a_story_agrees_with_the_game_it_is_about() {
        let mut won = [0, 0];
        for (seed, matchup) in Matchup::ALL.into_iter().enumerate() {
            let (story, game) = told(matchup, seed as u64);
            let view = game.view(Side::Runner);
            let about = format!("{matchup}, seed {seed}: {story:?}");
            assert_eq!(story.turns.len(), view.turn.div_ceil(2) as usize, "{about}");
            assert_eq!(story.points, (view.own.points, view.opponent.points));
            assert!(story.chances().all(|chance| (0.0..=1.0).contains(&chance)));
            let end = if story.won { 1.0 } else { 0.0 };
            assert_eq!(story.chances().last(), Some(end), "{about}");
            // Something always moves towards whoever wins in the end.
            let before = story.chances().nth(story.decided).expect("a turn");
            let after = story.turns[story.decided].chance;
            assert_eq!(after > before, story.won, "{about}");
            assert!(story.turns.iter().all(|turn| !turn.what.is_empty()));
            let credits = (view.own.credits, view.opponent.credits);
            assert_eq!(story.credits().last(), Some(credits), "{about}");
            assert_eq!((story.money.0.left(), story.money.1.left()), credits);
            won[usize::from(story.won)] += 1;
        }
        assert!(won.iter().all(|games| *games > 5), "{won:?}");
    }

    #[test]
    fn both_players_tell_of_the_same_game() {
        let (yours, game) = told(Matchup::STARTER, 3);
        let theirs = Story::of(game.replay(), Side::Corp, &Net::ours()).expect("it is over");
        assert_ne!(yours.won, theirs.won);
        assert_eq!(yours.decided, theirs.decided);
        assert_eq!(yours.points, (theirs.points.1, theirs.points.0));
        assert_eq!(yours.money.0, theirs.money.1);
        for (yours, theirs) in yours.chances().zip(theirs.chances()) {
            assert!((yours + theirs - 1.0).abs() < 1e-6);
        }
        assert!(
            theirs
                .turns
                .iter()
                .all(|turn| !turn.what.contains("the Corp"))
        );
    }

    #[test]
    fn a_game_that_goes_on_has_no_story() {
        let (game, _) = Game::new(Matchup::STARTER.setup(1)).expect("a game");
        assert_eq!(Story::of(game.replay(), Side::Runner, &Net::ours()), None);
    }

    #[test]
    fn the_turn_that_decided_it_moved_most_towards_the_winner() {
        let turn = |chance| Turn {
            chance,
            ..Turn::default()
        };
        let turns = [0.4, 0.8, 0.3, 0.6, 1.0].map(turn);
        assert_eq!(decided(0.5, &turns, true), 1);
        assert_eq!(decided(0.5, &turns, false), 2);
    }

    #[test]
    fn long_lists_are_cut_short() {
        let titles = ["Cleaver", "Cleaver", "Carmen", "Unity", "Buzzsaw", "Mayfly"];
        assert_eq!(each_once(&titles[..2]), "Cleaver");
        assert_eq!(each_once(&titles), "Cleaver, Carmen, Unity and 2 more");
    }
}
