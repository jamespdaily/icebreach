//! Plays either side by trying things out. For each choice it imagines many
//! games that fit what it can see, plays each a few turns on with the scripted
//! Corp against the practice Runner, and takes the choice that comes out best.
//!
//! It never looks at the other player's cards or decklist: [`DeckGuess`] makes up
//! what they might be, another time in every game.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZero;
use std::sync::Arc;
use std::thread;

use icebreach_engine::{
    CardType, Choice, Counter, Decision, DecisionKind, Event, Game, ObjectId, ServerId, Side, View,
    cards,
};

use crate::advice::Adviser;
use crate::corp;
use crate::deck_guess::{DeckGuess, DeckNet};
use crate::guess::Memory;
use crate::net::{self, Net, Placed, Position};
use crate::reading;
use crate::runner::Runner;
use crate::scoreboard::Player;
use crate::winning::{self, Search};
use crate::worth;

/// How hard to think.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effort {
    /// Games imagined for each choice before the worse half is dropped. Each
    /// round after that imagines twice as many.
    pub games: u64,
    /// Rounds of dropping the worse half.
    pub rounds: u32,
    /// How many turns to play on, counted across both players.
    pub turns: u32,
    /// How many games to play at the same time.
    pub threads: usize,
    /// How far it can be wrong about what a choice does to its odds of winning, as
    /// a power of e. It is wrong about each choice in a way of its own, but never
    /// about one that wins or loses for certain. 0 is as good as it gets. Only for
    /// a player with a network, since only that tells odds.
    pub misjudges: f32,
    /// Whether it only tries out what its adviser finds worth trying. Good advice
    /// leaves nothing bad to misjudge. Either way both sides take advice in the
    /// games it imagines.
    pub narrows: bool,
    /// How many choices to try at most, looking for a way to win this turn
    /// whatever the other player does. 0 is not to look for one.
    pub finishes: u32,
}

impl Effort {
    /// As much as a player at the table should have to wait for.
    #[must_use]
    pub fn at_the_table() -> Self {
        let cores = thread::available_parallelism().map_or(1, NonZero::get);
        Self {
            games: 4,
            rounds: 4,
            // The network does best looking no further than this.
            turns: 2,
            // Leaves the other half for drawing.
            threads: (cores / 2).clamp(1, 8),
            misjudges: 0.0,
            narrows: true,
            finishes: 4_000,
        }
    }

    /// As much as at the table, but wrong this often about which choice is
    /// better. Only one that never is has the help that would hide mistakes.
    #[must_use]
    pub fn misjudging(misjudges: f32) -> Self {
        let best = Self::at_the_table();
        if misjudges == 0.0 {
            return best;
        }
        Self {
            misjudges,
            narrows: false,
            finishes: 0,
            ..best
        }
    }
}

impl Default for Effort {
    fn default() -> Self {
        Self {
            games: 2,
            rounds: 3,
            // Over 60 games each way, looking 10 ahead did no better, and
            // looking 2 ahead did worse as Weyland.
            turns: 6,
            threads: 1,
            misjudges: 0.0,
            narrows: true,
            finishes: 0,
        }
    }
}

/// A player that thinks ahead.
#[derive(Clone, Debug)]
pub struct Thinker {
    side: Side,
    effort: Effort,
    /// What the Runner knows from accesses, as far as this side can tell.
    runner: Runner,
    /// What it has to go by when it guesses what it cannot see.
    memory: Memory,
    /// What tells how good a game looks, if not the rules of thumb.
    net: Option<Arc<Net>>,
    /// Who it asks what is worth trying, and what both sides would do in the
    /// games it imagines, if not the simple players.
    adviser: Option<Arc<Adviser>>,
}

/// A choice being tried out, and how its games ended up.
struct Tried {
    choice: Choice,
    results: Vec<f32>,
}

impl Tried {
    fn mean(&self) -> f32 {
        self.results.iter().sum::<f32>() / self.results.len().max(1) as f32
    }

