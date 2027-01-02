//! What just happened, step by step and in words, for the table to play out.

use icebreach_engine::{
    Cards, Counter, DamageKind, Event, ObjectId, Origin, Pile, SeenCard, ServerId, Side, View,
};
use serde::Serialize;

use super::{
    Board, CardShown, IceShown, Name, ScoreArea, hand, holding, ice, id, known_ice, list, names,
    reader, seat, strength, title, titles, unnamed,
};
use crate::log::Log;
use crate::text;

/// What a beat shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum BeatKind {
    CreditsGained,
    ClicksGained,
    Used,
    Mulliganed,
    Archives,
    CreditsSpent,
    ClicksSpent,
    Turn,
    Drew,
    Played,
    Installed,
    Rezzed,
    Derezzed,
    Advanced,
    Scored,
    RunBegan,
    IceApproached,
    IceEncountered,
    StrengthGained,
    StrengthLost,
    VirusPlaced,
    VirusSpent,
    CountersPlaced,
    CountersSpent,
    Purged,
    Found,
    SubroutineBroken,
    SubroutineFired,
    IcePassed,
    JackedOut,
    ServerApproached,
    RunSucceeded,
    Accessed,
    Stolen,
    Trashed,
    Forfeited,
    Loaded,
    Attached,
    Flipped,
    TrashedFromDeck,
    PutOnBottom,
    Arranged,
    Bids,
    Trace,
    Traced,
    TakenBack,
    MadeAgenda,
    BadPublicityTaken,
    BadPublicityRemoved,
    LookedAtRd,
    SubroutineGained,
    PutOnTop,
    ShuffledIn,
    Removed,
    Revealed,
    Named,
    Marked,
    ServerChosen,
    CardChosen,
    HostedTurned,
    #[default]
    Moved,
    SwappedIn,
    Hosted,
    RunMoved,
    Discarded,
    TagsTaken,
    TagsRemoved,
    RunEnded,
    Recovered,
    LookedUp,
    Damage(DamageKind),
}

/// Something that happened, for the table to animate.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Beat {
    pub kind: BeatKind,
    pub runner: bool,
    pub amount: u32,
    pub index: usize,
    /// The cards it is about.
    pub cards: Vec<Name>,
    /// Which card on the table did this, if one was used.
    pub used: Option<String>,
    pub ice: Option<IceShown>,
    pub server: Option<ServerId>,
    /// A line to show the player, if it needs saying.
    pub say: String,
    /// How the Corp's side stood just after, when this changed it.
    pub board: Option<Board>,
    /// How the Runner's rig stood just after, when this changed it.
    pub rig: Option<Vec<CardShown>>,
    /// The Runner's score area just after, when this changed it.
    pub score_area: Option<ScoreArea>,
    /// The cards the players hold and have used up, just after. A Runner sees
    /// each card of their own come and go, so only the last of a few beats has it.
    pub cards_held: Option<CardsHeld>,
    /// Whether a card the player played or installed came from their hand.
    pub from_hand: bool,
    /// The player's maximum hand size, which cards and core damage change.
    pub maximum_hand_size: i32,
    /// Everything that had happened by then.
    #[serde(skip)]
    pub log: Log,
}

impl Beat {
    /// Whether this side did it.
    pub fn is_by(&self, side: Side) -> bool {
        self.runner == (side == Side::Runner)
    }
}

/// What the Corp sees of its own hand, and of the Runner's cards that are not
/// installed.
#[derive(Clone, Debug, Serialize)]
pub struct CardsHeld {
    pub hand: Vec<CardShown>,
    pub grip: usize,
    pub deck: usize,
    pub heap: Vec<Name>,
}

pub fn cards_held(view: &View) -> CardsHeld {
    let runner = seat(view, Side::Runner);
    CardsHeld {
        hand: hand(view),
        grip: runner.hand_size,
        deck: runner.deck_size,
        heap: names(&runner.discard),
    }
}

/// What an event changes in a way worth seeing at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// The Corp's side.
    pub board: bool,
    /// The Runner's rig.
    pub rig: bool,
    /// The Runner's score area. The Corp can take agendas back out of it by
    /// installing them, or shuffling them into R&D.
    pub score_area: bool,
}

impl Changes {
    const NONE: Self = Self {
        board: false,
        rig: false,
        score_area: false,
    };
    const BOARD: Self = Self {
        board: true,
        ..Self::NONE
    };
    const RIG: Self = Self {
        rig: true,
        ..Self::NONE
    };
}

