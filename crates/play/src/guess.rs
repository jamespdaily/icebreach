//! What the Corp's facedown cards might be, going by what the Runner saw it do.
//!
//! A small network gives every card a weight for every place. It learned them
//! from games in which it is known what the cards were: `examples/guesses.rs`
//! plays those, and `tools/train_guess.py` learns from them.

use std::collections::HashMap;
use std::sync::LazyLock;

use icebreach_engine::{
    CardDef, CardType, Counter, Event, IceKind, InstalledView, ObjectId, ServerId, ServerView,
    Side, Subtype, View,
};

use crate::deck_guess::in_sight;
use crate::net::{Layer, NetError, cut_off_below_zero, numbers_after_heading};

/// Numbers about a place and a card that could be there.
pub const NUMBERS: usize = PLACE_NUMBERS + CARD_NUMBERS;
const PLACE_NUMBERS: usize = 28;
const CARD_NUMBERS: usize = 20;
/// How much of every guess stays open to anything, because the next Corp may
/// not play like those it learned from.
const DOUBT: f32 = 0.15;

/// What a player remembers of the opponent's cards: which there were, and for
/// the Runner, what there is to go by about those that are face down.
#[derive(Clone, Debug, Default)]
pub struct Memory {
    turn: u32,
    /// The Corp's credits when the Runner last had something to decide.
    credits: u32,
    installed: HashMap<ObjectId, u32>,
    /// Cards that have been seen and may be face down again.
    known: HashMap<ObjectId, &'static CardDef>,
    /// The ice being approached.
    approaching: Option<ObjectId>,
    left_alone: HashMap<ObjectId, LeftAlone>,
    /// The most copies of each of the opponent's cards seen at the same time.
    most_seen: HashMap<&'static str, usize>,
}

/// How often the Corp let the Runner past ice and did not rez it, and the most
/// credits it had when it did.
#[derive(Clone, Copy, Debug, Default)]
struct LeftAlone {
    times: u32,
    credits: u32,
}

impl Memory {
    /// Takes in something that happened, as the Runner sees it.
    pub fn saw(&mut self, event: &Event) {
        match event {
            Event::TurnBegan { turn, .. } => self.turn = *turn,
            Event::Installed {
                side: Side::Corp,
                card,
                ..
            } => {
                self.installed.insert(card.id, self.turn);
                self.known.remove(&card.id);
                self.left_alone.remove(&card.id);
            }
            Event::Accessed { card, .. } => {
                if let Some(card) = card.known {
                    self.known.insert(card.id, card.def);
                }
            }
            Event::Rezzed { card } | Event::Derezzed { card } => {
                self.known.insert(card.id, card.def);
            }
            Event::IceApproached { card } => self.approaching = Some(*card),
            Event::IcePassed { rezzed: false } => {
                if let Some(card) = self.approaching.take() {
                    let left = self.left_alone.entry(card).or_default();
                    left.times += 1;
                    left.credits = left.credits.max(self.credits);
                }
            }
            _ => {}
        }
    }

    /// Takes note of what is on the table when the player has to decide.
    pub fn looked(&mut self, view: &View) {
        self.credits = view.opponent.credits;
        let mut copies: HashMap<&str, usize> = HashMap::new();
        let facedown = self.facedown(view);
        let facedown = facedown.iter().filter_map(|card| card.known);
        for def in in_sight(view).into_iter().chain(facedown) {
            *copies.entry(def.id).or_default() += 1;
        }
        for (card, copies) in copies {
            let most = self.most_seen.entry(card).or_default();
            *most = copies.max(*most);
        }
    }

    /// The most copies of this card the opponent was seen to have.
    #[must_use]
    pub fn most_seen(&self, def: &CardDef) -> usize {
        self.most_seen.get(def.id).copied().unwrap_or(0)
    }

    /// Everything the Corp has on the table that the Runner cannot see now.
    #[must_use]
    pub fn facedown(&self, view: &View) -> Vec<Facedown> {
        let mut all = Vec::new();
        if view.opponent.identity.def.side == Side::Runner {
            return all;
        }
        for server in &view.servers {
            for (ice, cards) in [(true, &server.ice), (false, &server.root)] {
                for (at, card) in cards.iter().enumerate() {
                    // The Runner sees one while accessing it.
                    if !card.faceup && card.card.known.is_none() {
                        all.push(self.facedown_card(view, server, ice, at, card));
                    }
                }
            }
        }
        all
    }

