use crate::{Card, Outcome, Side};

/// Something that happened, in the order it happened. Animation, sound and the
/// game log are built from these.
///
/// Events hold full information. Pass them through [`Event::seen_by`] before
/// showing them to a player.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the fields say what they are")]
pub enum Event {
    /// A player's deck was shuffled.
    Shuffled { side: Side },
    /// A player shuffled their starting hand back to draw another.
    Mulliganed { side: Side, cards: usize },
    /// A turn began. Turns count from 1 across both players.
    TurnBegan { side: Side, turn: u32 },
    /// A turn ended.
    TurnEnded { side: Side, turn: u32 },
    /// Clicks were gained.
    ClicksGained { side: Side, amount: u32 },
    /// Clicks were spent on an action.
    ClicksSpent { side: Side, amount: u32 },
    /// Clicks were lost to an effect.
    ClicksLost { side: Side, amount: u32 },
    /// Credits were gained.
    CreditsGained { side: Side, amount: u32 },
    /// Credits were spent.
    CreditsSpent { side: Side, amount: u32 },
    /// Cards moved from a player's deck to their hand.
    Drew { side: Side, cards: Cards },
    /// A card was played from hand.
    Played { side: Side, card: Card },
    /// A card went to its owner's discard pile face up.
    Trashed { side: Side, card: Card },
    /// Cards were discarded for being over the maximum hand size.
    Discarded { side: Side, cards: Cards },
    /// The game is over.
    GameEnded(Outcome),
}

/// Cards in an event, which one player may not be allowed to see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cards {
    /// The cards themselves.
    Known(Vec<Card>),
    /// Only how many there were.
    Hidden(usize),
}

impl Cards {
    fn hidden(&self) -> Self {
        match self {
            Self::Known(cards) => Self::Hidden(cards.len()),
            Self::Hidden(count) => Self::Hidden(*count),
        }
    }
}

impl Event {
    /// This event with anything `viewer` may not see taken out.
    #[must_use]
    pub fn seen_by(&self, viewer: Side) -> Self {
        match self {
            Self::Drew { side, cards } if *side != viewer => Self::Drew {
                side: *side,
                cards: cards.hidden(),
            },
            // The Corp discards face down; the heap is open [5.5.2a, 4.4.7b].
            Self::Discarded { side, cards } if *side == Side::Corp && viewer == Side::Runner => {
                Self::Discarded {
                    side: *side,
                    cards: cards.hidden(),
                }
            }
            _ => self.clone(),
        }
    }

    /// Whether a player learned something new or chance was involved, which
    /// means choices before this point can no longer be taken back.
    #[must_use]
    pub const fn prevents_undo(&self) -> bool {
        matches!(self, Self::Shuffled { .. } | Self::Drew { .. })
    }
}
