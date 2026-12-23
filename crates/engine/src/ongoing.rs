//! Numbers and facts that depend on what is in play right now.

use std::mem::discriminant;

use crate::ability::{
    Ability, Agendas, Amount, Change, Condition, Constant, Cost, Count, Counter, Duration, Filter,
    Forbidden, Price, Purpose, RigType, Scope, Stat, Trigger,
};
use crate::happening::Happening;
use crate::run::{Accessed, AccessedFrom, Run, RunCost};
use crate::server::{Counters, Installed, Kinds, Server};
use crate::state::{State, Whence};
use crate::{Card, CardDef, CardType, Event, IceKind, ObjectId, ServerId, Servers, Side, Subtype};

const MAXIMUM_HAND_SIZE: u32 = 5;
const MEMORY_LIMIT: u32 = 4;

/// A change to some number that lasts for a while.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lasting {
    until: Duration,
    stat: Stat,
    by: i32,
    to: Changed,
}

/// What credits are being spent on, which decides the cards they can come from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Spending {
    Installing(Card),
    Playing(Card),
    /// Paying for an ability of a card.
    Using(Card),
    Rezzing(Card),
    /// Trashing a card while accessing it.
    Trashing,
    /// Anything that takes credits from cards with the stealth subtype only, for
    /// an ability of a card if it is on one.
    Stealth(Option<Card>),
    Other,
}

