//! Things that conditional abilities can be waiting for.

use crate::ability::{Ability, Agendas, Filter, Trigger};
use crate::position::is_same_action;
use crate::server::Installed;
use crate::state::{State, Whence};
use crate::{Card, CardDef, CardType, Choice, Counter, ObjectId, ServerId, Side};

/// Something that happened. Those from this turn are remembered, so that
/// abilities can ask whether it was the first time.
///
/// The Runner may not know what the Corp installs or advances, so those cards
/// are never named here, only their ids.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Happening {
    TurnBegan(Side),
    ActionPhaseEnded(Side),
    DiscardPhaseEnded(Side),
    /// This player discarded cards for being over their maximum hand size.
    DiscardedDown(Side),
    BasicDraw,
    /// This event or operation was played.
    Played(Card),
    /// The Runner installed this card.
    Installed {
        card: Card,
        /// Whether they spent no credits on it.
        for_nothing: bool,
        /// The card it was on before, if it was on one.
        from_host: Option<ObjectId>,
    },
    /// The Corp installed this card.
    CorpInstalled {
        card: ObjectId,
        /// Whether it was in HQ.
        from_hq: bool,
        /// Whether it went in a root, and not in front of a server.
        in_root: bool,
        /// Whether that was a remote server.
        in_remote: bool,
    },
    /// The Corp rezzed this card, perhaps during a run on its server.
    Rezzed {
        card: Card,
        run_here: bool,
        /// The server being run on, if any.
        during: Option<ServerId>,
    },
    /// This card of the Corp's was turned face down again.
    Derezzed(Card),
    /// This card moved to the root of another server.
    Moved(Card),
    /// The last counter of this kind left this card.
    Emptied(Card, Counter),
    /// This card got as many counters as it was waiting for.
    Reached(Card),
    /// The Corp trashed this rezzed card of its own, and not to install
    /// another.
    Scrapped(Card),
    /// The Corp advanced this card.
    Advanced {
        card: ObjectId,
        /// Whether it had no advancement counters before.
        untouched: bool,
    },
    Scored {
        card: Card,
        from: ServerId,
        /// Whether the Corp installed it this turn.
        fresh: bool,
        /// Whether the Corp has advanced it this turn.
        advanced: bool,
        /// Advancement counters on it beyond what it needed.
        excess: u32,
    },
    Stolen {
        card: Card,
        from: ServerId,
    },
    Forfeited(Card),
    /// An ability of this card gained its controller credits.
    GainedCredits(Card),
    TagsTaken {
        /// Whether the Runner had none before.
        first: bool,
    },
    /// This player removed tags.
    TagsRemoved(Side),
    BadPublicityTaken,
    /// The Corp purged virus counters.
    Purged,
    /// The Corp trashed cards from R&D.
    TrashedFromRd,
    /// This card of the Runner's was trashed.
    Tossed {
        card: Card,
        from: Whence,
        /// Who trashed it, unless the rules did.
        by: Option<Side>,
    },
    /// This player finished an action, which they have now taken this many
    /// times this turn.
    ActionTaken {
        side: Side,
        times: usize,
    },
    /// The Runner gained clicks during a run.
    ClicksGainedInRun,
    /// This card was played and has resolved, or the action on it has.
    Finished(Card),
    /// A player took the action on this installed card.
    TookActionOn(Card),
    /// This player's identity was turned over, perhaps during a run on this
    /// server.
    Flipped(Side, Option<ServerId>),
    /// This player did damage.
    DidDamage(Side),
    /// The Runner suffered core damage.
    CoreDamaged,
    /// This player trashed cards from their hand.
    TrashedFromHand(Side),
    RunBegan(ServerId),
    /// The Runner approached ice protecting this server.
    IceApproached(ServerId),
    Encountered(Card),
    EncounterEnded(Card),
    /// A subroutine began to resolve during a run.
    SubroutineResolved,
    /// The Runner broke a subroutine on this ice.
    SubroutineBroken {
        ice: Card,
        /// Whether it was the first in this encounter.
        first: bool,
        /// Whether it is printed on the ice.
        printed: bool,
    },
    /// An ability of a card of the Corp's had the Runner spend or lose credits
    /// during a run.
    CorpCostRunnerInRun,
    /// The Runner broke a subroutine on ice without any strength.
    WeakIceBroken,
    FullyBroken {
        ice: Card,
        /// The one card that broke all of it, if there is just one.
        by: Option<Card>,
    },
    Bypassed(Card),
    /// The Runner passed this ice, which may be face down.
    Passed {
        ice: ObjectId,
        /// Whether it was the outermost ice there.
        outermost: bool,
        /// Whether they had broken every subroutine.
        fully_broken: bool,
        /// The ice, if it was rezzed.
        rezzed: Option<Card>,
    },
    /// The Runner spent credits that were not in their pool during a run on
    /// this server.
    SpentFromCards(ServerId),
    /// Its controller spent credits that were on this installed card.
    SpentFromInstalled(Card),
    ServerApproached(ServerId),
    /// The Runner drew some cards, or tried to.
    Drew,
    /// A player revealed at least one card.
    Revealed(Side),
    RunSucceeded {
        server: ServerId,
        /// Whether a subroutine resolved during the run.
        after_subroutine: bool,
    },
    Breached(ServerId),
    /// This many cards in Archives were turned face up.
    ArchivesTurnedUp(usize),
    /// The Runner accessed this card.
    Accessed {
        card: ObjectId,
        installed: bool,
        /// Whether it was in Archives.
        discarded: bool,
    },
    /// Cards of the Runner's were trashed from their grip or stack.
    TossedUnplayed,
    /// A player used this installed card during a run.
    UsedInRun(Card),
    /// The Runner trashed a card of the Corp's.
    RunnerTrashed {
        /// Whether they were accessing it.
        accessing: bool,
        installed: bool,
        /// The card, if it was rezzed.
        rezzed: Option<Card>,
    },
    /// Someone trashed a card of the Corp's in or protecting this server, and
    /// not to install another.
    TrashedFrom {
        server: ServerId,
        /// The card, if it was rezzed.
        rezzed: Option<Card>,
    },
    RunEnded {
        server: ServerId,
        successful: bool,
    },
}

