use crate::{Card, ObjectId, Outcome, SeenCard, ServerId, Side};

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
    /// The Corp set up a new remote server.
    ServerCreated { server: ServerId },
    /// A remote server was left empty, so it is gone.
    ServerRemoved { server: ServerId },
    /// A card was installed: in the root of a server, protecting it if the
    /// card is ice, or in the Runner's rig if there is no server.
    Installed {
        side: Side,
        card: SeenCard,
        server: Option<ServerId>,
        ice: bool,
    },
    /// The Corp turned an installed card face up.
    Rezzed { card: Card },
    /// The Corp advanced a card.
    Advanced { card: ObjectId },
    /// Advancement counters were placed on a card without advancing it.
    AdvancementPlaced { card: ObjectId, amount: u32 },
    /// Credits were placed on a card.
    CreditsPlaced { card: ObjectId, amount: u32 },
    /// Credits moved from a card to its controller's pool.
    CreditsTaken {
        side: Side,
        card: ObjectId,
        amount: u32,
    },
    /// An ability of a card began to resolve.
    AbilityUsed { side: Side, card: Card },
    /// The Corp scored an agenda.
    Scored { card: Card, points: u32 },
    /// A card went to its owner's discard pile.
    Trashed {
        side: Side,
        card: SeenCard,
        faceup: bool,
    },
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
            // The Corp installs face down [8.5.2] and a card trashed face down
            // stays that way [8.5.7]. Whether it is ice is plain to see.
            Self::Installed {
                side: Side::Corp,
                card,
                server,
                ice,
            } if viewer == Side::Runner => Self::Installed {
                side: Side::Corp,
                card: card.hidden(),
                server: *server,
                ice: *ice,
            },
            Self::Trashed {
                side,
                card,
                faceup: false,
            } if *side != viewer => Self::Trashed {
                side: *side,
                card: card.hidden(),
                faceup: false,
            },
            _ => self.clone(),
        }
    }

    /// Whether a player learned something new or chance was involved, which
    /// means choices before this point can no longer be taken back.
    #[must_use]
    pub const fn prevents_undo(&self) -> bool {
        matches!(
            self,
            Self::Shuffled { .. } | Self::Drew { .. } | Self::Rezzed { .. } | Self::Scored { .. }
        )
    }
}