/// What this changes in a way worth seeing at once.
pub const fn changes(event: &Event) -> Changes {
    match event {
        Event::Rezzed { .. }
        | Event::Advanced { .. }
        | Event::Derezzed { .. }
        | Event::Swapped { .. }
        | Event::SwappedIn { .. }
        | Event::Moved { .. }
        | Event::PutOnTop { .. }
        | Event::PutOnBottom { .. }
        | Event::BadPublicityTaken { .. }
        | Event::BadPublicityRemoved { .. }
        | Event::Flipped { .. }
        | Event::Marked { .. }
        | Event::Scored { .. }
        | Event::Drew { .. }
        | Event::Played { .. }
        | Event::Discarded { .. }
        | Event::CreditsTaken { .. }
        | Event::Found { .. }
        | Event::TrashedFromHand { .. }
        | Event::TrashedFromDeck { .. } => Changes::BOARD,
        Event::Purged { .. }
        | Event::Attached { .. }
        | Event::ServerChosen { .. }
        | Event::CardChosen { .. }
        | Event::HostedTurned { .. } => Changes::RIG,
        Event::Hosted { .. } | Event::Removed { .. } => Changes {
            rig: true,
            ..Changes::BOARD
        },
        Event::Stolen { .. } | Event::Forfeited { .. } => Changes {
            score_area: true,
            ..Changes::BOARD
        },
        Event::MadeAgenda { .. } => Changes {
            rig: true,
            score_area: true,
            ..Changes::BOARD
        },
        Event::Installed { side, .. } => Changes {
            rig: true,
            score_area: matches!(side, Side::Corp),
            ..Changes::BOARD
        },
        Event::Returned { side, .. } => Changes {
            score_area: matches!(side, Side::Corp),
            ..Changes::BOARD
        },
        Event::Trashed { side, .. } | Event::TakenBack { side, .. } => Changes {
            rig: matches!(side, Side::Runner),
            ..Changes::BOARD
        },
        Event::CountersPlaced { counter, .. } | Event::CountersSpent { counter, .. } => {
            match counter {
                Counter::Advancement | Counter::BadPublicity => Changes::BOARD,
                Counter::Agenda => Changes {
                    score_area: true,
                    ..Changes::BOARD
                },
                Counter::Power => Changes {
                    rig: true,
                    ..Changes::BOARD
                },
                Counter::Virus => Changes::RIG,
                Counter::Credit => Changes::NONE,
            }
        }
        Event::Shuffled { .. }
        | Event::Mulliganed { .. }
        | Event::TurnBegan { .. }
        | Event::TurnEnded { .. }
        | Event::ClicksGained { .. }
        | Event::ClicksSpent { .. }
        | Event::ClicksLost { .. }
        | Event::CreditsGained { .. }
        | Event::CreditsSpent { .. }
        | Event::ServerCreated { .. }
        | Event::ServerRemoved { .. }
        | Event::AbilityUsed { .. }
        | Event::Arranged { .. }
        | Event::BidsRevealed { .. }
        | Event::Named { .. }
        | Event::ArchivesTurnedDown
        | Event::TraceSet { .. }
        | Event::Traced { .. }
        | Event::OtherSideSet { .. }
        | Event::Revealed { .. }
        | Event::CreditsLost { .. }
        | Event::HostedCreditsSpent { .. }
        | Event::RunBegan { .. }
        | Event::IceApproached { .. }
        | Event::IceEncountered { .. }
        | Event::StrengthGained { .. }
        | Event::StrengthLost { .. }
        | Event::LookedAt { .. }
        | Event::IceBypassed { .. }
        | Event::RunMoved { .. }
        | Event::SubroutineGained { .. }
        | Event::SubroutineBroken { .. }
        | Event::SubroutineResolved { .. }
        | Event::IcePassed { .. }
        | Event::JackedOut
        | Event::ServerApproached { .. }
        | Event::RunSucceeded { .. }
        | Event::Breached { .. }
        | Event::ArchivesTurnedUp { .. }
        | Event::Accessed { .. }
        | Event::Damaged { .. }
        | Event::TagsTaken { .. }
        | Event::TagsRemoved { .. }
        | Event::RunEnded { .. }
        | Event::GameEnded(_) => Changes::NONE,
    }
}

