//! Plays either side by trying things out. For each choice it imagines many
//! games that fit what it can see, plays each a few turns on with the scripted
//! Corp against the practice Runner, and takes the choice that comes out best.
//!
//! It never looks at the other player's cards: [`Game::imagine`] deals a new one every
//! time.

use std::collections::HashSet;
use std::num::NonZero;
use std::sync::Arc;
use std::thread;

use icebreach_engine::{
    CardDef, CardType, Choice, Counter, Decision, DecisionKind, Event, Game, ObjectId, Side,
};

use crate::corp;
use crate::net::{self, Net, Placed, Position};
use crate::reading;
use crate::runner::Runner;
use crate::scoreboard::Player;

/// How hard to think.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// What tells how good a game looks, if not the rules of thumb.
    net: Option<Arc<Net>>,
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
        let usual = match self.side {
            Side::Corp => corp::answer(game),
            Side::Runner => self.runner.answer(game),
        }?;
        if !is_worth_thinking_about(game, decision) {
            return Some(usual);
        }
        let choices = different(game, decision);
        if choices.len() < 2 {
            return Some(usual);
        }
        Some(self.think(game, usual, choices))
    }

    fn saw(&mut self, event: &Event) {
        self.runner.saw(event);
    }
}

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
        DecisionKind::Window if decision.side == Side::Runner => {
            let run = game.view(Side::Runner).run;
            run.is_none_or(|run| run.encounter.is_none())
        }
        _ => true,
    }
}

impl Thinker {
    /// The Corp that thinks this hard.
    #[must_use]
    pub fn corp(effort: Effort) -> Self {
        Self {
            side: Side::Corp,
            effort,
            runner: Runner::default(),
            net: None,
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

    /// The Runner that thinks this hard.
    #[must_use]
    pub fn runner(effort: Effort) -> Self {
        Self {
            side: Side::Runner,
            ..Self::corp(effort)
        }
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
        let mut tried: Vec<Tried> = [usual]
            .into_iter()
            .chain(choices.into_iter().filter(|choice| *choice != usual))
            .map(|choice| Tried {
                choice,
                results: Vec::new(),
            })
            .collect();
        let mut seeds = 0..;
        for round in 0..self.effort.rounds {
            let seeds: Vec<u64> = seeds
                .by_ref()
                .take((self.effort.games as usize) << round)
                // Different at every decision, but the same if asked again.
                .map(|seed: u64| seed ^ ((game.choices_made() as u64) << 32))
                .collect();
            let choices: Vec<Choice> = tried.iter().map(|tried| tried.choice).collect();
            let results = self.imagine(game, &seeds, &choices, last_turn);
            for (tried, results) in tried.iter_mut().zip(results) {
                tried.results.extend(results);
            }
            let rest = &mut tried[1..];
            rest.sort_by(|a, b| b.mean().total_cmp(&a.mean()));
            tried.truncate(1 + tried.len() / 2);
        }
        let best = tried[1..].iter().find(|other| other.beats(&tried[0]));
        best.unwrap_or(&tried[0]).choice
    }

    /// Plays each choice in the game imagined for each seed. The results are by
    /// choice, then by seed, however many threads there are.
    fn imagine(
        &self,
        game: &Game,
        seeds: &[u64],
        choices: &[Choice],
        last_turn: u32,
    ) -> Vec<Vec<f32>> {
        let judge = Judge::new(self.net.as_deref(), game);
        let play = |seed: &u64| -> Vec<f32> {
            let imagined = game.imagine(*seed);
            let play = |choice: &Choice| {
                let looks = play_on(imagined.fork(), *choice, self.runner_for(*seed), last_turn);
                let looks = judge.outlook(&looks);
                match self.side {
                    Side::Corp => looks,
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
            Some(_) if outlook(game) > 0.0 => 1.0,
            Some(_) => 0.0,
            None => outlook(game),
        }
    }
}

/// The game a few turns after this choice.
fn play_on(mut game: Game, choice: Choice, mut runner: Runner, last_turn: u32) -> Game {
    let mut next = Some(choice);
    while let Some(choice) = next {
        let events = game.choose(choice).expect("only what is on offer is tried");
        for event in &events {
            runner.saw(&event.seen_by(Side::Runner));
        }
        if game.turn() >= last_turn {
            break;
        }
        next = corp::answer(&game).or_else(|| runner.answer(&game));
    }
    game
}

/// The first of the Corp's turns that is no earlier than this one. The Corp
/// takes the odd ones.
const fn last_turn(turn: u32) -> u32 {
    turn | 1
}

/// Leaves out choices that come to the same: another copy of the same card in
/// the same place.
fn different(game: &Game, decision: &Decision) -> Vec<Choice> {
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
pub(crate) fn outlook(game: &Game) -> f32 {
    const WIN: f32 = 100.0;
    if let Some(outcome) = game.outcome() {
        return if outcome.winner == Side::Corp {
            WIN
        } else {
            -WIN
        };
    }
    let corp = game.view(Side::Corp);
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
    let thrown_away = corp
        .own
        .discard
        .iter()
        .map(|card| match card.def.card_type {
            CardType::Agenda { points, .. } => points,
            _ => 0,
        });
    let thrown_away = thrown_away.sum::<u32>() as f32 * 5.0;
    let rig: f32 = corp
        .rig
        .iter()
        .filter_map(|card| card.card.known)
        .map(|card| worth_in_rig(card.def))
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

fn worth_in_rig(def: &CardDef) -> f32 {
    if def.is_icebreaker() {
        2.0 + def.cost as f32
    } else {
        1.0 + def.cost as f32 * 0.5
    }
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
    };

    /// Plays a game and asks this player about each of its choices.
    fn ask_about(
        seed: u64,
        mut thinker: Thinker,
        mut check: impl FnMut(&mut Thinker, &Game, Choice),
    ) {
        let matchup = Matchup::ANARCH_AGAINST_WEYLAND;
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

    /// If the other player held other cards, and both decks lay in another
    /// order, it would do exactly the same.
    #[test]
    fn it_does_not_cheat() {
        for thinker in [Thinker::corp(EFFORT), Thinker::runner(EFFORT)] {
            let side = thinker.side;
            let mut asked = 0;
            ask_about(1, thinker, |thinker, game, choice| {
                let other = game.imagine(asked);
                assert_eq!(thinker.answer(&other), Some(choice), "{side:?}");
                asked += 1;
            });
            assert!(asked > 30, "{side:?} was asked {asked} times");
        }
    }

    #[test]
    fn it_decides_the_same_on_any_number_of_threads() {
        ask_about(2, Thinker::corp(EFFORT), |corp, game, choice| {
            corp.effort.threads = 3;
            assert_eq!(corp.answer(game), Some(choice));
        });
    }
}
