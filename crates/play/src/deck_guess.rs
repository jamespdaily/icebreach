//! What else might be in the opponent's deck, going by its identity and the
//! cards seen so far.
//!
//! A small network learned from decks that people published which cards go
//! together: `tools/train_decks.py` hides part of each and has it say what is
//! missing. A deck is filled in with it a few cards at a time, so the cards of
//! one guess go with each other and not only with what was seen.

use std::collections::HashMap;
use std::sync::LazyLock;

use icebreach_engine::{CardDef, CardType, Hunch, ObjectId, Side, View, agenda_points_for, cards};
use serde::Deserialize;

use crate::guess::{Guesser, Memory};
use crate::net::{Layer, NetError, cut_off_below_zero, numbers_after_heading};

/// How much the identity counts for, in copies of a card.
const IDENTITY: f32 = 3.0;
/// How many cards are added between one look at the deck and the next.
const AT_ONCE: usize = 4;

/// The first line of the file, which numbers follow.
#[derive(Deserialize)]
struct Heading {
    cards: Vec<String>,
    width: usize,
    hidden: usize,
}

/// What a trained network has learned about decks.
#[derive(Clone, Debug)]
pub struct DeckNet {
    /// How many cards there were when it was trained.
    inputs: usize,
    numbers: HashMap<&'static str, usize>,
    seen: Layer,
    hidden: Layer,
    next: Layer,
}

static OURS: LazyLock<DeckNet> = LazyLock::new(|| {
    let net = DeckNet::read(include_bytes!("../nets/decks.bin"));
    net.expect("it was trained for this version of the game")
});

impl DeckNet {
    /// The one that comes with the game.
    #[must_use]
    pub fn ours() -> &'static Self {
        &OURS
    }

    /// Reads what the training script wrote.
    ///
    /// # Errors
    ///
    /// If it is not a network like that.
    pub fn read(file: &[u8]) -> Result<Self, NetError> {
        let (heading, numbers): (Heading, _) = numbers_after_heading(file)?;
        let (count, width, hidden) = (heading.cards.len(), heading.width, heading.hidden);
        let sizes = [(count, width), (width, hidden), (hidden, count)];
        let expected = sizes.iter().map(|(from, to)| (from + 1) * to).sum();
        let found = numbers.len();
        if found != expected {
            return Err(NetError::Size { found, expected });
        }
        let known = heading.cards.iter().zip(0..);
        let mut numbers = numbers.into_iter();
        let [seen, hidden, next] = sizes.map(|(from, to)| Layer::read(&mut numbers, from, to));
        Ok(Self {
            inputs: count,
            // A card nobody has published a deck with yet is not expected.
            numbers: known
                .filter_map(|(id, number)| Some((cards::find(id)?.id, number)))
                .collect(),
            seen,
            hidden,
            next,
        })
    }

    /// How well every card goes with a deck of these, by its number.
    fn scores(&self, deck: &[f32]) -> Vec<f32> {
        [&self.hidden, &self.next]
            .into_iter()
            .fold(self.seen.apply(deck), |mut inner, layer| {
                cut_off_below_zero(&mut inner);
                layer.apply(&inner)
            })
    }
}

/// A card that could be in the deck.
#[derive(Clone, Debug)]
struct Candidate {
    def: &'static CardDef,
    /// Its number in the network, unless nobody has published a deck with it.
    number: Option<usize>,
    /// How many copies the deck is known or taken to have.
    copies: usize,
    /// How many of those are out of sight, and not placed yet.
    out_of_sight: usize,
    limit: usize,
    points: u32,
}

/// A deck being filled in, for one imagined game.
#[derive(Clone, Debug)]
pub struct DeckGuess<'a> {
    net: &'a DeckNet,
    candidates: Vec<Candidate>,
    /// Copies by number in the network, and the identity.
    deck: Vec<f32>,
    /// How likely the next card is to be each of the candidates.
    chances: Vec<f32>,
    /// Cards added since those were worked out.
    added: usize,
    /// How many cards are out of sight altogether.
    hidden: usize,
    /// Agenda points the deck still needs.
    points: u32,
    /// What there is to go by for each facedown card, by candidate.
    facedown: HashMap<ObjectId, Vec<f32>>,
    known: HashMap<ObjectId, &'static CardDef>,
}

