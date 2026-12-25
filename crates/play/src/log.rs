//! Everything both players did, turn by turn, in words.

use std::sync::Arc;

use icebreach_engine::{
    CardDef, Cards, Choice, Counter, Event, Game, ObjectId, Replay, ReplayError, SeenCard, Side,
    SpentOn, View,
};

use crate::show::{self, Name, list};
use crate::text::{self, count};

/// What has happened so far.
///
/// Copying one is cheap: only the turn that is still
/// going on ever changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Log {
    /// Every turn, with what happened before the first in one of its own.
    pub turns: Vec<Arc<LogTurn>>,
}

/// One player's turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogTurn {
    /// Which of their turns it is, from 1. What happens before the first is 0.
    pub round: u32,
    /// Whose turn it is.
    pub side: Side,
    /// What happened in it.
    pub lines: Vec<Line>,
}

/// Something that happened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// What to say.
    pub words: Vec<Word>,
    /// How many clicks were spent on it.
    pub clicks: u32,
    /// How many credits whoever did it gained by it, or lost.
    pub credits: i32,
    /// Whether it is a part of the run that was begun above it.
    pub in_run: bool,
}

/// A piece of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word {
    /// Ordinary words.
    Plain(String),
    /// Something to be happy about, or not.
    Outcome {
        /// What came of it.
        words: String,
        /// Whether that is good for the player.
        good: bool,
    },
    /// The title of a card.
    Card {
        /// Which one.
        name: Name,
        /// Whether the player could not see which card it was at the time.
        hidden: bool,
    },
}

impl Line {
    /// The whole line as plain words.
    #[must_use]
    pub fn text(&self) -> String {
        let words = self.words.iter().map(|word| match word {
            Word::Plain(words) | Word::Outcome { words, .. } => words,
            Word::Card { name, .. } => show::title(name),
        });
        words.collect()
    }

    /// Takes over what an older line cost, or brought.
    fn absorb(&mut self, old: &Self) {
        self.clicks += old.clicks;
        self.credits += old.credits;
    }

    fn names(&self, card: Name) -> bool {
        let mut words = self.words.iter();
        words.any(|word| matches!(word, Word::Card { name, .. } if *name == card))
    }
}

impl Log {
    /// The log of a game that was played before, with every card in it named,
    /// including those this player could not see.
    pub fn revealed(replay: Replay, you: Side) -> Result<Self, ReplayError> {
        let (_, writer) = Writer::revealing(you).play_back(replay, |_, _| ())?;
        Ok(writer.log)
    }

    /// The turns there is something to say about.
    pub fn shown(&self) -> impl Iterator<Item = &Arc<LogTurn>> {
        let turns = self.turns.iter();
        turns.filter(|turn| turn.round > 0 || !turn.lines.is_empty())
    }

    /// Whether any card in it was hidden from the player at the time.
    #[must_use]
    pub fn had_secrets(&self) -> bool {
        let lines = self.turns.iter().flat_map(|turn| &turn.lines);
        let mut words = lines.flat_map(|line| &line.words);
        words.any(|word| matches!(word, Word::Card { hidden: true, .. }))
    }
}

/// A card in a line, and whether the player could not see it at the time.
#[derive(Clone, Copy, Debug)]
struct Named {
    def: &'static CardDef,
    hidden: bool,
}

/// The subroutines being broken with one card.
#[derive(Clone, Debug)]
struct Breaking {
    with: Option<Named>,
    strength: u32,
    broken: usize,
}

/// What the last line is about, if more can come of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Last {
    /// Using a card.
    Used,
    /// Playing one.
    Played,
    /// Installing one, or rezzing it.
    Arrived,
    /// Nothing but clicks being spent.
    Spent,
    /// Jacking out.
    Left,
    Other,
}

/// Writes a log as a game goes on.
#[derive(Clone, Debug)]
pub(crate) struct Writer {
    log: Log,
    you: Side,
    /// Whether to name the cards the player cannot see.
    reveals: bool,
    /// How things stood after the last choice, as both players see them. The
    /// second is only kept if everything is named.
    views: Vec<Arc<View>>,
    /// The card whose ability was just paid for.
    using: Option<Named>,
    /// Whether that has been written down.
    said_so: bool,
    /// Whether the last turn is over, so that anything more belongs to the next.
    over: bool,
    in_run: bool,
    /// Clicks and credits that were spent on whatever comes next.
    clicks: u32,
    paid: Option<(Side, u32, SpentOn)>,
    /// The ice the Runner is at, once they have come up to it.
    ice: Option<ObjectId>,
    /// What the last line says of them, if that is what it is about.
    breaking: Option<Breaking>,
    /// Who did what the last line says, unless something else has begun since.
    last: Option<(Side, Last)>,
}

