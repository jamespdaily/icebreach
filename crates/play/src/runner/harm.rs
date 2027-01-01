//! How bad it is for the Runner to let subroutines resolve.

use icebreach_engine::ability::{Amount, Duration, Filter, Forbidden};
use icebreach_engine::{Condition, Cost, DamageKind, Effect, InstalledView, Side, View};

use super::is_frozen;
use super::running::STOPPED;
use crate::reading;
use crate::tactics::{Tactic, bit};
use crate::worth::{self, CARD, CLICK, PROGRAM, TAG};

/// What it costs to let these subroutines fire.
pub(super) fn trouble<'a>(
    subroutines: impl Iterator<Item = &'a [Effect]>,
    view: &View,
    (credits, clicks): (u32, u32),
    inside: f32,
) -> f32 {
    let mut harm = Harm {
        view,
        ice: view.ice_here(),
        inside,
        frozen: is_frozen(view),
        now: Standing {
            credits,
            clicks,
            corp: view.opponent.credits,
            damage: 0,
            tags: view.tags,
        },
    };
    let cost: f32 = subroutines
        .map(|effects| harm.all(effects, Side::Corp))
        .sum();
    let damage = harm.now.damage;
    match view.own.hand.len().checked_sub(damage) {
        None => 1_000.0,
        Some(0 | 1) if damage > 0 => cost + 3.0,
        Some(_) => cost,
    }
}

/// What subroutines do to the Runner as they fire one after another.
pub(super) struct Harm<'a> {
    view: &'a View,
    ice: Option<&'a InstalledView>,
    /// What there is to gain from the run.
    inside: f32,
    /// Whether the Runner cannot spend credits.
    frozen: bool,
    now: Standing,
}

impl Harm<'_> {
    fn stopped(&self) -> f32 {
        self.inside + STOPPED
    }

    pub(super) fn all(&mut self, effects: &[Effect], by: Side) -> f32 {
        effects.iter().map(|effect| self.one(effect, by)).sum()
    }

    /// What some effects would cost, and how things would stand after them.
    fn would(&mut self, effects: &[Effect], by: Side) -> (f32, Standing) {
        let before = self.now;
        let cost = self.all(effects, by);
        (cost, std::mem::replace(&mut self.now, before))
    }

    pub(super) fn amount(&self, amount: Amount) -> u32 {
        reading::amount(self.view, amount, self.ice)
    }

    /// What an effect costs the Runner. `by` is whoever it is about.
    fn one(&mut self, effect: &Effect, by: Side) -> f32 {
        match effect {
            Effect::EndRun => self.stopped(),
            // There is no stealing anything after this.
            Effect::Forbid(Duration::Run, Forbidden::StealingAndTrashing) => self.inside,
            Effect::UnlessRunnerPays { costs, effects } => self.unless_paid(costs, effects),
            Effect::As(side, effects) => self.all(effects, *side),
            Effect::Pay { then, .. } => self.all(then, by),
            Effect::If {
                condition,
                then,
                otherwise,
            } => match self.holds(condition) {
                Some(true) => self.all(then, by),
                Some(false) => self.all(otherwise, by),
                None => (self.would(then, by).0 + self.would(otherwise, by).0) / 2.0,
            },
            Effect::Trace { then, .. } => self.would(then, by).0 * worth::TRACED,
            Effect::OneOf { by, options, .. } => {
                let options: Vec<_> = options
                    .iter()
                    .map(|option| self.would(&option.effects, *by))
                    .collect();
                let options = options.into_iter();
                let picked = match by {
                    Side::Corp => options.max_by(|(a, _), (b, _)| a.total_cmp(b)),
                    Side::Runner => options.min_by(|(a, _), (b, _)| a.total_cmp(b)),
                };
                let Some((cost, after)) = picked else {
                    return 0.0;
                };
                self.now = after;
                cost
            }
            Effect::LoseClicks(clicks) => {
                let lost = self.now.clicks.min(*clicks);
                self.now.clicks -= lost;
                lost as f32 * CLICK
            }
            Effect::LoseCredits(Side::Runner, amount) => {
                let lost = self.now.credits.min(self.amount(*amount));
                self.now.credits -= lost;
                lost as f32
            }
            Effect::Damage(kind, amount) => {
                let amount = self.amount(*amount);
                self.now.damage += amount as usize;
                let each = match kind {
                    DamageKind::Net | DamageKind::Meat => CARD,
                    DamageKind::Core => 6.0,
                };
                amount as f32 * each
            }
            Effect::GiveTags(amount) => {
                let amount = self.amount(*amount);
                self.now.tags += amount;
                amount as f32 * TAG
            }
            Effect::GainCredits(amount) => {
                let amount = self.amount(*amount);
                match by {
                    Side::Corp => {
                        self.now.corp += amount;
                        amount as f32 * 0.7
                    }
                    Side::Runner => {
                        self.now.credits += amount;
                        -(amount as f32)
                    }
                }
            }
            effect if reading::installs_inward(effect) => 5.0,
            Effect::MayRez(..) | Effect::ResolveSubroutine(_) => 3.0,
            effect if reading::advances(effect) => 1.5,
            effect => reading::trashes_from_rig(effect).map_or(0.0, |like| self.trashed(like)),
        }
    }

    /// What it costs to have a card like this trashed, if there is one.
    fn trashed(&self, like: &Filter) -> f32 {
        match like {
            _ if !reading::in_rig(self.view, like) => 0.0,
            Filter::Resource => PROGRAM / 2.0,
            _ => PROGRAM,
        }
    }

    /// Pays the least it can if that is better than what happens otherwise.
    fn unless_paid(&mut self, costs: &[Cost], otherwise: &[Effect]) -> f32 {
        let (harm, after) = self.would(otherwise, Side::Corp);
        let grip = self.view.own.hand.len();
        let price = |cost: &Cost| match cost {
            Cost::Credits(price) if *price > self.now.credits || self.frozen => None,
            Cost::Clicks(clicks) if *clicks > self.now.clicks => None,
            Cost::Suffer(_, damage) if grip <= self.now.damage + *damage as usize => None,
            Cost::Suffer(_, damage) => Some(*damage as f32 * CARD),
            Cost::JackOut => Some(self.stopped()),
            cost => Some(worth::price(*cost)),
        };
        let prices = costs.iter().filter_map(|cost| Some((price(cost)?, *cost)));
        let least = prices.min_by(|(a, _), (b, _)| a.total_cmp(b));
        let Some((price, cost)) = least.filter(|(price, _)| *price < harm) else {
            self.now = after;
            return harm;
        };
        match cost {
            Cost::Credits(paid) => self.now.credits -= paid,
            Cost::Clicks(paid) => self.now.clicks -= paid,
            _ => {}
        }
        price
    }

    /// Whether something is true by now, if anyone can tell.
    pub(super) fn holds(&self, condition: &Condition) -> Option<bool> {
        match condition {
            Condition::RunnerCreditsAtMost(most) => Some(self.now.credits <= *most),
            Condition::CorpCreditsAtLeast(least) => Some(self.now.corp >= *least),
            Condition::CorpRicher => Some(self.now.corp > self.now.credits),
            Condition::Tagged => Some(self.now.tags > 0),
            Condition::Untagged => Some(self.now.tags == 0),
            Condition::TagsAtLeast(least) => Some(self.now.tags >= *least),
            Condition::Counters(counter, least) => {
                self.ice.map(|ice| ice.counters[*counter] >= *least)
            }
            Condition::IsKind(kind) => self.ice.map(|ice| reading::is_kind(self.view, ice, *kind)),
            _ => reading::holds(self.view, condition),
        }
    }
}