impl<'a> DeckGuess<'a> {
    /// What a player with this view and memory can tell about a deck of `size`
    /// cards for this identity, as it was when the game began.
    #[must_use]
    pub fn new(
        net: &'a DeckNet,
        memory: &Memory,
        view: &View,
        identity: &CardDef,
        size: usize,
    ) -> Self {
        let facedown = memory.facedown(view);
        let known: HashMap<_, _> = facedown
            .iter()
            .filter_map(|card| Some((card.id, card.known?)))
            .collect();
        let mut in_sight = in_sight(view);
        in_sight.extend(known.values());
        let mut candidates = Vec::new();
        let mut deck = vec![0.0; net.inputs];
        for def in cards::all().iter().filter(|def| def.side == identity.side) {
            let is = |other: &&&CardDef| other.id == def.id;
            let now = in_sight.iter().filter(is).count();
            let copies = memory.most_seen(def).max(now);
            let limit = def.copies_with(identity);
            if limit.max(copies) == 0 {
                continue;
            }
            let number = net.numbers.get(def.id).copied();
            if let Some(number) = number {
                deck[number] = copies as f32;
            }
            candidates.push(Candidate {
                def,
                number,
                copies,
                out_of_sight: copies - now,
                limit,
                points: match def.card_type {
                    CardType::Agenda { points, .. } => points,
                    _ => 0,
                },
            });
        }
        if let Some(number) = net.numbers.get(identity.id) {
            deck[*number] = IDENTITY;
        }
        let points = candidates
            .iter()
            .map(|card| card.points * card.copies as u32)
            .sum();
        let needed = match identity.side {
            Side::Corp => agenda_points_for(size),
            Side::Runner => 0,
        };
        let defs: Vec<_> = candidates.iter().map(|card| card.def).collect();
        let unknown = facedown.iter().filter(|card| card.known.is_none());
        let mut guess = Self {
            net,
            hidden: size.saturating_sub(in_sight.len()).max(1),
            points: needed.saturating_sub(points),
            facedown: unknown
                .map(|card| (card.id, Guesser::ours().weights(card, &defs)))
                .collect(),
            known,
            chances: Vec::new(),
            added: 0,
            candidates,
            deck,
        };
        guess.look_again();
        guess
    }

    /// The deck as far as it has been filled in.
    pub fn list(&self) -> impl Iterator<Item = (&'static CardDef, usize)> {
        let all = self.candidates.iter().map(|card| (card.def, card.copies));
        all.filter(|(_, copies)| *copies > 0)
    }

    /// Works out what goes with the deck as it is now.
    fn look_again(&mut self) {
        let scores = self.net.scores(&self.deck);
        let of = |card: &Candidate| card.number.map_or(f32::NEG_INFINITY, |at| scores[at]);
        let best = self.candidates.iter().map(of).fold(f32::MIN, f32::max);
        self.chances = self
            .candidates
            .iter()
            .map(|card| (of(card) - best).exp())
            .collect();
        let sum: f32 = self.chances.iter().sum();
        for chance in &mut self.chances {
            *chance /= sum;
        }
        self.added = 0;
    }

    /// Whether the rules let the deck have one more.
    fn has_room(&self, card: &Candidate) -> bool {
        // It may have one more point than it needs [1.4.6a].
        let points = card.points == 0 || self.points > 0 && card.points <= self.points + 1;
        card.copies < card.limit && points
    }

    fn add(&mut self, at: usize) {
        let card = &mut self.candidates[at];
        card.copies += 1;
        self.points = self.points.saturating_sub(card.points);
        if let Some(number) = card.number {
            self.deck[number] += 1.0;
        }
        self.added += 1;
        if self.added == AT_ONCE {
            self.look_again();
        }
    }

    /// Adds a card out of those that `may` be, if any can.
    fn add_one(&mut self, dice: f32, may: impl Fn(&Candidate) -> bool) -> Option<&'static CardDef> {
        let chances = self.candidates.iter().zip(&self.chances);
        let weights: Vec<f32> = chances
            .map(|(card, chance)| {
                if may(card) && self.has_room(card) {
                    *chance
                } else {
                    0.0
                }
            })
            .collect();
        let at = pick(&weights, dice)?;
        self.add(at);
        Some(self.candidates[at].def)
    }
}

impl Hunch for DeckGuess<'_> {
    fn facedown(
        &mut self,
        card: ObjectId,
        suits: &dyn Fn(&CardDef) -> bool,
        dice: &mut dyn FnMut() -> f32,
    ) -> &'static CardDef {
        if let Some(known) = self.known.get(&card) {
            return known;
        }
        let here = self.facedown.get(&card);
        let weigh = |(at, card): (usize, &Candidate)| {
            if !suits(card.def) {
                return 0.0;
            }
            let more = if self.has_room(card) {
                self.chances[at]
            } else {
                0.0
            };
            // How many there should be out of sight.
            let copies = card.out_of_sight as f32 + self.hidden as f32 * more;
            copies * here.map_or(1.0, |weights| weights[at])
        };
        let weights: Vec<f32> = self.candidates.iter().enumerate().map(weigh).collect();
        let Some(at) = pick(&weights, dice()) else {
            let any = cards::all()
                .iter()
                .find(|def| def.side == Side::Corp && suits(def));
            return any.expect("some card can be there");
        };
        let it = &mut self.candidates[at];
        let def = it.def;
        if it.out_of_sight > 0 {
            it.out_of_sight -= 1;
        } else {
            self.add(at);
        }
        def
    }

    fn elsewhere(&mut self, count: usize, dice: &mut dyn FnMut() -> f32) -> Vec<&'static CardDef> {
        let mut found = Vec::with_capacity(count);
        for card in &mut self.candidates {
            let there = std::mem::take(&mut card.out_of_sight);
            found.extend(std::iter::repeat_n(card.def, there));
        }
        found.truncate(count);
        while found.len() < count {
            let agenda = self.points > 0;
            let card = self
                .add_one(dice(), |card| (card.points > 0) == agenda)
                .or_else(|| self.add_one(dice(), |_| true));
            // Only a deck that breaks the rules runs out of cards to have.
            let card = card.unwrap_or_else(|| self.candidates[0].def);
            found.push(card);
        }
        found
    }
}