    /// Whether this did better than `other` in the same games by more than
    /// luck would explain about 5 times out of 6.
    fn beats(&self, other: &Self) -> bool {
        let pairs = self.results.iter().zip(&other.results);
        let gains: Vec<f32> = pairs.map(|(a, b)| a - b).collect();
        let count = gains.len().max(2) as f32;
        let mean = gains.iter().sum::<f32>() / count;
        let spread: f32 = gains.iter().map(|gain| (gain - mean).powi(2)).sum();
        mean > (spread / (count - 1.0) / count).sqrt()
    }
}

impl Player for Thinker {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        let decision = game.decision().filter(|d| d.side == self.side)?;
        self.looked(game);
        let usual = match self.side {
            Side::Corp => corp::answer(game),
            Side::Runner => self.runner.answer(game),
        }?;
        if let Some(choice) = self.finish(game, decision) {
            return Some(choice);
        }
        if !is_worth_thinking_about(game, decision) {
            return Some(usual);
        }
        let view = game.view(self.side);
        let (mut choices, mut usual) = sensible(different(game, decision), usual, |choice| {
            self.is_too_soon(&view, choice) || is_a_spare(&view, choice)
        });
        let adviser = self.adviser.as_ref().filter(|_| self.effort.narrows);
        if let Some(advice) = adviser.and_then(|it| it.shares(game)) {
            let share = |choice: &Choice| {
                let at = decision.options.iter().position(|it| it == choice);
                at.map_or(0.0, |at| advice[at])
            };
            choices.retain(|choice| share(choice) >= WORTH_TRYING);
            let best = choices.iter().max_by(|a, b| share(a).total_cmp(&share(b)));
            usual = best.copied().unwrap_or(usual);
        }
        if choices.len() < 2 {
            return Some(usual);
        }
        Some(self.think(game, usual, choices))
    }

    fn saw(&mut self, event: &Event) {
        self.runner.saw(event);
        self.memory.saw(event);
    }
}

/// In how many imagined games a plan has to win to count on it.
pub(crate) const CERTAIN: u64 = 8;

/// The seeds of the games to imagine for a decision: different at every one, but
/// the same if asked again.
fn seeds(game: &Game) -> impl Iterator<Item = u64> + use<> {
    let decision = (game.choices_made() as u64) << 32;
    (0..).map(move |seed: u64| seed ^ decision)
}

/// How likely the adviser must be to make a choice for it to be tried out.
const WORTH_TRYING: f32 = 0.01;

/// Whether to try things out, or do what the simple player would.
fn is_worth_thinking_about(game: &Game, decision: &Decision) -> bool {
    match decision.kind {
        // Nobody can think their way to what the other has in mind.
        DecisionKind::MakeRoom
        | DecisionKind::Name
        | DecisionKind::Bid
        | DecisionKind::Trace { .. } => false,
        // The practice Runner already finds the cheapest way past ice.
        DecisionKind::Break | DecisionKind::SplitPayment => false,
        DecisionKind::Pay => decision.side == Side::Corp,
        // Everything there is seen anyway, and late in a game there is a lot of it.
        DecisionKind::Access => {
            let run = game.view(decision.side).run;
            run.is_none_or(|run| run.server != ServerId::Archives)
        }
        DecisionKind::Window if decision.side == Side::Runner => {
            let run = game.view(Side::Runner).run;
            run.is_none_or(|run| run.encounter.is_none())
        }
        _ => true,
    }
}

impl Thinker {
    /// Whether this rezzes an asset that does nothing yet. The Corp's turn has a
    /// window before it formally begins [5.6.1b], and until then such a card only
    /// shows the Runner what to trash. The games it imagines are too few to tell.
    fn is_too_soon(&self, view: &View, choice: Choice) -> bool {
        let (Choice::Rez(id) | Choice::RezWith { card: id, .. }) = choice else {
            return false;
        };
        let about_to_begin = view.active == self.side && view.turn > self.memory.turn();
        let card = view.in_servers().find(|card| card.card.id == id);
        let def = card.and_then(|card| card.card.known).map(|card| card.def);
        !about_to_begin && def.is_some_and(reading::waits_for_a_turn)
    }