    fn facedown_card(
        &self,
        view: &View,
        server: &ServerView,
        ice: bool,
        at: usize,
        card: &InstalledView,
    ) -> Facedown {
        let id = card.card.id;
        let left = self.left_alone.get(&id).copied().unwrap_or_default();
        let since = self.installed.get(&id).copied().unwrap_or(view.turn);
        // Two turns are one of the Corp's.
        let age = (view.turn.saturating_sub(since) / 2) as f32;
        let advanced = card.counters[Counter::Advancement] as f32;
        let credits = view.opponent.credits as f32;
        let is = |is: bool| f32::from(u8::from(is));
        let rezzed = |cards: &[InstalledView]| cards.iter().filter(|card| card.faceup).count();
        let place = [
            is(ice),
            is(server.id == ServerId::Hq),
            is(server.id == ServerId::Rd),
            is(server.id == ServerId::Archives),
            server.ice.len().min(4) as f32 / 2.0,
            is(server.ice.is_empty()),
            rezzed(&server.ice).min(3) as f32,
            is(ice && at + 1 == server.ice.len()),
            is(at == 0),
            is(advanced >= 1.0),
            is(advanced >= 2.0),
            is(advanced >= 3.0),
            advanced.min(6.0) / 3.0,
            is(age >= 1.0),
            is(age >= 2.0),
            is(age >= 3.0),
            age.min(8.0) / 4.0,
            is(left.times >= 1),
            is(left.times >= 2),
            left.credits.min(20) as f32 / 10.0,
            credits.min(20.0) / 10.0,
            is(credits < 3.0),
            view.opponent.points as f32 / 7.0,
            view.own.points as f32 / 7.0,
            view.turn.min(40) as f32 / 20.0,
            server.root.len().min(3) as f32 / 2.0,
            rezzed(&server.root).min(2) as f32,
            view.servers.len().min(8) as f32 / 4.0,
        ];
        Facedown {
            id,
            known: self.known.get(&id).copied(),
            place,
            left,
            credits,
        }
    }
}

/// A facedown card on the table and what there is to go by.
#[derive(Clone, Debug)]
pub struct Facedown {
    /// The card.
    pub id: ObjectId,
    /// What it is, if the Runner has seen it.
    pub known: Option<&'static CardDef>,
    place: [f32; PLACE_NUMBERS],
    left: LeftAlone,
    credits: f32,
}

impl Facedown {
    /// All there is to go by when asking whether it is this card.
    #[must_use]
    pub fn as_card(&self, def: &CardDef) -> Vec<f32> {
        let is = |is: bool| f32::from(u8::from(is));
        let cost = def.cost as f32;
        let (points, requirement) = match def.card_type {
            CardType::Agenda {
                points,
                requirement,
            } => (points as f32, requirement as f32),
            _ => (0.0, 0.0),
        };
        let could_have = self.left.times > 0 && cost <= self.left.credits as f32;
        let card = [
            is(def.is_agenda()),
            is(matches!(def.card_type, CardType::Asset { .. })),
            is(matches!(def.card_type, CardType::Upgrade { .. })),
            is(def.is_ice()),
            points / 3.0,
            requirement / 5.0,
            is(def.is_advanceable()),
            is(def.is(Subtype::Ambush)),
            def.trash_cost().unwrap_or(0) as f32 / 5.0,
            cost.min(12.0) / 6.0,
            is(cost == 0.0),
            is(def.is_kind(IceKind::Barrier)),
            is(def.is_kind(IceKind::CodeGate)),
            is(def.is_kind(IceKind::Sentry)),
            def.strength().unwrap_or(0) as f32 / 5.0,
            def.subroutines().count() as f32 / 3.0,
            is(def.unique),
            is(could_have),
            is(cost <= self.credits),
            (self.credits - cost).clamp(-6.0, 6.0) / 6.0,
        ];
        self.place.iter().chain(&card).copied().collect()
    }
}

/// What a trained network has learned about facedown cards.
#[derive(Clone, Debug)]
pub struct Guesser {
    layers: Vec<Layer>,
}

static OURS: LazyLock<Guesser> = LazyLock::new(|| {
    let guesser = Guesser::read(include_bytes!("../nets/guess.bin"));
    guesser.expect("it was trained for this version of the game")
});