#[derive(Clone, Copy, Debug)]
enum Changed {
    One(ObjectId),
    Every(&'static Filter),
}

/// Whether a card is a program or a piece of hardware.
pub(crate) const fn is_gear(card: Card) -> bool {
    matches!(
        card.def.card_type,
        CardType::Program { .. } | CardType::Hardware { .. }
    )
}

fn signed(amount: u32, less: bool) -> i32 {
    let amount = amount.cast_signed();
    if less { -amount } else { amount }
}

impl State {
    /// Whether something is true, for an ability of `source`.
    pub fn holds(&self, condition: &Condition, source: ObjectId) -> bool {
        let runner = &self.players[Side::Runner];
        match condition {
            Condition::Tagged => self.tags > 0,
            Condition::TagsAtLeast(tags) => self.tags >= *tags,
            Condition::CardsInHqAtMost(cards) => self.players[Side::Corp].hand.len() <= *cards,
            Condition::PlayedThisTurn(filter) => {
                self.history.iter().any(|happening| match happening {
                    Happening::Played(card) => filter.fits(*card, None, self.turn),
                    _ => false,
                })
            }
            Condition::Installed(side, filter) => self
                .installed(*side)
                .any(|installed| filter.fits(installed.card, Some(installed), self.turn)),
            Condition::OnlyIceHere => self
                .servers
                .iter()
                .any(|server| matches!(server.ice[..], [only] if only.card.id == source)),
            Condition::SuccessfulRunThisTurn => self.has_run_successfully(),
            Condition::SuccessfulRunLastTurn => self.successful_last_turn,
            Condition::RunnerCreditsAtMost(amount) => runner.credits <= *amount,
            Condition::CorpCreditsAtLeast(amount) => self.players[Side::Corp].credits >= *amount,
            Condition::Threat(level) => {
                self.points(Side::Corp).max(self.points(Side::Runner)) >= *level
            }
            Condition::RunEventActive => {
                let mut played = self.play_area.iter();
                played
                    .any(|p| p.card.def.card_type == CardType::Event && p.card.def.is(Subtype::Run))
            }
            Condition::NoActionYet => !self.finished_action,
            Condition::PlayedFromDiscard => {
                let mut played = self.play_area.iter();
                played.any(|played| played.card.id == source && played.from_discard)
            }
            Condition::DamageTrashedOddCost => {
                self.damaged.iter().any(|card| card.def.cost % 2 == 1)
            }
            Condition::Protects(servers) => self.servers.iter().any(|server| {
                self.include(*servers, server.id) && server.ice.iter().any(|ice| ice.card.id == source)
            }),
            Condition::ThisIs(like) => self
                .find_installed(source)
                .is_some_and(|this| like.fits(this.card, Some(this), self.turn)),
            Condition::ArchivesUntouched => !self.players[Side::Corp].buried,
            Condition::Counters(counter, enough) => {
                self.count(Count::Counters(*counter), source) >= *enough
            }
            Condition::FacedownInArchives => {
                let archives = &self.players[Side::Corp].discard;
                archives.iter().any(|discarded| !discarded.faceup)
            }
            Condition::StoleThisRun => self.last_run.stole,
            Condition::MemoryFull => self.memory_used() >= self.memory_limit(),
            Condition::MemoryUnused => self.memory_used() < self.memory_limit(),
            Condition::NoneInstalledThisTurn(filter) => {
                !self.history.iter().any(|happening| match happening {
                    Happening::Installed { card, .. } => filter.fits(*card, None, self.turn),
                    _ => false,
                })
            }
            Condition::RanEveryCentral => {
                let mut centrals = [ServerId::Hq, ServerId::Rd, ServerId::Archives].into_iter();
                centrals.all(|central| self.has_succeeded_on(central))
            }
            Condition::SubroutineResolvedThisRun => self.last_run.subroutine_resolved,
            Condition::LastRunSuccessful => self.last_run.successful,
            Condition::RezzedIceWhereRun => {
                let ice = self.ice_where_run(None).iter();
                ice.into_iter().any(Installed::is_faceup)
            }
            Condition::Running => self.run.is_some(),
            Condition::RunHere => self.is_run_on(|server| self.whereabouts(source) == Some(server)),
            Condition::RunElsewhere => {
                self.is_run_on(|server| self.whereabouts(source) != Some(server))
            }
            Condition::IceRezzedThisTurn => self.history.iter().any(
                |happening| matches!(happening, Happening::Rezzed { card, .. } if card.def.is_ice()),
            ),
            Condition::AgendaTakenThisTurn => self.history.iter().any(|happening| {
                matches!(
                    happening,
                    Happening::Scored { .. } | Happening::Stolen { .. }
                )
            }),
            Condition::ScoredAfterWaiting => self
                .history
                .iter()
                .any(|happening| matches!(happening, Happening::Scored { fresh: false, .. })),
            Condition::ScoredThisTurn => self.history.iter().any(
                |happening| matches!(happening, Happening::Scored { card, .. } if card.id == source),
            ),
            Condition::RunnerOutOfClicks => runner.clicks == 0,
            Condition::RunnerClicksAtLeast(clicks) => runner.clicks >= *clicks,
            Condition::Untagged => self.tags == 0,
            Condition::TypeNamed(named) => {
                let encounter = self.encounter.as_ref();
                encounter.is_some_and(|encounter| encounter.named == Some(*named))
            }
            Condition::HqLeftAloneLastTurn => !self.run_last_turn.contains(&ServerId::Hq),
            Condition::LeftAloneLastTurn => self
                .whereabouts(source)
                .is_some_and(|here| !self.run_last_turn.contains(&here)),
            Condition::ActionPhaseOf(side) => self.in_action_phase && self.active == *side,
            Condition::SameHandSizes => self.players[Side::Corp].hand.len() == runner.hand.len(),
            Condition::SameCredits => self.players[Side::Corp].credits == runner.credits,
            Condition::AdvancedIceHere => self.advanced_ice_around(source) > 0,
            Condition::AnotherCopyScored => {
                let sides = [Side::Corp, Side::Runner].into_iter();
                let scored = sides.flat_map(|side| &self.players[side].score_area);
                let scored: Vec<&Card> = scored.collect();
                let this = scored.iter().find(|card| card.id == source);
                this.is_some_and(|this| {
                    let mut others = scored.iter().filter(|card| card.id != source);
                    others.any(|card| card.def.id == this.def.id)
                })
            }
            Condition::NoneActive(subtype) => {
                let sides = [Side::Corp, Side::Runner].into_iter();
                let mut active = sides.flat_map(|side| self.active_cards(side));
                !active.any(|card| card.def.is(*subtype))
            }
            Condition::TurnOf(side) => self.active == *side,
            Condition::MoreInHqThanGrip => {
                self.players[Side::Corp].hand.len() > runner.hand.len()
            }
            Condition::FirstPlayed(filter) => {
                let first = self.history.iter().find_map(|happening| match happening {
                    Happening::Played(card) if filter.fits(*card, None, self.turn) => Some(card.id),
                    _ => None,
                });
                first == Some(source)
            }
            Condition::InstalledFromHqThisTurn => self.history.iter().any(|happening| {
                matches!(happening, Happening::CorpInstalled { from_hq: true, .. })
            }),
            Condition::RobbedLastTurn => self.robbed_last_turn,
            Condition::TrashedOwnThisTurn => self.history.iter().any(|happening| {
                matches!(
                    happening,
                    Happening::Tossed {
                        from: Whence::Rig,
                        by: Some(Side::Runner),
                        ..
                    }
                )
            }),
            Condition::Not(condition) => !self.holds(condition, source),
            Condition::LinkAtLeast(link) => self.link() >= *link,
            Condition::IdentityIs(subtype) => {
                let side = self.locate(source).map(|found| found.card.def.side);
                side.is_some_and(|side| self.players[side].identity.def.is(*subtype))
            }
            Condition::AccessedThisTurn => {
                let mut history = self.history.iter();
                history.any(|happening| matches!(happening, Happening::Accessed { .. }))
            }
            Condition::RigTrashedThisTurn(filter) => {
                self.history.iter().any(|happening| match happening {
                    Happening::Tossed {
                        card,
                        from: Whence::Rig,
                        ..
                    } => filter.fits(*card, None, self.turn),
                    _ => false,
                })
            }
            Condition::EncounteringChosen => self.encountered().is_some_and(|ice| {
                self.chosen_cards.contains(&(source, ice.id))
            }),
            Condition::NoneInstalledFromHere => !self.history.iter().any(|happening| {
                matches!(happening, Happening::Installed { from_host, .. } if *from_host == Some(source))
            }),
            Condition::InstalledAtLeast(side, cards, filter) => {
                let like = self.installed(*side).filter(|installed| {
                    filter.fits(installed.card, Some(installed), self.turn)
                });
                like.count() >= *cards
            }
            Condition::NoIceHere => self
                .whereabouts(source)
                .is_some_and(|server| self.server(server).ice.is_empty()),
            Condition::RezzedThisTurn => self.history.iter().any(
                |happening| matches!(happening, Happening::Rezzed { card, .. } if card.id == source),
            ),
            Condition::IsKind(kind) => self
                .find_installed(source)
                .is_some_and(|ice| self.is_kind(ice.card, *kind)),
            Condition::HostIsNot(kind) => {
                let host = self.host_of(source).and_then(|id| self.find_installed(id));
                host.is_some_and(|ice| !self.is_kind(ice.card, *kind))
            }
            Condition::EncounteredStrengthAtMost(most) => {
                let strength = self.encountered().and_then(|ice| self.strength(ice.id));
                strength.is_some_and(|strength| strength <= *most)
            }
            Condition::EncounteringKind(kind) => {
                let ice = self.encountered();
                ice.is_some_and(|ice| self.is_kind(ice, *kind))
            }
            Condition::EncounteredWithin(counter) => {
                let strength = self.encountered().and_then(|ice| self.strength(ice.id));
                let counters = self.count(Count::Counters(*counter), source);
                strength.is_some_and(|strength| strength <= counters)
            }
            Condition::DamageTrashedNamedCard => {
                let mut damaged = self.damaged.iter();
                damaged.any(|card| Some(card.def.id) == self.named)
            }
            Condition::PointsAtLeast(side, least) => self.points(*side) >= *least,
            Condition::DamageTrashedNamed => {
                let named = self.encounter.as_ref().and_then(|e| e.named);
                let mut damaged = self.damaged.iter();
                named.is_some_and(|named| damaged.any(|card| named.is_type_of(*card)))
            }
            Condition::TrashedThisEncounter => {
                let encounter = self.encounter.as_ref();
                encounter.is_some_and(|encounter| encounter.trashed)
            }
            Condition::AccessesLeft(cards) => {
                let breach = self.breach.as_ref();
                breach.is_some_and(|breach| breach.random_left >= *cards)
            }
            Condition::AccessedThisRun(cards) => self.last_run.accessed >= *cards,
            Condition::HoldsCard => self.hosted_on(source).next().is_some(),
            Condition::CopiesInScoreArea(id, copies) => {
                let areas = [Side::Corp, Side::Runner].map(|side| &self.players[side].score_area);
                let mut counts = areas
                    .into_iter()
                    .map(|area| area.iter().filter(|card| card.def.id == *id).count());
                counts.any(|count| count >= *copies)
            }
            Condition::Encountering(like) => {
                let ice = self.encountered().and_then(|ice| self.find_installed(ice.id));
                ice.is_some_and(|ice| match like {
                    Filter::Is(subtype) if let Some(kind) = subtype.ice_kind() => {
                        self.is_kind(ice.card, kind)
                    }
                    _ => like.fits(ice.card, Some(ice), self.turn),
                })
            }
            Condition::EncounteredHosts(like) => self.encountered().is_some_and(|ice| {
                let mut on_it = self.rig.iter().filter(|card| card.host == Some(ice.id));
                on_it.any(|card| like.fits(card.card, Some(card), self.turn))
            }),
            Condition::RunOnHostServer => {
                let host = self.host_of(source).and_then(|host| self.whereabouts(host));
                self.is_run_on(|server| host == Some(server))
            }
            Condition::RunOn(wanted) => self.is_run_on(|server| server == *wanted),
            Condition::UnbrokenRun => self.run.is_some() && !self.last_run.broken,
            Condition::ClickGainsInRuns(times) => {
                let gained = |happening: &&Happening| {
                    matches!(happening, Happening::ClicksGainedInRun)
                };
                self.history.iter().filter(gained).count() >= *times
            }
            Condition::DerezzedIceThisRun => self.run.is_some() && self.last_run.derezzed_ice,
            Condition::PrintedUnbrokenBy(subtype) => {
                self.last_encounter.as_ref().is_some_and(|encounter| {
                    !encounter.breaks.iter().any(|(index, with)| {
                        encounter.printed.contains(index) && with.def.is(*subtype)
                    })
                })
            }
            Condition::PickedAny => self.just_picked > 0,
            Condition::FaceupInArchives(like) => {
                let mut archives = self.players[Side::Corp].discard.iter();
                archives.any(|discarded| {
                    discarded.faceup && like.fits(discarded.card, None, self.turn)
                })
            }
            Condition::IsStolen => runner.score_area.iter().any(|agenda| agenda.id == source),
            Condition::GripAtLeast(cards) => runner.hand.len() >= *cards,
            Condition::CorpRicher => self.players[Side::Corp].credits > runner.credits,
            Condition::IceWhereRun => !self.ice_where_run(None).is_empty(),
            Condition::SuccessfulRunOn(servers) => self.history.iter().any(|happening| {
                matches!(happening, Happening::RunSucceeded { server, .. } if self.include(*servers, *server))
            }),
            Condition::RunOnMark => self.is_run_on(|server| self.mark == Some(server)),
            Condition::BreachedThisRun => self.last_run.breached,
            Condition::StoleThisTurn => {
                let stole = |happening: &Happening| matches!(happening, Happening::Stolen { .. });
                self.history.iter().any(stole)
            }
            Condition::StoleLastTurn => self.stole_last_turn,
            Condition::BrokeThisEncounter => {
                let encounter = self.encounter.as_ref();
                encounter.is_some_and(|encounter| !encounter.breaks.is_empty())
            }
            Condition::OtherInstalled(side, filter) => self.installed(*side).any(|installed| {
                installed.card.id != source
                    && filter.fits(installed.card, Some(installed), self.turn)
            }),
            Condition::Hosts(filters) => filters.iter().all(|filter| {
                let mut on_it = self.rig.iter().filter(|card| card.host == Some(source));
                on_it.any(|card| filter.fits(card.card, Some(card), self.turn))
            }),
        }
    }

