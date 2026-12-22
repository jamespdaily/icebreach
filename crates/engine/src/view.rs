use crate::state::State;
use crate::{Card, CardDef, Side};

/// The game as one player is allowed to see it.
#[derive(Clone, Debug)]
pub struct View {
    /// Whose turn it is.
    pub active: Side,
    /// The turn number, counted across both players.
    pub turn: u32,
    /// The viewer's own side.
    pub own: OwnView,
    /// What the viewer can see of the other side.
    pub opponent: OpponentView,
    /// Cards being played.
    pub play_area: Vec<Card>,
}

/// A player's view of their own side.
#[derive(Clone, Debug)]
#[allow(missing_docs, reason = "the fields say what they are")]
pub struct OwnView {
    pub identity: &'static CardDef,
    pub credits: u32,
    pub clicks: u32,
    pub hand: Vec<Card>,
    pub deck_size: usize,
    pub discard: Vec<Card>,
}

/// A player's view of the other side.
#[derive(Clone, Debug)]
pub struct OpponentView {
    /// Their identity.
    pub identity: &'static CardDef,
    /// Credits in their pool.
    pub credits: u32,
    /// Clicks they have left.
    pub clicks: u32,
    /// Cards in their hand.
    pub hand_size: usize,
    /// Cards in their deck.
    pub deck_size: usize,
    /// Faceup cards in their discard pile.
    pub discard: Vec<Card>,
    /// How many more cards in their discard pile are face down.
    pub facedown_discards: usize,
}

impl View {
    pub(crate) fn new(state: &State, viewer: Side) -> Self {
        let own = &state.players[viewer];
        let opponent = &state.players[viewer.opponent()];
        let visible: Vec<Card> = opponent
            .discard
            .iter()
            .filter(|discarded| discarded.faceup)
            .map(|discarded| discarded.card)
            .collect();
        Self {
            active: state.active,
            turn: state.turn,
            own: OwnView {
                identity: own.identity,
                credits: own.credits,
                clicks: own.clicks,
                hand: own.hand.clone(),
                deck_size: own.deck.len(),
                discard: own.discard.iter().map(|d| d.card).collect(),
            },
            opponent: OpponentView {
                identity: opponent.identity,
                credits: opponent.credits,
                clicks: opponent.clicks,
                hand_size: opponent.hand.len(),
                deck_size: opponent.deck.len(),
                facedown_discards: opponent.discard.len() - visible.len(),
                discard: visible,
            },
            play_area: state.play_area.clone(),
        }
    }
}
