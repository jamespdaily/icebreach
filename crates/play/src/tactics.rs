//! The cheapest way past a piece of ice, worked out without trying it.
//!
//! [`crate::plan`] finds every way by playing them all, which is what a player
//! wants to choose from but far too slow for a computer player that thinks
//! about thousands of encounters.

use icebreach_engine::ability::{Condition, Limit, Which};
use icebreach_engine::{
    Ability, CardDef, Choice, Cost, Counter, Decision, DecisionKind, Effect, InstalledView,
    ObjectId, Subtype, View,
};

use crate::reading;

/// What to do about one piece of ice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tactic {
    /// Which subroutines to break, one bit each.
    pub breaks: u32,
    /// Credits it spends.
    pub credits: u32,
    /// Clicks it loses.
    pub clicks: u32,
    /// Virus counters it spends.
    pub virus: u32,
    /// Whether it uses an icebreaker that is trashed afterwards.
    pub trashes: bool,
    /// How many times to weaken the ice.
    weaken: u32,
    /// How many subroutines to break with a card on the ice.
    on_host: u32,
    /// How many times to use what the ice itself allows.
    on_ice: u32,
    /// The icebreaker, its abilities to break and get stronger, and how many
    /// times to do the second.
    breaker: Option<(ObjectId, usize, usize, u32)>,
    /// Whether that icebreaker only keeps the subroutines from ending the run.
    blunts: bool,
}

/// An icebreaker that works on the ice.
struct Breaker {
    card: ObjectId,
    strength: u32,
    breaks: usize,
    price: u32,
    /// Credits on top of the price for each subroutine.
    each: u32,
    up_to: u32,
    /// How many subroutines of this ice it can break in all.
    most: u32,
    trashes: bool,
    /// Whether it breaks nothing, but keeps subroutines from ending the run,
    /// all of them for the one price.
    blunts: bool,
    stronger: Vec<Stronger>,
}

/// An ability that makes an icebreaker stronger.
struct Stronger {
    ability: usize,
    by: u32,
    price: u32,
    /// Virus counters it takes each time.
    virus: u32,
    /// How many times it can be used.
    most: u32,
}

/// What there is to break ice with.
struct Tools {
    breakers: Vec<Breaker>,
    /// How much each virus counter weakens the ice, and how many there are.
    weaken: (u32, u32),
    /// Counters on cards the ice hosts.
    on_host: u32,
    /// What the ice itself takes to break subroutines, if it lets the Runner,
    /// and how many go at a time.
    on_ice: Option<(Cost, u32)>,
}

impl Tactic {
    /// The way to deal with the ice being encountered that weighs least, and
    /// what it weighs. Breaking nothing is always possible.
    pub fn lightest(view: &View, weigh: impl Fn(&Self) -> f32) -> Option<(Self, f32)> {
        let run = view.run.as_ref()?;
        let ice = view.ice_here()?;
        let encounter = run.encounter.as_ref()?;
        let broken = &encounter.broken;
        // The ones that do nothing but end the run.
        let only_end = encounter.subroutines.iter().enumerate();
        let only_end = only_end.filter(|(_, effects)| ***effects == [Effect::EndRun]);
        let only_end: u32 = only_end.map(|(index, _)| bit(index)).sum();
        let tools = Tools::of(view, ice, ice.card.known?.def);
        let credits = view.funds;
        let mut best = Self::default();
        let mut least = weigh(&best);
        let mut consider = |tactic: Self| {
            if tactic.credits <= credits {
                let weight = weigh(&tactic);
                if weight < least {
                    (best, least) = (tactic, weight);
                }
            }
        };
        let unbroken = broken.iter().zip(&encounter.subroutines).enumerate();
        let unbroken = unbroken.filter(|(_, (broken, _))| !**broken);
        let unbroken = unbroken.map(|(index, (_, effects))| (index, *effects));
        for breaks in ways_to_break(unbroken) {
            let count = breaks.count_ones();
            for on_host in 0..=count.min(tools.on_host) {
                let (clicks, price, most, at_once) = match tools.on_ice {
                    Some((Cost::LoseClicks(clicks), up_to)) => {
                        (clicks, 0, view.own.clicks / clicks.max(1), up_to)
                    }
                    Some((Cost::Credits(price), up_to)) => {
                        (0, price, credits / price.max(1), up_to)
                    }
                    _ => (0, 0, 0, 1),
                };
                for on_ice in 0..=most.min((count - on_host).div_ceil(at_once)) {
                    let tactic = Self {
                        breaks,
                        clicks: on_ice * clicks,
                        credits: on_ice * price,
                        on_host,
                        on_ice,
                        virus: on_host,
                        ..Self::default()
                    };
                    let left = (count - on_host).saturating_sub(on_ice * at_once);
                    if left == 0 {
                        consider(tactic);
                        continue;
                    }
                    let able = |breaker: &&Breaker| !breaker.blunts || breaks & !only_end == 0;
                    for breaker in tools.breakers.iter().filter(able) {
                        let strength = ice.strength.unwrap_or(0);
                        tools.with(breaker, strength, left, tactic, &mut consider);
                    }
                }
            }
        }
        Some((best, least))
    }

