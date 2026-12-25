use crate::{Condition, Cost, IceKind};

/// Why a player cannot use a card or make a run now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It is an action, and it is not their turn.
    NotYourTurn,
    /// It is an action, and a run is in progress.
    RunInProgress,
    /// It could be used, but not at this very moment.
    NotNow,
    /// Every action this time has to be unlike those before it.
    SameAction,
    /// It is used while encountering ice.
    NoEncounter,
    /// It is used while accessing a card.
    NotAccessing,
    /// It prevents something, and nothing of that kind is about to happen.
    NothingToPrevent,
    /// Ice is rezzed when the Runner approaches it.
    NotApproached,
    /// It is used only while this is true.
    Only(&'static Condition),
    /// The Corp trashes a resource only while the Runner is tagged.
    NotTagged,
    /// It was used already, and may be only once in a while.
    Used(Often),
    /// A card keeps it from being used.
    Barred,
    /// Nothing is there for it to do anything to.
    NothingToDo,
    /// It breaks only this kind of ice.
    WrongIce(IceKind),
    /// The ice being encountered is too strong for it.
    Weak {
        /// The strength of the ice.
        needs: u32,
        /// The strength of the icebreaker.
        has: u32,
    },
    /// It goes on ice, and there is none.
    NoIce,
    /// No server has room for it.
    NoServer,
    /// It takes up too much memory, whatever is trashed for it.
    Memory {
        /// What it takes up.
        needs: u32,
        /// What there can be for it.
        has: u32,
    },
    /// The agenda has too few advancement counters to be scored.
    Advancements {
        /// What it takes to score it.
        needs: u32,
        /// How many it has.
        has: u32,
    },
    /// It costs more clicks than there are.
    Clicks {
        /// What it costs.
        needs: u32,
        /// What is left.
        has: u32,
    },
    /// It costs more credits than there are to spend on it.
    Credits {
        /// What it costs.
        needs: u32,
        /// What there is.
        has: u32,
    },
    /// This cannot be paid.
    Cost(Cost),
}

/// How often something can be used, if not whenever its player likes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the names say what they are")]
pub enum Often {
    OncePerTurn,
    OncePerRun,
    OncePerEncounter,
}

/// Refuses something for this reason unless it holds.
pub(crate) const fn ensure(holds: bool, why: Refusal) -> Result<(), Refusal> {
    if holds { Ok(()) } else { Err(why) }
}

impl Refusal {
    /// How much this tells about a card that has several, from the least: when
    /// it can be used at all, then what is missing now.
    pub(crate) const fn telling(&self) -> u8 {
        match self {
            Self::NotNow | Self::SameAction => 0,
            Self::NoEncounter
            | Self::NotAccessing
            | Self::NothingToPrevent
            | Self::NotApproached => 1,
            Self::Only(_) | Self::NotTagged => 2,
            // Of two ways to use a card, this is about the one that is open now.
            Self::NothingToDo => 3,
            Self::NotYourTurn | Self::RunInProgress => 4,
            Self::Used(_) | Self::Barred => 5,
            Self::Clicks { .. } | Self::Credits { .. } | Self::Cost(_) => 6,
            Self::NoIce | Self::NoServer | Self::Memory { .. } | Self::Advancements { .. } => 7,
            Self::Weak { .. } => 8,
            Self::WrongIce(_) => 9,
        }
    }
}