impl Writer {
    pub fn new(you: Side) -> Self {
        let before = LogTurn {
            round: 0,
            side: Side::Corp,
            lines: Vec::new(),
        };
        Self {
            log: Log {
                turns: vec![Arc::new(before)],
            },
            you,
            reveals: false,
            views: Vec::new(),
            using: None,
            said_so: false,
            over: false,
            in_run: false,
            clicks: 0,
            paid: None,
            ice: None,
            breaking: None,
            last: None,
        }
    }

    /// One that names every card, whether or not the player could see it.
    pub fn revealing(you: Side) -> Self {
        Self {
            reveals: true,
            ..Self::new(you)
        }
    }

    pub const fn log(&self) -> &Log {
        &self.log
    }

    /// Writes down a game that was played before, and tells what happened after
    /// every choice.
    pub fn play_back(
        mut self,
        replay: Replay,
        mut tell: impl FnMut(&Game, &[Event]),
    ) -> Result<(Game, Self), ReplayError> {
        let choices = replay.choices.clone();
        let game = Game::from_replay_telling(replay, |game, events| {
            let mut views = vec![Arc::new(game.view(self.you))];
            if self.reveals {
                views.push(Arc::new(game.view(self.you.opponent())));
            }
            self.begin(views, choices[game.choices_made() - 1]);
            for event in events {
                self.take(event);
            }
            tell(game, events);
        })?;
        Ok((game, self))
    }

    /// Gets ready for what this choice led to. `views` is how things stand now.
    pub fn begin(&mut self, views: Vec<Arc<View>>, choice: Choice) {
        let used = match choice {
            Choice::Use { card, .. } | Choice::UsePaid { card, .. } => Some(card),
            _ => None,
        };
        // It may have been trashed for it.
        let before = used.and_then(|card| self.find(card));
        self.views = views;
        self.using = before.or_else(|| self.find(used?));
        self.said_so = false;
    }