    /// The next choice that carries this out.
    pub fn next(&mut self, view: &View, decision: &Decision) -> Choice {
        let offered = |choice: &Choice| decision.options.contains(choice);
        let first = decision.options[0];
        let encounter = view.run.as_ref().and_then(|run| run.encounter.as_ref());
        let broken = encounter.map_or(&[][..], |encounter| &encounter.broken);
        match decision.kind {
            DecisionKind::Break => {
                let mut wanted = (0..broken.len()).filter(|index| self.breaks & bit(*index) != 0);
                let next = wanted.find(|index| offered(&Choice::Break(*index)));
                let next = next.map(Choice::Break);
                next.or(Some(Choice::Done).filter(offered)).unwrap_or(first)
            }
            DecisionKind::SplitPayment => {
                reading::most_from_card(&decision.options).unwrap_or(first)
            }
            _ => {
                let done =
                    |(index, broken): (usize, &bool)| *broken || self.breaks & bit(index) == 0;
                let wanted = if broken.iter().enumerate().all(done) {
                    None
                } else {
                    self.next_ability(view, &decision.options)
                };
                wanted.filter(offered).unwrap_or(Choice::Pass)
            }
        }
    }

    fn next_ability(&mut self, view: &View, options: &[Choice]) -> Option<Choice> {
        let using = |wanted: fn(&Effect) -> bool| {
            options.iter().copied().find(|choice| {
                let Choice::UsePaid { card, ability } = choice else {
                    return false;
                };
                let mut rig = view.rig.iter().filter_map(|card| card.card.known);
                let card = rig.find(|known| known.id == *card);
                let ability = card.and_then(|card| card.def.abilities.get(*ability));
                matches!(ability, Some(Ability::Paid { effects, .. }) if effects.iter().any(wanted))
            })
        };
        if self.weaken > 0 {
            self.weaken -= 1;
            return using(|effect| effect.weakens_ice().is_some());
        }
        if self.on_host > 0 {
            self.on_host -= 1;
            return using(|effect| matches!(effect, Effect::BreakOnHost));
        }
        if self.on_ice > 0 {
            self.on_ice -= 1;
            let ice = view.run.as_ref()?.ice?;
            let its_own =
                |choice: &&Choice| matches!(choice, Choice::UsePaid { card, .. } if *card == ice);
            return options.iter().find(its_own).copied();
        }
        let (card, breaks, stronger, times) = self.breaker.as_mut()?;
        let ability = if *times > 0 {
            *times -= 1;
            *stronger
        } else {
            if self.blunts {
                // Once is enough, though they are all still there.
                self.breaks = 0;
            }
            *breaks
        };
        Some(Choice::UsePaid {
            card: *card,
            ability,
        })
    }
}

