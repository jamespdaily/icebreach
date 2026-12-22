use std::ops::{Index, IndexMut};

use crate::rng::Rng;
use crate::setup::ResolvedDeck;
use crate::{Card, CardDef, Cards, Effect, Event, ObjectId, Side};

pub(crate) const STARTING_CREDITS: u32 = 5;
pub(crate) const STARTING_HAND: usize = 5;
pub(crate) const MAXIMUM_HAND_SIZE: usize = 5;

/// How a finished game ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Who won.
    pub winner: Side,
    /// Why they won.
    pub reason: WinReason,
}

/// The ways to win.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinReason {
    /// The Corp had to draw with too few cards in R&D [1.7.2c].
    CorpDeckedOut,
}

#[derive(Clone, Debug)]
pub(crate) struct Player {
    pub identity: &'static CardDef,
    pub credits: u32,
    pub clicks: u32,
    /// The last card is the top of the deck.
    pub deck: Vec<Card>,
    pub hand: Vec<Card>,
    pub discard: Vec<DiscardedCard>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DiscardedCard {
    pub card: Card,
    pub faceup: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Players {
    corp: Player,
    runner: Player,
}

impl Index<Side> for Players {
    type Output = Player;

    fn index(&self, side: Side) -> &Player {
        match side {
            Side::Corp => &self.corp,
            Side::Runner => &self.runner,
        }
    }
}

impl IndexMut<Side> for Players {
    fn index_mut(&mut self, side: Side) -> &mut Player {
        match side {
            Side::Corp => &mut self.corp,
            Side::Runner => &mut self.runner,
        }
    }
}

/// The facts of a game, and the basic changes that can be made to them. Every
/// change reports itself as an event.
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub players: Players,
    pub play_area: Vec<Card>,
    pub active: Side,
    pub turn: u32,
    pub outcome: Option<Outcome>,
    rng: Rng,
    next_object: u32,
}

impl State {
    pub fn new(seed: u64, corp: ResolvedDeck, runner: ResolvedDeck) -> Self {
        let mut next_object = 0;
        let mut player = |deck: ResolvedDeck| Player {
            identity: deck.identity,
            credits: STARTING_CREDITS,
            clicks: 0,
            deck: deck
                .cards
                .into_iter()
                .map(|def| new_object(&mut next_object, def))
                .collect(),
            hand: Vec::new(),
            discard: Vec::new(),
        };
        let players = Players {
            corp: player(corp),
            runner: player(runner),
        };
        Self {
            players,
            play_area: Vec::new(),
            active: Side::Corp,
            turn: 0,
            outcome: None,
            rng: Rng::new(seed),
            next_object,
        }
    }

    pub fn shuffle(&mut self, side: Side, events: &mut Vec<Event>) {
        let deck = &mut self.players[side].deck;
        self.rng.shuffle(deck);
        // Nobody can tell which card is which any more [1.12.3].
        for card in deck {
            *card = new_object(&mut self.next_object, card.def);
        }
        events.push(Event::Shuffled { side });
    }

    pub fn return_hand_to_deck(&mut self, side: Side, events: &mut Vec<Event>) {
        let player = &mut self.players[side];
        let cards = player.hand.len();
        player.deck.append(&mut player.hand);
        events.push(Event::Mulliganed { side, cards });
        self.shuffle(side, events);
    }

    /// Draws as many of `count` cards as the deck holds. The Corp loses if that
    /// is not all of them.
    pub fn draw(&mut self, side: Side, count: usize, events: &mut Vec<Event>) {
        let player = &mut self.players[side];
        let available = count.min(player.deck.len());
        let from = player.deck.len() - available;
        let drawn: Vec<Card> = player
            .deck
            .drain(from..)
            .rev()
            .map(|card| new_object(&mut self.next_object, card.def))
            .collect();
        player.hand.extend(&drawn);
        if !drawn.is_empty() {
            events.push(Event::Drew {
                side,
                cards: Cards::Known(drawn),
            });
        }
        if side == Side::Corp && available < count {
            self.end(Side::Runner, WinReason::CorpDeckedOut, events);
        }
    }

    fn end(&mut self, winner: Side, reason: WinReason, events: &mut Vec<Event>) {
        let outcome = Outcome { winner, reason };
        self.outcome = Some(outcome);
        events.push(Event::GameEnded(outcome));
    }

    pub fn gain_credits(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        self.players[side].credits += amount;
        events.push(Event::CreditsGained { side, amount });
    }

    pub fn spend_credits(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        let credits = &mut self.players[side].credits;
        *credits = credits
            .checked_sub(amount)
            .expect("only affordable choices are offered");
        events.push(Event::CreditsSpent { side, amount });
    }

    pub fn gain_clicks(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        self.players[side].clicks += amount;
        events.push(Event::ClicksGained { side, amount });
    }

    pub fn spend_click(&mut self, side: Side, events: &mut Vec<Event>) {
        let clicks = &mut self.players[side].clicks;
        *clicks = clicks
            .checked_sub(1)
            .expect("actions are offered only while clicks remain");
        events.push(Event::ClicksSpent { side, amount: 1 });
    }

    fn lose_clicks(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        let clicks = &mut self.players[side].clicks;
        let amount = amount.min(*clicks);
        *clicks -= amount;
        if amount > 0 {
            events.push(Event::ClicksLost { side, amount });
        }
    }

    pub fn apply(&mut self, effect: Effect, side: Side, events: &mut Vec<Event>) {
        match effect {
            Effect::GainCredits(amount) => self.gain_credits(side, amount, events),
            Effect::Draw(count) => self.draw(side, count, events),
            Effect::LoseClicks(amount) => self.lose_clicks(side, amount, events),
        }
    }

    /// Moves a card from hand to the play area as a new object.
    pub fn put_into_play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) -> Card {
        let from_hand = take(&mut self.players[side].hand, id);
        let card = new_object(&mut self.next_object, from_hand.def);
        self.play_area.push(card);
        events.push(Event::Played { side, card });
        card
    }

    /// Trashes a card from the play area.
    pub fn trash_from_play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let in_play = take(&mut self.play_area, id);
        let card = new_object(&mut self.next_object, in_play.def);
        self.players[side]
            .discard
            .push(DiscardedCard { card, faceup: true });
        events.push(Event::Trashed { side, card });
    }

    /// Discards cards from hand, all at once [5.5.4c].
    pub fn discard(&mut self, side: Side, ids: &[ObjectId], events: &mut Vec<Event>) {
        let mut cards = Vec::with_capacity(ids.len());
        for &id in ids {
            let from_hand = take(&mut self.players[side].hand, id);
            let card = new_object(&mut self.next_object, from_hand.def);
            self.players[side].discard.push(DiscardedCard {
                card,
                faceup: side == Side::Runner,
            });
            cards.push(card);
        }
        events.push(Event::Discarded {
            side,
            cards: Cards::Known(cards),
        });
    }
}

fn new_object(next: &mut u32, def: &'static CardDef) -> Card {
    let id = ObjectId(*next);
    *next += 1;
    Card { id, def }
}

fn take(zone: &mut Vec<Card>, id: ObjectId) -> Card {
    let position = zone
        .iter()
        .position(|card| card.id == id)
        .expect("choices name only cards in the zone they were offered from");
    zone.remove(position)
}
