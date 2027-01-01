use serde::{Deserialize, Serialize};

use crate::{Card, CardName, Counter, Effect, ObjectId, Outcome, SeenCard, ServerId, Side};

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
    CreditsGained {
        side: Side,
        amount: u32,
        /// The card that gave them, unless it was the basic action.
        from: Option<Card>,
    },
    /// Credits were spent.
    CreditsSpent {
        side: Side,
        amount: u32,
        on: SpentOn,
    },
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
        faceup: bool,
    },
    /// The Corp turned an installed card face up.
    Rezzed { card: Card },
    /// The Corp advanced a card.
    Advanced { card: ObjectId },
    /// The Corp turned an installed card face down.
    Derezzed { card: Card },
    /// Counters were placed on a card without advancing it.
    CountersPlaced {
        card: ObjectId,
        counter: Counter,
        amount: u32,
    },
    /// Counters on a card were spent.
    CountersSpent {
        card: ObjectId,
        counter: Counter,
        amount: u32,
    },
    /// The Corp purged this many virus counters.
    Purged { amount: u32 },
    /// Credits moved from a card to its controller's pool.
    CreditsTaken { side: Side, card: Card, amount: u32 },
    /// An ability of a card began to resolve.
    AbilityUsed { side: Side, card: Card },
    /// The Corp scored an agenda.
    Scored { card: Card, points: i32 },
    /// A card went to its owner's discard pile.
    Trashed {
        side: Side,
        card: SeenCard,
        faceup: bool,
        /// Whether it was just played, and goes there because it is done. Those that
        /// linger in the play area do not.
        from_play: bool,
    },
    /// A player trashed cards from their hand.
    TrashedFromHand {
        side: Side,
        cards: Cards,
        /// Whether both players saw them first.
        revealed: bool,
    },
    /// A player forfeited an agenda.
    Forfeited { side: Side, card: Card },
    /// A card was put on another without being installed.
    Hosted {
        /// Whose card it is.
        side: Side,
        card: SeenCard,
        on: ObjectId,
        from: Origin,
        faceup: bool,
    },
    /// An installed card was moved onto another.
    Attached { card: ObjectId, on: ObjectId },
    /// An identity was turned over. This is its other side.
    Flipped { side: Side, card: Card },
    /// Cards were trashed from the top of a player's deck, face down.
    TrashedFromDeck { side: Side, cards: Cards },
    /// A card went to the bottom of its owner's deck.
    PutOnBottom {
        side: Side,
        card: SeenCard,
        /// Whether both players could see it where it was.
        seen: bool,
    },
    /// A player put this many cards back on top of a deck in a new order.
    Arranged {
        side: Side,
        /// Whose deck it is.
        deck: Side,
        cards: usize,
    },
    /// Both players revealed how many credits they bid.
    BidsRevealed { corp: u32, runner: u32 },
    /// A player named a card.
    Named { side: Side, name: CardName },
    /// The Corp turned every card in Archives face down.
    ArchivesTurnedDown,
    /// The Corp settled how strong a trace is.
    TraceSet { strength: u32 },
    /// The Runner answered a trace, which succeeded if it was stronger.
    Traced { strength: u32, link: u32 },
    /// An installed card went back to its owner's hand or deck.
    TakenBack {
        side: Side,
        /// The installed card.
        was: ObjectId,
        /// What it is now.
        card: SeenCard,
        /// Whether both players could see it.
        faceup: bool,
        to: Pile,
    },
    /// A card in play went to a score area and counts as an agenda there, or
    /// the Corp added an agenda in HQ to its own.
    MadeAgenda {
        side: Side,
        card: Card,
        /// What it was before.
        was: ObjectId,
        points: i32,
    },
    /// The Corp took bad publicity.
    BadPublicityTaken { amount: u32 },
    /// The Corp got rid of bad publicity.
    BadPublicityRemoved { amount: u32 },
    /// The Corp secretly gave its identity another back.
    OtherSideSet { back: Option<&'static str> },
    /// A random central server became the Runner's mark for the turn.
    Marked { server: ServerId },
    /// The Runner chose a server for a card.
    ServerChosen { card: Card, server: ServerId },
    /// A card was chosen for another, which goes on affecting it.
    CardChosen { by: ObjectId, card: ObjectId },
    /// A card on another was turned face up, or down. Both players still know
    /// it.
    HostedTurned { card: Card, down: bool },
    /// A card went on top of its owner's deck.
    PutOnTop { side: Side, card: SeenCard },
    /// Cards were revealed where they are.
    Revealed { side: Side, cards: Vec<Card> },
    /// An upgrade moved to the root of another server, or ice to its outermost
    /// position.
    Moved { card: Card, server: ServerId },
    /// An installed piece of ice was swapped with one that was not.
    SwappedIn {
        /// The ice that is there now, unrezzed.
        card: SeenCard,
        /// Whether both players could see it where it was.
        seen: bool,
        /// The ice that was there.
        old: ObjectId,
        /// What that is now.
        back: SeenCard,
        /// Whether it was rezzed.
        faceup: bool,
        /// Whether it is in Archives now, and not in HQ.
        to_archives: bool,
    },
    /// A card was removed from the game.
    Removed { side: Side, card: Card },
    /// A card went from a discard pile or hand to its owner's hand, or to
    /// their deck to be shuffled in.
    Returned {
        side: Side,
        card: SeenCard,
        /// Whether both players could see it where it was.
        faceup: bool,
        to_deck: bool,
    },
    /// Two installed pieces of ice changed places.
    Swapped { ice: [ObjectId; 2] },
    /// Cards were discarded for being over the maximum hand size.
    Discarded { side: Side, cards: Cards },
    /// Credits were lost to an effect.
    CreditsLost { side: Side, amount: u32 },
    /// The Runner spent credits that were on a card, or, if it is the Corp's
    /// identity, that they had for its bad publicity.
    HostedCreditsSpent {
        card: Card,
        amount: u32,
        on: SpentOn,
    },
    /// The Runner began a run, with this many credits for the Corp's bad
    /// publicity to spend during it.
    RunBegan { server: ServerId, fund: u32 },
    /// The Runner approached a piece of ice.
    IceApproached { card: ObjectId },
    /// The Runner encountered a piece of ice.
    IceEncountered { card: Card },
    /// An icebreaker gained strength for the encounter.
    StrengthGained { card: ObjectId, amount: u32 },
    /// A piece of ice lost strength for the encounter.
    StrengthLost { card: ObjectId, amount: u32 },
    /// A player searched their deck for a card, revealed it and added it to
    /// their hand.
    Found { side: Side, card: Card },
    /// A player looked at the top cards of a deck, topmost first.
    LookedAt {
        /// Who looked.
        side: Side,
        /// Whose deck it is.
        deck: Side,
        cards: Cards,
    },
    /// The Runner bypassed the ice they were encountering.
    IceBypassed { card: ObjectId },
    /// The Runner is running this server now, in place of another.
    RunMoved { server: ServerId },
    /// The ice being encountered gained a subroutine, before its others or
    /// after them.
    SubroutineGained {
        card: Card,
        effects: &'static [Effect],
        last: bool,
    },
    /// A subroutine was broken. They count from 0.
    SubroutineBroken {
        card: ObjectId,
        index: usize,
        /// What broke it: the ice itself, if it was done with clicks.
        by: Card,
    },
    /// A subroutine began to resolve.
    SubroutineResolved {
        card: Card,
        index: usize,
        /// What it does.
        effects: &'static [Effect],
    },
    /// The Runner passed a piece of ice, or where it was.
    IcePassed { rezzed: bool },
    /// The Runner chose to end the run.
    JackedOut,
    /// The Runner got past all the ice.
    ServerApproached { server: ServerId },
    /// The run was successful.
    RunSucceeded { server: ServerId },
    /// The Runner began to access cards in the server.
    Breached { server: ServerId },
    /// The facedown cards in Archives were turned up.
    ArchivesTurnedUp { cards: Vec<Card> },
    /// The Runner accessed a card.
    Accessed {
        card: SeenCard,
        server: ServerId,
        from_deck: bool,
    },
    /// The Runner stole an agenda.
    Stolen { card: Card, points: i32 },
    /// The Runner took damage, which trashed these cards.
    Damaged {
        kind: DamageKind,
        amount: u32,
        cards: Vec<Card>,
    },
    /// The Runner took tags.
    TagsTaken { amount: u32 },
    /// The Runner got rid of tags.
    TagsRemoved { amount: u32 },
    /// The run is over.
    RunEnded { server: ServerId, successful: bool },
    /// The game is over.
    GameEnded(Outcome),
}

