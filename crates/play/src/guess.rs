//! What the Corp's facedown cards might be, going by what the Runner saw it do.
//!
//! A small network gives every card a weight for every place. It learned them
//! from games in which it is known what the cards were: `examples/guesses.rs`
//! plays those, and `tools/train_guess.py` learns from them.

use std::collections::HashMap;
use std::iter;
use std::sync::LazyLock;

use icebreach_engine::{
    CardDef, CardType, Cards, Counter, Event, IceKind, InstalledView, ObjectId, ServerId,
    ServerView, Side, Subtype, View,
};

use crate::deck_guess::in_sight;
use crate::net::{Layers, NetError, numbers_after_heading};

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
    /// Cards the Runner saw that are still where they were, if they are in R&D at
    /// all. Whatever leaves it becomes a new object, and so does everything in it
    /// when it is shuffled.
    left_in_rd: HashMap<ObjectId, &'static CardDef>,
    /// The ice being approached.
    approaching: Option<ObjectId>,
    left_alone: HashMap<ObjectId, LeftAlone>,
    /// The most copies of each card seen at the same time.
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
    /// The last turn that has formally begun.
    pub const fn turn(&self) -> u32 {
        self.turn
    }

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
            Event::Accessed { card, server, .. } => {
                if let Some(card) = card.known {
                    self.known.insert(card.id, card.def);
                    self.saw_together(iter::once(card.def));
                    if *server == ServerId::Rd {
                        self.left_in_rd.insert(card.id, card.def);
                    }
                }
            }
            Event::LookedAt {
                side: Side::Runner,
                deck: Side::Corp,
                cards: Cards::Known(cards),
            } => self
                .left_in_rd
                .extend(cards.iter().map(|card| (card.id, card.def))),
            // Only the Corp knows which of them it took, or in what order it left
            // them. With a single card there is nothing to hide.
            Event::LookedAt {
                side: Side::Corp,
                deck: Side::Corp,
                cards: Cards::Hidden(2..),
            }
            | Event::Arranged {
                side: Side::Corp,
                deck: Side::Corp,
                ..
            } => self.left_in_rd.clear(),
            // It keeps being the same card for as long as it stays there.
            Event::Revealed { cards, .. } => {
                let revealed = cards.iter().map(|card| (card.id, card.def));
                self.left_in_rd.extend(revealed.clone());
                self.known.extend(revealed);
                self.saw_together(cards.iter().map(|card| card.def));
            }
            Event::Found { card, .. } => self.saw_together(iter::once(card.def)),
            Event::SwappedIn { card, .. } => {
                self.installed.insert(card.id, self.turn);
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
        let facedown = self.facedown(view);
        let facedown = facedown.iter().filter_map(|card| card.known);
        self.saw_together(in_sight(view).into_iter().chain(facedown));
    }

    /// Takes note of cards that could all be seen at the same time.
    fn saw_together(&mut self, cards: impl Iterator<Item = &'static CardDef>) {
        let mut copies: HashMap<&str, usize> = HashMap::new();
        for def in cards {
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

    /// Cards that the Runner saw and that are what they were, if they are in R&D.
    #[must_use]
    pub const fn left_in_rd(&self) -> &HashMap<ObjectId, &'static CardDef> {
        &self.left_in_rd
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
    layers: Layers,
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
        let layers = Layers::read(numbers, &sizes)?;
        Ok(Self { layers })
    }

    /// How likely this card is to be each of these, to compare with each other,
    /// if it was not seen yet.
    #[must_use]
    pub fn weights(&self, card: &Facedown, cards: &[&'static CardDef]) -> Vec<f32> {
        let scores: Vec<f32> = cards
            .iter()
            .map(|def| self.layers.apply(&card.as_card(def))[0])
            .collect();
        let best = scores.iter().copied().fold(f32::MIN, f32::max);
        let shares: Vec<f32> = scores.iter().map(|score| (score - best).exp()).collect();
        let evenly = DOUBT * shares.iter().sum::<f32>() / shares.len() as f32;
        shares.iter().map(|share| share + evenly).collect()
    }
}

#[cfg(test)]
mod tests {
    use icebreach_engine::{Game, SeenCard, cards};

    use super::*;
    use crate::decks::Matchup;
    use crate::runner::Runner;
    use crate::{Scripted, scoreboard::play_and_tell};

    /// Plays games and shows the Runner's memory at each of its choices.
    fn watch(seeds: std::ops::Range<u64>, mut check: impl FnMut(&Game, &Memory)) {
        for seed in seeds {
            let mut memory = Memory::default();
            let setup = Matchup::ANARCH_AGAINST_WEYLAND.setup(seed);
            let runner = &mut Runner::default();
            play_and_tell(setup, &mut Scripted, runner, |game, events| {
                for event in events {
                    memory.saw(&event.seen_by(Side::Runner));
                }
                if game.decision().is_some_and(|it| it.side == Side::Runner) {
                    memory.looked(&game.view(Side::Runner));
                    check(game, &memory);
                }
            });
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

    /// Whatever the Corp shows of a card stays with it.
    #[test]
    fn it_remembers_what_it_is_shown() {
        let mut shown = 0;
        watch(0..3, |game, memory| {
            let corp = game.view(Side::Corp);
            let view = game.view(Side::Runner);
            for unknown in memory
                .facedown(&view)
                .iter()
                .filter(|it| it.known.is_none())
            {
                let there = corp.in_servers().find(|there| there.card.id == unknown.id);
                let card = there.expect("the Corp sees it").card;
                let known = card.known.expect("the Corp knows");
                let is_known = |memory: &Memory| {
                    let facedown = memory.facedown(&view);
                    let mut same = facedown.iter().filter(|it| it.id == unknown.id);
                    same.any(|it| it.known.is_some_and(|def| def.id == known.def.id))
                };
                let revealed = Event::Revealed {
                    side: Side::Corp,
                    cards: vec![known],
                };
                let swapped = Event::SwappedIn {
                    card,
                    seen: true,
                    old: card.id,
                    back: card,
                    faceup: false,
                    to_archives: false,
                };
                for event in [revealed, swapped] {
                    let mut memory = memory.clone();
                    memory.saw(&event);
                    assert!(is_known(&memory), "{event:?}");
                    shown += 1;
                }
                let mut memory = memory.clone();
                memory.saw(&Event::Found {
                    side: Side::Corp,
                    card: known,
                });
                assert!(memory.most_seen(known.def) > 0);
            }
        });
        assert!(shown > 0, "nothing was ever face down");
    }

    #[test]
    fn a_card_left_in_rd_stays_known_until_the_corp_may_have_moved_it() {
        let (game, _) = Game::new(Matchup::STARTER.setup(1)).expect("the decks can be played");
        let card = game.view(Side::Corp).own.hand[0];
        // Not hidden from the Corp, as with cards that say they are revealed.
        let accessed = Event::Accessed {
            card: SeenCard::from(card),
            server: ServerId::Rd,
            from_deck: false,
        };
        let looked = |side, cards| Event::LookedAt {
            side,
            deck: Side::Corp,
            cards,
        };
        let seen = looked(Side::Runner, Cards::Known(vec![card]));
        let revealed = Event::Revealed {
            side: Side::Corp,
            cards: vec![card],
        };
        for event in [accessed, seen, revealed] {
            let mut memory = Memory::default();
            memory.saw(&event);
            memory.saw(&looked(Side::Corp, Cards::Hidden(1)));
            assert!(memory.left_in_rd().contains_key(&card.id), "{event:?}");
            memory.saw(&looked(Side::Corp, Cards::Hidden(3)));
            assert!(memory.left_in_rd().is_empty(), "{event:?}");
        }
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