impl Tools {
    fn of(view: &View, ice: &InstalledView, def: &CardDef) -> Self {
        let rig = || {
            let known = view.rig.iter();
            known.filter_map(|installed| Some((installed, installed.card.known?.def)))
        };
        let only_icebreakers = reading::only_icebreakers_break(view);
        // What is on the ice itself is no icebreaker either.
        let abilities = if ice.blank || only_icebreakers {
            &[]
        } else {
            &def.abilities[..]
        };
        let mut tools = Self {
            breakers: Vec::new(),
            weaken: (1, 0),
            on_host: 0,
            on_ice: abilities.iter().find_map(|ability| match ability {
                Ability::Paid { costs, effects, .. } => match (&costs[..], &effects[..]) {
                    ([cost], [Effect::Break { up_to, .. }]) => {
                        Some((*cost, u32::try_from(*up_to).ok()?))
                    }
                    _ => None,
                },
                _ => None,
            }),
        };
        let only = reading::only_broken_by(def);
        let limited = reading::breaks_limited_to_one_except(def).filter(|_| !ice.blank);
        let run = view.run.as_ref();
        let allowed = run
            .and_then(|run| run.encounter.as_ref()?.most_to_break)
            .map_or(u32::MAX, |most| u32::try_from(most).unwrap_or(u32::MAX));
        let silenced = |card: ObjectId| run.is_some_and(|run| run.cannot_break.contains(&card));
        let stealth = stealth_credits(view);
        let able = |card: ObjectId| !ice.unbreakable && !silenced(card);
        for (installed, card) in rig() {
            if !able(installed.card.id) || only_icebreakers && !card.is(Subtype::Icebreaker) {
                continue;
            }
            let mut breaks = None;
            let mut blunts = false;
            // How often it may be used on one piece of ice.
            let mut uses = u32::MAX;
            let mut stronger = Vec::new();
            for (index, ability) in card.abilities.iter().enumerate() {
                let Ability::Paid {
                    costs,
                    effects,
                    only_if,
                    limit,
                    cheaper,
                    ..
                } = ability
                else {
                    continue;
                };
                // What takes more than one thing is for the player to think of.
                let [cost] = &costs[..] else {
                    continue;
                };
                let closed = |condition| reading::holds(view, condition) == Some(false);
                let elsewhere = *only_if == Some(Condition::RunOnHostServer)
                    && !reading::is_run_past(view, installed);
                let empty = matches!(cost, Cost::Counters(counter, amount)
                    if installed.counters[*counter] < *amount)
                    || (*cost == Cost::TurnHostedDown
                        && !view
                            .hosted
                            .iter()
                            .any(|hosted| hosted.on == installed.card.id && !hosted.turned_down));
                if empty || elsewhere || only_if.as_ref().is_some_and(closed) {
                    continue;
                }
                let once = *limit != Limit::None;
                let less = cheaper.as_ref().filter(|(_, condition)| {
                    let holds = |condition| reading::holds(view, condition) == Some(true);
                    condition.as_ref().is_none_or(holds)
                });
                let less = less.map_or(0, |(by, _)| reading::amount(view, *by, Some(installed)));
                let price = match cost {
                    Cost::Credits(price) => price.saturating_sub(less),
                    _ => 0,
                };
                if let Some(kind) = reading::blunts(ability)
                    && reading::is_kind(view, ice, kind)
                {
                    breaks = Some((index, price, 0, u32::MAX));
                    blunts = true;
                }
                for effect in effects {
                    if let Some(by) = effect.strengthens() {
                        let virus = match cost {
                            Cost::Counters(Counter::Virus, virus) => *virus,
                            _ => 0,
                        };
                        let counters = installed.counters[Counter::Virus];
                        let most = counters.checked_div(virus).unwrap_or(u32::MAX);
                        stronger.push(Stronger {
                            ability: index,
                            by: reading::amount(view, by, Some(installed)),
                            price,
                            virus,
                            most: if once { most.min(1) } else { most },
                        });
                    }
                    // An icebreaker that weakens the ice for itself might as
                    // well be getting stronger.
                    if let (Cost::StealthCredits(price), Some((by, kind))) =
                        (cost, effect.weakens_ice())
                    {
                        if kind.is_none_or(|kind| reading::is_kind(view, ice, kind)) {
                            stronger.push(Stronger {
                                ability: index,
                                by: reading::amount(view, by, Some(installed)),
                                price: *price,
                                virus: 0,
                                most: stealth / price,
                            });
                        }
                    } else if let (Cost::Counters(Counter::Virus, _), Some((by, _))) =
                        (cost, effect.weakens_ice())
                    {
                        let counters = tools.weaken.1 + installed.counters[Counter::Virus];
                        tools.weaken = (reading::amount(view, by, Some(installed)), counters);
                    }
                    match effect {
                        Effect::Break { up_to, kind, each }
                            if only.is_none_or(|only| card.is(only))
                                && kind.is_none_or(|kind| reading::is_kind(view, ice, kind)) =>
                        {
                            let many = u32::try_from(*up_to).unwrap_or(u32::MAX);
                            breaks = Some((index, price, *each, many));
                            uses = if once { 1 } else { u32::MAX };
                        }
                        Effect::BreakOnHost
                            if only.is_none() && installed.host == Some(ice.card.id) =>
                        {
                            if matches!(cost, Cost::Credits(_)) {
                                breaks = Some((index, price, 0, 1));
                                uses = if once { 1 } else { u32::MAX };
                            } else {
                                tools.on_host += installed.counters[Counter::Virus];
                            }
                        }
                        _ => {}
                    }
                }
            }
            if let (Some((index, price, each, up_to)), Some(strength)) =
                (breaks, installed.strength)
            {
                let trashes_after = |effect: &Effect| matches!(effect, Effect::AfterRun(after) if after.contains(&Effect::Trash(Which::This)));
                let trashes = |ability: &Ability| {
                    matches!(ability, Ability::Paid { effects, .. }
                        if effects.iter().any(trashes_after))
                };
                tools.breakers.push(Breaker {
                    card: installed.card.id,
                    strength,
                    breaks: index,
                    price,
                    each,
                    up_to,
                    most: allowed.min(match limited {
                        Some(except) if !card.is(except) => 1,
                        _ => uses.saturating_mul(up_to),
                    }),
                    blunts,
                    trashes: card.abilities.iter().any(trashes),
                    stronger,
                });
            }
        }
        tools
    }