impl Happening {
    /// The card it happened to, if abilities may need to know.
    pub const fn subject(self) -> Option<ObjectId> {
        match self {
            Self::Installed { card, .. }
            | Self::Rezzed { card, .. }
            | Self::Emptied(card, _)
            | Self::Reached(card)
            | Self::Scrapped(card)
            | Self::Scored { card, .. }
            | Self::Stolen { card, .. }
            | Self::Forfeited(card)
            | Self::Tossed { card, .. }
            | Self::Moved(card)
            | Self::Derezzed(card)
            | Self::Finished(card)
            | Self::TookActionOn(card)
            | Self::Encountered(card)
            | Self::EncounterEnded(card)
            | Self::FullyBroken { ice: card, .. }
            | Self::Bypassed(card) => Some(card.id),
            Self::Accessed { card, .. }
            | Self::CorpInstalled { card, .. }
            | Self::Advanced { card, .. }
            | Self::Passed { ice: card, .. } => Some(card),
            Self::RunnerTrashed {
                rezzed: Some(card), ..
            }
            | Self::TrashedFrom {
                rezzed: Some(card), ..
            } => Some(card.id),
            Self::TurnBegan(..)
            | Self::ActionPhaseEnded(..)
            | Self::DiscardPhaseEnded(..)
            | Self::DiscardedDown(..)
            | Self::BasicDraw
            | Self::Played(..)
            | Self::GainedCredits(..)
            | Self::TagsTaken { .. }
            | Self::TagsRemoved(..)
            | Self::BadPublicityTaken
            | Self::Purged
            | Self::TrashedFromRd
            | Self::ActionTaken { .. }
            | Self::ClicksGainedInRun
            | Self::Flipped(..)
            | Self::DidDamage(..)
            | Self::CoreDamaged
            | Self::TrashedFromHand(..)
            | Self::RunBegan(..)
            | Self::IceApproached(..)
            | Self::SubroutineResolved
            | Self::SubroutineBroken { .. }
            | Self::CorpCostRunnerInRun
            | Self::WeakIceBroken
            | Self::SpentFromCards(..)
            | Self::SpentFromInstalled(..)
            | Self::ServerApproached(..)
            | Self::Drew
            | Self::Revealed(..)
            | Self::RunSucceeded { .. }
            | Self::Breached(..)
            | Self::ArchivesTurnedUp(..)
            | Self::TossedUnplayed
            | Self::UsedInRun(..)
            | Self::RunnerTrashed { .. }
            | Self::TrashedFrom { .. }
            | Self::RunEnded { .. } => None,
        }
    }
}