/// One of these, as often as its weight says, unless they are all 0.
fn pick(weights: &[f32], dice: f32) -> Option<usize> {
    let mut left = weights.iter().sum::<f32>() * dice;
    let mut last = None;
    for (at, weight) in weights
        .iter()
        .enumerate()
        .filter(|(_, weight)| **weight > 0.0)
    {
        last = Some(at);
        left -= weight;
        if left < 0.0 {
            break;
        }
    }
    last
}

/// Every card of the opponent's that the player can see now.
pub(crate) fn in_sight(view: &View) -> Vec<&'static CardDef> {
    let theirs = view.opponent.identity.def.side;
    let opponent = &view.opponent;
    let piles = [
        &opponent.discard,
        &opponent.removed,
        &opponent.score_area,
        &view.own.score_area,
        &view.own.searching,
        &view.revealed,
    ];
    let piles = piles.into_iter().flatten().copied();
    let table = view
        .in_servers()
        .chain(&view.rig)
        .map(|installed| installed.card);
    let hosted = view.hosted.iter().map(|hosted| hosted.card);
    let run = view
        .run
        .iter()
        .flat_map(|run| run.left_there.iter().copied());
    let seen = table.chain(hosted).chain(run).chain(view.accessing);
    let seen = seen.chain(view.installing.map(|installing| installing.card));
    let seen = seen.filter_map(|card| card.known);
    let played = view.play_area.iter().map(|played| played.card);
    let all = piles.chain(seen).chain(played);
    let all = all.filter(|card| card.def.side == theirs);
    // A card being accessed is somewhere else as well.
    let all: HashMap<ObjectId, _> = all.map(|card| (card.id, card.def)).collect();
    all.into_values()
        .filter(|def| !matches!(def.card_type, CardType::Identity { .. }))
        .collect()
}

#[cfg(test)]
mod tests {
    use icebreach_engine::{Deck, DeckProblem, Game};

    use super::*;
    use crate::decks::Matchup;
    use crate::runner::Runner;
    use crate::{corp, scoreboard::Player};

    /// Every deck it makes up could be played, and has all that was seen.
    #[test]
    fn its_decks_follow_the_rules_and_fit_what_was_seen() {
        for seed in 0..4 {
            let setup = Matchup::ANARCH_AGAINST_WEYLAND.setup(seed);
            let (mut game, _) = Game::new(setup).expect("the decks can be played");
            let mut runner = Runner::default();
            let mut memories = [Memory::default(), Memory::default()];
            while let Some(decision) = game.decision() {
                let side = decision.side;
                let memory = &mut memories[side as usize];
                let view = game.view(side);
                memory.looked(&view);
                if game.choices_made() % 5 == 0 {
                    check(&game, side, memory, &view);
                }
                let choice = corp::answer(&game).or_else(|| runner.answer(&game));
                let choice = choice.expect("a player answers its own decisions");
                for event in game.choose(choice).expect("players make legal choices") {
                    runner.saw(&event.seen_by(Side::Runner));
                    memories[Side::Corp as usize].saw(&event.seen_by(Side::Corp));
                    memories[Side::Runner as usize].saw(&event.seen_by(Side::Runner));
                }
            }
        }
    }

    fn check(game: &Game, side: Side, memory: &Memory, view: &View) {
        let theirs = match side {
            Side::Corp => &game.setup().runner,
            Side::Runner => &game.setup().corp,
        };
        let size = theirs.cards.iter().map(|(_, copies)| copies).sum();
        let identity = cards::find(&theirs.identity).expect("it is in the game");
        let guess = DeckGuess::new(DeckNet::ours(), memory, view, identity, size);
        for seed in 0..3 {
            let mut guess = guess.clone();
            let other = game.imagine_with(seed, &mut guess);
            assert_eq!(other.view(side).turn, view.turn);
            let deck = Deck {
                identity: theirs.identity.clone(),
                cards: guess
                    .list()
                    .map(|(def, copies)| (def.id.to_owned(), copies))
                    .collect(),
                on_top: Vec::new(),
            };
            let made_up: usize = deck.cards.iter().map(|(_, copies)| copies).sum();
            assert_eq!(made_up, size, "{side:?} on turn {}", view.turn);
            for def in in_sight(view) {
                assert!(guess.list().any(|(card, _)| card.id == def.id));
            }
            // Its cards may cost more influence than there is: that only makes
            // the guess a little less likely.
            let problems = deck.problems().into_iter();
            let problems: Vec<_> = problems
                .filter(|problem| !matches!(problem, DeckProblem::TooMuchInfluence { .. }))
                .collect();
            assert!(problems.is_empty(), "{side:?}: {problems:?}");
        }
    }
}
