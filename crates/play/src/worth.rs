//! What cards are worth to whoever plays them, worked out from what they do, so
//! that a player can make sense of a card it has never been told about.
//!
//! Everything is weighed in credits. These are rough guesses. A player that
//! thinks ahead uses them only to play on from what it is really trying out.

use icebreach_engine::ability::{
    Agendas, Alternative, Amount, Change, Constant, Count, Do, Filter, Install, Limit, Pick,
    Preventable, Price, Scope, Stat, Trigger, Where, Which, Zone,
};
use icebreach_engine::{
    Ability, CardDef, CardType, Condition, Cost, Counter, DamageKind, Effect, IceKind,
    InstalledView, ServerId, Side, View,
};

use crate::reading;

/// What a card in hand is worth.
pub const CARD: f32 = 1.5;
/// What a click is worth beyond the one an action always takes.
pub const CLICK: f32 = 1.5;
/// What it costs to live with a tag.
pub const TAG: f32 = 3.5;
/// What it costs the Corp to live with a bad publicity: about a credit for every
/// run.
const BAD_PUBLICITY: f32 = 3.0;
/// What an installed program is worth.
pub const PROGRAM: f32 = 5.0;
/// What it is worth to end the game by damage.
const DEATH: f32 = 50.0;
/// What seeing one more Corp card is worth.
const ACCESS: f32 = 2.5;
/// What a virus or power counter is worth on a card that uses it.
const USEFUL_COUNTER: f32 = 0.9;
/// How many such counters a card is likely to use up at once.
const MOST_COUNTERS: f32 = 4.0;
/// What an advancement counter is worth: a click and a credit.
const ADVANCEMENT: f32 = 2.0;
/// Turns that something installed early has to pay for itself.
const LONG: f32 = 6.0;

/// What an instruction may refer to.
#[derive(Clone, Copy)]
struct On<'a> {
    def: &'a CardDef,
    installed: Option<&'a InstalledView>,
}

impl On<'_> {
    fn counters(self, counter: Counter) -> u32 {
        self.installed
            .map_or(0, |installed| installed.counters[counter])
    }
}

/// Weighs things for one side, from what can be seen.
#[derive(Clone, Copy)]
pub struct Scales<'a> {
    view: &'a View,
    side: Side,
    /// Whether this weighs a card that another would bring back from the
    /// discard pile. What that one would bring back in turn does not count, or
    /// two of them would go round for ever.
    brought_back: bool,
}

impl<'a> Scales<'a> {
    pub const fn new(view: &'a View, side: Side) -> Self {
        Self {
            view,
            side,
            brought_back: false,
        }
    }

    fn is_own(self) -> bool {
        self.view.own.identity.def.side == self.side
    }

    fn credits(self) -> u32 {
        if self.is_own() {
            self.view.own.credits
        } else {
            self.view.opponent.credits
        }
    }

    fn runner_credits(self) -> u32 {
        Scales::new(self.view, Side::Runner).credits()
    }

    fn clicks(self) -> u32 {
        if self.is_own() {
            self.view.own.clicks
        } else {
            self.view.opponent.clicks
        }
    }

    /// Cards that can be drawn now and still be there next turn.
    fn space(self) -> usize {
        if !self.is_own() {
            return 5_usize.saturating_sub(self.view.opponent.hand_size);
        }
        let limit = usize::try_from(self.view.own.maximum_hand_size).unwrap_or(0);
        // The card that draws them leaves, and there is usually a click left
        // to use one of them.
        (limit + 2).saturating_sub(self.view.own.hand.len())
    }

    /// The part of the game that is left to get something back from what is
    /// installed now, in turns.
    fn turns_left(self) -> f32 {
        if self.view.turn < 16 {
            LONG
        } else {
            LONG / 2.0
        }
    }

    fn amount(self, amount: Amount, on: On<'_>) -> u32 {
        reading::amount(self.view, amount, on.installed)
    }

    /// What a card in hand gives when it is played, less what it costs. Any
    /// run it starts is not counted.
    pub fn playing(self, def: &CardDef) -> f32 {
        let effects = def.abilities.iter().filter_map(|ability| match ability {
            Ability::Play(effects) => Some(self.effects(effects, def, None)),
            _ => None,
        });
        // What a lockdown does, it does through the Runner's whole turn.
        let mut constants = def.constants();
        let stays = constants.any(|constant| *constant == Constant::StaysUntilNextTurn);
        let stays = if stays { 3.0 } else { 0.0 };
        effects.sum::<f32>() + stays - def.cost as f32 - also_costs(def)
    }

    /// What the action on an installed card gives, less what it costs beyond
    /// the click. A card may have more than one.
    pub fn using(self, installed: &InstalledView, ability: usize) -> f32 {
        let Some(card) = installed.card.known else {
            return 0.0;
        };
        let Some(Ability::Action { costs, effects, .. }) = card.def.abilities.get(ability) else {
            return 0.0;
        };
        let gives = self.effects(effects, card.def, Some(installed));
        // Something that grows every turn can be used only once. Unless money
        // is tight, it is worth waiting for.
        let gone = costs.contains(&Cost::TrashThis);
        if gone && grows(card.def) && gives < 8.0 && self.credits() >= 3 {
            return 0.0;
        }
        // The card's other action goes with it.
        let actions = card.def.abilities.iter();
        let actions = actions.filter(|ability| matches!(ability, Ability::Action { .. }));
        let lost = if gone && actions.count() > 1 {
            3.0
        } else {
            0.0
        };
        gives - lost - costs.iter().map(|cost| price(*cost)).sum::<f32>()
    }

    /// What a card gives over the rest of the game once it is installed or
    /// rezzed, less what that costs.
    pub fn installing(self, def: &CardDef) -> f32 {
        self.having(def, None) - def.cost as f32 - also_costs(def)
    }

    /// What an installed card still has to give.
    pub fn having(self, def: &CardDef, installed: Option<&InstalledView>) -> f32 {
        let on = On { def, installed };
        let loaded = if installed.is_some_and(|installed| installed.faceup) {
            on.counters(Counter::Credit)
        } else {
            load(def)
        };
        let abilities = def.abilities.iter();
        let each = abilities.map(|ability| self.over_time(ability, on, loaded));
        each.sum()
    }

