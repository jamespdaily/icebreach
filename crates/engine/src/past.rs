//! What has happened, for abilities that ask about it.

use crate::ability::Filter;
use crate::happening::Happening;
use crate::state::{State, Whence};
use crate::{ObjectId, Servers, Side};

/// A stretch of the game that is over, or still going on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// The turn so far.
    ThisTurn,
    /// The Runner's last turn.
    RunnersLastTurn,
    /// The run in progress, or the last one this turn.
    ThisRun,
}

/// Something that may have happened, as an ability asks about it.
#[derive(Debug, PartialEq, Eq)]
pub enum Deed {
    /// A player played a card like this.
    Played(Filter),
    /// The Runner installed a card like this.
    Installed(Filter),
    /// The Runner installed a card that was on this one.
    InstalledFromThis,
    /// The Corp installed a card from HQ.
    InstalledFromHq,
    /// The Corp rezzed a card like this.
    Rezzed(Filter),
    /// The Corp rezzed this card.
    RezzedThis,
    /// The Corp derezzed ice, or something had it do so.
    DerezzedIce,
    /// The Corp scored this agenda.
    ScoredThis,
    /// The Corp scored an agenda that it had installed on an earlier turn.
    ScoredAfterWaiting,
    /// The Runner stole an agenda.
    Stole,
    /// Either player scored or stole an agenda.
    TookAgenda,
    /// The Runner stole or trashed a card of the Corp's.
    Robbed,
    /// An installed card like this of the Runner's was trashed, whoever did it.
    RigTrashed(Filter),
    /// The Runner trashed an installed card of their own.
    TrashedOwn,
    /// The Runner made a successful run on one of these servers.
    RanSuccessfully(Servers),
    /// The Runner made a successful run on this card's server.
    RanHere,
    /// The Runner passed ice.
    PassedIce,
    /// The Runner broke a subroutine.
    BrokeSubroutine,
    /// A subroutine resolved.
    SubroutineResolved,
    /// The Runner breached one of these servers.
    Breached(Servers),
    /// The Runner accessed a card.
    Accessed,
    /// The Runner gained clicks during a run.
    GainedClicksInRun,
}

impl State {
    /// What happened then, oldest first.
    pub fn past(&self, span: Span) -> &[Happening] {
        match span {
            Span::ThisTurn => &self.history,
            Span::RunnersLastTurn => &self.runners_last_turn,
            Span::ThisRun => {
                let began = |happening: &Happening| matches!(happening, Happening::RunBegan(_));
                let ended = |happening: &Happening| matches!(happening, Happening::RunEnded { .. });
                let Some(start) = self.history.iter().rposition(began) else {
                    return &[];
                };
                let run = &self.history[start + 1..];
                let end = run.iter().position(ended);
                &run[..end.unwrap_or(run.len())]
            }
        }
    }

    /// How many times this happened then, for an ability of `source`.
    pub fn times(&self, span: Span, deed: &Deed, source: ObjectId) -> u32 {
        let past = self.past(span).iter();
        let times = past.filter(|happening| self.is_deed(deed, **happening, source));
        u32::try_from(times.count()).expect("a turn is never that long")
    }

    /// Whether this happened then, for an ability of `source`.
    pub fn happened(&self, span: Span, deed: &Deed, source: ObjectId) -> bool {
        let mut past = self.past(span).iter();
        past.any(|happening| self.is_deed(deed, *happening, source))
    }

    fn is_deed(&self, deed: &Deed, happening: Happening, source: ObjectId) -> bool {
        match (deed, happening) {
            (Deed::Played(like), Happening::Played(card))
            | (Deed::Installed(like), Happening::Installed { card, .. })
            | (Deed::Rezzed(like), Happening::Rezzed { card, .. })
            | (
                Deed::RigTrashed(like),
                Happening::Tossed {
                    card,
                    from: Whence::Rig,
                    ..
                },
            ) => like.fits(card, None, self.turn),
            (Deed::InstalledFromThis, Happening::Installed { from_host, .. }) => {
                from_host == Some(source)
            }
            (Deed::RezzedThis, Happening::Rezzed { card, .. })
            | (Deed::ScoredThis, Happening::Scored { card, .. }) => card.id == source,
            (Deed::DerezzedIce, Happening::Derezzed(card)) => card.def.is_ice(),
            (Deed::RanSuccessfully(servers), Happening::RunSucceeded { server, .. })
            | (Deed::Breached(servers), Happening::Breached(server)) => {
                self.include(*servers, server)
            }
            (Deed::RanHere, Happening::RunSucceeded { server, .. }) => {
                self.whereabouts(source) == Some(server)
            }
            (Deed::InstalledFromHq, Happening::CorpInstalled { from_hq: true, .. })
            | (Deed::ScoredAfterWaiting, Happening::Scored { fresh: false, .. })
            | (Deed::Stole | Deed::TookAgenda | Deed::Robbed, Happening::Stolen { .. })
            | (Deed::TookAgenda, Happening::Scored { .. })
            | (Deed::Robbed, Happening::RunnerTrashed { .. })
            | (
                Deed::TrashedOwn,
                Happening::Tossed {
                    from: Whence::Rig,
                    by: Some(Side::Runner),
                    ..
                },
            )
            | (Deed::PassedIce, Happening::Passed { .. })
            | (Deed::BrokeSubroutine, Happening::SubroutineBroken { .. })
            | (Deed::SubroutineResolved, Happening::SubroutineResolved)
            | (Deed::Accessed, Happening::Accessed { .. })
            | (Deed::GainedClicksInRun, Happening::ClicksGainedInRun) => true,
            _ => false,
        }
    }
}
