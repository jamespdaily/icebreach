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
            _ => None,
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
        let this = |id: ObjectId| id == source.id;
        let here = |server: ServerId| self.whereabouts(source.id) == Some(server);
        let from = |agendas: Agendas, card: Card, from: ServerId| match agendas {
            Agendas::This => this(card.id),
            Agendas::FromHere => here(from),
            Agendas::Any => true,
        };
        match (trigger, happening) {
            (Trigger::Installed, Happening::Installed { card, .. })
            | (Trigger::Rezzed, Happening::Rezzed { card, .. })
            | (
                Trigger::RezzedDuringRunHere,
                Happening::Rezzed {
                    card,
                    run_here: true,
                    ..
                },
            )
            | (Trigger::Reached(..), Happening::Reached(card))
            | (Trigger::Forfeited, Happening::Forfeited(card))
            | (Trigger::Encountered, Happening::Encountered(card))
            | (Trigger::EncounterEnded, Happening::EncounterEnded(card))
            | (Trigger::FullyBroken, Happening::FullyBroken { ice: card, .. })
            | (Trigger::Moved, Happening::Moved(card))
            | (Trigger::Bypassed, Happening::Bypassed(card)) => this(card.id),
            (Trigger::FullyBroke(kind), Happening::FullyBroken { ice, by }) => {
                by == Some(source) && kind.is_none_or(|kind| self.is_kind(ice, kind))
            }
            (
                Trigger::HostFirstBroken,
                Happening::SubroutineBroken {
                    ice, first: true, ..
                },
            ) => self.host_of(source.id) == Some(ice.id),
            // The ice has this ability, so it goes with its others.
            (Trigger::IceEncounteredHere, Happening::Encountered(ice)) => {
                self.whereabouts(ice.id).is_some_and(here) && !self.is_blank(ice.id)
            }
            (Trigger::TrashedHere, Happening::TrashedFrom { server, .. }) => {
                self.last_whereabouts(source.id) == Some(server)
            }
            (Trigger::HostEncountered, Happening::Encountered(ice))
            | (Trigger::HostRezzed, Happening::Rezzed { card: ice, .. })
            | (Trigger::HostDerezzed, Happening::Derezzed(ice)) => {
                self.host_of(source.id) == Some(ice.id)
            }
            (Trigger::HostPassed, Happening::Passed { ice, .. }) => {
                self.host_of(source.id) == Some(ice)
            }
            (Trigger::TookSameAction(wanted), Happening::ActionTaken { side, times }) => {
                side == source.def.side && times == *wanted
            }
            (
                Trigger::TrashedUnplayed,
                Happening::Tossed {
                    card,
                    from: Whence::Unplayed,
                    ..
                },
            ) => this(card.id),
            (Trigger::RezzedIcePassed(kinds), Happening::Passed { rezzed, .. }) => {
                rezzed.is_some_and(|ice| kinds.iter().any(|kind| self.is_kind(ice, *kind)))
            }
            (
                Trigger::InstalledFromElsewhere,
                Happening::CorpInstalled {
                    card,
                    from_hq: false,
                    ..
                },
            ) => this(card),
            (Trigger::RezzedDuringRun(filter), Happening::Rezzed { card, during, .. }) => {
                during.is_some() && filter.fits(card, None, self.turn)
            }
            (Trigger::RezzedDuringRunOnHere(filter), Happening::Rezzed { card, during, .. }) => {
                during.is_some_and(here) && filter.fits(card, None, self.turn)
            }
            (Trigger::TookActionOn(filter), Happening::TookActionOn(card))
            | (Trigger::Finished(filter), Happening::Finished(card)) => {
                card.def.side == source.def.side && filter.fits(card, None, self.turn)
            }
            (Trigger::Passed, Happening::Passed { ice, .. }) => this(ice),
            (Trigger::Advanced, Happening::Advanced { card, .. }) => this(card),
            (Trigger::AnyRezzed(filter), Happening::Rezzed { card, .. })
            | (Trigger::CorpTrashedRezzed(filter), Happening::Scrapped(card)) => {
                filter.fits(card, None, self.turn)
            }
            (Trigger::GainedCreditsFrom(filter), Happening::GainedCredits(card)) => {
                card.def.side == source.def.side && filter.fits(card, None, self.turn)
            }
            (
                Trigger::FaceupAgendaAccessed,
                Happening::Accessed {
                    card: id,
                    installed: true,
                    ..
                },
            ) => {
                let installed = self.find_installed(id);
                installed.is_some_and(|installed| {
                    installed.is_faceup() && Filter::Agenda.fits(installed.card, None, self.turn)
                })
            }
            (
                Trigger::AccessedWhileInstalled,
                Happening::Accessed {
                    card,
                    installed: true,
                    ..
                },
            )
            | (
                Trigger::Accessed,
                Happening::Accessed {
                    card,
                    discarded: false,
                    ..
                },
            )
            | (Trigger::AccessedAnywhere, Happening::Accessed { card, .. }) => this(card),
            (
                Trigger::TrashedByRunner,
                Happening::RunnerTrashed {
                    rezzed: Some(card), ..
                },
            ) => this(card.id),
            (
                Trigger::RunnerTrashedInstalled,
                Happening::RunnerTrashed {
                    installed: true, ..
                },
            ) => self.active == Side::Runner,
            (
                Trigger::Scored(agendas),
                Happening::Scored {
                    card, from: server, ..
                },
            )
            | (Trigger::Stolen(agendas), Happening::Stolen { card, from: server }) => {
                from(*agendas, card, server)
            }
            (Trigger::TurnBegan, Happening::TurnBegan(side))
            | (Trigger::ActionPhaseEnded, Happening::ActionPhaseEnded(side))
            | (Trigger::DiscardedDown, Happening::DiscardedDown(side))
            | (Trigger::YouDidDamage, Happening::DidDamage(side))
            | (Trigger::YouTrashedFromHand, Happening::TrashedFromHand(side))
            | (Trigger::YouRemovedTags, Happening::TagsRemoved(side))
            | (Trigger::DiscardPhaseEnded, Happening::DiscardPhaseEnded(side)) => {
                side == source.def.side
            }
            (Trigger::RunnerActionPhaseEnded, Happening::ActionPhaseEnded(side))
            | (Trigger::RunnerDiscardPhaseEnded, Happening::DiscardPhaseEnded(side)) => {
                side == Side::Runner
            }
            (Trigger::FlippedDuringRunOn(wanted), Happening::Flipped(side, during)) => {
                side == source.def.side && during == Some(*wanted)
            }
            (Trigger::TurnedUpInArchives(enough), Happening::ArchivesTurnedUp(cards)) => {
                cards >= *enough
            }
            (Trigger::Emptied(kind), Happening::Emptied(card, last)) => {
                card.id == source.id && *kind == last
            }
            (Trigger::RunSucceededElsewhere, Happening::RunSucceeded { server, .. }) => self
                .whereabouts(source.id)
                .is_some_and(|here| here != server),
            (
                Trigger::PrintedSubroutineBroken,
                Happening::SubroutineBroken {
                    ice, printed: true, ..
                },
            ) => ice.id == source.id,
            (Trigger::RunnerTurnBegan, Happening::TurnBegan(side)) => side == Side::Runner,
            (
                Trigger::InstalledInRootHere,
                Happening::CorpInstalled {
                    card,
                    in_root: true,
                    ..
                },
            ) => {
                // It may be gone by the time another is installed.
                let there = self.last_whereabouts(card);
                there.is_some() && there == self.whereabouts(source.id)
            }
            (Trigger::RunSucceededOnChosen, Happening::RunSucceeded { server, .. }) => {
                self.chosen_servers.contains(&(source.id, server))
            }
            (Trigger::RunSucceededOnHost, Happening::RunSucceeded { server, .. }) => {
                let host = self.host_of(source.id);
                host.and_then(|host| self.whereabouts(host)) == Some(server)
            }
            (Trigger::YouTrashed(filter), Happening::Tossed { card, by, from }) => {
                by == Some(source.def.side)
                    && card.def.side == source.def.side
                    && from != Whence::Play
                    && filter.fits(card, None, self.turn)
            }
            (Trigger::CorpTrashedLoyal, Happening::Tossed { card, by, .. }) => {
                let identity = self.players[Side::Runner].identity.def;
                by == Some(Side::Corp) && card.def.faction == identity.faction
            }
            (Trigger::RunnersTrashed(filter), Happening::Tossed { card, .. }) => {
                filter.fits(card, None, self.turn)
            }
            (Trigger::SpentFromInstalled(filter), Happening::SpentFromInstalled(card))
            | (Trigger::UsedInRun(filter), Happening::UsedInRun(card)) => {
                card.def.side == source.def.side && filter.fits(card, None, self.turn)
            }
            (Trigger::YouInstalled(filter), Happening::Installed { card, .. })
            | (Trigger::YouPlayed(filter), Happening::Played(card)) => {
                card.def.side == source.def.side && filter.fits(card, None, self.turn)
            }
            (
                Trigger::InstalledForNothing,
                Happening::Installed {
                    card,
                    for_nothing: true,
                    ..
                },
            ) => card.def.side == source.def.side,
            (Trigger::TookThreeDifferentActions, Happening::ActionTaken { side, .. }) => {
                let different = |(index, action): (usize, &Choice)| {
                    let mut before = self.actions[..index].iter();
                    before.all(|other| !is_same_action(*other, *action))
                };
                side == source.def.side
                    && self.actions.len() == 3
                    && self.actions.iter().enumerate().all(different)
            }
            (Trigger::AccessedNamed, Happening::Accessed { card, .. }) => {
                let accessed = self.accessing.map(|accessed| accessed.card);
                let accessed = accessed.filter(|accessed| accessed.id == card);
                accessed.is_some_and(|accessed| self.named == Some(accessed.def.id))
            }
            (Trigger::YouRevealed, Happening::Revealed(by)) => by == source.def.side,
            (Trigger::ServerApproached, Happening::ServerApproached(server))
            | (Trigger::IceApproachedHere, Happening::IceApproached(server))
            | (Trigger::RunSucceededHere, Happening::RunSucceeded { server, .. })
            | (Trigger::SpentFromCardsHere, Happening::SpentFromCards(server))
            | (Trigger::RunEndedHere, Happening::RunEnded { server, .. }) => here(server),
            (Trigger::RunSucceeded(servers), Happening::RunSucceeded { server, .. })
            | (Trigger::RunBegan(servers), Happening::RunBegan(server))
            | (Trigger::RunEnded(servers), Happening::RunEnded { server, .. })
            | (
                Trigger::SuccessfulRunEnded(servers),
                Happening::RunEnded {
                    server,
                    successful: true,
                    ..
                },
            ) => self.include(*servers, server),
            (Trigger::Breached(wanted), Happening::Breached(server)) => *wanted == server,
            (Trigger::AdvancedUntouched, Happening::Advanced { untouched, .. }) => untouched,
            (Trigger::BadPublicityTaken, Happening::BadPublicityTaken)
            | (Trigger::WeakIceBroken, Happening::WeakIceBroken)
            | (Trigger::ScoredAfterWaiting, Happening::Scored { fresh: false, .. })
            | (
                Trigger::ScoredUntouched,
                Happening::Scored {
                    fresh: false,
                    advanced: false,
                    ..
                },
            )
            | (
                Trigger::RunnerTrashedAnyInstalled,
                Happening::RunnerTrashed {
                    installed: true, ..
                },
            )
            | (
                Trigger::OutermostIceBeaten,
                Happening::Passed {
                    outermost: true,
                    fully_broken: true,
                    ..
                },
            )
            | (Trigger::TagsTaken, Happening::TagsTaken { .. })
            | (Trigger::BecameTagged, Happening::TagsTaken { first: true })
            | (Trigger::TagsRemoved, Happening::TagsRemoved(_))
            | (Trigger::Purged, Happening::Purged)
            | (Trigger::TrashedFromGripOrStack, Happening::TossedUnplayed)
            | (Trigger::CorpCostRunnerInRun, Happening::CorpCostRunnerInRun)
            | (Trigger::TrashedFromRd, Happening::TrashedFromRd)
            | (Trigger::CoreDamageSuffered, Happening::CoreDamaged)
            | (Trigger::AnyIceBypassed, Happening::Bypassed(_))
            | (Trigger::AnyTurnEnded, Happening::DiscardPhaseEnded(_))
            | (Trigger::InstalledInRoot, Happening::CorpInstalled { in_root: true, .. })
            | (
                Trigger::InstalledInRemote,
                Happening::CorpInstalled {
                    in_remote: true, ..
                },
            )
            | (Trigger::AnyIceEncountered, Happening::Encountered(_))
            | (
                Trigger::RunSucceededAfterSubroutine,
                Happening::RunSucceeded {
                    after_subroutine: true,
                    ..
                },
            )
            | (
                Trigger::TrashedWhileAccessing,
                Happening::RunnerTrashed {
                    accessing: true, ..
                },
            )
            | (Trigger::RunnerTrashed, Happening::RunnerTrashed { .. }) => true,
            _ => false,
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
        let departed = || self.departed.iter().find(|(gone, ..)| *gone == id);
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

    /// Whether being of this kind can depend on being of the other.
    pub(crate) fn asks_for(&self, other: &Self) -> bool {
        self == other
            || match self {
                Self::Not(filter) => filter.asks_for(other),
                Self::Either(filters) | Self::Both(filters) => {
                    filters.iter().any(|filter| filter.asks_for(other))
                }
                _ => false,
            }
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