    fn over_time(self, ability: &Ability, on: On<'_>, loaded: u32) -> f32 {
        let turns = self.turns_left();
        match ability {
            Ability::Action { effects, costs, .. } => {
                let supply = taken(effects).filter(|_| loaded > 0);
                let each = match supply {
                    Some(amount) => amount.min(loaded) as f32,
                    None => self.effects(effects, on.def, None),
                };
                // Using it takes the click that would have given 1 credit,
                // unless it is spent on a run that was wanted anyway.
                let runs = effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::Run(_)));
                let each = if runs { each * 0.8 } else { each - 1.0 };
                let each = each - costs.iter().map(|cost| price(*cost)).sum::<f32>();
                let times =
                    supply.map_or(turns * 0.3, |amount| loaded.div_ceil(amount.max(1)) as f32);
                (each * times).max(0.0) * 0.8
            }
            Ability::When {
                triggers, effects, ..
            } => {
                let mut worth = 0.0;
                // What it arrives with is counted as it is taken off.
                let triggers = triggers.iter().filter(|trigger| {
                    loaded == 0 || !matches!(trigger, Trigger::Installed | Trigger::Rezzed)
                });
                for trigger in triggers {
                    let times = times(trigger, turns);
                    worth += match taken(effects) {
                        Some(_) if loaded > 0 => loaded as f32 * 0.8,
                        // Whatever fills it up is what is worth something.
                        Some(_) => 0.0,
                        None => self.effects(effects, on.def, None) * times,
                    };
                }
                let counters = effects.iter().any(|effect| {
                    matches!(effect, Effect::Place(Counter::Virus | Counter::Power, ..))
                });
                if counters {
                    worth.min(USEFUL_COUNTER * MOST_COUNTERS)
                } else {
                    worth
                }
            }
            Ability::TrashAccessed { costs, then, .. } => {
                let more = self.effects(then, on.def, None);
                if costs.contains(&Cost::TrashThis) {
                    // It is used once, on something that would cost about this
                    // much to trash.
                    3.0 + more
                } else {
                    (0.9 + more) * turns
                }
            }
            Ability::Always(Constant::FirstBasicDraw(cards)) => {
                (cards.saturating_sub(1)) as f32 * CARD * 0.6 * turns
            }
            Ability::Always(Constant::Change(change)) => self.change(change, turns),
            Ability::Always(Constant::Recurring(credits)) => *credits as f32 * 0.6 * turns,
            Ability::Always(Constant::HostStaysStrong) => 2.0,
            Ability::Always(Constant::FirstDoubleCheaper) => 0.4 * CLICK * turns,
            Ability::Always(Constant::HostsInstalls(_, less)) => *less as f32 * 2.0,
            Ability::Always(Constant::StealingAlsoCosts(Agendas::Any, cost)) => {
                self.against_the_runner(price(*cost) * 0.3 * turns)
            }
            Ability::Always(Constant::ChosenUnbreakable |Constant::NoSuccessHere | Constant::FirstRunNotRemote) => 3.0,
            Ability::Always(Constant::TrashingAlsoCosts(cost)) => {
                self.against_the_runner(price(*cost) * 0.3)
            }
            // It pays whenever some of the damage is held back.
            Ability::Prevents {
                what: Preventable::OwnNetDamage,
                then,
                ..
            } => self.effects(then, on.def, None) * 0.3 * turns,
            Ability::Always(Constant::RunningAlsoCosts(_, credits)) => {
                self.against_the_runner(*credits as f32 * 0.4 * turns)
            }
            // Power counters make it dearer, and it is only a deterrent.
            Ability::Always(Constant::RunningHereAlsoCosts(_)) => {
                let power = on.counters(Counter::Power) as f32;
                self.against_the_runner((0.3 + power) * 0.6)
            }
            Ability::Always(Constant::AccessesHere(_)) => 2.0 * ACCESS,
            Ability::Always(Constant::BurdensHaste | Constant::TrashingTaxed(..)) => 2.0,
            Ability::Always(Constant::HostsFromArchives) => 3.0,
            Ability::Always(Constant::HostIsBlank) => 1.5,
            Ability::Always(Constant::BeforeFirstDraw(_)) => 0.5 * turns,
            Ability::Always(Constant::SoftensEncounters(_)) => 0.8 * turns,
            // It waits for the right moment, which may not come.
            Ability::Paid { effects, .. }
                if self.side == Side::Corp
                    && matches!(on.def.card_type, CardType::Asset { .. })
                    && effects.iter().any(|effect| {
                        matches!(effect, Effect::GiveTags(_) | Effect::Pick(_))
                    }) =>
            {
                1.0
            }
            Ability::Always(
                Constant::Advanceable
                | Constant::PlayOnlyIf(_)
                | Constant::PlayAlsoCosts(_)
                | Constant::PlayableFromDiscard
                | Constant::RezzedLikeOthers
                | Constant::BlanksIdentities
                | Constant::RezAlsoCosts(_)
                | Constant::RezForLess(..)
                | Constant::PaysFor(_)
                | Constant::FaceupAgendas
                | Constant::HostedAsInHand
                | Constant::HostIsEveryKind
                | Constant::RunnerCannotTrash
                | Constant::RevealedInRd
                | Constant::RemovedAfterPlay
                | Constant::PoolLocked
                | Constant::InstalledFaceup
                | Constant::OnlyIn(_)
                | Constant::StealingAlsoCosts(..)
                | Constant::WorthLessToRunner(_)
                | Constant::WorksWhenStolen
                | Constant::OnlyBrokenBy(_)
                | Constant::BreaksLimited(_)
                | Constant::RezOnlyIf(_)
                | Constant::ScoreOnlyIf(_)
                | Constant::RemoteLimit(_)
                | Constant::FreezesCredits(_)
                | Constant::TalliesSubroutines
                | Constant::InstallOnlyIf(_)
                | Constant::ReturnsBadPublicity
                | Constant::RemovedWhenUninstalled
                | Constant::Singletons
                // What scoring it takes is weighed when it can be scored.
                | Constant::ScoringAlsoCosts(_)
                | Constant::SubroutineForEach { .. }
                | Constant::SubroutineWhile(..)
                | Constant::StaysUntilNextTurn
                | Constant::BreaksLimitedWhile(_)
                | Constant::OnlyIcebreakersBreak
                | Constant::StealingCostsPerAdvancement(_)
                | Constant::StolenWithCounters(_)
                | Constant::WorthMoreWithCounter
                | Constant::AgendasFromEachFaction(_),
            )
            // The counters it takes are what is worth something.
            | Ability::Prevents { .. }
            | Ability::Play(_)
            | Ability::Subroutine(_)
            | Ability::Paid { .. } => 0.0,
        }
    }

    fn change(self, change: &Change, turns: f32) -> f32 {
        let by = change.by.least() as f32;
        let worth = match change.stat {
            Stat::Memory => 1.0,
            Stat::MaximumHandSize => 0.8,
            Stat::InstallCost | Stat::RezCost => 0.4 * turns,
            Stat::Strength => 0.5,
            Stat::TrashCost => 0.3,
            Stat::PlayCost => 0.7,
            Stat::Requirement => ADVANCEMENT,
            Stat::Clicks => CLICK * turns,
            Stat::PointsToWin => 6.0,
            Stat::Link => 0.4,
        };
        // What makes a card itself cheaper shows in its cost.
        let is_cost = matches!(
            change.stat,
            Stat::InstallCost | Stat::PlayCost | Stat::RezCost | Stat::Requirement
        );
        match (&change.of, change.less) {
            (Scope::This, _) if is_cost => 0.0,
            // Weaker ice only helps the Runner.
            (Scope::Every(_), true) if change.stat == Stat::Strength => {
                self.against_the_corp(by * worth * turns)
            }
            _ => by * worth,
        }
    }

    /// What it gives this side to carry out these instructions now.
    pub fn effects(
        self,
        effects: &[Effect],
        def: &CardDef,
        installed: Option<&InstalledView>,
    ) -> f32 {
        let on = On { def, installed };
        let mut credits = on.counters(Counter::Credit);
        let mut lost = 0;
        let mut worth = 0.0;
        for effect in effects {
            if let Effect::LoseCredits(who, amount) = effect {
                let has = Scales::new(self.view, *who).credits();
                lost = self.amount(*amount, on).min(has);
            }
            worth += match effect {
                Effect::GainCredits(Amount::Each(each, Count::CreditsJustLost)) => {
                    (each * lost) as f32
                }
                Effect::Place(Counter::Credit, amount, Which::This) => {
                    let amount = self.amount(*amount, on);
                    credits += amount;
                    // They are counted when they are taken.
                    if taken(effects).is_some() {
                        0.0
                    } else {
                        stored(def, credits, amount)
                    }
                }
                Effect::TakeCredits(most) => credits.min(*most) as f32,
                effect => self.effect(effect, on),
            };
        }
        worth
    }

    /// What this side gains from a tag on the Runner, or loses.
    fn against_the_runner(self, worth: f32) -> f32 {
        match self.side {
            Side::Corp => worth * 0.8,
            Side::Runner => -worth,
        }
    }

    /// What this side gains from something that hurts the Corp, or loses.
    fn against_the_corp(self, worth: f32) -> f32 {
        match self.side {
            Side::Corp => -worth,
            Side::Runner => worth * 0.8,
        }
    }

    /// The best card like this to play from there.
    fn best_to_play(self, from: &Zone, like: &Filter) -> f32 {
        if !self.is_own() {
            return 2.0;
        }
        if *from == Zone::Hand {
            let hand = self.view.own.hand.iter();
            let playable = hand.filter(|card| reading::fits(like, card.def));
            // It saves the click. What the card itself does would come anyway.
            return if playable.count() > 0 { CLICK } else { 0.0 };
        }
        let discard = self.view.own.discard.iter();
        let playable = discard.filter(|card| reading::fits(like, card.def));
        let worth = playable.map(|card| self.playing(card.def));
        // Something will turn up.
        worth.fold(2.0, f32::max)
    }

    /// How many cards the Runner holds.
    fn grip(self) -> usize {
        match self.side {
            Side::Corp => self.view.opponent.hand_size,
            Side::Runner => self.view.own.hand.len(),
        }
    }

    /// What else the Corp could do to a Runner who had a tag: play a card
    /// that needs one, or trash the best resource for 2 credits.
    fn chance(self) -> f32 {
        if self.side == Side::Runner || self.view.tags > 0 {
            return 0.0;
        }
        let hand = self.view.own.hand.iter();
        let cards = hand.filter(|card| needs_a_tag(card.def)).count() as f32;
        let rig = self.view.rig.iter().filter_map(|card| card.card.known);
        let resources = rig.filter(|card| card.def.card_type == CardType::Resource);
        let resource = resources.map(|card| in_rig(card.def) - 2.0);
        cards * 2.0 + resource.fold(0.0, f32::max)
    }

    fn effect(self, effect: &Effect, on: On<'_>) -> f32 {
        let all = |effects: &[Effect]| self.effects(effects, on.def, on.installed);
        let amount = |amount: Amount| self.amount(amount, on) as f32;
        match effect {
            Effect::GainCredits(gained) => amount(*gained),
            Effect::LoseCredits(who, lost) => {
                let has = Scales::new(self.view, *who).credits() as f32;
                let lost = amount(*lost).min(has);
                match who {
                    Side::Runner => self.against_the_runner(lost),
                    Side::Corp => self.against_the_corp(lost),
                }
            }
            Effect::Draw(cards) => {
                let cards = amount(*cards);
                let kept = cards.min(self.space() as f32);
                kept * CARD + (cards - kept) * 0.2
            }
            Effect::GainClicks(clicks) => *clicks as f32 * CLICK,
            // The click that pays for the action is already gone by then.
            Effect::LoseClicks(clicks) => {
                -(self.clicks().saturating_sub(1).min(*clicks) as f32 * CLICK)
            }
            Effect::GiveTags(tags) => {
                let more = if amount(*tags) > 0.0 {
                    self.chance()
                } else {
                    0.0
                };
                self.against_the_runner(amount(*tags) * TAG) + more
            }
            Effect::Damage(kind, damage) => {
                let each = match kind {
                    DamageKind::Net | DamageKind::Meat => CARD,
                    DamageKind::Core => 6.0,
                };
                let kills = amount(*damage) > self.grip() as f32;
                let worth = self.against_the_runner(amount(*damage) * each);
                worth + self.against_the_runner(if kills { DEATH } else { 0.0 })
            }
            Effect::Place(counter, placed, _) => counted(*counter, amount(*placed)),
            Effect::Derez(Which::This) => 0.0,
            Effect::Derez(_) | Effect::Rez(_) => 3.0,
            Effect::Pick(pick) => self.pick(pick, on),
            Effect::ClicksNextTurn(who, clicks) => {
                let clicks = *clicks as f32 * CLICK;
                if *who == self.side {
                    clicks
                } else {
                    clicks * -0.8
                }
            }
            Effect::TakeBadPublicity(taken) => self.against_the_corp(*taken as f32 * BAD_PUBLICITY),
            Effect::RemoveBadPublicity(removed) => {
                let removed = (*removed).min(self.view.bad_publicity);
                -self.against_the_corp(removed as f32 * BAD_PUBLICITY)
            }
            Effect::LookAtRd => ACCESS * 0.4,
            Effect::AddToHand(_) => CARD,
            Effect::AddToScoreArea(points) => *points as f32 * 6.0,
            Effect::As(who, effects) => {
                let theirs = Scales::new(self.view, *who);
                let worth = theirs.effects(effects, on.def, on.installed);
                if *who == self.side { worth } else { -worth }
            }
            Effect::IfIt(_, effects) => all(effects) * 0.7,
            Effect::ResolveOn { .. } => 2.0,
            Effect::TrashToResolve => 1.0,
            Effect::LimitBreaks => 2.0,
            Effect::IdentifyMark | Effect::ChooseServer { .. } => 0.3,
            Effect::TurnHostedUp => 0.5,
            Effect::RemoveAnyTags => -self.against_the_runner(self.view.tags as f32 * TAG),
            Effect::RevealGrip => self.against_the_runner(0.4),
            Effect::Search(_) => CARD + 1.0,
            Effect::SearchToTop(_) => CARD,
            Effect::LookAtTop { cards, then, .. } => amount(*cards) * 0.2 + all(then),
            Effect::TakeLookedAt => 2.0 * CARD,
            Effect::MayRez(_, less) => *less as f32,
            Effect::MoveToServerOf(_) => 0.5,
            Effect::MoveRunner(_) => self.against_the_runner(4.0),
            // There is seldom another one that is rezzed.
            Effect::ResolveSubroutine(_) => 1.0,
            Effect::TakeFromTop(_) => CARD * 0.5,
            Effect::Install(install) if install.price == Price::Free => {
                let mut hand = self.view.own.hand.iter();
                let any = hand.any(|card| reading::fits(&install.like, card.def));
                let elsewhere = install.from.contains(&Zone::Deck);
                if install.only.is_some() || elsewhere || !self.is_own() || any {
                    3.0
                } else {
                    0.0
                }
            }
            // It takes points from the Runner and may well be scored again.
            Effect::Install(install) if install.from.contains(&Zone::StolenForTags) => {
                self.against_the_runner(12.0)
            }
            Effect::Install(install)
                if self.is_own() && !self.brought_back && install.from[..] == [Zone::Discard] =>
            {
                let discard = self.view.own.discard.iter();
                let fitting = discard.filter(|card| reading::fits(&install.like, card.def));
                let worth = fitting.map(|card| self.bringing_back(install, card.def));
                worth.fold(0.0, f32::max)
            }
            // The Runner has to guess what they are.
            Effect::Install(install) if install.to == Where::NewRemote && self.is_own() => {
                let hand = self.view.own.hand.iter();
                let fitting = hand.filter(|card| match card.def.card_type {
                    CardType::Agenda { requirement, .. } => requirement >= 3,
                    CardType::Asset { .. } => card.def.is_advanceable(),
                    _ => false,
                });
                let cards = fitting.count().min(install.up_to) as f32;
                cards * (CLICK + 2.0 * ADVANCEMENT)
            }
            // The right ice, where it is most needed.
            Effect::Install(install) if install.to == Where::Central => {
                let bare = |id| {
                    let server = self.view.servers.iter().find(|server| server.id == id);
                    server.is_none_or(|server| server.ice.is_empty())
                };
                let needed = bare(ServerId::Hq) || bare(ServerId::Rd);
                CARD + CLICK + if needed { 3.0 } else { 1.0 }
            }
            // Something among them will do.
            Effect::Install(install) if install.from[..] == [Zone::JustDiscarded] => {
                match install.price {
                    Price::Less(less) => less as f32 + 0.5,
                    _ => 1.0,
                }
            }
            Effect::Install(_) => 1.0,
            Effect::MayPlay(from, like) => self.best_to_play(from, like),
            Effect::RemoveTags(tags) => {
                -self.against_the_runner((*tags).min(self.view.tags) as f32 * TAG)
            }
            Effect::Purge => {
                let rig = self.view.rig.iter();
                let viruses = rig.map(|card| card.counters[Counter::Virus]).sum::<u32>();
                self.against_the_runner(viruses as f32 * USEFUL_COUNTER)
            }
            Effect::HostFromHq => self.against_the_corp(CARD),
            Effect::TrashFromHq(cards) => self.against_the_corp(*cards as f32 * CARD),
            // The Corp picks the cards it will miss least.
            Effect::Sabotage(cards) => self.against_the_corp(*cards as f32 * CARD * 0.8),
            // It is gone at the end of the turn unless it is used by then.
            Effect::HostFromTop => CARD * 0.6,
            Effect::AccessHq => self.against_the_corp(ACCESS),
            Effect::Bypass => self.against_the_corp(4.0),
            Effect::If {
                condition,
                then,
                otherwise,
            } => match self.holds(condition, on) {
                Some(true) => all(then),
                Some(false) => all(otherwise),
                None => f32::midpoint(all(then), all(otherwise)),
            },
            Effect::OneOf { by, times, options } => {
                let times = self.amount(*times, on) as usize;
                self.one_of(*by, times, options, on)
            }
            Effect::Pay { costs, then } => {
                let costs: f32 = costs.iter().map(|cost| price(*cost)).sum();
                (all(then) - costs).max(0.0)
            }
            Effect::UnlessRunnerPays { costs, effects } => {
                let credits = self.runner_credits();
                let can_pay = |cost: &&Cost| !matches!(cost, Cost::Credits(n) if *n > credits);
                let costs = costs.iter().filter(can_pay).map(|cost| price(*cost));
                let least = self.against_the_runner(costs.fold(f32::INFINITY, f32::min));
                match self.side {
                    Side::Corp => all(effects).min(least),
                    Side::Runner => all(effects).max(least),
                }
            }
            Effect::AccessMore(cards) => amount(*cards) * ACCESS,
            Effect::EndRun => match self.side {
                Side::Corp => 4.0,
                Side::Runner => -4.0,
            },
            // Whoever bids has a third of a chance of matching the other.
            Effect::Psi { differ, same } => (all(differ) * 2.0 + all(same)) / 3.0,
            // The Runner pays to get out of some of them.
            Effect::Trace { then, .. } => all(then) * TRACED,
            Effect::ShuffleAllIn => 1.0,
            Effect::Repeat(times, effects) => amount(*times).min(3.0) * all(effects),
            Effect::SetAside { cards, then, .. } => amount(*cards) * 0.2 + all(then),
            Effect::TrashRoot => self.against_the_corp(3.0),
            Effect::SkipDiscard => CARD,
            Effect::MayScore(_) => self.scoring_early(),
            Effect::RevealAtRandom(side, cards, then) => {
                let each = match then {
                    Do::ShuffleIntoDeck => CARD,
                    Do::PutOnTop => 1.0,
                    _ => 0.2,
                };
                let lost = *cards as f32 * each;
                match side {
                    Side::Corp => self.against_the_corp(lost),
                    Side::Runner => self.against_the_runner(lost),
                }
            }
            Effect::TrashFromHqAtRandom(cards) => self.against_the_corp(*cards as f32 * CARD),
            Effect::TrashEncountered => self.against_the_corp(PROGRAM),
            Effect::Breach(_) => self.against_the_corp(ACCESS),
            Effect::InsteadOfBreach => -self.against_the_corp(ACCESS),
            Effect::EncounterAgain => self.against_the_runner(2.0),
            Effect::GainSubroutine(_, times, effects) => {
                all(effects) * amount(*times).min(2.0) * 0.7
            }
            // It takes a point back from the Runner.
            Effect::ShuffleThisIn => self.against_the_runner(7.0),
            Effect::AccessOnly(_) => self.against_the_corp(-ACCESS),
            Effect::BecomeKind(kind) => {
                let breakers = self.view.rig.iter().filter_map(|card| card.card.known);
                let broken = breakers.clone().any(|card| breaks(card.def, *kind));
                self.against_the_runner(if broken { -3.0 } else { 2.0 })
            }
            Effect::Dig { .. } => 6.0,
            Effect::EncounteredBecomes(kind) => {
                let mut breakers = self.view.rig.iter().filter_map(|card| card.card.known);
                let broken = breakers.any(|card| breaks(card.def, *kind));
                self.against_the_corp(if broken { 2.0 } else { 0.0 })
            }
            // Only the ice at the very edge has to be passed again for sure.
            Effect::BackToOutermost => self.against_the_runner(4.0),
            Effect::Whenever(watch) => {
                let times = if watch.once { 0.7 } else { 2.0 };
                all(&watch.effects) * times
            }
            Effect::RepeatWhile(_, effects) => all(effects) * 1.2,
            Effect::PayAsMany(count, effects) => {
                let paid = self.amount(Amount::Each(1, *count), on).min(2) as f32;
                (all(effects) - paid).max(0.0)
            }
            Effect::TrashUnlessPaid(like, price) => {
                let runner = Scales::new(self.view, Side::Runner);
                let lost = self.view.rig.iter().filter_map(|installed| {
                    let def = installed.card.known?.def;
                    let worth = runner.having(def, Some(installed)).max(in_rig(def));
                    reading::fits(like, def).then(|| worth.min(*price as f32))
                });
                self.against_the_runner(lost.sum())
            }
            Effect::TakeDifferentAction => CLICK,
            // The right one has to be named first, and then found.
            Effect::StealAccessed => self.against_the_corp(4.0),
            Effect::MoveToAnotherRoot => 0.5,
            Effect::MoveToOutermost => 1.0,
            Effect::EncounterIce(_) => self.against_the_runner(2.0),
            // The cards it hides are harder to find among the others.
            Effect::TurnArchivesDown => 1.0,
            Effect::NameType(_) => 0.0,
            Effect::Win(_) => DEATH,
            Effect::CannotScore(_) => -0.5,
            Effect::Forbid(..) => 0.0,
            Effect::TakeCredits(_)
            | Effect::Trash(_)
            | Effect::TrashFromTop(_)
            | Effect::BreachInstead(_)
            | Effect::CannotAccess(_)
            | Effect::RemoveThis
            | Effect::Shuffle
            | Effect::CannotRez(_)
            | Effect::NameCard(_)
            | Effect::RevealLookedAt
            | Effect::RemoveFromTop(_)
            | Effect::Reveal(_)
            | Effect::WhenTurnEnds(_)
            | Effect::TrashHosted
            | Effect::RemoveCounters(..)
            | Effect::PutOnTop(_)
            | Effect::PutOnBottom(_)
            | Effect::RezIt
            | Effect::ShuffleHostedIn
            | Effect::SetOtherSide(_)
            | Effect::IceGains(_)
            | Effect::Flip
            | Effect::Change(..)
            | Effect::Run(_)
            | Effect::MayJackOut
            | Effect::Break { .. }
            | Effect::BreakOnHost
            | Effect::AfterRun(_) => 0.0,
        }
    }

    /// What a card that installs others from the discard pile gets out of this
    /// one.
    fn bringing_back(self, install: &Install, def: &CardDef) -> f32 {
        let saved = match install.price {
            Price::Full | Price::More(_) => 0,
            Price::Less(less) => less.min(def.cost),
            Price::LessEach(count) => {
                reading::amount(self.view, Amount::Each(1, count), None).min(def.cost)
            }
            Price::Free | Price::NoCredits => def.cost,
        };
        let worth = match def.card_type {
            // It no longer lies where it is easiest to steal.
            CardType::Agenda { points, .. } => points as f32 * 3.0,
            CardType::Ice { .. } => def.cost as f32 * 0.5 + 1.0,
            _ => {
                let scales = Self {
                    brought_back: true,
                    ..self
                };
                scales.having(def, None)
            }
        };
        let charged = install.then.contains(&Effect::RezIt);
        worth + if charged { saved as f32 } else { 0.0 }
    }

    fn pick(self, pick: &Pick, on: On<'_>) -> f32 {
        // There may be nothing to put counters on yet.
        if matches!(pick.then, Do::Place(..)) && self.side == Side::Corp && self.is_own() {
            let installed = self.view.in_servers();
            let mut known = installed.filter_map(|card| card.card.known);
            if !known.any(|card| reading::fits(&pick.like, card.def)) {
                return 0.0;
            }
        }
        match (&pick.from[..], pick.then) {
            ([Zone::LookedAt], Do::Trash) => return -0.3,
            ([Zone::Installed(Side::Runner)], Do::ShuffleIntoDeck) => {
                return self.against_the_runner(3.0);
            }
            ([Zone::Revealed], _) => return self.against_the_corp(CARD),
            ([Zone::Grip], _) => return self.against_the_runner(pick.at_most as f32 * CARD),
            // Only cards that are not wanted go back.
            ([Zone::Hand], Do::ShuffleIntoDeck) if pick.at_least == 0 => return 0.0,
            _ => {}
        }
        let own_hand = pick.from[..] == [Zone::Hand];
        let mut most = match pick.exactly {
            Some(count) => self.amount(Amount::Each(1, count), on) as usize,
            None => pick.at_most.min(3),
        };
        if own_hand && matches!(pick.then, Do::Host | Do::Claim) && self.is_own() {
            let hand = self.view.own.hand.iter();
            let fitting = hand.filter(|card| reading::fits(&pick.like, card.def));
            most = most.min(fitting.count());
        }
        let cards = most as f32;
        let after = self.effects(&pick.after, on.def, on.installed);
        after
            + cards
                * match pick.then {
                    Do::Trash if own_hand => -CARD * 0.7,
                    // There is seldom such a card.
                    Do::Trash if pick.from[..] == [Zone::CopiesOfAccessed] => 0.5,
                    Do::Trash => self.best_target(pick),
                    Do::Remove if pick.from[..] == [Zone::Installed(Side::Runner)] => {
                        self.best_target(pick)
                    }
                    Do::PutOnBottom | Do::PutOnTop => 0.3,
                    Do::RevealOthers => -0.5,
                    Do::SwapWithApproached => 2.0,
                    // The new ice has to be paid for again.
                    Do::SwapInFor(_) => -1.0,
                    // It saves most of the click that installing each would take.
                    Do::Host => 0.9,
                    Do::Attach(_) => 1.0,
                    Do::Claim => 6.0,
                    Do::Uncount(..) => self.against_the_runner(2.0),
                    Do::MoveCounter(..) => 0.5,
                    Do::TurnUp => -0.3,
                    Do::Rez | Do::Derez | Do::Protect => 3.0,
                    Do::Blank => 2.0,
                    Do::CannotBreak => 3.0,
                    Do::DerezForCost => self.derezzed(&pick.like),
                    Do::Remove => 0.2,
                    Do::Place(counter, amount) => {
                        counted(counter, reading::amount(self.view, amount, None) as f32)
                    }
                    Do::AddToHand => CARD,
                    // Everything else is lost.
                    Do::KeepOnly => -1.0,
                    Do::ShuffleIntoDeck if own_hand => -CARD * 0.5,
                    Do::ShuffleIntoDeck => 0.7,
                    Do::InstallInward => 4.0,
                    Do::Swap | Do::SwapWith(_) | Do::MoveToAnotherRoot | Do::Arrange => 0.5,
                    Do::Access { .. } if pick.from[..] == [Zone::LookedAt] => {
                        self.against_the_corp(2.0 * ACCESS)
                    }
                    Do::Access { .. } => self.against_the_corp(ACCESS),
                    Do::Remember => 1.0,
                    Do::Reveal | Do::Choose => 0.0,
                }
    }

    /// What the Corp gets for its average rezzed card like this by turning it
    /// face down, if it then has to pay for it again.
    fn derezzed(self, like: &Filter) -> f32 {
        let ice = self.view.servers.iter().flat_map(|server| &server.ice);
        let rezzed = ice
            .filter(|ice| ice.faceup)
            .filter_map(|ice| ice.card.known);
        let like_it = rezzed.filter(|card| reading::fits(like, card.def));
        let costs: Vec<f32> = like_it.map(|card| card.def.cost as f32).collect();
        costs.iter().sum::<f32>() / costs.len().max(1) as f32 * 0.4
    }

    /// What the Corp gets for scoring an agenda with counters that were only just
    /// placed on it.
    fn scoring_early(self) -> f32 {
        if self.side == Side::Runner || !self.is_own() {
            return 0.0;
        }
        let roots = self.view.servers.iter().flat_map(|server| &server.root);
        let points = roots.filter_map(|installed| match installed.card.known?.def.card_type {
            CardType::Agenda { points, .. } => Some(points as f32 * 3.0),
            _ => None,
        });
        points.fold(0.0, f32::max)
    }

    /// What it is worth to trash the best thing it could be used on.
    fn best_target(self, pick: &Pick) -> f32 {
        if pick.from[..] == [Zone::Installed(Side::Corp)] {
            return self.against_the_corp(PROGRAM);
        }
        let rig = self.view.rig.iter().filter_map(|card| card.card.known);
        let found = rig.filter(|card| reading::fits(&pick.like, card.def));
        let worth = found.map(|card| in_rig(card.def));
        let best = worth.fold(0.0, f32::max);
        // The Runner picks what they will miss least.
        match self.side {
            Side::Corp => best,
            Side::Runner => -best.min(2.0),
        }
    }

    fn one_of(self, by: Side, times: usize, options: &[Alternative], on: On<'_>) -> f32 {
        let open = options.iter().filter(|option| {
            let condition = option.only_if.as_ref();
            condition.is_none_or(|condition| self.holds(condition, on) != Some(false))
        });
        let worth = open.map(|option| self.effects(&option.effects, on.def, on.installed));
        let mut worth: Vec<f32> = worth.collect();
        worth.sort_by(f32::total_cmp);
        if by == self.side {
            worth.reverse();
        }
        worth.iter().take(times).sum()
    }

    /// Whether something is true, as far as can be told.
    fn holds(self, condition: &Condition, on: On<'_>) -> Option<bool> {
        match condition {
            Condition::Counters(counter, least) => Some(on.counters(*counter) >= *least),
            condition => reading::holds(self.view, condition),
        }
    }
}