    /// The opponent that comes with the game, on this side: it goes by all the
    /// networks there are.
    #[must_use]
    pub fn ours(side: Side, effort: Effort) -> Self {
        let thinker = match side {
            // The advice serves the Corp well: over 600 deals, trying out everything
            // won it 55 in 100 rather than 60.
            Side::Corp => Self::corp(effort),
            // The advice overlooks good runs: over 596 deals, trying out everything
            // won the Runner 36 in 100 rather than 31.
            Side::Runner => Self::runner(Effort {
                narrows: false,
                // What the Corp hides can nearly always stop it: in 358 games it
                // found one sure win, which was none.
                finishes: 0,
                ..effort
            }),
        };
        thinker.trained(Net::ours()).advised(Adviser::ours())
    }

    /// The Corp that thinks this hard.
    #[must_use]
    pub fn corp(effort: Effort) -> Self {
        Self {
            side: Side::Corp,
            effort,
            runner: Runner::default(),
            memory: Memory::default(),
            net: None,
            adviser: None,
        }
    }

    #[cfg(test)]
    pub(crate) const fn memory(&self) -> &Memory {
        &self.memory
    }

    /// Takes in how things stand, if it has to decide now. Answering does this
    /// too, so it is for games played back.
    pub(crate) fn looked(&mut self, game: &Game) {
        if game.decision().is_some_and(|it| it.side == self.side) {
            self.memory.looked(&game.view(self.side));
        }
    }

    /// The same, going by what a network has learned and not by rules of thumb.
    #[must_use]
    pub fn trained(self, net: Arc<Net>) -> Self {
        Self {
            net: Some(net),
            ..self
        }
    }

    /// The same, asking a network what is worth trying.
    #[must_use]
    pub fn advised(self, adviser: Arc<Adviser>) -> Self {
        Self {
            adviser: Some(adviser),
            ..self
        }
    }

    /// The Runner that thinks this hard.
    #[must_use]
    pub fn runner(effort: Effort) -> Self {
        Self {
            side: Side::Runner,
            ..Self::corp(effort)
        }
    }

    /// What wins this turn for certain, as far as it can tell.
    fn finish(&self, game: &Game, decision: &Decision) -> Option<Choice> {
        if self.effort.finishes == 0 || decision.options.len() < 2 {
            return None;
        }
        let view = game.view(self.side);
        if view.active != self.side || !winning::in_reach(&view) {
            return None;
        }
        let deck = self.deck_guess(game);
        let games: Vec<Game> = seeds(game)
            .take(CERTAIN as usize)
            .map(|seed| game.imagine_with(seed, &mut deck.clone()))
            .collect();
        Search::new(self.side, game.turn(), self.effort.finishes).choice(&games)
    }

    /// The Runner in the game imagined for this seed. The Corp cannot know what
    /// kind of Runner it faces, so it expects every kind in turn.
    fn runner_for(&self, seed: u64) -> Runner {
        match self.side {
            Side::Corp => self.runner.as_kind(seed as usize),
            Side::Runner => self.runner.clone(),
        }
    }

    /// Tries everything out in the same imagined games, giving more of them to
    /// what looks best. What the simple player would do stays in to the end
    /// and is only passed over for something clearly better.
    fn think(&self, game: &Game, usual: Choice, choices: Vec<Choice>) -> Choice {
        let last_turn = last_turn(game.turn() + self.effort.turns);
        let deck = self.deck_guess(game);
        let mut tried: Vec<Tried> = [usual]
            .into_iter()
            .chain(choices.into_iter().filter(|choice| *choice != usual))
            .map(|choice| Tried {
                choice,
                results: Vec::new(),
            })
            .collect();
        let mut seeds = seeds(game);
        for round in 0..self.effort.rounds {
            let seeds: Vec<u64> = seeds
                .by_ref()
                .take((self.effort.games as usize) << round)
                .collect();
            let choices: Vec<Choice> = tried.iter().map(|tried| tried.choice).collect();
            let results = self.imagine(game, &deck, &seeds, &choices, last_turn);
            for (tried, results) in tried.iter_mut().zip(results) {
                let wrong = self.wrong_about(game, tried.choice);
                tried
                    .results
                    .extend(results.iter().map(|chance| at_odds(*chance, wrong)));
            }
            let rest = &mut tried[1..];
            rest.sort_by(|a, b| b.mean().total_cmp(&a.mean()));
            tried.truncate(1 + tried.len() / 2);
        }
        let best = tried[1..].iter().find(|other| other.beats(&tried[0]));
        best.unwrap_or(&tried[0]).choice
    }