impl State {
    /// Whether `happening` is what an ability of `source` is waiting for.
    pub fn sets_off(&self, trigger: &Trigger, happening: Happening, source: Card) -> bool {
        // From the discard pile a card hears only what it says it does there.
        let mut discard = self.players[source.def.side].discard.iter();
        // Unless the Runner is accessing it there.
        let in_discard = discard.any(|discarded| discarded.card.id == source.id)
            && !self.is_accessing(source.id);
        if let Trigger::InDiscard(trigger) = trigger {
            return in_discard && self.is_met(trigger, happening, source);
        }
        !in_discard && self.is_met(trigger, happening, source)
    }

    fn is_met(&self, trigger: &Trigger, happening: Happening, source: Card) -> bool {
        #[allow(clippy::enum_glob_use, reason = "every one of them is named below")]
        use Happening::*;

        let this = |id: ObjectId| id == source.id;
        let here = |server: ServerId| self.whereabouts(source.id) == Some(server);
        let from = |agendas: Agendas, card: Card, from: ServerId| match agendas {
            Agendas::This => this(card.id),
            Agendas::FromHere => here(from),
            Agendas::Any => true,
        };
        let host_is = |ice: ObjectId| self.host_of(source.id) == Some(ice);
        let yours = |side: Side| side == source.def.side;
        let like = |filter: &Filter, card: Card| filter.fits(card, None, self.turn);
        let your = |filter: &Filter, card: Card| yours(card.def.side) && like(filter, card);
        match trigger {
            // To this card.
            Trigger::Installed => matches!(happening, Installed { card, .. } if this(card.id)),
            Trigger::InstalledFromElsewhere => {
                matches!(happening, CorpInstalled { card, from_hq: false, .. } if this(card))
            }
            Trigger::Rezzed => matches!(happening, Rezzed { card, .. } if this(card.id)),
            Trigger::RezzedDuringRunHere => {
                matches!(happening, Rezzed { card, run_here: true, .. } if this(card.id))
            }
            Trigger::Moved => matches!(happening, Moved(card) if this(card.id)),
            Trigger::Advanced => matches!(happening, Advanced { card, .. } if this(card)),
            Trigger::Reached(..) => matches!(happening, Reached(card) if this(card.id)),
            Trigger::Emptied(kind) => {
                matches!(happening, Emptied(card, last) if this(card.id) && *kind == last)
            }
            Trigger::Forfeited => matches!(happening, Forfeited(card) if this(card.id)),
            Trigger::TrashedUnplayed => {
                matches!(happening, Tossed { card, from: Whence::Unplayed, .. } if this(card.id))
            }
            Trigger::TrashedByRunner => {
                matches!(happening, RunnerTrashed { rezzed: Some(card), .. } if this(card.id))
            }
            Trigger::Accessed => {
                matches!(happening, Accessed { card, discarded: false, .. } if this(card))
            }
            Trigger::AccessedWhileInstalled => {
                matches!(happening, Accessed { card, installed: true, .. } if this(card))
            }
            Trigger::AccessedAnywhere => matches!(happening, Accessed { card, .. } if this(card)),

            // To this ice, or to the ice this card is on.
            Trigger::Encountered => matches!(happening, Encountered(ice) if this(ice.id)),
            Trigger::EncounterEnded => matches!(happening, EncounterEnded(ice) if this(ice.id)),
            Trigger::FullyBroken => matches!(happening, FullyBroken { ice, .. } if this(ice.id)),
            Trigger::PrintedSubroutineBroken => {
                matches!(happening, SubroutineBroken { ice, printed: true, .. } if this(ice.id))
            }
            Trigger::Bypassed => matches!(happening, Bypassed(ice) if this(ice.id)),
            Trigger::Passed => matches!(happening, Passed { ice, .. } if this(ice)),
            Trigger::HostEncountered => matches!(happening, Encountered(ice) if host_is(ice.id)),
            Trigger::HostRezzed => matches!(happening, Rezzed { card, .. } if host_is(card.id)),
            Trigger::HostDerezzed => matches!(happening, Derezzed(card) if host_is(card.id)),
            Trigger::HostPassed => matches!(happening, Passed { ice, .. } if host_is(ice)),
            Trigger::HostFirstBroken => {
                matches!(happening, SubroutineBroken { ice, first: true, .. } if host_is(ice.id))
            }

            // To any ice.
            Trigger::FullyBroke(kind) => {
                matches!(happening, FullyBroken { ice, by } if by == Some(source)
                    && kind.is_none_or(|kind| self.is_kind(ice, kind)))
            }
            // The ice has this ability, so it goes with its others.
            Trigger::IceEncounteredHere => {
                matches!(happening, Encountered(ice) if !self.is_blank(ice.id)
                    && self.whereabouts(ice.id).is_some_and(here))
            }
            Trigger::RezzedIcePassed(kinds) => {
                let is_one = |ice| kinds.iter().any(|kind| self.is_kind(ice, *kind));
                matches!(happening, Passed { rezzed: Some(ice), .. } if is_one(ice))
            }
            Trigger::OutermostIceBeaten => {
                matches!(
                    happening,
                    Passed {
                        outermost: true,
                        fully_broken: true,
                        ..
                    }
                )
            }
            Trigger::AnyIceEncountered => matches!(happening, Encountered(_)),
            Trigger::AnyIceBypassed => matches!(happening, Bypassed(_)),
            Trigger::WeakIceBroken => matches!(happening, WeakIceBroken),
            Trigger::IceApproachedHere => {
                matches!(happening, IceApproached(server) if here(server))
            }

            // What players do with cards.
            Trigger::YouPlayed(filter) => {
                matches!(happening, Played(card) if your(filter, card))
            }
            Trigger::YouInstalled(filter) => {
                matches!(happening, Installed { card, .. } if your(filter, card))
            }
            Trigger::InstalledForNothing => {
                matches!(happening, Installed { card, for_nothing: true, .. } if yours(card.def.side))
            }
            Trigger::InstalledInRoot => {
                matches!(happening, CorpInstalled { in_root: true, .. })
            }
            Trigger::InstalledInRemote => {
                matches!(
                    happening,
                    CorpInstalled {
                        in_remote: true,
                        ..
                    }
                )
            }
            Trigger::InstalledInRootHere => {
                // It may be gone by the time another is installed.
                let is_here = |card| {
                    let there = self.last_whereabouts(card);
                    there.is_some() && there == self.whereabouts(source.id)
                };
                matches!(happening, CorpInstalled { card, in_root: true, .. } if is_here(card))
            }
            Trigger::AnyRezzed(filter) => {
                matches!(happening, Rezzed { card, .. } if like(filter, card))
            }
            Trigger::RezzedDuringRun(filter) => {
                matches!(happening, Rezzed { card, during: Some(_), .. } if like(filter, card))
            }
            Trigger::RezzedDuringRunOnHere(filter) => {
                matches!(happening, Rezzed { card, during: Some(server), .. }
                    if here(server) && like(filter, card))
            }
            Trigger::AdvancedUntouched => {
                matches!(
                    happening,
                    Advanced {
                        untouched: true,
                        ..
                    }
                )
            }
            Trigger::TookActionOn(filter) => {
                matches!(happening, TookActionOn(card) if your(filter, card))
            }
            Trigger::Finished(filter) => {
                matches!(happening, Finished(card) if your(filter, card))
            }
            Trigger::UsedInRun(filter) => {
                matches!(happening, UsedInRun(card) if your(filter, card))
            }
            Trigger::GainedCreditsFrom(filter) => {
                matches!(happening, GainedCredits(card) if your(filter, card))
            }
            Trigger::SpentFromInstalled(filter) => {
                matches!(happening, SpentFromInstalled(card) if your(filter, card))
            }
            Trigger::TookSameAction(wanted) => {
                matches!(happening, ActionTaken { side, times } if yours(side) && times == *wanted)
            }
            Trigger::TookThreeDifferentActions => {
                let different = |(index, action): (usize, &Choice)| {
                    let mut before = self.this_turn.actions[..index].iter();
                    before.all(|other| !is_same_action(*other, *action))
                };
                matches!(happening, ActionTaken { side, .. } if yours(side))
                    && self.this_turn.actions.len() == 3
                    && self.this_turn.actions.iter().enumerate().all(different)
            }
            Trigger::YouRevealed => matches!(happening, Revealed(side) if yours(side)),
            Trigger::FlippedDuringRunOn(wanted) => {
                matches!(happening, Flipped(side, Some(server)) if yours(side) && server == *wanted)
            }

            // What is trashed.
            Trigger::YouTrashed(filter) => {
                matches!(happening, Tossed { card, by: Some(side), from }
                    if yours(side) && from != Whence::Play && your(filter, card))
            }
            Trigger::RunnersTrashed(filter) => {
                matches!(happening, Tossed { card, .. } if like(filter, card))
            }
            Trigger::CorpTrashedLoyal => {
                let loyal = self.players[Side::Runner].identity.def.faction;
                matches!(happening, Tossed { card, by: Some(Side::Corp), .. }
                    if card.def.faction == loyal)
            }
            Trigger::TrashedFromGripOrStack => matches!(happening, TossedUnplayed),
            Trigger::YouTrashedFromHand => {
                matches!(happening, TrashedFromHand(side) if yours(side))
            }
            Trigger::DiscardedDown => matches!(happening, DiscardedDown(side) if yours(side)),
            Trigger::CorpTrashedRezzed(filter) => {
                matches!(happening, Scrapped(card) if like(filter, card))
            }
            Trigger::TrashedFromRd => matches!(happening, TrashedFromRd),
            Trigger::TrashedHere => {
                matches!(happening, TrashedFrom { server, .. }
                    if self.last_whereabouts(source.id) == Some(server))
            }
            Trigger::RunnerTrashed => matches!(happening, RunnerTrashed { .. }),
            Trigger::TrashedWhileAccessing => {
                matches!(
                    happening,
                    RunnerTrashed {
                        accessing: true,
                        ..
                    }
                )
            }
            Trigger::RunnerTrashedAnyInstalled => {
                matches!(
                    happening,
                    RunnerTrashed {
                        installed: true,
                        ..
                    }
                )
            }
            Trigger::RunnerTrashedInstalled => {
                matches!(
                    happening,
                    RunnerTrashed {
                        installed: true,
                        ..
                    }
                ) && self.active == Side::Runner
            }

            // Agendas.
            Trigger::Scored(agendas) => {
                matches!(happening, Scored { card, from: server, .. }
                    if from(*agendas, card, server))
            }
            Trigger::ScoredAfterWaiting => matches!(happening, Scored { fresh: false, .. }),
            Trigger::ScoredUntouched => {
                matches!(
                    happening,
                    Scored {
                        fresh: false,
                        advanced: false,
                        ..
                    }
                )
            }
            Trigger::Stolen(agendas) => {
                matches!(happening, Stolen { card, from: server } if from(*agendas, card, server))
            }

            // Turns.
            Trigger::TurnBegan => matches!(happening, TurnBegan(side) if yours(side)),
            Trigger::RunnerTurnBegan => matches!(happening, TurnBegan(Side::Runner)),
            Trigger::ActionPhaseEnded => {
                matches!(happening, ActionPhaseEnded(side) if yours(side))
            }
            Trigger::RunnerActionPhaseEnded => {
                matches!(happening, ActionPhaseEnded(Side::Runner))
            }
            Trigger::DiscardPhaseEnded => {
                matches!(happening, DiscardPhaseEnded(side) if yours(side))
            }
            Trigger::RunnerDiscardPhaseEnded => {
                matches!(happening, DiscardPhaseEnded(Side::Runner))
            }
            Trigger::AnyTurnEnded => matches!(happening, DiscardPhaseEnded(_)),

            // Tags, damage and bad publicity.
            Trigger::TagsTaken => matches!(happening, TagsTaken { .. }),
            Trigger::BecameTagged => matches!(happening, TagsTaken { first: true }),
            Trigger::TagsRemoved => matches!(happening, TagsRemoved(_)),
            Trigger::YouRemovedTags => matches!(happening, TagsRemoved(side) if yours(side)),
            Trigger::YouDidDamage => matches!(happening, DidDamage(side) if yours(side)),
            Trigger::CoreDamageSuffered => matches!(happening, CoreDamaged),
            Trigger::BadPublicityTaken => matches!(happening, BadPublicityTaken),
            Trigger::Purged => matches!(happening, Purged),

            // Runs.
            Trigger::RunBegan(servers) => {
                matches!(happening, RunBegan(server) if self.include(*servers, server))
            }
            Trigger::ServerApproached => {
                matches!(happening, ServerApproached(server) if here(server))
            }
            Trigger::RunSucceeded(servers) => {
                matches!(happening, RunSucceeded { server, .. } if self.include(*servers, server))
            }
            Trigger::RunSucceededHere => {
                matches!(happening, RunSucceeded { server, .. } if here(server))
            }
            Trigger::RunSucceededElsewhere => {
                let elsewhere = |server| self.whereabouts(source.id).is_some_and(|at| at != server);
                matches!(happening, RunSucceeded { server, .. } if elsewhere(server))
            }
            Trigger::RunSucceededOnChosen => {
                let chosen = |server| self.chosen_servers.contains(&(source.id, server));
                matches!(happening, RunSucceeded { server, .. } if chosen(server))
            }
            Trigger::RunSucceededOnHost => {
                let host = self.host_of(source.id);
                let there = host.and_then(|host| self.whereabouts(host));
                matches!(happening, RunSucceeded { server, .. } if there == Some(server))
            }
            Trigger::RunSucceededAfterSubroutine => {
                matches!(
                    happening,
                    RunSucceeded {
                        after_subroutine: true,
                        ..
                    }
                )
            }
            Trigger::RunEnded(servers) => {
                matches!(happening, RunEnded { server, .. } if self.include(*servers, server))
            }
            Trigger::SuccessfulRunEnded(servers) => {
                matches!(happening, RunEnded { server, successful: true }
                    if self.include(*servers, server))
            }
            Trigger::RunEndedHere => matches!(happening, RunEnded { server, .. } if here(server)),
            Trigger::SpentFromCardsHere => {
                matches!(happening, SpentFromCards(server) if here(server))
            }
            Trigger::CorpCostRunnerInRun => matches!(happening, CorpCostRunnerInRun),

            // What the Runner gets to see.
            Trigger::Breached(wanted) => {
                matches!(happening, Breached(server) if server == *wanted)
            }
            Trigger::TurnedUpInArchives(enough) => {
                matches!(happening, ArchivesTurnedUp(cards) if cards >= *enough)
            }
            Trigger::AccessedNamed => {
                let accessed = self.accessing.map(|accessed| accessed.card);
                let named = accessed.filter(|card| self.named == Some(card.def.id));
                matches!(happening, Accessed { card, .. } if named.is_some_and(|it| it.id == card))
            }
            Trigger::FaceupAgendaAccessed => {
                let is_one = |id| {
                    let installed = self.find_installed(id);
                    installed.is_some_and(|it| it.is_faceup() && it.card.def.is_agenda())
                };
                matches!(happening, Accessed { card, installed: true, .. } if is_one(card))
            }

            // One that waits in the discard pile is taken apart before this.
            Trigger::InDiscard(_) => false,
        }
    }