impl Guesser {
    /// The one that comes with the game.
    #[must_use]
    pub fn ours() -> &'static Self {
        &OURS
    }

    /// Reads what the training script wrote: the size of each layer, and then
    /// the numbers.
    ///
    /// # Errors
    ///
    /// If it was made to go by other numbers than these.
    pub fn read(file: &[u8]) -> Result<Self, NetError> {
        let (sizes, numbers): (Vec<usize>, _) = numbers_after_heading(file)?;
        if sizes.first() != Some(&NUMBERS) || sizes.last() != Some(&1) {
            return Err(NetError::Layout);
        }
        let layers = || sizes.windows(2).map(|size| (size[0], size[1]));
        let expected = layers().map(|(from, to)| (from + 1) * to).sum();
        let found = numbers.len();
        if found != expected {
            return Err(NetError::Size { found, expected });
        }
        let mut numbers = numbers.into_iter();
        Ok(Self {
            layers: layers()
                .map(|(from, to)| Layer::read(&mut numbers, from, to))
                .collect(),
        })
    }

    /// How likely this card is to be each of these, to compare with each other,
    /// if it was not seen yet.
    #[must_use]
    pub fn weights(&self, card: &Facedown, cards: &[&'static CardDef]) -> Vec<f32> {
        let scores: Vec<f32> = cards
            .iter()
            .map(|def| self.score(card.as_card(def)))
            .collect();
        let best = scores.iter().copied().fold(f32::MIN, f32::max);
        let shares: Vec<f32> = scores.iter().map(|score| (score - best).exp()).collect();
        let evenly = DOUBT * shares.iter().sum::<f32>() / shares.len() as f32;
        shares.iter().map(|share| share + evenly).collect()
    }

    fn score(&self, mut numbers: Vec<f32>) -> f32 {
        for (at, layer) in self.layers.iter().enumerate() {
            if at > 0 {
                cut_off_below_zero(&mut numbers);
            }
            numbers = layer.apply(&numbers);
        }
        numbers[0]
    }
}

#[cfg(test)]
mod tests {
    use icebreach_engine::{Game, cards};

    use super::*;
    use crate::decks::Matchup;
    use crate::runner::Runner;
    use crate::{corp, scoreboard::Player};

    /// Plays games and shows the Runner's view and memory at each of its choices.
    fn watch(seeds: std::ops::Range<u64>, mut check: impl FnMut(&Game, &Memory)) {
        for seed in seeds {
            let setup = Matchup::ANARCH_AGAINST_WEYLAND.setup(seed);
            let (mut game, _) = Game::new(setup).expect("the decks can be played");
            let (mut runner, mut memory) = (Runner::default(), Memory::default());
            while let Some(decision) = game.decision() {
                if decision.side == Side::Runner {
                    memory.looked(&game.view(Side::Runner));
                    check(&game, &memory);
                }
                let choice = corp::answer(&game).or_else(|| runner.answer(&game));
                let choice = choice.expect("a player answers its own decisions");
                for event in game.choose(choice).expect("players make legal choices") {
                    let event = event.seen_by(Side::Runner);
                    runner.saw(&event);
                    memory.saw(&event);
                }
            }
        }
    }

    #[test]
    fn what_it_remembers_is_really_there() {
        let mut remembered = 0;
        watch(0..40, |game, memory| {
            let corp = game.view(Side::Corp);
            for card in memory.facedown(&game.view(Side::Runner)) {
                let there = corp.in_servers().find(|there| there.card.id == card.id);
                let there = there
                    .and_then(|there| there.card.known)
                    .expect("the Corp knows");
                if let Some(known) = card.known {
                    assert_eq!(known.id, there.def.id);
                    remembered += 1;
                }
            }
        });
        assert!(remembered > 0, "nothing was ever remembered");
    }

    #[test]
    fn nothing_is_ruled_out() {
        let deck: Vec<_> = cards::all()
            .iter()
            .filter(|def| def.side == Side::Corp)
            .collect();
        watch(0..3, |game, memory| {
            for card in memory.facedown(&game.view(Side::Runner)) {
                let weights = Guesser::ours().weights(&card, &deck);
                let possible = weights.iter().filter(|weight| **weight > 0.0).count();
                assert_eq!(possible, deck.len());
                assert!(weights.iter().all(|weight| weight.is_finite()));
            }
        });
    }
}