/// Whether a card does something only to a tagged Runner.
fn needs_a_tag(def: &CardDef) -> bool {
    def.abilities.iter().any(|ability| {
        let tagged = |effect: &Effect| match effect {
            Effect::If { condition, .. } => *condition == Condition::Tagged,
            _ => false,
        };
        matches!(
            ability,
            Ability::Always(Constant::PlayOnlyIf(Condition::Tagged))
        ) || ability.effects().iter().flat_map(Effect::all).any(tagged)
    })
}

/// How often the Corp wins a trace, more or less.
pub const TRACED: f32 = 0.6;

/// What a cost is worth to whoever pays it.
pub fn price(cost: Cost) -> f32 {
    match cost {
        Cost::Credits(amount) | Cost::StealthCredits(amount) | Cost::Counters(_, amount) => {
            amount as f32
        }
        // They come from cards that have little else to spend them on.
        Cost::StealthForAccessed => 1.0,
        Cost::Clicks(amount) | Cost::LoseClicks(amount) => amount as f32 * CLICK,
        Cost::TakeTags(amount) => amount as f32 * TAG,
        Cost::TrashFromHand(cards)
        | Cost::RevealAndTrash(cards)
        | Cost::TrashAtRandom(cards)
        | Cost::BottomAtRandom(cards) => cards as f32 * CARD,
        // It leaves the Corp a point or two further from winning.
        Cost::Forfeit | Cost::ForfeitThis => 8.0,
        Cost::ReturnHosted(cards) => cards as f32 * 0.5,
        Cost::TrashHardwareFromHand | Cost::HostFacedown(_) | Cost::RevealAndTrashThis => CARD,
        Cost::HostBadPublicity => -BAD_PUBLICITY * 0.7,
        // The run is as good as lost.
        Cost::JackOut => 3.0,
        Cost::TrashThis | Cost::RemoveThis | Cost::DerezThis => 2.0,
        Cost::CreditPerSubroutine => 2.5,
        Cost::AddThisToHand | Cost::TakeBackGear => CLICK,
        Cost::VirusCounters(counters) => counters as f32 * 0.5,
        Cost::TrashTopOfDeck => 0.5,
        Cost::TakeBadPublicity(amount) => amount as f32 * BAD_PUBLICITY,
        Cost::TrashAnother | Cost::TrashResource | Cost::TrashProgram => 3.0,
        // It would only have been trashed.
        Cost::TrashWhileAccessed => 1.0,
        Cost::CreditsPerAdvancedIce(each) => each as f32 * 1.5,
        // The Corp gives up what it could have done with them.
        Cost::RemoveTags(tags) => tags as f32 * TAG * 0.5,
        Cost::TagsForStolen => TAG,
        // Core damage is felt for the rest of the game.
        Cost::Suffer(DamageKind::Core, damage) => damage as f32 * (CARD + 1.5),
        Cost::Suffer(_, damage) => damage as f32 * CARD,
        Cost::TurnHostedDown => 0.3,
        Cost::DerezOther(_) => 2.0,
        Cost::TrashWhereAttacked(_) => 5.0,
    }
}