    /// Every card with an ability that could wait for something, starting with the one it
    /// happened to. A card being accessed or stolen hears it face down too
    /// [7.1.3], and a rezzed one hears that it was trashed.
    pub fn listeners(&self, happening: Happening) -> Vec<Card> {
        let subject = match happening {
            Happening::Stolen { card, .. } | Happening::Forfeited(card) => Some(card),
            Happening::Accessed { card, .. } => {
                let accessed = self.accessing.map(|accessed| accessed.card);
                accessed.filter(|accessed| accessed.id == card)
            }
            Happening::RunnerTrashed { rezzed, .. } | Happening::TrashedFrom { rezzed, .. } => {
                rezzed
            }
            Happening::CorpInstalled { card, .. } => {
                self.find_installed(card).map(|installed| installed.card)
            }
            _ => None,
        };
        let id = happening.subject();
        let outlasting = self.outlasting.iter().map(|(card, _)| *card);
        let listens = |def: &CardDef| {
            let mut abilities = def.abilities.iter();
            abilities.any(|ability| matches!(ability, Ability::When { .. }))
        };
        let mut listeners: Vec<Card> = subject.into_iter().collect();
        listeners.extend(
            [Side::Corp, Side::Runner]
                .into_iter()
                .flat_map(|side| self.active_where(side, listens))
                .chain(outlasting)
                .chain(self.alert_in_discard())
                .filter(|card| subject.is_none_or(|subject| subject.id != card.id)),
        );
        // Stable, so everything else stays in the order it came into play.
        listeners.sort_by_key(|card| Some(card.id) != id);
        listeners
    }