    /// Writes down something that happened, unless it goes without saying.
    pub fn take(&mut self, event: &Event) {
        let seen = event.seen_by(self.you);
        let hidden = self.reveals && seen != *event;
        let event = if self.reveals { event } else { &seen };
        let named = |def| Named { def, hidden };
        let known = |card: &SeenCard| card.known.map(|card| named(card.def));
        let all = |cards: &Cards| match cards {
            Cards::Known(cards) => cards.iter().map(|card| named(card.def)).collect(),
            Cards::Hidden(_) => Vec::new(),
        };
        match event {
            Event::TurnBegan { side, .. } => {
                if self.over || self.round() == 0 || self.turn() != *side {
                    self.next_turn(*side);
                }
            }
            Event::TurnEnded { .. } => {
                self.settle();
                self.over = true;
            }
            Event::ClicksSpent { side, amount } if self.in_run => {
                // They are spent one at a time.
                let more = self.last == Some((*side, Last::Spent));
                let before = self.lines().pop_if(|_| more).map_or(0, |line| line.clicks);
                self.clicks = before + amount;
                let clicks = count(self.clicks as usize, "click");
                self.act(*side, &format!("spent {clicks}"), &[]);
                self.now(Last::Spent);
            }
            // The rest of what it costs to use a card, or to play one.
            Event::ClicksSpent { amount, .. } if self.said_so || self.is_playing() => {
                if let Some(line) = self.last_line_mut() {
                    line.clicks += amount;
                }
            }
            Event::ClicksSpent { amount, .. } => {
                self.settle();
                self.clicks += amount;
                self.last = None;
            }
            // Those that a turn begins with go without saying.
            Event::ClicksGained { side, amount } => {
                if !self.over && self.round() > 0 {
                    let clicks = count(*amount as usize, "click");
                    self.act(*side, &format!("gained {clicks}"), &[]);
                }
            }
            // Some ice is broken with clicks.
            Event::ClicksLost { amount, .. } if self.on_ice() => self.clicks += amount,
            Event::ClicksLost { side, amount } => {
                let clicks = count(*amount as usize, "click");
                self.act(*side, &format!("lost {clicks}"), &[]);
            }
            Event::CreditsGained { side, amount, from } => {
                self.gain(*side, *amount, from.map(|card| named(card.def)), "gained");
            }
            Event::CreditsTaken { side, card, amount } => {
                self.gain(*side, *amount, Some(named(card.def)), "took");
            }
            Event::CreditsLost { side, amount } => {
                let credits = count(*amount as usize, "credit");
                self.act(*side, &format!("lost {credits}"), &[]);
                self.add(-signed(*amount));
            }
            Event::CreditsSpent { side, amount, on } => self.pay(*side, *amount, *on),
            Event::Mulliganed { side, .. } => self.act(*side, "took a mulligan", &[]),
            Event::Drew { side, cards } if self.round() > 0 => {
                let drawn = all(cards);
                self.act(*side, &format!("drew {}", some(cards)), &drawn);
            }
            Event::Played { side, card } => {
                let what = format!("played {}", card.def.title);
                self.act(*side, &what, &[named(card.def)]);
                self.now(Last::Played);
            }
            Event::Installed {
                side,
                card,
                server,
                ice,
                ..
            } => {
                let place = server.map(|server| {
                    let how = if *ice { "protecting" } else { "in" };
                    format!(" {how} {}", text::server(server))
                });
                let place = place.unwrap_or_default();
                let what = match card.known {
                    Some(card) => card.def.title,
                    None if *ice => "ice",
                    None => "a card",
                };
                let what = format!("installed {what}{place}");
                self.act(*side, &what, known(card).as_slice());
                self.now(Last::Arrived);
            }
            Event::Rezzed { card } => {
                let what = format!("rezzed {}", card.def.title);
                self.act(Side::Corp, &what, &[named(card.def)]);
                self.now(Last::Arrived);
            }
            Event::Derezzed { card } => {
                let what = format!("{} was derezzed", card.def.title);
                self.write(Side::Corp, &what, &[named(card.def)]);
            }
            Event::Advanced { card } => {
                let (what, card) = self.installed(*card);
                self.act(Side::Corp, &format!("advanced {what}"), &card);
            }
            Event::CountersPlaced {
                card,
                counter,
                amount,
            } => self.count(*card, *counter, *amount),
            Event::AbilityUsed { .. } if self.on_ice() => {}
            Event::AbilityUsed { side, card } => {
                self.used(*side, named(card.def));
            }
            Event::Scored { card, points } => {
                let what = format!("scored {}", card.def.title);
                self.act(Side::Corp, &what, &[named(card.def)]);
                self.points(Side::Corp, *points);
            }
            Event::Stolen { card, points } => {
                let what = format!("stole {}", card.def.title);
                self.act(Side::Runner, &what, &[named(card.def)]);
                self.points(Side::Runner, *points);
            }
            // That goes without saying, but it is over.
            Event::Trashed {
                from_play: true, ..
            } => self.last = None,
            Event::Trashed { side, card, .. } => self.trashed(*side, known(card)),
            Event::TrashedFromHand { side, cards, .. } => {
                let from = match (cards, side) {
                    (Cards::Hidden(_), Side::Corp) => " from HQ",
                    _ => "",
                };
                let what = format!("trashed {}{from}", some(cards));
                self.act(*side, &what, &all(cards));
            }
            Event::Discarded { side, cards } => {
                self.act(*side, &format!("discarded {}", some(cards)), &all(cards));
            }
            Event::RunBegan { server, .. } => {
                self.act(Side::Runner, &format!("ran {}", text::server(*server)), &[]);
                self.in_run = true;
                self.ice = None;
                self.last = None;
            }
            Event::IceApproached { card } => {
                self.settle();
                self.ice = Some(*card);
            }
            Event::IceEncountered { card } => {
                self.settle();
                self.breaking = None;
                // It may have been rezzed for this just now.
                if !self.just(Last::Arrived, card.def.id) {
                    let what = format!("encountered {}", card.def.title);
                    self.act(Side::Runner, &what, &[named(card.def)]);
                }
            }
            Event::StrengthGained { card, amount } => {
                let with = self.find(*card);
                self.broke(with, *amount, 0);
            }
            Event::SubroutineBroken { by, .. } => {
                let with = (!by.def.is_ice()).then(|| named(by.def));
                self.broke(with, 0, 1);
            }
            Event::SubroutineResolved { card, effects, .. } => {
                self.settle();
                let (main, more) = show::subroutine(self.you, effects);
                if !main.is_empty() {
                    let mut said = format!("{}: {}", card.def.title, text::within(&main));
                    // It may well have done nothing.
                    if ["if ", "unless "].iter().any(|it| more.starts_with(it)) {
                        said = format!("{said}, {more}");
                    }
                    self.write(Side::Corp, &said, &[named(card.def)]);
                }
            }
            Event::IcePassed { rezzed } => {
                self.settle();
                let ice = self.ice.take().and_then(|ice| self.find(ice));
                if !rezzed {
                    let what = ice.map_or("the ice", |ice| ice.def.title);
                    let what = format!("didn\u{2019}t rez {what}");
                    self.act(Side::Corp, &what, ice.as_slice());
                }
            }
            Event::IceBypassed { card } => {
                let ice = self.find(*card);
                let what = ice.map_or("the ice", |ice| ice.def.title);
                self.act(Side::Runner, &format!("bypassed {what}"), ice.as_slice());
            }
            Event::JackedOut => {
                self.act(Side::Runner, "jacked out", &[]);
                self.now(Last::Left);
            }
            Event::RunSucceeded { .. } => {
                self.settle();
                self.write(Side::Runner, "", &[]);
                self.outcome("Successful", Side::Runner);
            }
            Event::RunEnded { successful, .. } => {
                self.settle();
                let left = self.last == Some((Side::Runner, Last::Left));
                if !successful && !left {
                    self.write(Side::Runner, "", &[]);
                    self.outcome("Unsuccessful", Side::Corp);
                }
                self.in_run = false;
                self.last = None;
            }
            // Each of them is accessed after this.
            Event::ArchivesTurnedUp { .. } => {}
            Event::Accessed { card, .. } => {
                let what = card.known.map_or("a card", |card| card.def.title);
                let what = format!("accessed {what}");
                self.act(Side::Runner, &what, known(card).as_slice());
            }
            Event::Damaged {
                kind,
                amount,
                cards,
            } => {
                let mut what = text::damage(*kind, *amount);
                if !cards.is_empty() {
                    what = format!("{what} trashed {}", list(&show::titles(cards)));
                }
                let lost: Vec<Named> = cards.iter().map(|card| named(card.def)).collect();
                if *amount > 0 {
                    self.write(Side::Corp, &what, &lost);
                }
            }
            Event::TagsTaken { amount } => {
                let tags = count(*amount as usize, "tag");
                self.act(Side::Runner, &format!("took {tags}"), &[]);
            }
            Event::TagsRemoved { amount } => {
                let tags = count(*amount as usize, "tag");
                self.act(Side::Runner, &format!("removed {tags}"), &[]);
            }
            Event::SwappedIn {
                card,
                seen,
                to_archives,
                ..
            } => {
                let from = if *to_archives { "Archives" } else { "HQ" };
                let what = card.known.map_or("a card", |card| card.def.title);
                let card = known(card).map(|card| Named {
                    hidden: card.hidden && !seen,
                    ..card
                });
                let what = format!("swapped in {what} from {from}");
                self.act(Side::Corp, &what, card.as_slice());
            }
            _ => {
                if matches!(event, Event::Removed { .. }) {
                    self.last = None;
                }
                let Some(beat) = show::beat(event, &self.views[0]) else {
                    return;
                };
                // These only change numbers on the table.
                if beat.say.is_empty() {
                    return;
                }
                let cards = beat
                    .cards
                    .iter()
                    .filter_map(|name| icebreach_engine::cards::find(name).map(named));
                let side = if beat.runner {
                    Side::Runner
                } else {
                    Side::Corp
                };
                self.tell(side, &beat.say, &cards.collect::<Vec<_>>());
            }
        }
    }