    /// Whether this server is one of these, as things stand.
    pub fn include(&self, servers: Servers, server: ServerId) -> bool {
        match servers {
            Servers::Mark => self.mark == Some(server),
            Servers::LastRun => self.last_run.server == Some(server),
            Servers::ProtectedByIce => {
                let mut servers = self.servers.iter();
                servers.any(|there| there.id == server && !there.ice.is_empty())
            }
            _ => servers.include(server),
        }
    }

    fn is_run_on(&self, wanted: impl Fn(ServerId) -> bool) -> bool {
        self.run.as_ref().is_some_and(|run| wanted(run.server))
    }

    /// Ice protecting this server, or else the one that was last run on.
    pub fn ice_where_run(&self, server: Option<ServerId>) -> &[Installed] {
        let wanted = server.or(self.last_run.server);
        let mut servers = self.servers.iter();
        let server = servers.find(|server| Some(server.id) == wanted);
        server.map_or(&[], |server| &server.ice)
    }

    /// Whether the Runner has made a successful run on this server this turn.
    pub fn has_succeeded_on(&self, wanted: ServerId) -> bool {
        self.history.iter().any(|happening| {
            matches!(happening, Happening::RunSucceeded { server, .. } if *server == wanted)
        })
    }

    pub fn has_run_successfully(&self) -> bool {
        let mut history = self.history.iter();
        history.any(|happening| matches!(happening, Happening::RunSucceeded { .. }))
    }

    /// How many there are of something, for an ability of `source`.
    pub fn count(&self, count: Count, source: ObjectId) -> u32 {
        match count {
            Count::Counters(counter) => match self.counters(source) {
                Some(counters) => counters[counter],
                None => {
                    let mut departed = self.departed.iter();
                    let last = departed.find(|(id, ..)| *id == source);
                    last.map_or(0, |(_, counters, _)| counters[counter])
                }
            },
            Count::Icebreakers => {
                let icebreakers = self.rig.iter().filter(|card| card.card.def.is_icebreaker());
                u32::try_from(icebreakers.count()).expect("a rig never has that many cards")
            }
            Count::InHeap(subtype) => {
                let heap = self.players[Side::Runner].discard.iter();
                let like = heap.filter(|discarded| discarded.card.def.is(subtype));
                u32::try_from(like.count()).expect("a heap never has that many cards")
            }
            Count::ClicksLeft => self.players[self.active].clicks,
            Count::CostOfTrashed => self.cost_of_trashed,
            Count::CostOfPicked => self.cost_of_picked,
            Count::RigAtCostPicked => {
                let rig = self.rig.iter();
                let alike = rig.filter(|card| card.card.def.cost == self.cost_of_picked);
                u32::try_from(alike.count()).expect("a rig is small")
            }
            Count::AboutToDraw => self.about_to_draw,
            Count::InGrip(kind) => {
                let grip = self.players[Side::Runner].hand.iter();
                let alike = grip.filter(|card| kind.is_type_of(**card));
                u32::try_from(alike.count()).expect("hands are small")
            }
            Count::JustPaid => self.just_paid,
            Count::CopiesAcross => {
                let areas = [Side::Corp, Side::Runner].map(|side| &self.players[side].score_area);
                let this = |card: &&Card| card.id == source;
                let here = areas
                    .iter()
                    .find_map(|area| Some((area, area.iter().find(this)?)));
                here.map_or(0, |(area, this)| {
                    let across = areas.iter().filter(|other| !std::ptr::eq(**other, *area));
                    let copies = across.flat_map(|area| area.iter());
                    let copies = copies.filter(|card| card.def.id == this.def.id);
                    u32::try_from(copies.count()).expect("a deck has few copies of a card")
                })
            }
            Count::PointsScoredThisTurn => self.points_scored_this_turn(),
            Count::AccessedThisRun => self.last_run.accessed,
            Count::ExcessAdvancements => {
                let excess = |happening: &Happening| match happening {
                    Happening::Scored { card, excess, .. } if card.id == source => Some(*excess),
                    _ => None,
                };
                self.history.iter().find_map(excess).unwrap_or(0)
            }
            Count::CreditsJustLost => self.just_lost,
            Count::TagsJustRemoved => self.just_removed_tags,
            Count::Tags => self.tags,
            Count::IceProtecting(id) => {
                let ice = self.server(id).ice.len();
                u32::try_from(ice).expect("a server never has that much ice")
            }
            Count::GuardedRemotes => {
                let guarded = self.servers.iter().filter(|server| {
                    server.id.is_remote() && !server.ice.is_empty() && !server.root.is_empty()
                });
                u32::try_from(guarded.count()).expect("there are never that many servers")
            }
            Count::TypesInArchives => {
                let archives = self.players[Side::Corp].discard.iter();
                let faceup = archives.filter(|discarded| discarded.faceup);
                let mut types: Vec<_> = Vec::new();
                for card in faceup.map(|discarded| discarded.card) {
                    let this = discriminant(&card.def.card_type);
                    if !types.contains(&this) {
                        types.push(this);
                    }
                }
                u32::try_from(types.len()).expect("there are only a few types")
            }
            Count::JustPicked => {
                u32::try_from(self.just_picked).expect("nobody picks that many cards")
            }
            Count::AgendasPicked => {
                u32::try_from(self.agendas_picked).expect("nobody picks that many cards")
            }
            Count::CardsInGrip => {
                let grip = self.players[Side::Runner].hand.len();
                u32::try_from(grip).expect("a hand never has that many cards")
            }
            Count::IcePassed => self.last_run.passed,
            Count::CardsInHq => {
                let hand = self.players[Side::Corp].hand.len();
                u32::try_from(hand).expect("a hand never has that many cards")
            }
            Count::OtherUnrezzedIce => {
                let ice = self.servers.iter().flat_map(|server| &server.ice);
                let others = ice.filter(|ice| !ice.is_faceup() && ice.card.id != source);
                u32::try_from(others.count()).expect("there is never that much ice")
            }
            Count::UniqueResources(subtype) => {
                let unique = self.rig.iter().map(|installed| installed.card.def);
                let unique = unique.filter(|def| {
                    def.unique && def.card_type == CardType::Resource && def.is(subtype)
                });
                u32::try_from(unique.count()).expect("there are never that many")
            }
            Count::CostOfLookedAt => {
                let looking = self.looking.map(|looking| looking.by);
                let top = looking.and_then(|side| self.looked_at(side).next());
                top.map_or(0, |card| card.def.cost)
            }
            Count::HardwareInRig(subtype) => {
                let like = self.rig.iter().map(|installed| installed.card);
                let like = like
                    .filter(|card| Filter::Hardware.fits(*card, None, self.turn))
                    .filter(|card| card.def.is(subtype));
                u32::try_from(like.count()).expect("a rig never has that many cards")
            }
            Count::RezzedIce(subtype) => {
                let ice = self.rezzed_ice(subtype).count();
                u32::try_from(ice).expect("there is never that much ice")
            }
            Count::CoreDamage => self.core_damage,
            Count::BadPublicity => self.bad_publicity,
        }
    }