    /// Breaks what is `left` with one icebreaker, for every number of virus
    /// counters that might be spent to help it.
    fn with(
        &self,
        breaker: &Breaker,
        strength: u32,
        left: u32,
        tactic: Tactic,
        consider: &mut impl FnMut(Tactic),
    ) {
        if left > breaker.most {
            return;
        }
        let (by, counters) = self.weaken;
        for weaken in 0..=counters {
            let short = strength
                .saturating_sub(weaken * by)
                .saturating_sub(breaker.strength);
            let mut with = |ability, times, price, virus| {
                consider(Tactic {
                    credits: tactic.credits
                        + times * price
                        + left.div_ceil(breaker.up_to) * breaker.price
                        + left * breaker.each,
                    virus: tactic.virus + weaken + times * virus,
                    trashes: breaker.trashes,
                    blunts: breaker.blunts,
                    weaken,
                    breaker: Some((breaker.card, breaker.breaks, ability, times)),
                    ..tactic
                });
            };
            if short == 0 {
                with(breaker.breaks, 0, 0, 0);
            } else {
                for stronger in &breaker.stronger {
                    let times = short.div_ceil(stronger.by.max(1));
                    if stronger.by > 0 && times <= stronger.most {
                        with(stronger.ability, times, stronger.price, stronger.virus);
                    }
                }
            }
            if short == 0 {
                break;
            }
        }
    }
}

/// The bit that stands for a subroutine. Ice can gain any number of them, and
/// nobody breaks more than there are bits.
pub fn bit(index: usize) -> u32 {
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    1_u32.checked_shl(index).unwrap_or(0)
}