    /// How much better this choice looks to it than it is, the same every time it
    /// is asked. Small mistakes are more common than large ones.
    fn wrong_about(&self, game: &Game, choice: Choice) -> f32 {
        if self.effort.misjudges == 0.0 || self.net.is_none() {
            return 0.0;
        }
        let mut hasher = DefaultHasher::new();
        (game.setup().seed, game.choices_made(), choice).hash(&mut hasher);
        let dice = hasher.finish();
        let part = |bits: u64| (bits & 0xffff) as f32 / 65_535.0;
        self.effort.misjudges * (part(dice) - part(dice >> 16))
    }

    /// What the opponent's deck might be.
    fn deck_guess(&self, game: &Game) -> DeckGuess<'_> {
        let setup = game.setup();
        let deck = match self.side {
            Side::Corp => &setup.runner,
            Side::Runner => &setup.corp,
        };
        // Everyone can count the cards in a deck.
        let size = deck.cards.iter().map(|(_, copies)| copies).sum();
        let identity = cards::find(&deck.identity).expect("the game began with it");
        let view = game.view(self.side);
        DeckGuess::new(DeckNet::ours(), &self.memory, &view, identity, size)
    }

    /// Plays each choice in the game imagined for each seed. The results are by
    /// choice, then by seed, however many threads there are.
    fn imagine(
        &self,
        game: &Game,
        deck: &DeckGuess,
        seeds: &[u64],
        choices: &[Choice],
        last_turn: u32,
    ) -> Vec<Vec<f32>> {
        let play = |seed: &u64| -> Vec<f32> {
            let imagined = game.imagine_with(*seed, &mut deck.clone());
            let judge = Judge::new(self.net.as_deref(), &imagined);
            let play = |choice: &Choice| {
                let runner = self.runner_for(*seed);
                let adviser = self.adviser.as_deref();
                let looks = play_on(imagined.clone(), *choice, runner, adviser, last_turn);
                let looks = judge.outlook(&looks);
                match self.side {
                    Side::Corp => looks,
                    Side::Runner if self.net.is_some() => 1.0 - looks,
                    Side::Runner => -looks,
                }
            };
            choices.iter().map(play).collect()
        };
        let share = seeds.len().div_ceil(self.effort.threads.max(1)).max(1);
        let by_seed: Vec<Vec<f32>> = if share == seeds.len() {
            seeds.iter().map(play).collect()
        } else {
            thread::scope(|scope| {
                let some = |seeds: &'_ [u64]| seeds.iter().map(play).collect::<Vec<_>>();
                let shares = seeds.chunks(share);
                let workers: Vec<_> = shares.map(|s| scope.spawn(move || some(s))).collect();
                let results = workers.into_iter().map(|worker| worker.join());
                results
                    .flat_map(|results| results.expect("no game went wrong"))
                    .collect()
            })
        };
        let of_choice = |choice: usize| by_seed.iter().map(|results| results[choice]).collect();
        (0..choices.len()).map(of_choice).collect()
    }
}

/// This chance with its odds changed by a power of e. What is certain stays so.
fn at_odds(chance: f32, by: f32) -> f32 {
    if by == 0.0 {
        return chance;
    }
    let better = chance * by.exp();
    better / (better + (1.0 - chance))
}

/// Tells how good a game looks for the Corp.
struct Judge<'a> {
    net: Option<(&'a Net, Vec<Placed>)>,
}

impl<'a> Judge<'a> {
    fn new(net: Option<&'a Net>, game: &Game) -> Self {
        Self {
            net: net.map(|net| (net, net::decks(game.setup()))),
        }
    }