    /// Rezzed pieces of ice with this subtype.
    pub fn rezzed_ice(&self, subtype: Subtype) -> impl Iterator<Item = Card> {
        let ice = self.servers.iter().flat_map(|server| &server.ice);
        let rezzed = ice.filter(|ice| ice.is_faceup()).map(|ice| ice.card);
        rezzed.filter(move |ice| ice.def.is(subtype))
    }

    /// Whether this installed card has lost its abilities. Ice keeps its
    /// printed subroutines all the same.
    pub fn is_blank(&self, id: ObjectId) -> bool {
        let blanks = |constant: &Constant| *constant == Constant::HostIsBlank;
        let mut on_it = self.rig.iter().filter(|card| card.host == Some(id));
        let run = self.run.as_ref().filter(|run| run.blanks_root);
        let burns = |run: &Run| {
            let mut servers = self.servers.iter();
            let attacked = servers.find(|server| server.id == run.server);
            attacked.is_some_and(|server| server.root.iter().any(|card| card.card.id == id))
        };
        let is_identity = [Side::Corp, Side::Runner]
            .iter()
            .any(|side| self.players[*side].identity.id == id);
        let mut played = self.play_area.iter();
        let blanks_identities = is_identity
            && played.any(|played| {
                let mut constants = played.card.def.constants();
                constants.any(|constant| *constant == Constant::BlanksIdentities)
            });
        blanks_identities
            || self.blank.iter().any(|(card, _)| *card == id)
            || run.is_some_and(burns)
            || on_it.any(|card| card.card.def.constants().any(blanks))
    }

    /// The constant abilities a card has now.
    pub fn constants_of(&self, card: Card) -> impl Iterator<Item = &'static Constant> {
        let blank = self.is_blank(card.id);
        card.def.constants().filter(move |_| !blank)
    }

    /// Printed points on the agendas the Corp scored this turn.
    pub fn points_scored_this_turn(&self) -> u32 {
        let points = |happening: &Happening| match happening {
            Happening::Scored { card, .. } => card.def.points(),
            _ => 0,
        };
        self.history.iter().map(points).sum()
    }

    pub fn amount(&self, amount: Amount, source: ObjectId) -> u32 {
        amount.count(|count| self.count(count, source))
    }

    fn by(&self, change: &Change, source: ObjectId) -> i32 {
        let applies = change
            .only_if
            .as_ref()
            .is_none_or(|condition| self.holds(condition, source));
        if applies {
            signed(self.amount(change.by, source), change.less)
        } else {
            0
        }
    }

    /// Every constant change in play to this number, with the card it is on.
    fn changes(&self, stat: Stat, side: Side) -> impl Iterator<Item = (Card, &'static Change)> {
        let outlasting = self.outlasting.iter().map(|(card, _)| *card);
        let outlasting = outlasting.filter(move |card| card.def.side == side);
        let persistent = outlasting
            .flat_map(|card| card.changes().map(move |change| (card, change)))
            .filter(|(_, change)| change.persistent);
        self.active_cards(side)
            .flat_map(|card| card.changes().map(move |change| (card, change)))
            .chain(persistent)
            .filter(move |(_, change)| change.stat == stat)
    }

    /// A number belonging to a card once everything has changed it. Below 0 it
    /// counts as 0.
    fn changed(&self, stat: Stat, printed: u32, card: Card, own_abilities_work: bool) -> u32 {
        let installed = self.find_installed(card.id);
        let own_abilities_work = own_abilities_work && !self.is_blank(card.id);
        let own: i32 = card
            .changes()
            .filter(|change| own_abilities_work && change.stat == stat && change.of == Scope::This)
            .map(|change| self.by(change, card.id))
            .sum();
        let others: i32 = [Side::Corp, Side::Runner]
            .into_iter()
            .flat_map(|side| self.changes(stat, side))
            .filter(|(source, change)| match &change.of {
                Scope::Every(filter) => filter.fits(card, installed, self.turn),
                Scope::Here(filter) => {
                    installed.is_some()
                        && self.whereabouts(source.id) == self.whereabouts(card.id)
                        && filter.fits(card, installed, self.turn)
                }
                Scope::Host => self.host_of(source.id) == Some(card.id),
                Scope::AroundHost(filter) => {
                    let host = self.host_of(source.id);
                    let server = host.and_then(|host| self.whereabouts(host));
                    server.is_some()
                        && host != Some(card.id)
                        && self.whereabouts(card.id) == server
                        && filter.fits(card, installed, self.turn)
                }
                _ => false,
            })
            .map(|(source, change)| self.by(change, source.id))
            .sum();
        let lasting = self.lasting.iter().filter(|lasting| {
            lasting.stat == stat
                && match lasting.to {
                    Changed::One(id) => id == card.id,
                    Changed::Every(filter) => filter.fits(card, installed, self.turn),
                }
        });
        let lasting: i32 = lasting.map(|lasting| lasting.by).sum();
        printed.saturating_add_signed(own + others + lasting)
    }

    /// Strength with everything that changes it, for ice and icebreakers.
    pub fn strength(&self, id: ObjectId) -> Option<u32> {
        let installed = self.find_installed(id)?;
        let printed = installed.card.def.strength()?;
        Some(self.changed(
            Stat::Strength,
            printed,
            installed.card,
            installed.is_faceup(),
        ))
    }

