//! What has happened, for abilities that ask about it.

use crate::ability::Filter;
use crate::happening::Happening;
use crate::state::{State, Whence};
use crate::{Card, ObjectId, Servers, Side};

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
            Span::ThisTurn => &self.this_turn.history,
            Span::RunnersLastTurn => &self.runners_last_turn,
            Span::ThisRun => {
                let began = |happening: &Happening| matches!(happening, Happening::RunBegan(_));
                let ended = |happening: &Happening| matches!(happening, Happening::RunEnded { .. });
                let Some(start) = self.this_turn.history.iter().rposition(began) else {
                    return &[];
                };
                let run = &self.this_turn.history[start + 1..];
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
        let fits = |like: &Filter, card: Card| like.fits(card, None, self.turn);
        match deed {
            Deed::Played(like) => matches!(happening, Happening::Played(card) if fits(like, card)),
            Deed::Installed(like) => {
                matches!(happening, Happening::Installed { card, .. } if fits(like, card))
            }
            Deed::Rezzed(like) => {
                matches!(happening, Happening::Rezzed { card, .. } if fits(like, card))
            }
            Deed::RigTrashed(like) => matches!(
                happening,
                Happening::Tossed { card, from: Whence::Rig, .. } if fits(like, card)
            ),
            Deed::InstalledFromThis => matches!(
                happening,
                Happening::Installed { from_host, .. } if from_host == Some(source)
            ),
            Deed::RezzedThis => {
                matches!(happening, Happening::Rezzed { card, .. } if card.id == source)
            }
            Deed::ScoredThis => {
                matches!(happening, Happening::Scored { card, .. } if card.id == source)
            }
            Deed::DerezzedIce => {
                matches!(happening, Happening::Derezzed(card) if card.def.is_ice())
            }
            Deed::RanSuccessfully(servers) => matches!(
                happening,
                Happening::RunSucceeded { server, .. } if self.include(*servers, server)
            ),
            Deed::Breached(servers) => {
                matches!(happening, Happening::Breached(server) if self.include(*servers, server))
            }
            Deed::RanHere => matches!(
                happening,
                Happening::RunSucceeded { server, .. } if self.whereabouts(source) == Some(server)
            ),
            Deed::InstalledFromHq => {
                matches!(happening, Happening::CorpInstalled { from_hq: true, .. })
            }
            Deed::ScoredAfterWaiting => matches!(happening, Happening::Scored { fresh: false, .. }),
            Deed::Stole => matches!(happening, Happening::Stolen { .. }),
            Deed::TookAgenda => {
                matches!(
                    happening,
                    Happening::Stolen { .. } | Happening::Scored { .. }
                )
            }
            Deed::Robbed => {
                matches!(
                    happening,
                    Happening::Stolen { .. } | Happening::RunnerTrashed { .. }
                )
            }
            Deed::TrashedOwn => matches!(
                happening,
                Happening::Tossed {
                    from: Whence::Rig,
                    by: Some(Side::Runner),
                    ..
                }
            ),
            Deed::PassedIce => matches!(happening, Happening::Passed { .. }),
            Deed::BrokeSubroutine => matches!(happening, Happening::SubroutineBroken { .. }),
            Deed::SubroutineResolved => matches!(happening, Happening::SubroutineResolved),
            Deed::Accessed => matches!(happening, Happening::Accessed { .. }),
            Deed::GainedClicksInRun => matches!(happening, Happening::ClicksGainedInRun),
        }
    }
}