    /// Cards in discard piles that wait for something there.
    fn alert_in_discard(&self) -> impl Iterator<Item = Card> {
        let piles = [Side::Corp, Side::Runner].into_iter();
        let cards = piles.flat_map(|side| self.players[side].discard.iter());
        cards.map(|discarded| discarded.card).filter(|card| {
            let mut abilities = card.def.abilities.iter();
            abilities.any(|ability| match ability {
                Ability::When { triggers, .. } => {
                    let mut triggers = triggers.iter();
                    triggers.any(|trigger| matches!(trigger, Trigger::InDiscard(_)))
                }
                _ => false,
            })
        })
    }

    /// The server a card is in or protecting. A card whose abilities outlast
    /// it still counts as being where it was [9.12.5].
    pub fn whereabouts(&self, id: ObjectId) -> Option<ServerId> {
        let mut servers = self.servers.iter();
        let holds = servers.find(|server| server.cards().any(|installed| installed.card.id == id));
        let outlasting = || self.outlasting.iter().find(|(card, _)| card.id == id);
        holds
            .map(|server| server.id)
            .or_else(|| outlasting().map(|(_, server)| *server))
    }
}

impl State {
    /// The server a card is in, or was in when it left play this turn.
    pub fn last_whereabouts(&self, id: ObjectId) -> Option<ServerId> {
        let departed = || {
            self.this_turn
                .departed
                .iter()
                .find(|(gone, ..)| *gone == id)
        };
        self.whereabouts(id)
            .or_else(|| departed().and_then(|(.., server)| *server))
    }
}