    /// What a card of the Runner's costs to install now.
    pub fn rig_cost(&self, card: Card) -> u32 {
        self.changed(Stat::InstallCost, card.def.cost, card, true)
    }

    /// What an event or operation costs to play now.
    pub fn play_cost(&self, card: Card) -> u32 {
        self.changed(Stat::PlayCost, card.def.cost, card, true)
    }

    pub fn rez_cost(&self, card: Card) -> u32 {
        self.changed(Stat::RezCost, card.def.cost, card, true)
    }

    /// What the Runner pays to trash a card they are accessing, if they can.
    pub fn trash_cost(&self, card: Card) -> Option<u32> {
        let printed = card.def.trash_cost()?;
        Some(self.changed(Stat::TrashCost, printed, card, true))
    }

    /// How many advancement counters it takes to score this agenda now.
    pub fn requirement(&self, card: Card) -> Option<u32> {
        let CardType::Agenda { requirement, .. } = card.def.card_type else {
            return None;
        };
        Some(self.changed(Stat::Requirement, requirement, card, true))
    }

    /// Cards with credits on them that can be spent on this. What the Runner
    /// has for bad publicity counts as being on the Corp's identity.
    pub fn purses(&self, side: Side, spending: Spending) -> Vec<(ObjectId, u32)> {
        if self.cannot_spend(side) {
            return Vec::new();
        }
        let mut purses = Vec::new();
        if side == Side::Runner && self.run.is_some() {
            // Credits on an event are for anything, unless it says what for.
            let events = self.play_area.iter();
            let events = events.filter(|played| played.card.def.side == side);
            let played = events.filter(|played| {
                let constants = played.card.def.constants();
                let mut purposes = constants.filter_map(|constant| match constant {
                    Constant::PaysFor(purpose) => Some(purpose),
                    _ => None,
                });
                purposes.all(|purpose| self.pays(purpose, played.card, spending))
            });
            purses.extend(played.map(|played| (played.card, played.counters[Counter::Credit])));
        }
        if let Some(run) = self.run.as_ref().filter(|_| side == Side::Runner) {
            purses.push((self.players[Side::Corp].identity, run.fund));
        }
        let paying = self.installed(side).filter(|installed| {
            let pays = |constant: &Constant| match constant {
                Constant::PaysFor(purpose) => self.pays(purpose, installed.card, spending),
                _ => false,
            };
            installed.is_faceup() && self.constants_of(installed.card).any(pays)
        });
        purses.extend(paying.map(|card| (card.card, card.counters[Counter::Credit])));
        let stealth = matches!(spending, Spending::Stealth(_));
        purses
            .into_iter()
            .filter(|(card, credits)| *credits > 0 && (!stealth || card.def.is(Subtype::Stealth)))
            .map(|(card, credits)| (card.id, credits))
            .collect()
    }

    fn pays(&self, purpose: &Purpose, source: Card, spending: Spending) -> bool {
        match (purpose, spending) {
            (Purpose::Installing(filter), Spending::Installing(card)) => {
                filter.fits(card, None, self.turn)
            }
            (Purpose::Playing(filter), Spending::Playing(card))
            | (Purpose::Using(filter), Spending::Using(card) | Spending::Stealth(Some(card))) => {
                filter.fits(card, None, self.turn)
            }
            (Purpose::Trashing, Spending::Trashing) => true,
            (Purpose::DuringRuns(servers), _) => {
                self.is_run_on(|server| self.include(*servers, server))
            }
            (
                Purpose::UsingInRuns(filter),
                Spending::Using(card) | Spending::Stealth(Some(card)),
            ) => self.run.is_some() && filter.fits(card, None, self.turn),
            (Purpose::DuringSuccess, _) => self.run.as_ref().is_some_and(|run| run.successful),
            (Purpose::DuringItsRuns, _) => self
                .run
                .as_ref()
                .is_some_and(|run| run.by == Some(source.id)),
            (Purpose::RezzingHere, Spending::Rezzing(card)) => {
                (card.def.is_ice() || Filter::Asset.fits(card, None, self.turn))
                    && self.whereabouts(card.id) == self.whereabouts(source.id)
            }
            _ => false,
        }
    }

    /// Spends credits that are on a card. Returns the card if it is installed
    /// and now has none left.
    pub fn spend_hosted(
        &mut self,
        id: ObjectId,
        amount: u32,
        events: &mut Vec<Event>,
    ) -> Option<Card> {
        events.push(Event::HostedCreditsSpent { card: id, amount });
        if let Some(played) = self.play_area.iter_mut().find(|p| p.card.id == id) {
            played.counters[Counter::Credit] -= amount;
            return None;
        }
        if id == self.players[Side::Corp].identity.id {
            self.run_mut().fund -= amount;
            return None;
        }
        let installed = self.find_installed_mut(id)?;
        installed.counters[Counter::Credit] -= amount;
        (installed.counters[Counter::Credit] == 0).then_some(installed.card)
    }

    /// Everything a player could spend on this.
    pub fn funds(&self, side: Side, spending: Spending) -> u32 {
        let purses = self.purses(side, spending).into_iter();
        self.pool_for(side, spending) + purses.map(|(_, credits)| credits).sum::<u32>()
    }

    /// What of the credits in a player's pool they could spend on this.
    pub fn pool_for(&self, side: Side, spending: Spending) -> u32 {
        match spending {
            Spending::Stealth(_) => 0,
            _ if self.cannot_spend(side) => 0,
            _ => self.pool(side),
        }
    }

    /// Whether the ice whose subroutines are resolving keeps this player from
    /// spending credits.
    fn cannot_spend(&self, side: Side) -> bool {
        let resolving = self.resolving().filter(|_| side == Side::Runner);
        resolving.is_some_and(|ice| {
            self.constants_of(ice).any(|constant| match constant {
                Constant::FreezesCredits(condition) => self.holds(condition, ice.id),
                _ => false,
            })
        })
    }

    pub fn change_to_player(&self, stat: Stat, side: Side) -> i32 {
        let own = self.changes(stat, side);
        let own = own.filter(|(_, change)| change.of == Scope::This);
        let theirs = self.changes(stat, side.opponent());
        own.chain(theirs.filter(|(_, change)| change.of == Scope::Opponent))
            .map(|(source, change)| self.by(change, source.id))
            .sum()
    }

    /// Core damage can take this below 0 [5.5.3b].
    pub fn maximum_hand_size(&self, side: Side) -> i32 {
        let lost = match side {
            Side::Corp => 0,
            Side::Runner => self.core_damage.cast_signed(),
        };
        MAXIMUM_HAND_SIZE.cast_signed() + self.change_to_player(Stat::MaximumHandSize, side) - lost
    }

    pub fn memory_limit(&self) -> u32 {
        MEMORY_LIMIT.saturating_add_signed(self.change_to_player(Stat::Memory, Side::Runner))
    }

    /// What the Runner's link strength starts from in a trace [10.7].
    pub fn link(&self) -> u32 {
        let base = self.players[Side::Runner].identity.def.base_link;
        base.saturating_add_signed(self.change_to_player(Stat::Link, Side::Runner))
    }

