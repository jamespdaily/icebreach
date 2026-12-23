//! Numbers and facts that depend on what is in play right now.

use crate::ability::{
    Amount, Change, Condition, Constant, Cost, Count, Counter, Duration, Filter, Forbidden,
    Purpose, Scope, Stat,
};
use crate::happening::Happening;
use crate::server::{Counters, Server};
use crate::state::State;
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
    Rezzing(Card),
    /// Trashing a card while accessing it.
    Trashing,
    Other,
}

#[derive(Clone, Copy, Debug)]
enum Changed {
    One(ObjectId),
    Every(&'static Filter),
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
                let points = |side: Side| self.players[side].points();
                points(Side::Corp).max(points(Side::Runner)) >= *level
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
            Condition::ProtectsRemote => self.servers.iter().any(|server| {
                server.is_remote() && server.ice.iter().any(|ice| ice.card.id == source)
            }),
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
        }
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
                    let last = departed.find(|(id, _)| *id == source);
                    last.map_or(0, |(_, counters)| counters[counter])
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
        }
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

    pub fn rez_cost(&self, card: Card) -> u32 {
        self.changed(Stat::RezCost, card.def.cost, card, true)
    }

    /// What the Runner pays to trash a card they are accessing, if they can.
    pub fn trash_cost(&self, card: Card) -> Option<u32> {
        let printed = card.def.trash_cost()?;
        Some(self.changed(Stat::TrashCost, printed, card, true))
    }

    /// Cards with credits on them that can be spent on this.
    pub fn purses(&self, side: Side, spending: Spending) -> Vec<(ObjectId, u32)> {
        let mut purses = Vec::new();
        if side == Side::Runner && self.run.is_some() {
            let played = self.play_area.iter();
            purses.extend(played.map(|played| (played.card.id, played.credits)));
        }
        let paying = self.installed(side).filter(|installed| {
            let pays = |constant: &Constant| match constant {
                Constant::PaysFor(purpose) => self.pays(purpose, installed.card, spending),
                _ => false,
            };
            installed.is_faceup() && installed.card.def.constants().any(pays)
        });
        purses.extend(paying.map(|card| (card.card.id, card.counters[Counter::Credit])));
        purses.retain(|(_, credits)| *credits > 0);
        purses
    }

    fn pays(&self, purpose: &Purpose, source: Card, spending: Spending) -> bool {
        match (purpose, spending) {
            (Purpose::Installing(filter), Spending::Installing(card)) => {
                filter.fits(card, None, self.turn)
            }
            (Purpose::Trashing, Spending::Trashing) => true,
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
            played.credits -= amount;
            return None;
        }
        let installed = self.find_installed_mut(id)?;
        installed.counters[Counter::Credit] -= amount;
        (installed.counters[Counter::Credit] == 0).then_some(installed.card)
    }

    /// Everything a player could spend on this.
    pub fn funds(&self, side: Side, spending: Spending) -> u32 {
        let purses = self.purses(side, spending).into_iter();
        self.players[side].credits + purses.map(|(_, credits)| credits).sum::<u32>()
    }

    fn change_to_player(&self, stat: Stat, side: Side) -> i32 {
        self.changes(stat, side)
            .filter(|(_, change)| change.of == Scope::This)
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
    ) -> Option<(ObjectId, u32)> {
        let to = match &change.of {
            Scope::This => Changed::One(source),
            Scope::Host => Changed::One(self.host_of(source)?),
            Scope::EncounteredIce => Changed::One(self.encountered()?.id),
            Scope::Every(filter) => Changed::Every(filter),
            Scope::Here(_) => unreachable!("nothing changes a server for a while"),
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
        matches!(ice.def.card_type, CardType::Ice { kind, .. } if kind == wanted) || disguised()
    }

    /// Ends everything that lasts only this long.
    pub fn expire(&mut self, duration: Duration) {
        self.lasting.retain(|lasting| lasting.until != duration);
        self.forbidden.retain(|(until, _)| *until != duration);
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
        cost: Cost,
        cheaper: Option<&(u32, Condition)>,
        source: ObjectId,
    ) -> Cost {
        match (cost, cheaper) {
            (Cost::Credits(amount), Some((less, condition))) if self.holds(condition, source) => {
                Cost::Credits(amount.saturating_sub(*less))
            }
            _ => cost,
        }
    }

    /// Whether a player can pay this for an ability of `source`.
    pub fn can_pay(&self, side: Side, cost: Cost, source: ObjectId) -> bool {
        let player = &self.players[side];
        match cost {
            Cost::Credits(amount) => amount <= self.funds(side, Spending::Other),
            Cost::Clicks(amount) | Cost::LoseClicks(amount) => amount <= player.clicks,
            Cost::Counters(counter, amount) => self
                .counters(source)
                .is_some_and(|counters| amount <= counters[counter]),
            Cost::TrashThis | Cost::RemoveThis => self.find_installed(source).is_some(),
            Cost::TrashAnother => self.installed(side).any(|card| card.card.id != source),
            Cost::TrashFromHand(cards)
            | Cost::RevealAndTrash(cards)
            | Cost::TrashAtRandom(cards) => cards <= player.hand.len(),
            Cost::TakeTags(_) | Cost::SufferNetDamage(_) => true,
            Cost::RemoveTags(tags) => tags <= self.tags,
            Cost::TagsForStolen => !self.tags_for_stolen().is_empty(),
            Cost::TrashWhereAttacked(subtype) => !self.rezzed_where_attacked(subtype).is_empty(),
            Cost::Forfeit => !player.score_area.is_empty(),
            Cost::ReturnHosted(cards) => cards <= self.hosted_on(source).count(),
        }
    }

    /// How many tags would be worth an agenda the Runner stole, fewest first.
    pub fn tags_for_stolen(&self) -> Vec<u32> {
        let stolen = self.players[Side::Runner].score_area.iter();
        let mut worth: Vec<u32> = stolen.map(|agenda| agenda.def.points()).collect();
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
        if let Some(counters) = self.counters_mut(id) {
            counters[counter] += amount;
        } else if let Some(played) = self.play_area.iter_mut().find(|p| p.card.id == id)
            && counter == Counter::Credit
        {
            played.credits += amount;
        } else {
            return;
        }
        events.push(Event::CountersPlaced {
            card: id,
            counter,
            amount,
        });
    }

    /// Whether the card being accessed is an agenda the Runner may steal, or a
    /// card they may trash, as far as other cards allow.
    pub fn may_take_corp_cards(&self) -> bool {
        !self.is_forbidden(Forbidden::StealingAndTrashing)
    }

    /// Servers a card can run now.
    pub fn servers_to_run(&self, servers: Servers) -> Vec<ServerId> {
        let has_run = |id: ServerId| {
            let mut history = self.history.iter();
            history.any(|happening| matches!(happening, Happening::RunBegan(ran) if *ran == id))
        };
        self.servers
            .iter()
            .map(|server| server.id)
            .filter(|id| servers.include(*id))
            .filter(|id| servers != Servers::CentralNotRunThisTurn || !has_run(*id))
            .collect()
    }
}

impl State {
    /// The counters on a card that is installed or in a score area, or on an
    /// identity.
    pub fn counters(&self, id: ObjectId) -> Option<&Counters> {
        if let Some(installed) = self.find_installed(id) {
            return Some(&installed.counters);
        }
        let mut others = self.on_others.iter();
        others.find(|(card, _)| *card == id).map(|(_, on)| on)
    }

    pub fn counters_mut(&mut self, id: ObjectId) -> Option<&mut Counters> {
        // Looked up twice, because a borrow cannot be given back once returned.
        if self.find_installed(id).is_some() {
            return Some(&mut self.find_installed_mut(id)?.counters);
        }
        let mut others = self.on_others.iter_mut();
        others.find(|(card, _)| *card == id).map(|(_, on)| on)
    }

    /// The installed card that an installed card is on.
    pub fn host_of(&self, id: ObjectId) -> Option<ObjectId> {
        self.find_installed(id)?.host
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
    /// Agenda points, or 0 for anything else.
    #[must_use]
    pub const fn points(&self) -> u32 {
        match self.card_type {
            CardType::Agenda { points, .. } => points,
            _ => 0,
        }
    }
}