/// The view behind these beats was taken after the last of them. This takes the
/// credits and clicks the Corp gains and spends later back out of each earlier
/// board, so that none are counted twice.
pub fn count_back(beats: &mut [Beat]) {
    let (mut gained, mut spent) = (0, 0);
    let (mut more_clicks, mut fewer_clicks) = (0, 0);
    for beat in beats.iter_mut().rev() {
        if let Some(board) = &mut beat.board {
            board.credits = (board.credits + spent).saturating_sub(gained);
            board.clicks = (board.clicks + fewer_clicks).saturating_sub(more_clicks);
        }
        match beat.kind {
            BeatKind::CreditsGained if !beat.runner => gained += beat.amount,
            BeatKind::CreditsSpent if !beat.runner => spent += beat.amount,
            BeatKind::ClicksGained if !beat.runner => more_clicks += beat.amount,
            BeatKind::ClicksSpent if !beat.runner => fewer_clicks += beat.amount,
            _ => {}
        }
    }
}

/// Turns an event the player may see into something to animate. `view` is how
/// things stood just after it.
///
/// Nothing is said of what the player did themselves, if it can be seen anyway.
pub fn beat(event: &Event, view: &View) -> Option<Beat> {
    let reader = reader(view);
    // What the other player did, and nothing if it was this one.
    let of_other = |side: Side, did: String| match side {
        side if side == reader => String::new(),
        Side::Corp => format!("The Corp {did}"),
        Side::Runner => format!("You {did}"),
    };
    let who = |side: Side| {
        if side == Side::Runner {
            "You"
        } else {
            "The Corp"
        }
    };
    let amount_of = |cards: &Cards| match cards {
        Cards::Known(cards) => cards.len(),
        Cards::Hidden(count) => *count,
    };
    let names_of = |cards: &Cards| match cards {
        Cards::Known(cards) => names(cards),
        Cards::Hidden(_) => Vec::new(),
    };
    let name = |card: &SeenCard| card.known.map(|card| card.def.id);
    let named = |server: ServerId| text::server(server);
    let plain = |kind, side: Side, amount| Beat {
        kind,
        runner: side == Side::Runner,
        amount,
        ..Beat::default()
    };
    let beat = match event {
        Event::CreditsGained { side, amount, .. } => Beat {
            say: of_other(
                *side,
                format!("gained {}", text::count(*amount as usize, "credit")),
            ),
            ..plain(BeatKind::CreditsGained, *side, *amount)
        },
        Event::CreditsTaken { side, card, amount } => Beat {
            cards: vec![card.def.id],
            say: {
                let credits = text::count(*amount as usize, "credit");
                of_other(*side, format!("took {credits} from {}", card.def.title))
            },
            ..plain(BeatKind::CreditsGained, *side, *amount)
        },
        Event::ClicksGained { side, amount } => plain(BeatKind::ClicksGained, *side, *amount),
        Event::AbilityUsed {
            side: Side::Corp,
            card,
        } => Beat {
            cards: vec![card.def.id],
            used: Some(id(card.id)),
            say: format!("The Corp used {}", card.def.title),
            ..plain(BeatKind::Used, Side::Corp, 0)
        },
        Event::Mulliganed { side, .. } => Beat {
            say: format!("{} took a mulligan", who(*side)),
            ..plain(BeatKind::Mulliganed, *side, 0)
        },
        Event::ArchivesTurnedUp { cards } if !cards.is_empty() => Beat {
            cards: names(cards),
            say: format!("You accessed {} in Archives", list(&titles(cards))),
            ..plain(BeatKind::Archives, Side::Runner, 0)
        },
        Event::CreditsSpent { side, amount, .. } => plain(BeatKind::CreditsSpent, *side, *amount),
        Event::CreditsLost { side, amount } => plain(BeatKind::CreditsSpent, *side, *amount),
        Event::ClicksSpent { side, amount } => plain(BeatKind::ClicksSpent, *side, *amount),
        Event::ClicksLost { side, amount } => Beat {
            say: of_other(
                *side,
                format!("lost {}", text::count(*amount as usize, "click")),
            ),
            ..plain(BeatKind::ClicksSpent, *side, *amount)
        },
        Event::TurnBegan { side, .. } => Beat {
            say: if *side == Side::Corp {
                "The Corp's turn".to_owned()
            } else {
                "Your turn".to_owned()
            },
            ..plain(BeatKind::Turn, *side, 0)
        },
        Event::Drew { side, cards } => Beat {
            cards: names_of(cards),
            say: of_other(
                *side,
                format!("drew {}", text::count(amount_of(cards), "card")),
            ),
            ..plain(BeatKind::Drew, *side, u32::try_from(amount_of(cards)).ok()?)
        },
        Event::Played { side, card } => Beat {
            cards: vec![card.def.id],
            say: format!("{} played {}", who(*side), card.def.title),
            ..plain(BeatKind::Played, *side, 0)
        },
        Event::Installed {
            side,
            card,
            server,
            ice,
            faceup,
        } => {
            let place = server.map(named).unwrap_or_default();
            Beat {
                cards: name(card).into_iter().collect(),
                say: match (card.known, ice) {
                    (Some(card), _) if *faceup && *side == Side::Corp => {
                        format!("The Corp installed {} faceup in {place}", card.def.title)
                    }
                    (Some(card), _) => format!("{} installed {}", who(*side), card.def.title),
                    (None, true) => format!("The Corp installed ice protecting {place}"),
                    (None, false) => format!("The Corp installed a card in {place}"),
                },
                server: *server,
                ..plain(BeatKind::Installed, *side, u32::from(*ice))
            }
        }
        Event::Rezzed { card } => Beat {
            ice: card
                .def
                .is_ice()
                .then(|| known_ice(view, *card, strength(view, *card))),
            cards: vec![card.def.id],
            say: format!("The Corp rezzed {}", card.def.title),
            server: holding(view, card.id),
            ..plain(BeatKind::Rezzed, Side::Corp, 0)
        },
        Event::Derezzed { card } => Beat {
            cards: vec![card.def.id],
            say: format!("{} was derezzed", card.def.title),
            server: holding(view, card.id),
            ..plain(BeatKind::Derezzed, Side::Corp, 0)
        },
        Event::Advanced { card }
        | Event::CountersPlaced {
            card,
            counter: Counter::Advancement,
            ..
        } => {
            let what = unnamed(view, *card).unwrap_or_default();
            Beat {
                say: format!("The Corp advanced {what}"),
                server: holding(view, *card),
                ..plain(BeatKind::Advanced, Side::Corp, 1)
            }
        }
        Event::Scored { card, points } => Beat {
            cards: vec![card.def.id],
            say: format!("The Corp scored {}", card.def.title),
            ..plain(
                BeatKind::Scored,
                Side::Corp,
                u32::try_from(*points).unwrap_or(0),
            )
        },
        Event::RunBegan { server, .. } => Beat {
            server: Some(*server),
            say: match reader {
                Side::Corp => format!("You run on {}", named(*server)),
                Side::Runner => format!("Running {}", named(*server)),
            },
            ..plain(BeatKind::RunBegan, Side::Runner, 0)
        },
        Event::IceApproached { card } => Beat {
            ice: view
                .in_servers()
                .find(|installed| installed.card.id == *card)
                .and_then(|installed| ice(view, installed)),
            ..plain(BeatKind::IceApproached, Side::Runner, 0)
        },
        Event::IceEncountered { card } => Beat {
            ice: Some(known_ice(view, *card, strength(view, *card))),
            ..plain(BeatKind::IceEncountered, Side::Runner, 0)
        },
        Event::StrengthGained { card, amount } => Beat {
            cards: in_rig(view, *card),
            ..plain(BeatKind::StrengthGained, Side::Runner, *amount)
        },
        Event::StrengthLost { card, amount } => Beat {
            ice: view
                .in_servers()
                .find(|installed| installed.card.id == *card)
                .and_then(|installed| ice(view, installed)),
            ..plain(BeatKind::StrengthLost, Side::Runner, *amount)
        },
        Event::CountersPlaced {
            card,
            counter: Counter::Virus,
            amount,
        } => Beat {
            cards: in_rig(view, *card),
            ..plain(BeatKind::VirusPlaced, Side::Runner, *amount)
        },
        Event::CountersSpent {
            card,
            counter: Counter::Virus,
            amount,
        } => Beat {
            cards: in_rig(view, *card),
            ..plain(BeatKind::VirusSpent, Side::Runner, *amount)
        },
        // These only change the numbers on the table.
        Event::CountersPlaced {
            counter: Counter::Agenda | Counter::Power | Counter::BadPublicity,
            amount,
            ..
        } => plain(BeatKind::CountersPlaced, Side::Corp, *amount),
        Event::CountersSpent {
            counter: Counter::Agenda | Counter::Power | Counter::BadPublicity | Counter::Advancement,
            amount,
            ..
        } => plain(BeatKind::CountersSpent, Side::Corp, *amount),
        Event::Purged { amount } => Beat {
            say: match amount {
                0 => "The Corp purged, but there were no virus counters".to_owned(),
                1 => "The Corp purged your virus counter".to_owned(),
                _ => format!("The Corp purged your {amount} virus counters"),
            },
            ..plain(BeatKind::Purged, Side::Corp, *amount)
        },
        Event::Found { side, card } => Beat {
            cards: vec![card.def.id],
            say: match side {
                Side::Corp => format!(
                    "The Corp found {} in R&D and added it to HQ",
                    card.def.title
                ),
                Side::Runner => format!(
                    "You found {} in your stack and added it to your grip",
                    card.def.title
                ),
            },
            ..plain(BeatKind::Found, *side, 0)
        },
        Event::SubroutineBroken { index, .. } => Beat {
            index: *index,
            ..plain(BeatKind::SubroutineBroken, Side::Runner, 0)
        },
        Event::SubroutineResolved { index, effects, .. } => Beat {
            index: *index,
            say: text::subroutine(effects).0,
            ..plain(BeatKind::SubroutineFired, Side::Corp, 0)
        },
        Event::IcePassed { rezzed } => Beat {
            say: if *rezzed || reader == Side::Corp {
                String::new()
            } else {
                "The Corp didn't rez it".to_owned()
            },
            ..plain(BeatKind::IcePassed, Side::Runner, u32::from(*rezzed))
        },
        Event::JackedOut => Beat {
            say: "You jacked out".to_owned(),
            ..plain(BeatKind::JackedOut, Side::Runner, 0)
        },
        Event::ServerApproached { server } => Beat {
            server: Some(*server),
            ..plain(BeatKind::ServerApproached, Side::Runner, 0)
        },
        Event::RunSucceeded { server } => Beat {
            server: Some(*server),
            say: "Run successful".to_owned(),
            ..plain(BeatKind::RunSucceeded, Side::Runner, 0)
        },
        Event::Accessed { card, .. } => Beat {
            cards: name(card).into_iter().collect(),
            say: card.known.map_or_else(String::new, |card| {
                of_other(Side::Runner, format!("accessed {}", card.def.title))
            }),
            ..plain(BeatKind::Accessed, Side::Runner, 0)
        },
        Event::Stolen { card, points } => Beat {
            cards: vec![card.def.id],
            say: format!("You stole {}", card.def.title),
            ..plain(
                BeatKind::Stolen,
                Side::Runner,
                u32::try_from(*points).unwrap_or(0),
            )
        },
        Event::Trashed { side, card, .. } => Beat {
            cards: name(card).into_iter().collect(),
            say: match card.known {
                Some(card) if *side == Side::Runner => format!("{} was trashed", card.def.title),
                _ => String::new(),
            },
            ..plain(BeatKind::Trashed, *side, 0)
        },
        Event::Forfeited { side, card } => Beat {
            cards: vec![card.def.id],
            say: format!("{} forfeited {}", who(*side), card.def.title),
            ..plain(BeatKind::Forfeited, *side, 0)
        },
        Event::Hosted {
            side: Side::Runner,
            card,
            on,
            from,
            ..
        } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (card.known, &in_rig(view, *on)[..]) {
                (Some(card), [host]) => format!("{} went onto {}", card.def.title, title(host)),
                _ => String::new(),
            },
            from_hand: *from == Origin::Hand && reader == Side::Runner,
            ..plain(BeatKind::Loaded, Side::Runner, 0)
        },
        Event::Attached { card, on } => Beat {
            cards: in_rig(view, *card),
            say: match (&in_rig(view, *card)[..], &in_rig(view, *on)[..]) {
                ([card], [host]) => format!("{} is on {}", title(card), title(host)),
                _ => String::new(),
            },
            ..plain(BeatKind::Attached, Side::Runner, 0)
        },
        Event::Flipped { side, card } => Beat {
            cards: vec![card.def.id],
            say: match card.def.title.split_once(": ") {
                Some((name, epithet)) => format!("{name} is now {epithet}"),
                None => format!("{} flipped", card.def.title),
            },
            ..plain(BeatKind::Flipped, *side, 0)
        },
        Event::TrashedFromDeck { side, cards } => {
            let count = u32::try_from(amount_of(cards)).ok()?;
            Beat {
                cards: names_of(cards),
                say: format!(
                    "{} trashed {} from the top of {}",
                    who(*side),
                    text::count(count as usize, "card"),
                    text::deck_of(*side),
                ),
                ..plain(BeatKind::TrashedFromDeck, *side, count)
            }
        }
        Event::PutOnBottom { side, card, .. } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (side, card.known) {
                (Side::Corp, Some(card)) => {
                    format!("The Corp put {} on the bottom of R&D", card.def.title)
                }
                (Side::Corp, None) => "The Corp put a card on the bottom of R&D".to_owned(),
                (Side::Runner, Some(card)) => {
                    format!("{} went to the bottom of your stack", card.def.title)
                }
                (Side::Runner, None) => String::new(),
            },
            ..plain(BeatKind::PutOnBottom, *side, 0)
        },
        Event::Arranged { side, deck, cards } => Beat {
            say: format!(
                "{} arranged the top {} of {}",
                who(*side),
                text::count(*cards, "card"),
                text::deck_of(*deck)
            ),
            ..plain(BeatKind::Arranged, *side, u32::try_from(*cards).ok()?)
        },
        Event::BidsRevealed { corp, runner } => Beat {
            say: format!("The Corp bid {corp} and you bid {runner}"),
            ..plain(BeatKind::Bids, Side::Corp, *corp)
        },
        Event::TraceSet { strength } => Beat {
            say: format!("The trace strength is {strength}"),
            ..plain(BeatKind::Trace, Side::Corp, *strength)
        },
        Event::Traced { strength, link } => Beat {
            say: if strength > link {
                format!("The trace succeeded, {strength} to your link of {link}")
            } else {
                format!("You beat the trace with a link of {link}")
            },
            ..plain(BeatKind::Traced, Side::Runner, *link)
        },
        Event::TakenBack { side, card, to, .. } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (card.known, side, to) {
                (Some(card), Side::Runner, Pile::Hand) => {
                    format!("{} went back to your grip", card.def.title)
                }
                (Some(card), Side::Runner, Pile::Deck) => {
                    format!("{} went back to your stack", card.def.title)
                }
                (Some(card), Side::Corp, _) => {
                    format!("The Corp took {} back", card.def.title)
                }
                (None, ..) => String::new(),
            },
            ..plain(BeatKind::TakenBack, *side, u32::from(*to == Pile::Deck))
        },
        Event::MadeAgenda {
            side, card, points, ..
        } => Beat {
            cards: vec![card.def.id],
            say: format!(
                "{} is now in {} score area, worth {points}",
                card.def.title,
                if *side == Side::Corp {
                    "the Corp's"
                } else {
                    "your"
                },
            ),
            ..plain(BeatKind::MadeAgenda, *side, 0)
        },
        Event::BadPublicityTaken { amount } => Beat {
            say: format!("The Corp took {amount} bad publicity"),
            ..plain(BeatKind::BadPublicityTaken, Side::Corp, *amount)
        },
        Event::BadPublicityRemoved { amount } => Beat {
            say: format!("The Corp removed {amount} bad publicity"),
            ..plain(BeatKind::BadPublicityRemoved, Side::Corp, *amount)
        },
        Event::LookedAt {
            side: Side::Runner,
            deck: Side::Corp,
            cards: Cards::Known(cards),
        } if !cards.is_empty() => Beat {
            cards: names(cards),
            say: format!("You looked at {} on top of R&D", list(&titles(cards))),
            ..plain(BeatKind::LookedAtRd, Side::Runner, 0)
        },
        Event::SubroutineGained { card, effects, .. } => Beat {
            ice: Some(known_ice(view, *card, strength(view, *card))),
            say: format!(
                "{} gained a subroutine: {}",
                card.def.title,
                text::subroutine(effects).0
            ),
            ..plain(BeatKind::SubroutineGained, Side::Corp, 0)
        },
        Event::PutOnTop { side, card } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (side, card.known) {
                (Side::Corp, Some(card)) => {
                    format!("The Corp put {} on top of R&D", card.def.title)
                }
                (Side::Corp, None) => "The Corp put a card from HQ on top of R&D".to_owned(),
                (Side::Runner, Some(card)) => {
                    format!("{} went on top of your stack", card.def.title)
                }
                (Side::Runner, None) => String::new(),
            },
            ..plain(BeatKind::PutOnTop, *side, 0)
        },
        Event::Returned {
            side: Side::Runner,
            card,
            to_deck: true,
            ..
        } => Beat {
            cards: name(card).into_iter().collect(),
            say: card.known.map_or_else(String::new, |card| {
                format!("{} was shuffled into your stack", card.def.title)
            }),
            ..plain(BeatKind::ShuffledIn, Side::Runner, 0)
        },
        // Only a card from the stack was unseen where it was.
        Event::Returned {
            side: Side::Runner,
            card,
            faceup,
            to_deck: false,
        } => {
            let kind = if *faceup {
                BeatKind::Recovered
            } else {
                BeatKind::LookedUp
            };
            Beat {
                cards: name(card).into_iter().collect(),
                say: card.known.map_or_else(String::new, |card| {
                    format!("{} was added to your grip", card.def.title)
                }),
                ..plain(kind, Side::Runner, 0)
            }
        }
        Event::Removed { side, card } => Beat {
            cards: vec![card.def.id],
            say: format!("{} was removed from the game", card.def.title),
            ..plain(BeatKind::Removed, *side, 0)
        },
        Event::Returned {
            side: Side::Corp,
            card,
            to_deck,
            ..
        } => {
            let what = card.known.map_or("A card", |card| card.def.title);
            let (kind, went) = if *to_deck {
                (BeatKind::ShuffledIn, "shuffled into R&D")
            } else {
                (BeatKind::TakenBack, "added to HQ")
            };
            Beat {
                cards: name(card).into_iter().collect(),
                say: format!("{what} was {went}"),
                ..plain(kind, Side::Corp, 0)
            }
        }
        Event::Revealed { side, cards } if !cards.is_empty() => Beat {
            cards: names(cards),
            say: format!(
                "{} {} revealed",
                list(&titles(cards)),
                if cards.len() == 1 { "was" } else { "were" }
            ),
            ..plain(BeatKind::Revealed, *side, u32::try_from(cards.len()).ok()?)
        },
        Event::Named { side, name } => {
            let named = icebreach_engine::cards::find(name.id())?;
            Beat {
                cards: vec![named.id],
                say: format!("{} named {}", who(*side), named.title),
                ..plain(BeatKind::Named, *side, 0)
            }
        }
        Event::Marked { server } => Beat {
            say: format!("Your mark is {}", named(*server)),
            server: Some(*server),
            ..plain(BeatKind::Marked, Side::Runner, 0)
        },
        Event::ServerChosen { card, server } => Beat {
            cards: vec![card.def.id],
            say: format!("You chose {} for {}", named(*server), card.def.title),
            server: Some(*server),
            ..plain(BeatKind::ServerChosen, Side::Runner, 0)
        },
        Event::CardChosen { by, card } => {
            let installed = view
                .servers
                .iter()
                .flat_map(|it| it.root.iter().chain(&it.ice));
            let titled = |id: ObjectId| {
                let card = installed.clone().find(|card| card.card.id == id)?;
                Some(card.card.known?.def)
            };
            let (by, card) = (titled(*by)?, titled(*card)?);
            Beat {
                cards: vec![card.id],
                say: format!("{} protects {}", by.title, card.title),
                ..plain(BeatKind::CardChosen, Side::Corp, 0)
            }
        }
        Event::HostedTurned { down, .. } => Beat {
            say: if *down {
                ""
            } else {
                "Your copies are ready again"
            }
            .to_owned(),
            ..plain(BeatKind::HostedTurned, Side::Runner, 0)
        },
        Event::Moved { card, server } => Beat {
            cards: vec![card.def.id],
            say: format!("{} moved to {}", card.def.title, named(*server)),
            server: Some(*server),
            ..plain(BeatKind::Moved, Side::Corp, 0)
        },
        Event::Swapped { ice } => {
            let known = ice.map(|ice| {
                let mut installed = view.in_servers();
                let installed = installed.find(|installed| installed.card.id == ice);
                installed.and_then(|installed| installed.card.known)
            });
            let [one, other] = known.map(|card| card.map_or("unrezzed ice", |card| card.def.title));
            Beat {
                cards: known
                    .into_iter()
                    .flatten()
                    .map(|card| card.def.id)
                    .collect(),
                say: match known {
                    [None, None] => "Two pieces of unrezzed ice changed places".to_owned(),
                    _ => text::sentence(&format!("{one} and {other} changed places")),
                },
                ..plain(BeatKind::SwappedIn, Side::Corp, 0)
            }
        }
        Event::SwappedIn {
            card, to_archives, ..
        } => {
            let from = if *to_archives { "Archives" } else { "HQ" };
            Beat {
                cards: name(card).into_iter().collect(),
                say: match card.known {
                    Some(card) => {
                        format!("The Corp swapped in {} from {from}", card.def.title)
                    }
                    None => format!("The Corp swapped in a card from {from}"),
                },
                ..plain(BeatKind::SwappedIn, Side::Corp, 0)
            }
        }
        Event::Hosted {
            side,
            card,
            on,
            from,
            ..
        } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (card.known, &in_rig(view, *on)[..]) {
                (Some(card), [host]) => {
                    let from = match from {
                        Origin::Hand => format!(" from {}", text::hand_of(*side)),
                        Origin::Deck => format!(" from {}", text::deck_of(*side)),
                        Origin::Discard => format!(" from {}", text::discard_of(*side)),
                        Origin::Play(_) => String::new(),
                    };
                    format!("{} went{from} onto {}", card.def.title, title(host))
                }
                _ => String::new(),
            },
            ..plain(BeatKind::Hosted, Side::Runner, 0)
        },
        Event::IceBypassed { .. } => Beat {
            say: "You bypassed the ice".to_owned(),
            ..plain(BeatKind::IcePassed, Side::Runner, 1)
        },
        Event::RunMoved { server } => Beat {
            server: Some(*server),
            say: format!("Now you are running {}", named(*server)),
            ..plain(BeatKind::RunMoved, Side::Runner, 0)
        },
        Event::TrashedFromHand { side, cards, .. } => Beat {
            cards: names_of(cards),
            say: match cards {
                Cards::Known(cards) => format!("{} trashed {}", who(*side), list(&titles(cards))),
                Cards::Hidden(cards) => {
                    let cards = text::count(*cards, "card");
                    format!("{} trashed {cards} from HQ", who(*side))
                }
            },
            ..plain(
                BeatKind::Discarded,
                *side,
                u32::try_from(amount_of(cards)).ok()?,
            )
        },
        Event::Damaged {
            kind,
            amount,
            cards,
        } => {
            let word = match kind {
                DamageKind::Net => "net",
                DamageKind::Meat => "meat",
                DamageKind::Core => "core",
            };
            Beat {
                cards: names(cards),
                say: format!("{amount} {word} damage trashed {}", list(&titles(cards))),
                ..plain(BeatKind::Damage(*kind), Side::Runner, *amount)
            }
        }
        Event::TagsTaken { amount } => Beat {
            say: format!("You took {}", text::count(*amount as usize, "tag")),
            ..plain(BeatKind::TagsTaken, Side::Runner, *amount)
        },
        Event::TagsRemoved { amount } => plain(BeatKind::TagsRemoved, Side::Runner, *amount),
        Event::Discarded { side, cards } => Beat {
            cards: names_of(cards),
            say: format!("{} discarded down to hand size", who(*side)),
            ..plain(
                BeatKind::Discarded,
                *side,
                u32::try_from(amount_of(cards)).ok()?,
            )
        },
        Event::RunEnded { successful, .. } => Beat {
            say: if *successful {
                String::new()
            } else {
                "Run unsuccessful".to_owned()
            },
            ..plain(BeatKind::RunEnded, Side::Runner, u32::from(*successful))
        },
        // Nobody saw a card.
        Event::ArchivesTurnedUp { .. } | Event::Revealed { .. } | Event::LookedAt { .. } => {
            return None;
        }
        // The table shows these, or what comes next does.
        Event::AbilityUsed {
            side: Side::Runner, ..
        }
        | Event::CountersPlaced {
            counter: Counter::Credit,
            ..
        }
        | Event::CountersSpent {
            counter: Counter::Credit,
            ..
        }
        | Event::Shuffled { .. }
        | Event::TurnEnded { .. }
        | Event::ServerCreated { .. }
        | Event::ServerRemoved { .. }
        | Event::ArchivesTurnedDown
        | Event::OtherSideSet { .. }
        | Event::HostedCreditsSpent { .. }
        | Event::Breached { .. }
        | Event::GameEnded(_) => return None,
    };
    Some(Beat {
        say: text::told_to(reader, &beat.say),
        ..beat
    })
}

/// The name of a card in the rig, if it is there.
fn in_rig(view: &View, card: ObjectId) -> Vec<Name> {
    let rig = view.rig.iter().map(|installed| installed.card);
    rig.filter(|seen| seen.id == card)
        .filter_map(|seen| seen.known)
        .map(|card| card.def.id)
        .collect()
}