impl Filter {
    /// The installed cards here that are of this kind.
    pub(crate) fn among(&self, cards: &[Installed], turn: u32) -> impl Iterator<Item = Card> {
        let like = move |installed: &&Installed| self.fits(installed.card, Some(installed), turn);
        cards.iter().filter(like).map(|installed| installed.card)
    }

    /// Whether only cards of the other kind can be of this kind.
    pub(crate) fn requires(&self, other: &Self) -> bool {
        self == other
            || matches!(self, Self::Both(filters) if filters.iter().any(|f| f.requires(other)))
    }

    /// Whether a card is of this kind. `installed` is what is known of it in
    /// play, if it is there.
    pub(crate) fn fits(&self, card: Card, installed: Option<&Installed>, turn: u32) -> bool {
        match self {
            Self::Any => true,
            Self::Agenda => card.def.is_agenda(),
            Self::Asset => matches!(card.def.card_type, CardType::Asset { .. }),
            Self::Operation => matches!(card.def.card_type, CardType::Operation { .. }),
            Self::Event => card.def.card_type == CardType::Event,
            Self::Advanceable => card.def.is_advanceable(),
            Self::Upgrade => matches!(card.def.card_type, CardType::Upgrade { .. }),
            Self::Unique => card.def.unique,
            Self::TrashesItself => card.def.abilities.iter().any(Ability::trashes_itself),
            // Faceup agendas are neither rezzed nor unrezzed [8.1.1].
            Self::Rezzed => !card.def.is_agenda() && installed.is_some_and(Installed::is_faceup),
            Self::Ice => card.def.is_ice(),
            Self::Called(id) => card.def.id == *id,
            Self::Program => matches!(card.def.card_type, CardType::Program { .. }),
            Self::Hardware => matches!(card.def.card_type, CardType::Hardware { .. }),
            Self::Resource => card.def.card_type == CardType::Resource,
            Self::Is(subtype) => {
                let became = |kind| installed.is_some_and(|installed| installed.became.has(kind));
                card.def.is(*subtype) || subtype.ice_kind().is_some_and(became)
            }
            Self::With(counter) => {
                installed.is_some_and(|installed| installed.counters[*counter] > 0)
            }
            Self::CostAtLeast(least) => card.def.cost >= *least,
            Self::PointsAtMost(most) => {
                Self::Agenda.fits(card, installed, turn) && card.def.points() <= *most
            }
            Self::Unrezzed => installed.is_some_and(|installed| !installed.is_faceup()),
            Self::NotInstalledThisTurn => {
                installed.is_some_and(|installed| installed.installed_on != turn)
            }
            Self::Not(filter) => !filter.fits(card, installed, turn),
            Self::Either(filters) => filters.iter().any(|f| f.fits(card, installed, turn)),
            Self::Both(filters) => filters.iter().all(|f| f.fits(card, installed, turn)),
        }
    }
}