/// What it costs to play or rez a card on top of its credits, if the cheapest
/// way is picked.
fn also_costs(def: &CardDef) -> f32 {
    let costs = def.abilities.iter().map(|ability| match ability {
        Ability::Always(Constant::PlayAlsoCosts(cost)) => price(*cost),
        Ability::Always(Constant::RezAlsoCosts(costs)) => {
            let costs = costs.iter().map(|cost| price(*cost));
            costs.fold(f32::INFINITY, f32::min)
        }
        _ => 0.0,
    });
    costs.sum()
}

/// What an installed Runner card is worth to the Runner.
pub fn in_rig(def: &CardDef) -> f32 {
    if def.is_icebreaker() {
        2.0 + def.cost as f32
    } else {
        1.0 + def.cost as f32 * 0.5
    }
}

fn counted(counter: Counter, amount: f32) -> f32 {
    amount
        * match counter {
            Counter::Advancement => ADVANCEMENT,
            Counter::BadPublicity => 0.0,
            Counter::Credit | Counter::Virus | Counter::Power | Counter::Agenda => USEFUL_COUNTER,
        }
}

/// How many times something happens in this many turns.
fn times(trigger: &Trigger, turns: f32) -> f32 {
    let each_turn = match trigger {
        Trigger::Installed | Trigger::Rezzed | Trigger::Emptied(_) => return 1.0,
        // What waits for ice trashes itself for it.
        Trigger::AnyIceEncountered => return 0.5,
        Trigger::Forfeited | Trigger::Purged => return 0.2,
        Trigger::InDiscard(inner) => return times(inner, turns) * 0.3,
        Trigger::InstalledFromElsewhere => return 0.2,
        Trigger::TookThreeDifferentActions => 0.7,
        Trigger::CorpTrashedLoyal | Trigger::YouRevealed | Trigger::AccessedNamed => 0.5,
        Trigger::AnyTurnEnded => 2.0,
        Trigger::HostEncountered | Trigger::RezzedIcePassed(_) | Trigger::Finished(_) => 0.5,
        Trigger::HostFirstBroken | Trigger::IceEncounteredHere => 0.4,
        Trigger::TrashedHere | Trigger::RunnerTrashedAnyInstalled => 0.4,
        Trigger::ScoredUntouched => 0.2,
        Trigger::SpentFromInstalled(_) => 0.6,
        Trigger::InstalledInRootHere | Trigger::CorpCostRunnerInRun => 0.8,
        Trigger::RunnerTurnBegan => 1.0,
        Trigger::PrintedSubroutineBroken => 0.6,
        Trigger::RunnersTrashed(_) | Trigger::TrashedFromGripOrStack | Trigger::UsedInRun(_) => 0.5,
        // It is there for one go at that.
        Trigger::Reached(..) => return 0.6,
        Trigger::CorpTrashedRezzed(_) => 0.3,
        Trigger::CoreDamageSuffered => 0.2,
        Trigger::FullyBroke(_) | Trigger::AnyRezzed(_) | Trigger::TookActionOn(_) => 0.5,
        Trigger::RezzedDuringRun(_)
        | Trigger::BecameTagged
        | Trigger::YouRemovedTags
        | Trigger::TrashedFromRd
        | Trigger::Moved => 0.3,
        Trigger::RezzedDuringRunOnHere(_) | Trigger::AnyIceBypassed => 0.2,
        Trigger::RunBegan(servers) if servers.include(ServerId::Remote(1)) => 1.2,
        Trigger::RunBegan(_) => 0.3,
        Trigger::HostPassed | Trigger::InstalledInRoot => 0.6,
        Trigger::InstalledInRemote => 0.8,
        Trigger::RunSucceededHere | Trigger::TookSameAction(_) | Trigger::TrashedUnplayed => 0.3,
        // It is turned up once, and seldom down again.
        Trigger::HostRezzed => return 0.7,
        Trigger::HostDerezzed => return 0.1,
        Trigger::GainedCreditsFrom(_) => 0.5,
        Trigger::FaceupAgendaAccessed => 0.1,
        Trigger::Scored(Agendas::This) | Trigger::Stolen(Agendas::This) => return 1.0,
        Trigger::TurnBegan | Trigger::DiscardPhaseEnded => 1.0,
        Trigger::RunSucceeded(servers) => {
            if servers.include(ServerId::Remote(1)) {
                0.9
            } else {
                0.7
            }
        }
        Trigger::YouInstalled(_) => 0.5,
        Trigger::RunEnded(_) | Trigger::SuccessfulRunEnded(_) => 0.5,
        Trigger::Breached(_) => 0.35,
        Trigger::ServerApproached
        | Trigger::RunEndedHere
        | Trigger::RunSucceededAfterSubroutine
        | Trigger::DiscardedDown => 0.3,
        Trigger::InstalledForNothing => 0.2,
        // Whatever waits for this has to be paid for with counters.
        Trigger::ActionPhaseEnded => 0.5,
        Trigger::RunnerActionPhaseEnded | Trigger::RunnerDiscardPhaseEnded => 1.0,
        Trigger::RunSucceededOnChosen
        | Trigger::RunSucceededOnHost
        | Trigger::OutermostIceBeaten
        | Trigger::Advanced => 0.4,
        Trigger::WeakIceBroken => 0.6,
        Trigger::FlippedDuringRunOn(_) => 0.3,
        Trigger::TurnedUpInArchives(_) | Trigger::SpentFromCardsHere => 0.2,
        Trigger::ScoredAfterWaiting | Trigger::BadPublicityTaken => 0.2,
        Trigger::RunSucceededElsewhere => 0.6,
        Trigger::YouTrashed(_) => 0.2,
        Trigger::TrashedWhileAccessing | Trigger::RunnerTrashed | Trigger::AdvancedUntouched => 0.4,
        Trigger::Scored(_) | Trigger::Stolen(_) | Trigger::TagsTaken | Trigger::TagsRemoved => 0.2,
        Trigger::YouPlayed(_) => 0.7,
        Trigger::YouDidDamage | Trigger::RunnerTrashedInstalled | Trigger::IceApproachedHere => 0.3,
        Trigger::RezzedDuringRunHere
        | Trigger::Encountered
        | Trigger::EncounterEnded
        | Trigger::FullyBroken
        | Trigger::Bypassed
        | Trigger::Passed
        | Trigger::AccessedWhileInstalled
        | Trigger::Accessed
        | Trigger::AccessedAnywhere
        | Trigger::TrashedByRunner
        | Trigger::YouTrashedFromHand => 0.1,
    };
    each_turn * turns
}

