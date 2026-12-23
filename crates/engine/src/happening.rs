//! Things that conditional abilities can be waiting for.

use crate::ability::{Agendas, Filter, Trigger};
use crate::server::Installed;
use crate::state::State;
use crate::{Card, CardType, ObjectId, ServerId, Side};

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
    },
    /// The Corp rezzed this card, perhaps during a run on its server.
    Rezzed {
        card: Card,
        run_here: bool,
    },
    Emptied(Card),
    AdvancedUntouched,
    Scored {
        card: Card,
        from: ServerId,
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
    TagsTaken,
    TagsRemoved,
    /// This player did damage.
    DidDamage(Side),
    /// This player trashed cards from their hand.
    TrashedFromHand(Side),
    RunBegan(ServerId),
    /// The Runner approached ice protecting this server.
    IceApproached(ServerId),
    Encountered(Card),
    ServerApproached(ServerId),
    RunSucceeded {
        server: ServerId,
        /// Whether a subroutine resolved during the run.
        after_subroutine: bool,
    },
    Breached(ServerId),
    /// The Runner accessed this card, but not in Archives.
    Accessed {
        card: ObjectId,
        installed: bool,
    },
    /// The Runner trashed a card of the Corp's.
    RunnerTrashed {
        /// Whether they were accessing it.
        accessing: bool,
        installed: bool,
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
            | Self::Emptied(card)
            | Self::Scored { card, .. }
            | Self::Stolen { card, .. }
            | Self::Forfeited(card)
            | Self::Encountered(card) => Some(card.id),
            Self::Accessed { card, .. } => Some(card),
            Self::RunnerTrashed {
                rezzed: Some(card), ..
            } => Some(card.id),
            _ => None,
        }
    }
}

impl State {
    /// Whether `happening` is what an ability of `source` is waiting for.
    pub fn sets_off(&self, trigger: &Trigger, happening: Happening, source: Card) -> bool {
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
                },
            )
            | (Trigger::Emptied, Happening::Emptied(card))
            | (Trigger::Forfeited, Happening::Forfeited(card))
            | (Trigger::Encountered, Happening::Encountered(card)) => this(card.id),
            (Trigger::AnyIceRezzed, Happening::Rezzed { card, .. }) => card.def.is_ice(),
            (Trigger::GainedCreditsFrom(filter), Happening::GainedCredits(card)) => {
                card.def.side == source.def.side && filter.fits(card, None, self.turn)
            }
            (
                Trigger::FaceupAgendaAccessed,
                Happening::Accessed {
                    card: id,
                    installed: true,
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
                },
            )
            | (Trigger::Accessed, Happening::Accessed { card, .. }) => this(card),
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
            | (Trigger::DiscardPhaseEnded, Happening::DiscardPhaseEnded(side)) => {
                side == source.def.side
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
                },
            ) => card.def.side == source.def.side,
            (Trigger::ServerApproached, Happening::ServerApproached(server))
            | (Trigger::IceApproachedHere, Happening::IceApproached(server))
            | (Trigger::RunEndedHere, Happening::RunEnded { server, .. }) => here(server),
            (Trigger::RunSucceeded(servers), Happening::RunSucceeded { server, .. })
            | (Trigger::RunEnded(servers), Happening::RunEnded { server, .. })
            | (
                Trigger::SuccessfulRunEnded(servers),
                Happening::RunEnded {
                    server,
                    successful: true,
                },
            ) => servers.include(server),
            (Trigger::Breached(wanted), Happening::Breached(server)) => *wanted == server,
            (Trigger::AdvancedUntouched, Happening::AdvancedUntouched)
            | (Trigger::TagsTaken, Happening::TagsTaken)
            | (Trigger::TagsRemoved, Happening::TagsRemoved)
            | (Trigger::RunBegan, Happening::RunBegan(_))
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

    /// Every card that hears about something, starting with the one it
    /// happened to. A card being accessed or stolen hears it face down too
    /// [7.1.3], and a rezzed one hears that it was trashed.
    pub fn listeners(&self, happening: Happening) -> Vec<Card> {
        let subject = match happening {
            Happening::Stolen { card, .. } | Happening::Forfeited(card) => Some(card),
            Happening::Accessed { card, .. } => {
                let accessed = self.accessing.map(|accessed| accessed.card);
                accessed.filter(|accessed| accessed.id == card)
            }
            Happening::RunnerTrashed { rezzed, .. } => rezzed,
            _ => None,
        };
        let id = happening.subject();
        let outlasting = self.outlasting.iter().map(|(card, _)| *card);
        let mut listeners: Vec<Card> = subject.into_iter().collect();
        listeners.extend(
            [Side::Corp, Side::Runner]
                .into_iter()
                .flat_map(|side| self.active_cards(side))
                .chain(outlasting)
                .filter(|card| subject.is_none_or(|subject| subject.id != card.id)),
        );
        // Stable, so everything else stays in the order it came into play.
        listeners.sort_by_key(|card| Some(card.id) != id);
        listeners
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

impl Filter {
    /// Whether a card is of this kind. `installed` is what is known of it in
    /// play, if it is there.
    pub(crate) fn fits(&self, card: Card, installed: Option<&Installed>, turn: u32) -> bool {
        match self {
            Self::Any => true,
            Self::Agenda => matches!(card.def.card_type, CardType::Agenda { .. }),
            Self::Asset => matches!(card.def.card_type, CardType::Asset { .. }),
            Self::Operation => matches!(card.def.card_type, CardType::Operation { .. }),
            Self::Event => card.def.card_type == CardType::Event,
            Self::Advanceable => card.def.is_advanceable(),
            Self::Ice => card.def.is_ice(),
            Self::Program => matches!(card.def.card_type, CardType::Program { .. }),
            Self::Hardware => matches!(card.def.card_type, CardType::Hardware { .. }),
            Self::Resource => card.def.card_type == CardType::Resource,
            Self::Is(subtype) => card.def.is(*subtype),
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