    fn round(&self) -> u32 {
        self.log.turns.last().map_or(0, |turn| turn.round)
    }

    /// Whose turn it is.
    fn turn(&self) -> Side {
        self.log.turns.last().map_or(Side::Corp, |turn| turn.side)
    }

    fn next_turn(&mut self, side: Side) {
        // The Corp goes first.
        let round = self.round() + u32::from(side == Side::Corp);
        self.log.turns.push(Arc::new(LogTurn {
            round,
            side,
            lines: Vec::new(),
        }));
        self.over = false;
        self.last = None;
    }

    fn lines(&mut self) -> &mut Vec<Line> {
        let turn = self.log.turns.last_mut().expect("there is always one");
        &mut Arc::make_mut(turn).lines
    }

    fn last_line(&self) -> Option<&Line> {
        self.log.turns.last()?.lines.last()
    }

    fn last_line_mut(&mut self) -> Option<&mut Line> {
        self.lines().last_mut()
    }

    /// What the line that was just written is about.
    fn now(&mut self, about: Last) {
        if let Some((_, last)) = &mut self.last {
            *last = about;
        }
    }

    /// Whether the last line is about this, and names this card.
    fn just(&self, about: Last, card: Name) -> bool {
        self.last.is_some_and(|(_, last)| last == about)
            && self.last_line().is_some_and(|line| line.names(card))
    }

    /// Whether a card was just played and nothing has come of it yet.
    fn is_playing(&self) -> bool {
        matches!(self.last, Some((_, Last::Played)))
    }

    /// Whether the Runner is using the ice they are encountering.
    fn on_ice(&self) -> bool {
        self.in_run && self.using.is_some_and(|used| used.def.is_ice())
    }