    pub fn memory_used(&self) -> u32 {
        let programs = self.rig.iter().map(|program| program.card.def.memory());
        programs.sum()
    }

    /// Makes a change that lasts a while. How big it is is settled now, and so
    /// is which card it is about if it is about one [9.10].
    ///
    /// Returns that card and how much by.
    pub fn change(
        &mut self,
        until: Duration,
        change: &'static Change,
        source: ObjectId,
        cause: Option<ObjectId>,
    ) -> Option<(ObjectId, u32)> {
        let to = match &change.of {
            Scope::This => Changed::One(source),
            Scope::Host => Changed::One(self.host_of(source)?),
            Scope::Cause => Changed::One(cause?),
            Scope::EncounteredIce(_) => Changed::One(self.encountered()?.id),
            Scope::Every(filter) => Changed::Every(filter),
            Scope::Here(_) | Scope::AroundHost(_) | Scope::Opponent => {
                unreachable!("nothing changes a server or a player for a while")
            }
        };
        let amount = self.amount(change.by, source);
        let stays = until == Duration::Encounter
            && change.stat == Stat::Strength
            && !change.less
            && matches!(to, Changed::One(id) if self.stays_strong(id));
        let until = if stays { Duration::Run } else { until };
        self.lasting.push(Lasting {
            until,
            stat: change.stat,
            by: signed(amount, change.less),
            to,
        });
        match to {
            Changed::One(id) => Some((id, amount)),
            Changed::Every(_) => None,
        }
    }

    /// Whether something on this card keeps it strong for the whole run.
    fn stays_strong(&self, id: ObjectId) -> bool {
        let keeps = |constant: &Constant| *constant == Constant::HostStaysStrong;
        self.rig
            .iter()
            .filter(|card| card.host == Some(id))
            .any(|card| card.card.def.constants().any(keeps))
    }

    /// Whether an installed piece of ice counts as this kind.
    pub fn is_kind(&self, ice: Card, wanted: IceKind) -> bool {
        let every = |constant: &Constant| *constant == Constant::HostIsEveryKind;
        let disguised = || {
            let mut on_it = self.rig.iter().filter(|card| card.host == Some(ice.id));
            on_it.any(|card| card.card.def.constants().any(every))
        };
        let became = || {
            let ice = self.find_installed(ice.id);
            ice.is_some_and(|ice| self.became(ice).has(wanted))
        };
        ice.def.is_kind(wanted) || became() || disguised()
    }

    /// The kinds of ice an installed card has become, beyond what it is anyway.
    pub fn became(&self, installed: &Installed) -> Kinds {
        let encounter = self.encounter.as_ref();
        let encounter = encounter.filter(|encounter| encounter.ice == installed.card.id);
        let for_now = encounter.map_or_else(Kinds::default, |encounter| encounter.became);
        installed.became.with(for_now)
    }

    /// Ends everything that lasts only this long.
    pub fn expire(&mut self, duration: Duration) {
        self.lasting.retain(|lasting| lasting.until != duration);
        self.forbidden.retain(|(until, _)| *until != duration);
        self.watching.retain(|(_, watch)| watch.until != duration);
    }

    pub fn is_forbidden(&self, forbidden: Forbidden) -> bool {
        self.forbidden.iter().any(|(_, what)| *what == forbidden)
    }

    pub fn first_basic_draw(&self, side: Side) -> Option<usize> {
        self.active_cards(side)
            .flat_map(|card| card.def.constants())
            .find_map(|constant| match constant {
                Constant::FirstBasicDraw(cards) => Some(*cards),
                _ => None,
            })
    }

    /// What a paid ability costs now.
    pub fn discounted(
        &self,
        costs: &[Cost],
        cheaper: Option<&(Amount, Option<Condition>)>,
        source: ObjectId,
    ) -> Vec<Cost> {
        let holds = |condition: &Condition| self.holds(condition, source);
        let applies = cheaper.filter(|(_, condition)| condition.as_ref().is_none_or(holds));
        let less = applies.map_or(0, |(less, _)| self.amount(*less, source));
        let now = |cost: &Cost| match *cost {
            Cost::Credits(amount) => Cost::Credits(amount.saturating_sub(less)),
            other => other,
        };
        costs.iter().map(now).collect()
    }

    /// How many cards the Corp has to trash from HQ to trash this resource with
    /// the basic action.
    pub fn trashing_tax(&self, resource: Card) -> usize {
        let active = self.active_cards(Side::Runner);
        let taxes = active.flat_map(|card| card.def.constants().map(move |c| (card, c)));
        let applies = |(card, constant): &(Card, &Constant)| {
            let Constant::TrashingTaxed(scope, condition) = constant else {
                return false;
            };
            let about = match scope {
                Scope::This => card.id == resource.id,
                Scope::Every(filter) => {
                    filter.fits(resource, self.find_installed(resource.id), self.turn)
                }
                _ => false,
            };
            let holds = |condition| self.holds(condition, card.id);
            about && condition.as_ref().is_none_or(holds)
        };
        taxes.filter(applies).count()
    }

    /// How many subroutines the ice being encountered has.
    fn subroutines_encountered(&self) -> Option<u32> {
        let encounter = self.encounter.as_ref()?;
        u32::try_from(encounter.subroutines.len()).ok()
    }

    /// What a cost for each subroutine comes to.
    pub fn credits_for_subroutines(&self) -> u32 {
        self.subroutines_encountered().unwrap_or(0)
    }

    /// What a price set by an ability of `source` comes to.
    pub fn settled(&self, price: Price, source: ObjectId) -> Price {
        match price {
            Price::LessEach(count) => Price::Less(self.amount(Amount::Each(1, count), source)),
            price => price,
        }
    }