/// What both players have left partway through.
#[derive(Clone, Copy)]
struct Standing {
    credits: u32,
    clicks: u32,
    /// The Corp's credits.
    corp: u32,
    damage: usize,
    tags: u32,
}

/// The subroutines that would still fire.
fn unbroken<'a>(view: &'a View, tactic: &Tactic) -> impl Iterator<Item = &'a [Effect]> {
    let breaks = tactic.breaks;
    let run = view.run.as_ref();
    let encounter = run.and_then(|run| run.encounter.as_ref()).into_iter();
    let subroutines = encounter.flat_map(|it| it.subroutines.iter().copied().zip(&it.broken));
    let subroutines = subroutines.enumerate();
    subroutines
        .filter(move |(index, (_, broken))| !**broken && breaks & bit(*index) == 0)
        .map(|(_, (effects, _))| effects)
}

/// Whether the ice being encountered is trouble enough to use up a card that
/// gets past it.
pub(super) fn worth_bypassing(view: &View, inside: f32) -> bool {
    best_tactic(view, inside).is_none_or(|(_, cost)| cost > 4.0)
}

/// The way to deal with the ice being encountered that costs least all told,
/// and what it costs. Being stopped costs whatever is `inside`.
pub(super) fn best_tactic(view: &View, inside: f32) -> Option<(Tactic, f32)> {
    Tactic::lightest(view, |tactic| {
        let credits = view.funds.saturating_sub(tactic.credits);
        let clicks = view.own.clicks.saturating_sub(tactic.clicks);
        let left = unbroken(view, tactic);
        tactic.credits as f32
            + tactic.clicks as f32 * CLICK
            + tactic.counters as f32 * 0.7
            // Mayfly is gone once it has been used.
            + if tactic.trashes { 3.0 } else { 0.0 }
            + trouble(left, view, (credits, clicks), inside)
    })
}

/// Whether what happens next cannot be known: the Corp picks, or it depends on
/// which card the damage hits.
pub(super) fn leaves_it_to_chance(view: &View, tactic: &Tactic) -> bool {
    unbroken(view, tactic).any(|effects| {
        effects.iter().any(|effect| {
            matches!(
                effect,
                Effect::EndRun | Effect::OneOf { .. } | Effect::Trace { .. }
            ) || reading::ends_run_if(effect).is_some_and(|condition| match condition {
                Condition::DamageTrashedOddCost => true,
                Condition::Threat(_) | Condition::CorpRicher => {
                    reading::holds(view, condition) == Some(true)
                }
                _ => false,
            })
        })
    })
}