    /// Only comparisons mean anything, and only with the same judge.
    fn outlook(&self, game: &Game) -> f32 {
        match &self.net {
            Some((net, decks)) if game.outcome().is_none() => {
                net.chance(&Position::new(game), decks)
            }
            Some(_) => f32::from(game.outcome().is_some_and(|it| it.winner == Side::Corp)),
            None => outlook(game, &game.view(Side::Corp)),
        }
    }
}

/// The most choices to play on for. A few turns take far fewer, unless the
/// adviser goes round in circles. It is not asked in the second half of them, so
/// that the simple players can end that.
const MOST_CHOICES: usize = 1000;

/// The game a few turns after this choice.
fn play_on(
    mut game: Game,
    choice: Choice,
    mut runner: Runner,
    adviser: Option<&Adviser>,
    last_turn: u32,
) -> Game {
    let mut next = Some(choice);
    for made in 0..MOST_CHOICES {
        let Some(choice) = next else { break };
        let events = game.choose(choice).expect("only what is on offer is tried");
        for event in &events {
            runner.saw(&event.seen_by(Side::Runner));
        }
        if game.turn() >= last_turn {
            break;
        }
        // The Runner only keeps track of its answers while it gets past ice, and
        // there is no advice on that, so it need not be asked first.
        let adviser = adviser.filter(|_| made < MOST_CHOICES / 2);
        next = adviser
            .and_then(|adviser| adviser.best(&game))
            .or_else(|| runner.answer(&game))
            .or_else(|| corp::answer(&game));
    }
    game
}

/// The first of the Corp's turns that is no earlier than this one. The Corp
/// takes the odd ones.
const fn last_turn(turn: u32) -> u32 {
    turn | 1
}

/// Whether this installs an icebreaker that the Runner already has. The few turns a
/// player looks ahead do not show what a waste that is: played to the end from about
/// 170 such positions, it won 6 games more in 100 without.
fn is_a_spare(view: &View, choice: Choice) -> bool {
    let Choice::Install { card, .. } = choice else {
        return false;
    };
    // The Corp has no icebreakers.
    let own = view.own.hand.iter().find(|own| own.id == card);
    own.is_some_and(|own| {
        let mut rig = view.rig.iter().filter_map(|card| card.card.known);
        reading::is_enough_alone(own.def) && rig.any(|card| card.def.id == own.def.id)
    })
}

/// Leaves out what is wasted, unless a card leaves nothing else to do. What the
/// simple player would do makes way for something else if it is.
fn sensible(
    mut choices: Vec<Choice>,
    usual: Choice,
    is_wasted: impl Fn(Choice) -> bool,
) -> (Vec<Choice>, Choice) {
    if choices.iter().all(|choice| is_wasted(*choice)) {
        return (choices, usual);
    }
    choices.retain(|choice| !is_wasted(*choice));
    let usual = if !is_wasted(usual) {
        usual
    } else if choices.contains(&Choice::Pass) {
        Choice::Pass
    } else {
        choices[0]
    };
    (choices, usual)
}

/// Leaves out choices that come to the same: another copy of the same card in
/// the same place.
pub(crate) fn different(game: &Game, decision: &Decision) -> Vec<Choice> {
    let view = game.view(decision.side);
    let own = &view.own;
    let hand = || own.hand.iter().chain(&own.searching).chain(&own.discard);
    let name = |id: ObjectId| hand().find(|card| card.id == id).map(|card| card.def.id);
    let mut seen = HashSet::new();
    let is_new = |choice: &&Choice| match **choice {
        Choice::Play(id) | Choice::Target(id) | Choice::Discard(id) => {
            name(id).is_none_or(|name| seen.insert((name, None)))
        }
        Choice::Install { card, at } => {
            name(card).is_none_or(|name| seen.insert((name, Some((at, false)))))
        }
        Choice::InstallFaceup { card, at } => {
            name(card).is_none_or(|name| seen.insert((name, Some((at, true)))))
        }
        _ => true,
    };
    decision.options.iter().filter(is_new).copied().collect()
}