/// Where a card came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Its owner's hand.
    Hand,
    /// The top of its owner's deck.
    Deck,
    /// Its owner's discard pile.
    Discard,
    /// It was this installed card.
    Play(ObjectId),
}

/// Where a card went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pile {
    /// Its owner's hand.
    Hand,
    /// The top of its owner's deck.
    Deck,
}

/// The kinds of damage [10.4.2].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageKind {
    /// Trashes cards from the grip.
    Net,
    /// The same, but in the flesh.
    Meat,
    /// As net damage, and the Runner can keep fewer cards from then on.
    Core,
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

/// What a player spent credits on. It never says which card, because that can be
/// a secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpentOn {
    /// Playing a card.
    Playing,
    /// Installing one.
    Installing,
    /// Rezzing one.
    Rezzing,
    /// An ability of one of their own cards.
    Using,
    /// Trashing one of their opponent's cards.
    Trashing,
    /// Advancing a card.
    Advancing,
    /// The basic action that removes a tag.
    RemovingTags,
    /// What a card of their opponent's has them pay.
    Taxes,
    /// Anything else, such as a trace.
    Other,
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
            // The Corp trashes cards from HQ face down too [4.4.6b].
            Self::TrashedFromHand {
                side: Side::Corp,
                cards,
                revealed: false,
            } if viewer == Side::Runner => Self::TrashedFromHand {
                side: Side::Corp,
                cards: cards.hidden(),
                revealed: false,
            },
            Self::TrashedFromDeck { side, cards } if *side != viewer => Self::TrashedFromDeck {
                side: *side,
                cards: cards.hidden(),
            },
            Self::Hosted {
                side,
                card,
                on,
                from,
                faceup: false,
            } if *side != viewer => Self::Hosted {
                side: *side,
                card: card.hidden(),
                on: *on,
                from: *from,
                faceup: false,
            },
            Self::PutOnBottom {
                side,
                card,
                seen: false,
            } if *side != viewer => Self::PutOnBottom {
                side: *side,
                card: card.hidden(),
                seen: false,
            },
            Self::TakenBack {
                side,
                was,
                card,
                faceup: false,
                to,
            } if *side != viewer => Self::TakenBack {
                side: *side,
                was: *was,
                card: card.hidden(),
                faceup: false,
                to: *to,
            },
            Self::OtherSideSet { .. } if viewer == Side::Runner => {
                Self::OtherSideSet { back: None }
            }
            Self::LookedAt { side, deck, cards } if *side != viewer => Self::LookedAt {
                side: *side,
                deck: *deck,
                cards: cards.hidden(),
            },
            Self::Returned {
                side,
                card,
                faceup: false,
                to_deck,
            } if *side != viewer => Self::Returned {
                side: *side,
                card: card.hidden(),
                faceup: false,
                to_deck: *to_deck,
            },
            Self::PutOnTop { side, card } if *side != viewer => Self::PutOnTop {
                side: *side,
                card: card.hidden(),
            },
            Self::SwappedIn {
                card,
                seen,
                old,
                back,
                faceup,
                to_archives,
            } if viewer == Side::Runner => Self::SwappedIn {
                card: if *seen { *card } else { card.hidden() },
                seen: *seen,
                old: *old,
                back: if *faceup { *back } else { back.hidden() },
                faceup: *faceup,
                to_archives: *to_archives,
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
                faceup: false,
            } if viewer == Side::Runner => Self::Installed {
                side: Side::Corp,
                card: card.hidden(),
                server: *server,
                ice: *ice,
                faceup: false,
            },
            Self::Trashed {
                side,
                card,
                faceup: false,
                from_play,
            } if *side != viewer => Self::Trashed {
                side: *side,
                card: card.hidden(),
                faceup: false,
                from_play: *from_play,
            },
            // The Runner alone sees what they access from R&D [7.1.2].
            Self::Accessed {
                card,
                server,
                from_deck: true,
            } if viewer == Side::Corp => Self::Accessed {
                card: card.hidden(),
                server: *server,
                from_deck: true,
            },
            // A new event has to say here whether it hides anything.
            Self::Shuffled { .. }
            | Self::Mulliganed { .. }
            | Self::TurnBegan { .. }
            | Self::TurnEnded { .. }
            | Self::ClicksGained { .. }
            | Self::ClicksSpent { .. }
            | Self::ClicksLost { .. }
            | Self::CreditsGained { .. }
            | Self::CreditsSpent { .. }
            | Self::Drew { .. }
            | Self::Played { .. }
            | Self::ServerCreated { .. }
            | Self::ServerRemoved { .. }
            | Self::Installed { .. }
            | Self::Rezzed { .. }
            | Self::Advanced { .. }
            | Self::Derezzed { .. }
            | Self::CountersPlaced { .. }
            | Self::CountersSpent { .. }
            | Self::Purged { .. }
            | Self::CreditsTaken { .. }
            | Self::AbilityUsed { .. }
            | Self::Scored { .. }
            | Self::Trashed { .. }
            | Self::TrashedFromHand { .. }
            | Self::Forfeited { .. }
            | Self::Hosted { .. }
            | Self::Attached { .. }
            | Self::Flipped { .. }
            | Self::TrashedFromDeck { .. }
            | Self::PutOnBottom { .. }
            | Self::Arranged { .. }
            | Self::BidsRevealed { .. }
            | Self::Named { .. }
            | Self::ArchivesTurnedDown
            | Self::TraceSet { .. }
            | Self::Traced { .. }
            | Self::TakenBack { .. }
            | Self::MadeAgenda { .. }
            | Self::BadPublicityTaken { .. }
            | Self::BadPublicityRemoved { .. }
            | Self::OtherSideSet { .. }
            | Self::Marked { .. }
            | Self::ServerChosen { .. }
            | Self::CardChosen { .. }
            | Self::HostedTurned { .. }
            | Self::PutOnTop { .. }
            | Self::Revealed { .. }
            | Self::Moved { .. }
            | Self::SwappedIn { .. }
            | Self::Removed { .. }
            | Self::Returned { .. }
            | Self::Swapped { .. }
            | Self::Discarded { .. }
            | Self::CreditsLost { .. }
            | Self::HostedCreditsSpent { .. }
            | Self::RunBegan { .. }
            | Self::IceApproached { .. }
            | Self::IceEncountered { .. }
            | Self::StrengthGained { .. }
            | Self::StrengthLost { .. }
            | Self::Found { .. }
            | Self::LookedAt { .. }
            | Self::IceBypassed { .. }
            | Self::RunMoved { .. }
            | Self::SubroutineGained { .. }
            | Self::SubroutineBroken { .. }
            | Self::SubroutineResolved { .. }
            | Self::IcePassed { .. }
            | Self::JackedOut
            | Self::ServerApproached { .. }
            | Self::RunSucceeded { .. }
            | Self::Breached { .. }
            | Self::ArchivesTurnedUp { .. }
            | Self::Accessed { .. }
            | Self::Stolen { .. }
            | Self::Damaged { .. }
            | Self::TagsTaken { .. }
            | Self::TagsRemoved { .. }
            | Self::RunEnded { .. }
            | Self::GameEnded(_) => self.clone(),
        }
    }

    /// Whether a player learned something new or chance was involved, which
    /// means choices before this point can no longer be taken back.
    #[must_use]
    pub const fn prevents_undo(&self) -> bool {
        match self {
            Self::Shuffled { .. }
                | Self::Drew { .. }
                | Self::Rezzed { .. }
                | Self::Scored { .. }
                | Self::ArchivesTurnedUp { .. }
                | Self::Accessed { .. }
                | Self::LookedAt { .. }
                | Self::Revealed { .. }
                | Self::BidsRevealed { .. }
                | Self::TraceSet { .. }
                | Self::ArchivesTurnedDown
                | Self::Hosted {
                    side: Side::Corp,
                    ..
                }
                | Self::Hosted {
                    from: Origin::Deck,
                    ..
                }
                | Self::TrashedFromDeck { .. }
                | Self::TrashedFromHand {
                    side: Side::Corp,
                    revealed: true,
                    ..
                }
                | Self::Damaged { .. }
                | Self::Marked { .. }
                // The Corp has shown it will not rez that ice.
                | Self::IcePassed { rezzed: false } => true,
            Self::Mulliganed { .. }
            | Self::TurnBegan { .. }
            | Self::TurnEnded { .. }
            | Self::ClicksGained { .. }
            | Self::ClicksSpent { .. }
            | Self::ClicksLost { .. }
            | Self::CreditsGained { .. }
            | Self::CreditsSpent { .. }
            | Self::Played { .. }
            | Self::ServerCreated { .. }
            | Self::ServerRemoved { .. }
            | Self::Installed { .. }
            | Self::Advanced { .. }
            | Self::Derezzed { .. }
            | Self::CountersPlaced { .. }
            | Self::CountersSpent { .. }
            | Self::Purged { .. }
            | Self::CreditsTaken { .. }
            | Self::AbilityUsed { .. }
            | Self::Trashed { .. }
            | Self::TrashedFromHand { .. }
            | Self::Forfeited { .. }
            | Self::Hosted { .. }
            | Self::Attached { .. }
            | Self::Flipped { .. }
            | Self::PutOnBottom { .. }
            | Self::Arranged { .. }
            | Self::Named { .. }
            | Self::Traced { .. }
            | Self::TakenBack { .. }
            | Self::MadeAgenda { .. }
            | Self::BadPublicityTaken { .. }
            | Self::BadPublicityRemoved { .. }
            | Self::OtherSideSet { .. }
            | Self::ServerChosen { .. }
            | Self::CardChosen { .. }
            | Self::HostedTurned { .. }
            | Self::PutOnTop { .. }
            | Self::Moved { .. }
            | Self::SwappedIn { .. }
            | Self::Removed { .. }
            | Self::Returned { .. }
            | Self::Swapped { .. }
            | Self::Discarded { .. }
            | Self::CreditsLost { .. }
            | Self::HostedCreditsSpent { .. }
            | Self::RunBegan { .. }
            | Self::IceApproached { .. }
            | Self::IceEncountered { .. }
            | Self::StrengthGained { .. }
            | Self::StrengthLost { .. }
            | Self::Found { .. }
            | Self::IceBypassed { .. }
            | Self::RunMoved { .. }
            | Self::SubroutineGained { .. }
            | Self::SubroutineBroken { .. }
            | Self::SubroutineResolved { .. }
            | Self::IcePassed { .. }
            | Self::JackedOut
            | Self::ServerApproached { .. }
            | Self::RunSucceeded { .. }
            | Self::Breached { .. }
            | Self::Stolen { .. }
            | Self::TagsTaken { .. }
            | Self::TagsRemoved { .. }
            | Self::RunEnded { .. }
            | Self::GameEnded(_) => false,
        }
    }
}