/// Every choice of subroutines to break, but for breaking none. Of those that
/// do the same it only ever takes the first few, because it makes no difference
/// which ones they are.
fn ways_to_break(subroutines: impl Iterator<Item = (usize, &'static [Effect])>) -> Vec<u32> {
    let mut groups: Vec<(&[Effect], Vec<u32>)> = Vec::new();
    for (index, effects) in subroutines {
        match groups.iter_mut().find(|(same, _)| *same == effects) {
            Some((_, bits)) => bits.push(bit(index)),
            None => groups.push((effects, vec![bit(index)])),
        }
    }
    let mut ways = vec![0];
    for (_, bits) in groups {
        let first: Vec<u32> = (0..=bits.len()).map(|n| bits[..n].iter().sum()).collect();
        let more = ways
            .iter()
            .flat_map(|way| first.iter().map(move |bits| way | bits));
        ways = more.collect();
    }
    ways.retain(|way| *way != 0);
    ways.sort_unstable();
    ways.dedup();
    ways
}

/// Credits the Runner can spend from cards with the stealth subtype.
pub fn stealth_credits(view: &View) -> u32 {
    let rig = view.rig.iter().filter(|installed| {
        let mut known = installed.card.known.into_iter();
        known.any(|card| card.def.is(Subtype::Stealth))
    });
    let rig = rig.map(|installed| installed.counters[Counter::Credit]);
    let played = view.play_area.iter();
    let played = played.filter(|played| played.card.def.is(Subtype::Stealth));
    rig.chain(played.map(|played| played.counters[Counter::Credit]))
        .sum()
}

#[cfg(test)]
mod tests {
    use icebreach_engine::{Event, Game, Side};

    use super::*;
    use crate::decks::Matchup;
    use crate::plan;
    use crate::scoreboard::Player;
    use crate::{Runner, Scripted};

    fn price(credits: u32, clicks: u32, virus: u32) -> f32 {
        credits as f32 + clicks as f32 * 1.5 + virus as f32 * 0.7
    }

    /// Breaks everything the way `tactic` says and returns what that cost.
    fn carry_out(game: &Game, mut tactic: Tactic) -> f32 {
        let mut game = game.clone();
        let money = |view: &View| {
            let virus = view.rig.iter().map(|card| card.counters[Counter::Virus]);
            let virus: u32 = virus.sum();
            (view.funds, view.own.clicks, virus)
        };
        let before = money(&game.view(Side::Runner));
        loop {
            let view = game.view(Side::Runner);
            let decision = game.decision().expect("the game goes on");
            let next = tactic.next(&view, decision);
            let encounter = view.run.as_ref().and_then(|run| run.encounter.as_ref());
            let broken = encounter.is_none_or(|encounter| encounter.broken.iter().all(|b| *b));
            if broken || next == Choice::Pass {
                assert!(broken, "{tactic:?} left something unbroken");
                let after = money(&view);
                return price(before.0 - after.0, before.1 - after.1, before.2 - after.2);
            }
            game.choose(next).expect("a tactic makes legal choices");
        }
    }

    #[test]
    fn it_is_as_cheap_as_trying_everything() {
        let (mut compared, mut dearer) = (0, 0);
        for seed in 1..=10 {
            let matchup = Matchup::ANARCH_AGAINST_WEYLAND;
            let (mut game, _) = Game::new(matchup.setup(seed)).expect("the decks can be played");
            let mut runner = Runner::default();
            while let Some(decision) = game.decision() {
                let view = game.view(Side::Runner);
                let run = view.run.as_ref();
                let fresh = run.and_then(|run| run.encounter.as_ref());
                let fresh = fresh.is_some_and(|encounter| !encounter.broken.contains(&true));
                if fresh && decision.side == Side::Runner && decision.kind == DecisionKind::Window {
                    let plans = plan::plans(&game).into_iter();
                    let whole = plans.filter(|plan| plan.broken.iter().all(|broken| *broken));
                    let cost = whole.map(|plan| price(plan.credits, plan.clicks, plan.virus));
                    let cheapest = cost.min_by(f32::total_cmp);
                    let all = (1 << plan::encountered(&game).len()) - 1;
                    let (tactic, weight) = Tactic::lightest(&view, |tactic| {
                        let left = if tactic.breaks == all { 0.0 } else { 1_000.0 };
                        left + price(tactic.credits, tactic.clicks, tactic.virus)
                    })
                    .expect("there is ice here");
                    if let Some(cheapest) = cheapest {
                        compared += 1;
                        // Two icebreakers sharing one piece of ice are the only
                        // thing it does not think of.
                        dearer += usize::from(weight > cheapest + 0.01);
                        assert!(
                            weight >= cheapest - 0.01,
                            "{tactic:?} is too good to be true"
                        );
                    }
                    if weight < 1_000.0 && tactic != Tactic::default() {
                        // The last thing it does may end the encounter at once.
                        let (left, clicks) =
                            (view.funds.saturating_sub(tactic.credits), view.own.clicks);
                        if left > 0 && clicks > tactic.clicks {
                            assert!((carry_out(&game, tactic) - weight).abs() < 0.01);
                        }
                    }
                }
                let choice = match decision.side {
                    Side::Corp => Scripted.answer(&game),
                    Side::Runner => runner.answer(&game),
                };
                let choice = choice.expect("a player answers its own decisions");
                for event in game.choose(choice).expect("players make legal choices") {
                    runner.saw(&event.seen_by(Side::Runner));
                }
            }
        }
        assert!(
            compared > 20 && dearer * 20 <= compared,
            "{dearer} of {compared}"
        );
    }

    #[test]
    fn nothing_but_icebreakers_is_counted_on_once_the_corp_forbids_it() {
        let mut view = crate::scenario::start().view(Side::Corp);
        let bran = |view: &View| {
            let mut ice = view.servers.iter().flat_map(|server| &server.ice);
            let is_bran = |ice: &&InstalledView| {
                let def = ice.card.known.map(|card| card.def.id);
                def == Some("bran_1_0")
            };
            let ice = *ice.find(is_bran).expect("it is rezzed");
            Tools::of(view, &ice, ice.card.known.expect("it is rezzed").def)
        };
        assert!(bran(&view).on_ice.is_some());
        let def = icebreach_engine::cards::find("next_activation_command");
        view.play_area.push(icebreach_engine::PlayedCard {
            card: icebreach_engine::Card {
                def: def.expect("it exists"),
                ..view.own.identity
            },
            counters: Default::default(),
            from_discard: false,
        });
        assert!(bran(&view).on_ice.is_none());
    }

    #[test]
    fn subroutines_that_do_the_same_are_not_told_apart() {
        static END: [Effect; 1] = [Effect::EndRun];
        static LOSE: [Effect; 1] = [Effect::LoseClicks(1)];
        let ways = |all: &[&'static [Effect]]| ways_to_break(all.iter().copied().enumerate());
        assert_eq!(ways(&[&END, &END]), [0b01, 0b11]);
        assert_eq!(ways(&[&LOSE, &END]), [0b01, 0b10, 0b11]);
        // Ice may gain more of them than there are bits.
        assert_eq!(ways(&[&END as &[_]; 40]).len(), 32);
    }

    /// Banner breaks nothing. Once it is used, what is left on the barrier no
    /// longer matters.
    #[test]
    fn a_barrier_can_be_passed_with_its_subroutines_unbroken() {
        let mut passed = 0;
        for seed in 1..=12 {
            let matchup = Matchup::LOUP_AGAINST_HAAS_BIOROID;
            let (mut game, _) = Game::new(matchup.setup(seed)).expect("the decks can be played");
            let mut runner = Runner::default();
            let mut used = false;
            while let Some(decision) = game.decision() {
                let side = decision.side;
                let choice = match side {
                    Side::Runner => runner.answer(&game),
                    Side::Corp => Scripted.answer(&game),
                };
                let choice = choice.expect("there is always an answer");
                let view = game.view(Side::Runner);
                if let (Side::Runner, Choice::UsePaid { card, .. }) = (side, choice) {
                    let mut rig = view.rig.iter().filter_map(|card| card.card.known);
                    let def = rig.find(|known| known.id == card).map(|known| known.def);
                    if def.is_some_and(|def| def.id == "banner") {
                        assert!(!used, "once is enough");
                        used = true;
                    }
                }
                let events = game.choose(choice).expect("the answer is legal");
                for event in &events {
                    match event {
                        Event::IcePassed { .. } if used => {
                            passed += 1;
                            used = false;
                        }
                        Event::RunEnded { .. } => used = false,
                        _ => {}
                    }
                    runner.saw(event);
                }
            }
        }
        assert!(passed > 0);
    }
}