    /// A card that is in play, if it may be named.
    fn find(&self, id: ObjectId) -> Option<Named> {
        let mut views = self.views.iter().enumerate();
        views.find_map(|(number, view)| {
            let mut all = view.in_servers().chain(&view.rig);
            let installed = all.find(|installed| installed.card.id == id);
            let known = installed.and_then(|installed| installed.card.known);
            // Nobody hides the others.
            let scored = view.own.score_area.iter().chain(&view.opponent.score_area);
            let played = view.play_area.iter().map(|played| &played.card);
            let mut others = [&view.own.identity, &view.opponent.identity]
                .into_iter()
                .chain(scored)
                .chain(played);
            let card = known.or_else(|| others.find(|card| card.id == id).copied())?;
            Some(Named {
                def: card.def,
                hidden: number > 0,
            })
        })
    }

    /// What to call a card that is in play, whether or not it may be named.
    fn installed(&self, id: ObjectId) -> (String, Vec<Named>) {
        if let Some(card) = self.find(id) {
            return (card.def.title.to_owned(), vec![card]);
        }
        let what = show::unnamed(&self.views[0], id);
        (what.unwrap_or_else(|| "a card".to_owned()), Vec::new())
    }

    /// Writes that someone did something, in the past tense.
    fn act(&mut self, side: Side, did: &str, cards: &[Named]) {
        self.go_on();
        // Whoever's turn it is did whatever nobody is named for.
        let words = if side == self.turn() {
            text::sentence(did)
        } else {
            format!("{} {did}", self.called(side))
        };
        self.write(side, &words, cards);
    }

    /// Writes a sentence that is made for the player already.
    fn tell(&mut self, side: Side, told: &str, cards: &[Named]) {
        self.go_on();
        let did = told.strip_prefix(self.called(self.turn()));
        let did = did.and_then(|did| did.strip_prefix(' '));
        let words = did.map_or_else(|| told.to_owned(), text::sentence);
        self.write(side, &words, cards);
    }