/// How well the Corp is doing, in credits. Either side winning is worth more
/// than anything else could be.
pub(crate) fn outlook(game: &Game, corp: &View) -> f32 {
    const WIN: f32 = 100.0;
    if let Some(outcome) = game.outcome() {
        return if outcome.winner == Side::Corp {
            WIN
        } else {
            -WIN
        };
    }
    // The last points count for more than the first.
    let points = |points: u32, to_win: u32| {
        let share = points as f32 / to_win.max(1) as f32;
        WIN * 0.6 * (share + share * share) / 2.0
    };
    let money = |credits: u32| {
        let credits = credits as f32;
        credits.min(15.0) + (credits - 15.0).clamp(0.0, 20.0) * 0.3
    };
    let ice: f32 = corp
        .servers
        .iter()
        .flat_map(|server| server.ice.iter().enumerate())
        .filter_map(|(depth, ice)| {
            let def = ice.card.known?.def;
            // Rezzed ice has been paid for. The third piece adds little.
            let worth = if ice.faceup {
                2.0 + def.cost as f32
            } else {
                2.0
            };
            Some(worth / (1.0 + depth as f32 * 0.5))
        })
        .sum();
    let root: f32 = corp
        .servers
        .iter()
        .flat_map(|server| &server.root)
        .filter_map(|card| {
            let def = card.card.known?.def;
            let advanced = card.counters[Counter::Advancement] as f32 * 1.5;
            if card.faceup && reading::wins_when_empty(def) {
                let left = card.counters[Counter::BadPublicity];
                return Some(8.0 + WIN * 0.3 / left.max(1) as f32);
            }
            Some(match def.card_type {
                CardType::Agenda { points, .. } => points as f32 * 2.0 + advanced,
                _ => 1.0 + advanced + card.counters[Counter::Credit] as f32 * 0.6,
            })
        })
        .sum();
    // Archives is the easiest place to steal from.
    let thrown_away = corp.own.discard.iter().map(|card| card.def.points());
    let thrown_away = thrown_away.sum::<u32>() as f32 * 5.0;
    let rig: f32 = corp
        .rig
        .iter()
        .filter_map(|card| card.card.known)
        .map(|card| worth::in_rig(card.def))
        .sum();
    let hosted: u32 = corp
        .rig
        .iter()
        .map(|card| card.counters[Counter::Credit])
        .sum();
    points(corp.own.points, corp.own.points_to_win)
        - points(corp.opponent.points, corp.opponent.points_to_win)
        + 0.8 * money(corp.own.credits)
        - 0.8 * money(corp.opponent.credits)
        + 0.8 * ice
        + root
        - thrown_away
        + corp.own.hand.len() as f32
        - corp.opponent.hand_size as f32 * 1.5
        - rig
        - hosted as f32 * 0.4
        + corp.tags as f32 * 3.0
        + corp.core_damage as f32 * 6.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decks::Matchup;

    const EFFORT: Effort = Effort {
        games: 2,
        rounds: 2,
        turns: 2,
        threads: 1,
        misjudges: 0.0,
        narrows: true,
        finishes: 0,
    };

    const WRONG: Effort = Effort {
        games: 1,
        rounds: 1,
        misjudges: 0.5,
        ..EFFORT
    };

    /// Plays a game and asks this player about each of its choices.
    fn ask_about(seed: u64, thinker: Thinker, check: impl FnMut(&mut Thinker, &Game, Choice)) {
        ask_about_in(Matchup::ANARCH_AGAINST_WEYLAND, seed, thinker, check);
    }

    fn ask_about_in(
        matchup: Matchup,
        seed: u64,
        mut thinker: Thinker,
        mut check: impl FnMut(&mut Thinker, &Game, Choice),
    ) {
        let (mut game, _) = Game::new(matchup.setup(seed)).expect("the decks can be played");
        let mut runner = Runner::default();
        while let Some(decision) = game.decision() {
            let choice = if decision.side == thinker.side {
                // The Runner remembers how far it has got with a piece of ice,
                // so the checks get to ask one that has not answered yet.
                let mut before = thinker.clone();
                let choice = thinker.answer(&game).expect("it answers its own decisions");
                check(&mut before, &game, choice);
                choice
            } else {
                let choice = corp::answer(&game).or_else(|| runner.answer(&game));
                choice.expect("a player answers its own decisions")
            };
            for event in game.choose(choice).expect("players make legal choices") {
                thinker.saw(&event.seen_by(thinker.side));
                runner.saw(&event.seen_by(Side::Runner));
            }
        }
    }

    /// The Runner sees nothing new on top of R&D until the Corp draws, and has
    /// to know that when it imagines another run there.
    #[test]
    fn it_remembers_what_it_left_on_top_of_rd() {
        /// Runs R&D, and tells what is still on top afterwards.
        fn run(game: &mut Game, mut saw: impl FnMut(&Event)) -> Option<&'static str> {
            let mut top = None;
            let mut next = Choice::Run(ServerId::Rd);
            loop {
                for event in game.choose(next).expect("nothing is in the way") {
                    let event = event.seen_by(Side::Runner);
                    saw(&event);
                    match event {
                        Event::Accessed { card, .. } => top = card.known.map(|card| card.def.id),
                        Event::Stolen { .. } => top = None,
                        _ => {}
                    }
                }
                let options = &game.decision().expect("the game goes on").options;
                let on = [Choice::Continue, Choice::Pass];
                match on.into_iter().find(|choice| options.contains(choice)) {
                    Some(choice) => next = choice,
                    None => return top,
                }
            }
        }
        let mut left = 0;
        for seed in 0..8 {
            let mut thinker = Thinker::runner(EFFORT);
            let (mut game, _) =
                Game::new(Matchup::STARTER.setup(seed)).expect("the decks can be played");
            while game.view(Side::Runner).own.clicks < 4 {
                for event in game
                    .choose(crate::script::waits(&game))
                    .expect("it is an option")
                {
                    thinker.saw(&event.seen_by(Side::Runner));
                }
            }
            let top = run(&mut game, |event| thinker.saw(event));
            if top.is_none() {
                continue;
            }
            left += 1;
            for seed in 0..8 {
                let mut again = game.imagine_with(seed, &mut thinker.deck_guess(&game));
                assert_eq!(run(&mut again, |_| {}), top);
            }
        }
        assert!(left > 0, "it stole everything");
    }

    /// What an asset gives as a turn begins cannot come any sooner, so there is no
    /// reason to show it to the Runner before.
    #[test]
    fn it_keeps_assets_hidden_until_they_do_something() {
        let quick = Effort {
            games: 1,
            rounds: 1,
            turns: 1,
            ..EFFORT
        };
        let (mut early, mut in_time) = (0, 0);
        for seed in 1..=4 {
            let corp = Thinker::corp(quick);
            ask_about_in(Matchup::STARTER, seed, corp, |corp, game, choice| {
                let view = game.view(Side::Corp);
                let root = view.servers.iter().flat_map(|server| &server.root);
                let cards = root.filter_map(|card| card.card.known);
                let options = &game.decision().expect("it was asked something").options;
                for card in cards.filter(|card| card.def.id == "nico_campaign") {
                    let rez = Choice::Rez(card.id);
                    if !options.contains(&rez) {
                        continue;
                    }
                    if view.active == Side::Corp && view.turn > corp.memory.turn() {
                        in_time += 1;
                        assert!(!corp.is_too_soon(&game.view(Side::Corp), rez));
                    } else {
                        early += 1;
                        assert_ne!(choice, rez);
                    }
                }
            });
        }
        assert!(early > 0 && in_time > 0, "{early} and {in_time}");
    }

    #[test]
    fn it_never_installs_an_icebreaker_that_it_has() {
        let quick = Effort {
            games: 1,
            rounds: 1,
            turns: 1,
            ..EFFORT
        };
        let mut offered = 0;
        for seed in 1..=4 {
            ask_about(seed, Thinker::runner(quick), |_, game, choice| {
                let view = game.view(Side::Runner);
                let options = &game.decision().expect("it was asked something").options;
                let spare = |choice: &&Choice| is_a_spare(&view, **choice);
                offered += options.iter().filter(spare).count();
                assert!(!is_a_spare(&view, choice), "{choice:?}");
            });
        }
        assert!(offered > 0);
    }

    /// Rigging Up has the Runner install something, even if all they have is a
    /// second copy of an icebreaker.
    #[test]
    fn what_is_wasted_is_only_left_out_for_something_else() {
        use Choice::{Draw, GainCredit, Pass};
        let sensible =
            |choices: &[Choice], usual| sensible(choices.to_vec(), usual, |choice| choice == Draw);
        assert_eq!(sensible(&[Draw], Draw), (vec![Draw], Draw));
        assert_eq!(sensible(&[Draw, Pass], Draw), (vec![Pass], Pass));
        assert_eq!(
            sensible(&[Draw, GainCredit], Draw),
            (vec![GainCredit], GainCredit)
        );
        let kept = (vec![GainCredit, Pass], GainCredit);
        assert_eq!(sensible(&[GainCredit, Draw, Pass], GainCredit), kept);
    }

    #[test]
    fn a_second_icebreaker_only_helps_if_the_first_is_used_up() {
        let enough = |id| reading::is_enough_alone(cards::find(id).expect("there is such a card"));
        for id in ["cleaver", "buzzsaw", "hyperbaric"] {
            assert!(enough(id), "{id}");
        }
        for id in ["propeller", "hantu", "mayfly", "slap_vandal", "leech"] {
            assert!(!enough(id), "{id}");
        }
    }

    #[test]
    fn only_some_assets_do_nothing_until_a_turn_begins() {
        let waits = |id| reading::waits_for_a_turn(cards::find(id).expect("there is such a card"));
        for id in ["nico_campaign", "otto_campaign", "clearinghouse"] {
            assert!(waits(id), "{id}");
        }
        // One tags whoever trashes it, and one is used with clicks.
        for id in ["public_access_plaza", "regolith_mining_license"] {
            assert!(!waits(id), "{id}");
        }
    }

    /// If the other player had another deck, and both lay in another order, it
    /// would do exactly the same.
    #[test]
    fn it_does_not_cheat() {
        // Nor does what it gets wrong hang on what it cannot see.
        let erring = [Thinker::corp(WRONG), Thinker::runner(WRONG)];
        let erring = erring.map(|thinker| thinker.trained(Net::ours()));
        let usual = [Thinker::corp(EFFORT), Thinker::runner(EFFORT)];
        let advised = usual.clone().map(|thinker| {
            let thinker = thinker.trained(Net::ours());
            thinker.advised(Adviser::ours())
        });
        for thinker in usual.into_iter().chain(erring).chain(advised) {
            let side = thinker.side;
            let mut asked = 0;
            ask_about(1, thinker, |thinker, game, choice| {
                // Its own guess is a deck like any other that fits what it saw.
                thinker.memory.looked(&game.view(side));
                let other = game.imagine_with(asked, &mut thinker.deck_guess(game));
                assert_eq!(thinker.answer(&other), Some(choice), "{side:?}");
                asked += 1;
            });
            assert!(asked > 20, "{side:?} was asked {asked} times");
        }
    }

    #[test]
    fn it_decides_the_same_on_any_number_of_threads() {
        ask_about(2, Thinker::corp(EFFORT), |corp, game, choice| {
            corp.effort.threads = 3;
            assert_eq!(corp.answer(game), Some(choice));
        });
    }

    #[test]
    fn it_can_be_wrong_about_anything_but_what_is_certain() {
        for by in [-4.0, -0.2, 0.2, 4.0] {
            assert_eq!([0.0, 1.0].map(|sure| at_odds(sure, by)), [0.0, 1.0]);
            let wrong = at_odds(0.5, by);
            assert_eq!(wrong > 0.5, by > 0.0);
            assert!(wrong > 0.0 && wrong < 1.0);
        }
        let thinker = Thinker::corp(WRONG).trained(Net::ours());
        let (mut asked, mut wrong) = (0, 0);
        ask_about(3, thinker, |thinker, game, choice| {
            assert_eq!(
                thinker.answer(game),
                Some(choice),
                "it is wrong the same way"
            );
            thinker.effort.misjudges = 0.0;
            asked += 1;
            wrong += u32::from(thinker.answer(game) != Some(choice));
        });
        assert!(wrong > 0 && wrong < asked, "{wrong} of {asked}");
    }
}