    /// Whether a player can pay this for an ability of `source`.
    pub fn can_pay(&self, side: Side, cost: Cost, source: ObjectId) -> bool {
        let player = &self.players[side];
        let user = self.find_installed(source).map(|installed| installed.card);
        let using = user.map_or(Spending::Other, Spending::Using);
        match cost {
            Cost::Credits(amount) => amount <= self.funds(side, using),
            Cost::Clicks(amount) | Cost::LoseClicks(amount) => amount <= player.clicks,
            Cost::Counters(counter, amount) => self
                .counters(source)
                .is_some_and(|counters| amount <= counters[counter]),
            Cost::TrashThis | Cost::RemoveThis | Cost::AddThisToHand => {
                self.find_installed(source).is_some()
            }
            Cost::CreditsPerAdvancedIce(each) => {
                each * self.advanced_ice_around(source) <= self.funds(side, using)
            }
            Cost::TrashWhileAccessed => self.accessing.is_some_and(|accessed| {
                accessed.card.id == source && accessed.from != AccessedFrom::Discard
            }),
            Cost::TrashAnother => self.installed(side).any(|card| card.card.id != source),
            Cost::TrashResource => self
                .installed(side)
                .any(|card| card.card.def.card_type == CardType::Resource),
            Cost::TrashProgram => {
                let mut rig = self.rig.iter();
                rig.any(|card| Filter::Program.fits(card.card, None, self.turn))
            }
            Cost::TakeBackGear => {
                let mut rig = self.rig.iter();
                rig.any(|card| is_gear(card.card))
            }
            Cost::VirusCounters(amount) => {
                let on = self.rig.iter().map(|card| card.counters[Counter::Virus]);
                amount <= on.sum()
            }
            Cost::TrashHardwareFromHand => {
                let mut hand = player.hand.iter();
                hand.any(|card| Filter::Hardware.fits(*card, None, self.turn))
            }
            Cost::RevealAndTrashThis => player.hand.iter().any(|card| card.id == source),
            Cost::StealthCredits(amount) => amount <= self.funds(side, Spending::Stealth(user)),
            Cost::StealthForAccessed => self.accessing.is_some_and(|accessed| {
                accessed.card.def.cost <= self.funds(side, Spending::Stealth(user))
            }),
            Cost::HostFacedown(most) => {
                self.find_installed(source).is_some()
                    && !player.hand.is_empty()
                    && self.hosted_on(source).count() < most
            }
            Cost::HostBadPublicity => {
                self.bad_publicity > 0 && self.find_installed(source).is_some()
            }
            Cost::JackOut => self.run.is_some(),
            Cost::TrashFromHand(cards)
            | Cost::RevealAndTrash(cards)
            | Cost::BottomAtRandom(cards)
            | Cost::TrashAtRandom(cards) => cards <= player.hand.len(),
            Cost::TakeTags(_) | Cost::Suffer(..) | Cost::TakeBadPublicity(_) => true,
            Cost::CreditPerSubroutine => self
                .subroutines_encountered()
                .is_some_and(|credits| credits <= self.funds(side, using)),
            Cost::DerezThis => self
                .find_installed(source)
                .is_some_and(Installed::is_faceup),
            Cost::TrashTopOfDeck => !player.deck.is_empty(),
            Cost::RemoveTags(tags) => tags <= self.tags,
            Cost::TagsForStolen => !self.tags_for_stolen().is_empty(),
            Cost::TrashWhereAttacked(subtype) => !self.rezzed_where_attacked(subtype).is_empty(),
            Cost::TurnHostedDown => !self.hosted_faceup(source).is_empty(),
            Cost::DerezOther(subtype) => self.rezzed_ice(subtype).any(|ice| ice.id != source),
            Cost::Forfeit => !self.forfeitable(side).is_empty(),
            Cost::ForfeitThis => self.forfeitable(side).iter().any(|card| card.id == source),
            Cost::ReturnHosted(cards) => cards <= self.hosted_on(source).count(),
        }
    }

    /// How many tags would be worth an agenda the Runner stole, fewest first.
    pub fn tags_for_stolen(&self) -> Vec<u32> {
        let stolen = self.players[Side::Runner].score_area.iter();
        let worth = stolen.filter_map(|agenda| u32::try_from(self.worth(*agenda)).ok());
        let mut worth: Vec<u32> = worth.collect();
        worth.retain(|points| *points <= self.tags);
        worth.sort_unstable();
        worth.dedup();
        worth
    }

    /// Rezzed cards with this subtype in or protecting the attacked server.
    pub fn rezzed_where_attacked(&self, subtype: Subtype) -> Vec<Card> {
        let attacked = self.run.as_ref().map(|run| run.server);
        let mut servers = self.servers.iter();
        let server = servers.find(|server| Some(server.id) == attacked);
        let cards = server.into_iter().flat_map(Server::cards);
        cards
            .filter(|installed| installed.is_faceup() && installed.card.def.is(subtype))
            .map(|installed| installed.card)
            .collect()
    }

    /// Places counters on a card in play, if it is still there.
    pub fn place(&mut self, id: ObjectId, counter: Counter, amount: u32, events: &mut Vec<Event>) {
        if amount == 0 {
            return;
        }
        let Some(counters) = self.counters_mut(id) else {
            return;
        };
        let before = counters[counter];
        counters[counter] += amount;
        let now = before + amount;
        let reaches = |trigger: &Trigger| match trigger {
            Trigger::Reached(kind, enough) => {
                *kind == counter && before < *enough && now >= *enough
            }
            _ => false,
        };
        let card = self.find_installed(id).map(|installed| installed.card);
        self.reached.extend(card.filter(|card| {
            card.def.abilities.iter().any(|ability| match ability {
                Ability::When { triggers, .. } => triggers.iter().any(reaches),
                _ => false,
            })
        }));
        events.push(Event::CountersPlaced {
            card: id,
            counter,
            amount,
        });
    }

    /// Whether the Runner may steal or trash this card, as far as other cards
    /// allow.
    pub fn may_take(&self, card: Card) -> bool {
        let is_agenda = matches!(card.def.card_type, CardType::Agenda { .. });
        let spared = |accessed: Accessed| accessed.spares_agendas && accessed.card == card;
        !self.is_forbidden(Forbidden::StealingAndTrashing)
            && !self.protected.contains(&card.def.id)
            && !(is_agenda && self.accessing.is_some_and(spared))
    }

    /// What the Runner has to pay to steal this agenda, which is in this
    /// server or was found there. Credits are added up.
    pub fn stealing_costs(&self, agenda: Card, from: ServerId) -> Vec<Cost> {
        let mut costs = Vec::new();
        let mut credits = 0;
        let active = self
            .active_cards(Side::Corp)
            .filter(|card| card.id != agenda.id);
        let outlasting = self.outlasting.iter().map(|(card, _)| *card);
        for card in [agenda].into_iter().chain(active).chain(outlasting) {
            for constant in card.def.constants() {
                if let Constant::StealingCostsPerAdvancement(each) = constant {
                    let on = self.counters(agenda.id);
                    credits += each * on.map_or(0, |on| on[Counter::Advancement]);
                }
                let Constant::StealingAlsoCosts(agendas, cost) = constant else {
                    continue;
                };
                let applies = match agendas {
                    Agendas::This => card.id == agenda.id,
                    Agendas::FromHere => self.whereabouts(card.id) == Some(from),
                    Agendas::Any => self.find_installed(card.id).is_some() || card.def.lingers(),
                };
                match cost {
                    _ if !applies => {}
                    Cost::Credits(amount) => credits += amount,
                    cost => costs.push(*cost),
                }
            }
        }
        costs.extend((credits > 0).then_some(Cost::Credits(credits)));
        costs
    }

    /// Whether the next operation with the double subtype costs a click less.
    pub fn double_is_cheaper(&self, card: Card) -> bool {
        let double = |card: Card| card.def.is(Subtype::Double);
        let played =
            |happening: &Happening| matches!(happening, Happening::Played(card) if double(*card));
        let cheaper = |constant: &Constant| *constant == Constant::FirstDoubleCheaper;
        double(card)
            && !self.history.iter().any(played)
            && self
                .active_cards(card.def.side)
                .any(|card| card.def.constants().any(cheaper))
    }