    /// What the player calls this side.
    fn called(&self, side: Side) -> &'static str {
        match side {
            side if side == self.you => "You",
            Side::Corp => "The Corp",
            Side::Runner => "The Runner",
        }
    }

    /// Goes on to the next turn if the last one is over.
    fn go_on(&mut self) {
        if self.over {
            self.next_turn(self.turn().opponent());
        }
    }

    /// Writes a line that this side is behind.
    fn write(&mut self, side: Side, words: &str, cards: &[Named]) {
        self.go_on();
        self.breaking = None;
        let mut line = Line {
            words: words_of(words, cards),
            clicks: std::mem::take(&mut self.clicks),
            credits: 0,
            in_run: self.in_run,
        };
        if let Some((_, paid, _)) = self.paid.take_if(|(who, ..)| *who == side) {
            line.credits -= signed(paid);
        }
        // What came of using a card says enough by itself.
        let mut named = cards.iter().map(|card| card.def.id);
        let used = named.any(|name| self.just(Last::Used, name));
        let lines = self.lines();
        if let Some(before) = lines.pop_if(|_| used) {
            line.absorb(&before);
        }
        lines.push(line);
        self.last = Some((side, Last::Other));
    }

    /// Adds something to the last line.
    fn outcome(&mut self, words: &str, for_side: Side) {
        let good = for_side == self.you;
        if let Some(line) = self.last_line_mut() {
            line.words.push(Word::Outcome {
                words: words.to_owned(),
                good,
            });
        }
    }

    fn points(&mut self, side: Side, points: i32) {
        let word = if points.abs() == 1 { "point" } else { "points" };
        self.outcome(&format!("  {points:+} {word}"), side);
    }

    fn add(&mut self, credits: i32) {
        if let Some(line) = self.last_line_mut() {
            line.credits += credits;
        }
    }

    /// Credits go with whatever the card that gave them just did.
    fn gain(&mut self, side: Side, amount: u32, from: Option<Named>, how: &str) {
        let same = from.is_some_and(|from| {
            self.last.is_some_and(|(who, _)| who == side)
                && self.last_line().is_some_and(|line| line.names(from.def.id))
        });
        if !same {
            let credits = count(amount as usize, "credit");
            match from {
                Some(from) => {
                    let what = format!("{how} {credits} from {}", from.def.title);
                    self.act(side, &what, &[from]);
                }
                None => self.act(side, &format!("{how} {credits}"), &[]),
            }
        }
        self.add(signed(amount));
    }

    /// Keeps what was paid until it is clear what for.
    fn pay(&mut self, side: Side, amount: u32, on: SpentOn) {
        // A card is played before it is paid for.
        if on == SpentOn::Playing && self.is_playing() {
            return self.add(-signed(amount));
        }
        let already = match self.paid.take() {
            Some((who, already, before)) if who == side && before == on => already,
            other => {
                self.paid = other;
                self.settle();
                0
            }
        };
        self.paid = Some((side, already + amount, on));
        if on == SpentOn::Other || (on == SpentOn::Taxes && self.in_run) {
            self.settle();
        }
    }

    /// Writes down what was paid if nothing came of it that would say so.
    fn settle(&mut self) {
        if let Some((side, amount, on)) = self.paid.take_if(|(_, amount, _)| *amount > 0) {
            if let Some(card) = self.using.filter(|_| on == SpentOn::Using && !self.said_so) {
                self.used(side, card);
                return self.add(-signed(amount));
            }
            let credits = count(amount as usize, "credit");
            self.act(side, &format!("paid {credits}"), &[]);
            self.add(-signed(amount));
        }
        self.paid = None;
    }

    fn count(&mut self, card: ObjectId, counter: Counter, amount: u32) {
        // How many credits are on a card is there to see.
        if counter == Counter::Credit || amount == 0 {
            return;
        }
        let (what, card) = self.installed(card);
        // Some come with counters on them.
        if card
            .first()
            .is_some_and(|card| self.just(Last::Arrived, card.def.id))
        {
            return;
        }
        let counters = match amount {
            1 if counter == Counter::BadPublicity => "1 bad publicity".to_owned(),
            1 if matches!(counter, Counter::Advancement | Counter::Agenda) => {
                format!("an {}", text::counter(counter))
            }
            1 => format!("a {}", text::counter(counter)),
            _ => count(amount as usize, text::counter(counter)),
        };
        let what = text::sentence(&format!("{what} got {counters}"));
        let side = match counter {
            Counter::Virus => Side::Runner,
            _ => self.turn(),
        };
        self.write(side, &what, &card);
    }

    /// Writes that a card was used, unless that is just what was written.
    fn used(&mut self, side: Side, card: Named) {
        let is_it = self.using.is_some_and(|used| used.def.id == card.def.id);
        if !(is_it && self.said_so) {
            let breaking = self.breaking.take();
            self.act(side, &format!("used {}", card.def.title), &[card]);
            self.now(Last::Used);
            // It may be to break more.
            let more = |it: &Breaking| it.with.is_some_and(|with| with.def.id == card.def.id);
            self.breaking = breaking.filter(more);
            self.said_so = is_it;
        }
    }

    /// Somebody paid to trash it, or it went by itself.
    fn trashed(&mut self, side: Side, card: Option<Named>) {
        if let Some(card) = card {
            let is_it = self.using.is_some_and(|used| used.def.id == card.def.id);
            if is_it && !self.said_so {
                self.used(side, card);
            }
            if self.just(Last::Used, card.def.id) {
                // Whatever comes of it now must not take the place of this.
                self.now(Last::Other);
                self.breaking = None;
                if let Some(line) = self.last_line_mut() {
                    line.words.push(Word::Plain(" and trashed it".to_owned()));
                }
                return;
            }
        }
        let what = card.map_or("a card", |card| card.def.title);
        if let Some((who, _, SpentOn::Trashing)) = self.paid {
            return self.act(who, &format!("trashed {what}"), card.as_slice());
        }
        // It made room for whatever the click was spent on.
        let clicks = std::mem::take(&mut self.clicks);
        let what = text::sentence(&format!("{what} was trashed"));
        self.write(side, &what, card.as_slice());
        self.clicks = clicks;
    }

    /// One line says everything one card did to a piece of ice.
    fn broke(&mut self, with: Option<Named>, strength: u32, subroutines: usize) {
        let name = |card: Option<Named>| card.map(|card| card.def.id);
        let before = self.breaking.take();
        let before = before.filter(|before| name(before.with) == name(with));
        // The line is written anew, with more in it. So is one that only says that
        // the card was used once more.
        let again = with.is_some_and(|with| self.just(Last::Used, with.def.id));
        let mut old = Line::default();
        for _ in 0..before.as_ref().map_or(0, |_| 1 + usize::from(again)) {
            old.absorb(&self.lines().pop().unwrap_or_default());
        }
        let mut now = before.unwrap_or(Breaking {
            with,
            strength: 0,
            broken: 0,
        });
        now.strength += strength;
        now.broken += subroutines;
        let broken = count(now.broken, "subroutine");
        if let Some(with) = with {
            let what = match now.broken {
                0 => format!("got +{} strength", now.strength),
                _ => format!("broke {broken}"),
            };
            self.write(Side::Runner, &format!("{} {what}", with.def.title), &[with]);
        } else {
            self.act(Side::Runner, &format!("broke {broken}"), &[]);
        }
        if let Some(new) = self.last_line_mut() {
            new.absorb(&old);
        }
        self.breaking = Some(now);
    }
}