/// Whether this breaks that kind of ice.
fn breaks(def: &CardDef, wanted: IceKind) -> bool {
    let mut effects = def.abilities.iter().flat_map(Ability::effects);
    def.is_icebreaker()
        && effects.any(|effect| {
            matches!(effect, Effect::Break { kind, .. } if kind.is_none_or(|kind| kind == wanted))
        })
}

/// How many credits these take from the card at a time, if they do.
fn taken(effects: &[Effect]) -> Option<u32> {
    effects.iter().find_map(|effect| match effect {
        Effect::TakeCredits(amount) => Some(*amount),
        Effect::Run(plan) => taken(&plan.if_successful),
        _ => None,
    })
}

/// How many credits are put on the card when it arrives.
fn load(def: &CardDef) -> u32 {
    let loads = def.abilities.iter().filter_map(|ability| match ability {
        Ability::When {
            triggers, effects, ..
        } if triggers
            .iter()
            .any(|t| matches!(t, Trigger::Installed | Trigger::Rezzed)) =>
        {
            Some(effects)
        }
        _ => None,
    });
    let credits = loads.flatten().map(|effect| match effect {
        Effect::Place(Counter::Credit, amount, Which::This) => amount.least(),
        _ => 0,
    });
    credits.sum()
}

/// What putting credits on a card is worth, given how they come off again.
/// `credits` counts the ones just added.
fn stored(def: &CardDef, credits: u32, added: u32) -> f32 {
    let trickle = def.abilities.iter().find_map(|ability| match ability {
        Ability::When {
            triggers, effects, ..
        } if triggers.contains(&Trigger::TurnBegan) => taken(effects),
        _ => None,
    });
    match trickle {
        // Only what is taken in the next few turns is any use.
        Some(each) => {
            let useful = (each as f32 * LONG - (credits - added) as f32).max(0.0);
            useful.min(added as f32) * 0.7
        }
        None => added as f32 * USEFUL_COUNTER,
    }
}