    /// The servers whose roots a card in play could move to.
    pub fn other_roots(&self, card: Card) -> Vec<ServerId> {
        let here = self.whereabouts(card.id);
        let servers = self.servers.iter().map(|server| server.id);
        servers
            .filter(|server| Some(*server) != here && card.def.can_be_in(*server))
            .collect()
    }

    /// Whether the next run cannot be on a remote server.
    fn keeps_off_remotes(&self) -> bool {
        let ran = |happening: &Happening| matches!(happening, Happening::RunBegan(_));
        let mut constants = self
            .active_cards(Side::Corp)
            .flat_map(|card| card.def.constants());
        constants.any(|constant| *constant == Constant::FirstRunNotRemote)
            && !self.history.iter().any(ran)
    }

    /// Whether the Corp can have another remote server.
    pub fn has_room_for_remote(&self) -> bool {
        let remotes = self.servers.iter().filter(|server| server.id.is_remote());
        let remotes = remotes.count();
        let mut constants = self
            .active_cards(Side::Corp)
            .flat_map(|card| card.def.constants());
        constants.all(|c| !matches!(c, Constant::RemoteLimit(most) if remotes >= *most))
    }

    /// Whether a card of the Corp's can be rezzed now, whatever it costs.
    pub fn may_be_rezzed(&self, card: Card) -> bool {
        !self.unrezzable.contains(&card.id)
            && self.constants_of(card).all(|constant| match constant {
                Constant::RezOnlyIf(condition) => self.holds(condition, card.id),
                _ => true,
            })
    }

    /// How many pieces of ice with advancement counters protect the server this
    /// card is in.
    pub fn advanced_ice_around(&self, card: ObjectId) -> u32 {
        let Some(here) = self.whereabouts(card) else {
            return 0;
        };
        let ice = self.server(here).ice.iter();
        let advanced = ice.filter(|ice| ice.counters[Counter::Advancement] > 0);
        u32::try_from(advanced.count()).unwrap_or(u32::MAX)
    }

    /// What the Runner has to pay to run this server, on top of anything else.
    pub fn cost_to_run(&self, server: ServerId) -> RunCost {
        let mut total = RunCost::default();
        for card in self.active_cards(Side::Corp) {
            for constant in card.def.constants() {
                match constant {
                    Constant::RunningAlsoCosts(servers, cost) if servers.include(server) => {
                        total.credits += cost;
                    }
                    Constant::RunningHereAlsoCosts(each)
                        if self.whereabouts(card.id) == Some(server) =>
                    {
                        let counters = self.count(Count::Counters(Counter::Power), card.id);
                        total.credits += each.credits * counters;
                        total.clicks += each.clicks * counters;
                    }
                    _ => {}
                }
            }
        }
        total
    }

    /// The same, but only those the Runner can pay to run once they have spent
    /// this many clicks to get to do so.
    pub fn affordable_runs(&self, servers: Servers, spent: u32) -> Vec<ServerId> {
        let funds = self.funds(Side::Runner, Spending::Other);
        let clicks = self.players[Side::Runner].clicks;
        let mut servers = self.servers_to_run(servers);
        servers.retain(|server| {
            let cost = self.cost_to_run(*server);
            cost.credits <= funds && (cost.clicks == 0 || cost.clicks + spent <= clicks)
        });
        servers
    }

    /// Servers a card can run now, whatever it costs.
    pub fn servers_to_run(&self, servers: Servers) -> Vec<ServerId> {
        let has_run = |id: ServerId| {
            let mut history = self.history.iter();
            history.any(|happening| matches!(happening, Happening::RunBegan(ran) if *ran == id))
        };
        let no_remotes = self.keeps_off_remotes();
        self.servers
            .iter()
            .map(|server| server.id)
            .filter(|id| self.include(servers, *id) && !(no_remotes && id.is_remote()))
            .filter(|id| match servers {
                Servers::CentralNotRunThisTurn => !has_run(*id),
                Servers::ProtectedByIce => !self.server(*id).ice.is_empty(),
                _ => true,
            })
            .collect()
    }
}

impl State {
    /// The counters on a card that is installed, being played or in a score
    /// area, or on an identity.
    pub fn counters(&self, id: ObjectId) -> Option<&Counters> {
        if let Some(installed) = self.find_installed(id) {
            return Some(&installed.counters);
        }
        if let Some(played) = self.play_area.iter().find(|p| p.card.id == id) {
            return Some(&played.counters);
        }
        let mut others = self.on_others.iter();
        others.find(|(card, _)| *card == id).map(|(_, on)| on)
    }

    pub fn counters_mut(&mut self, id: ObjectId) -> Option<&mut Counters> {
        // Looked up twice, because a borrow cannot be given back once returned.
        if self.find_installed(id).is_some() {
            return Some(&mut self.find_installed_mut(id)?.counters);
        }
        if let Some(played) = self.play_area.iter_mut().find(|p| p.card.id == id) {
            return Some(&mut played.counters);
        }
        let mut others = self.on_others.iter_mut();
        others.find(|(card, _)| *card == id).map(|(_, on)| on)
    }

    /// The installed card that an installed card is on.
    pub fn host_of(&self, id: ObjectId) -> Option<ObjectId> {
        self.find_installed(id)?.host
    }

    /// Cards on another that have not been turned face down there.
    pub fn hosted_faceup(&self, host: ObjectId) -> Vec<ObjectId> {
        let hosted = self.hosted.iter().filter(|card| card.on == host);
        let faceup = hosted.filter(|card| !card.turned_down);
        faceup.map(|card| card.card.id).collect()
    }

    /// Cards on another that are not installed themselves.
    pub fn hosted_on(&self, host: ObjectId) -> impl Iterator<Item = Card> {
        let hosted = self.hosted.iter();
        hosted
            .filter(move |card| card.on == host)
            .map(|card| card.card)
    }
}

impl Card {
    /// The changes this card makes for as long as it is active.
    fn changes(self) -> impl Iterator<Item = &'static Change> {
        self.def.constants().filter_map(|constant| match constant {
            Constant::Change(change) => Some(change),
            _ => None,
        })
    }
}

impl CardDef {
    /// Whether a card says it can be in this server.
    pub(crate) fn can_be_in(&self, server: ServerId) -> bool {
        self.constants().all(|constant| match constant {
            Constant::OnlyIn(servers) => servers.include(server),
            _ => true,
        })
    }

    /// Whether an operation stays in play for a while.
    pub(crate) fn lingers(&self) -> bool {
        let mut constants = self.constants();
        constants.any(|constant| *constant == Constant::StaysUntilNextTurn)
    }

    /// Agenda points, or 0 for anything else.
    #[must_use]
    pub const fn points(&self) -> u32 {
        match self.card_type {
            CardType::Agenda { points, .. } => points,
            _ => 0,
        }
    }
}

impl RigType {
    /// Whether a card is of this type.
    fn is_type_of(self, card: Card) -> bool {
        match self {
            Self::Event => card.def.card_type == CardType::Event,
            Self::Resource => card.def.card_type == CardType::Resource,
            Self::Program => matches!(card.def.card_type, CardType::Program { .. }),
            Self::Hardware => matches!(card.def.card_type, CardType::Hardware { .. }),
        }
    }
}