/// "2 cards", or what they are if that may be known and there are only a few.
fn some(cards: &Cards) -> String {
    const MOST: usize = 5;
    match cards {
        Cards::Known(cards) if (1..=MOST).contains(&cards.len()) => list(&show::titles(cards)),
        Cards::Known(cards) => count(cards.len(), "card"),
        Cards::Hidden(cards) => count(*cards, "card"),
    }
}

fn signed(credits: u32) -> i32 {
    i32::try_from(credits).unwrap_or(i32::MAX)
}

/// Cuts a sentence up around the titles of these cards.
fn words_of(mut sentence: &str, cards: &[Named]) -> Vec<Word> {
    let mut words = Vec::new();
    let plain = |words: &mut Vec<Word>, text: &str| {
        if !text.is_empty() {
            words.push(Word::Plain(text.to_owned()));
        }
    };
    loop {
        let found = cards.iter().filter_map(|card| {
            let at = sentence.find(card.def.title)?;
            Some((at, card))
        });
        // The longer title, if one begins with another.
        let first = found.min_by_key(|(at, card)| (*at, usize::MAX - card.def.title.len()));
        let Some((at, card)) = first else {
            plain(&mut words, sentence);
            return words;
        };
        plain(&mut words, &sentence[..at]);
        words.push(Word::Card {
            name: card.def.id,
            hidden: card.hidden,
        });
        sentence = &sentence[at + card.def.title.len()..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoreboard::play_and_tell;
    use crate::{Matchup, Runner, Scripted, Session};

    /// A whole game between two simple players.
    fn game(matchup: usize, seed: u64) -> Replay {
        let mut last = None;
        let (mut corp, mut runner) = (Scripted, Runner::default());
        let setup = Matchup::ALL[matchup].setup(seed);
        play_and_tell(setup, &mut corp, &mut runner, |game, _| {
            last = Some(game.replay());
        });
        last.expect("something happened")
    }

    fn games() -> impl Iterator<Item = Replay> {
        (0..Matchup::ALL.len()).map(|matchup| game(matchup, 5))
    }

    fn seen(replay: Replay, you: Side) -> Log {
        let writer = Writer::new(you).play_back(replay, |_, _| ());
        writer.expect("it was just played").1.log
    }

    /// Every line of a log, with its turn.
    fn lines(log: &Log) -> impl Iterator<Item = (&LogTurn, &Line)> {
        let turns = log.turns.iter();
        turns.flat_map(|turn| turn.lines.iter().map(move |line| (&**turn, line)))
    }

    #[test]
    fn every_credit_and_click_is_accounted_for() {
        for replay in games() {
            let (start, _) = Game::new(replay.setup.clone()).expect("it was just played");
            let mut credits = [Side::Corp, Side::Runner].map(|side| start.view(side).own.credits);
            let mut clicks = 0;
            let mut left = credits;
            Game::from_replay_telling(replay.clone(), |game, events| {
                for event in events {
                    if let Event::ClicksSpent { amount, .. } = event {
                        clicks += amount;
                    }
                }
                left = [Side::Corp, Side::Runner].map(|side| game.view(side).own.credits);
            })
            .expect("it was just played");
            let log = seen(replay, Side::Runner);
            let total: i32 = lines(&log).map(|(_, line)| line.credits).sum();
            credits[0] += credits[1];
            let gained = (left[0] + left[1]) as i32 - credits[0] as i32;
            assert_eq!(total, gained);
            let said: u32 = lines(&log).map(|(_, line)| line.clicks).sum();
            assert!(said >= clicks, "{said} of {clicks} clicks");
        }
    }

    #[test]
    fn everything_is_told_once_and_of_the_right_card() {
        let naming = |log: &Log, what: &str, title: &str| {
            let said = lines(log).map(|(_, line)| line.text());
            said.filter(|said| said.contains(what) && said.contains(title))
                .count()
        };
        for replay in games() {
            let mut broken = 0;
            let mut resolved = 0;
            let mut trashed: Vec<&str> = Vec::new();
            let (_, writer) = Writer::revealing(Side::Corp)
                .play_back(replay, |_, events| {
                    for event in events {
                        match event {
                            Event::SubroutineBroken { .. } => broken += 1,
                            Event::SubroutineResolved { effects, .. } => {
                                resolved += usize::from(!text::subroutine(effects).0.is_empty());
                            }
                            Event::Trashed {
                                card,
                                from_play: false,
                                ..
                            } => trashed.extend(card.known.map(|card| card.def.title)),
                            _ => {}
                        }
                    }
                })
                .expect("it was just played");
            let log = writer.log();
            let mut said = (0, 0);
            for (_, line) in lines(log) {
                let line = line.text();
                assert!(!line.contains("A card got"), "{line}");
                if let Some((_, what)) = line.split_once("roke ") {
                    let number = what.split_once(" subroutine").map(|(number, _)| number);
                    said.0 += number.map_or(0, |it| it.parse::<usize>().expect("a number"));
                }
                if let Some((title, _)) = line.split_once(": ") {
                    let ice = icebreach_engine::cards::all()
                        .iter()
                        .find(|def| def.title == title);
                    said.1 += usize::from(ice.is_some_and(|def| def.is_ice()));
                }
                if let Some(title) = line.strip_prefix("You didn\u{2019}t rez ") {
                    let def = icebreach_engine::cards::all()
                        .iter()
                        .find(|def| def.title == title);
                    assert!(def.is_some_and(|def| def.is_ice()), "{line}");
                }
            }
            assert_eq!(said, (broken, resolved));
            for title in &trashed {
                let times = trashed.iter().filter(|other| *other == title).count();
                assert!(naming(log, "rashed", title) >= times, "{title}");
            }
        }
    }

    #[test]
    fn nobody_reads_what_they_could_not_see() {
        let hidden = |word: &Word| match word {
            Word::Card { name, hidden: true } => Some(*name),
            _ => None,
        };
        let mut with_secrets = 0;
        for replay in games() {
            for you in [Side::Runner, Side::Corp] {
                let log = seen(replay.clone(), you);
                assert!(!log.had_secrets());
                let all = Log::revealed(replay.clone(), you).expect("it was just played");
                with_secrets += usize::from(all.had_secrets());
                for (now, then) in log.turns.iter().zip(&all.turns) {
                    // Knowing a card can make two lines into one.
                    if now.lines.len() != then.lines.len() {
                        continue;
                    }
                    for (now, then) in now.lines.iter().zip(&then.lines) {
                        let hidden: Vec<Name> = then.words.iter().filter_map(hidden).collect();
                        if hidden.is_empty() {
                            assert_eq!(now, then);
                        }
                        let given_away = hidden.iter().any(|name| now.names(name));
                        assert!(!given_away, "{}", now.text());
                    }
                }
            }
        }
        assert!(with_secrets > Matchup::ALL.len());
    }

    #[test]
    fn turns_alternate_and_count_up() {
        for replay in games() {
            let log = seen(replay, Side::Corp);
            let turns: Vec<_> = log
                .turns
                .iter()
                .map(|turn| (turn.round, turn.side))
                .collect();
            for (number, turn) in turns.iter().enumerate().skip(1) {
                let side = if number % 2 == 1 {
                    Side::Corp
                } else {
                    Side::Runner
                };
                assert_eq!(*turn, (number.div_ceil(2) as u32, side));
            }
        }
    }

    #[test]
    fn what_is_taken_back_leaves_the_log() {
        let mut session = Session::new(3);
        let mut before = session.log().clone();
        let mut taken_back = 0;
        for number in 0..200 {
            let Some(prompt) = session.scene().prompt else {
                break;
            };
            session.choose(number % prompt.options.len());
            let after = session.log().clone();
            if session.undo() {
                assert_eq!(*session.log(), before);
                taken_back += 1;
                session.choose(number % prompt.options.len());
                assert_eq!(*session.log(), after);
            }
            before = session.log().clone();
        }
        assert!(taken_back > 5);
        let saved = session.save();
        let again = Session::restore(saved, crate::Level::Easy.effort());
        if let Ok(again) = again {
            assert_eq!(*again.log(), before);
        }
    }

    #[test]
    fn lines_are_as_short_as_they_can_be() {
        let replay = game(0, 3);
        let text = |log: &Log| -> Vec<String> { lines(log).map(|(_, line)| line.text()).collect() };
        let yours = text(&seen(replay.clone(), Side::Runner));
        let has = |all: &[String], line: &str| all.iter().any(|other| other == line);
        for line in [
            "Played Hedge Fund",
            "Installed ice protecting R&D",
            "Installed Verbal Plasticity",
            "Ran Server 1",
            "The Corp rezzed Palisade",
            "Broke 3 subroutines",
            "Stole Superconducting Hub  +1 point",
        ] {
            assert!(has(&yours, line), "{line}");
        }
        let theirs = text(&seen(replay, Side::Corp));
        for line in ["Installed Palisade protecting HQ", "You rezzed Palisade"] {
            assert!(has(&theirs, line), "{line}");
        }
    }
}