/// Whether the card gathers counters every turn.
fn grows(def: &CardDef) -> bool {
    def.abilities.iter().any(|ability| match ability {
        Ability::When {
            triggers,
            effects,
            limit: Limit::None,
            ..
        } => {
            triggers.contains(&Trigger::TurnBegan)
                && effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::Place(_, _, Which::This)))
        }
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use icebreach_engine::{Card, Game, cards};

    use super::*;
    use crate::decks::Matchup;

    /// What the card is worth played, and installed.
    fn weigh(card: &str) -> (f32, f32) {
        let (game, _) = Game::new(Matchup::STARTER.setup(1)).expect("the decks can be played");
        let def = cards::find(card).expect("a real card");
        let view = game.view(def.side);
        let scales = Scales::new(&view, def.side);
        (scales.playing(def), scales.installing(def))
    }

    #[test]
    fn events_that_pay_are_worth_what_they_leave() {
        let playing = |card| weigh(card).0;
        assert!((playing("sure_gamble") - 4.0).abs() < 0.01);
        assert!((playing("hedge_fund") - 4.0).abs() < 0.01);
        assert!((playing("government_subsidy") - 5.0).abs() < 0.01);
        assert!(
            playing("wildcat_strike") < 4.0,
            "the Corp picks the worse half"
        );
    }

    #[test]
    fn what_pays_over_time_is_worth_a_click_but_not_a_fortune() {
        for card in [
            "telework_contract",
            "red_team",
            "smartware_distributor",
            "pennyshaver",
            "verbal_plasticity",
            "docklands_pass",
            "nico_campaign",
            "regolith_mining_license",
        ] {
            let worth = weigh(card).1;
            assert!((1.0..12.0).contains(&worth), "{card} is worth {worth}");
        }
    }

    /// A card that installs itself from the heap must not be weighed for ever.
    #[test]
    fn a_card_can_bring_itself_back() {
        let (game, _) = Game::new(Matchup::STARTER.setup(1)).expect("the decks can be played");
        for side in [Side::Runner, Side::Corp] {
            let mut view = game.view(side);
            let id = view.own.identity.id;
            for def in cards::all().iter().filter(|def| def.side == side) {
                view.own.discard.push(Card { id, def });
            }
            let scales = Scales::new(&view, side);
            for def in cards::all().iter().filter(|def| def.side == side) {
                assert!(scales.having(def, None).is_finite(), "{}", def.id);
            }
        }
    }

    #[test]
    fn every_card_can_be_weighed() {
        for def in cards::all() {
            let (played, installed) = weigh(def.id);
            assert!(played.abs() < 40.0, "{} is worth {played}", def.id);
            assert!(installed.abs() < 40.0, "{} is worth {installed}", def.id);
        }
    }
    /// Cards that the scales see nothing in. Some are weighed where they are
    /// used, such as what starts a run. The rest are played only by chance.
    const WEIGHTLESS: [&str; 44] = [
        "alarm_clock",
        "anoetic_void",
        "arruaceiras_crew",
        "b_1001",
        "baker",
        "bass_ch1r180g4",
        "beatriz_friere_gonzalez",
        "beta_build",
        "cerebral_overwriter",
        "chromatophores",
        "clearinghouse",
        "devil_charm",
        "eru_ayase_pessoa",
        "flip_switch",
        "gachapon",
        "hype_machine",
        "idiosyncresis",
        "illumination",
        "increased_drop_rates",
        "jailbreak",
        "jeitinho",
        "knickknack_obrian",
        "la_costa_grid",
        "light_the_fire",
        "lucky_charm",
        "no_free_lunch",
        "paules_cafe",
        "penumbral_toolkit",
        "pivot",
        "privileged_access",
        "read_write_share",
        "ritual",
        "scapegoat",
        "self_modifying_code",
        "simulchip",
        "stargate",
        "stick_and_poke",
        "stoneship_chart_room",
        "svyatogor_excavator",
        "the_wizards_chest",
        "transfer_of_wealth",
        "ubiquitous_vig",
        "vladisibirsk_city_grid",
        "window_of_opportunity",
    ];

    /// A new card that is not worth anything to the computer should be noticed.
    #[test]
    fn cards_that_weigh_nothing_are_known() {
        let (game, _) = Game::new(Matchup::STARTER.setup(1)).expect("the decks can be played");
        let weightless = cards::all().iter().filter(|def| {
            let view = game.view(def.side);
            let scales = Scales::new(&view, def.side);
            let worth = match def.card_type {
                CardType::Event | CardType::Operation { .. } => scales.playing(def),
                CardType::Asset { .. }
                | CardType::Upgrade { .. }
                | CardType::Hardware { .. }
                | CardType::Resource
                | CardType::Program { .. }
                    if !def.is_icebreaker() =>
                {
                    scales.having(def, None)
                }
                _ => return false,
            };
            worth == 0.0
        });
        let mut weightless: Vec<&str> = weightless.map(|def| def.id).collect();
        weightless.sort_unstable();
        assert_eq!(weightless, WEIGHTLESS);
    }
}
