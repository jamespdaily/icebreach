//! Paid abilities, and whether using one would do anything.

use super::effects::Context;
use super::picking::searches;
use super::{Pending, Position};
use crate::ability::{Ability, Forbidden, Limit, Timing, Zone};
use crate::refusal::{Often, Refusal, ensure};
use crate::server::Installed;
use crate::{Card, Choice, Cost, Effect, Event, ObjectId, Side};

impl Position {
    pub(super) fn can_pay_all(&self, costs: &[Cost], context: Context) -> bool {
        self.check_costs(costs, context).is_ok()
    }

    /// Whether an ability that may be declined would do nothing at all, so
    /// that nobody need be asked about it.
    pub(super) fn is_pointless(&self, pending: &Pending) -> bool {
        pending.optional && self.comes_to_nothing(pending.effects, pending.context)
    }

    pub(super) fn comes_to_nothing(&self, effects: &[Effect], context: Context) -> bool {
        effects
            .iter()
            .all(|effect| self.does_nothing(effect, context))
    }

    fn does_nothing(&self, effect: &Effect, context: Context) -> bool {
        match effect {
            Effect::Pay { costs, then } => {
                // With nothing after them, the costs are the point.
                !self.can_pay_all(costs, context)
                    || (!then.is_empty() && self.comes_to_nothing(then, context))
            }
            Effect::Pick(pick) => self.to_pick_from(pick, context).is_empty(),
            // Nobody knows before they search.
            Effect::Install(install) if install.from.contains(&Zone::DeckJustBelow) => {
                let cause = context.cause;
                let cause = cause.and_then(|id| self.state.in_hand_or_discard(id));
                cause.is_none_or(|cause| cause.def.cost == 0)
            }
            Effect::Install(install) => {
                !searches(&install.from) && self.installs(install, context).is_empty()
            }
            Effect::GainCredits(amount) => self.amount(*amount, context) == 0,
            Effect::RemoveTags(_) => self.state.tags == 0,
            Effect::If {
                condition,
                then,
                otherwise,
            } => {
                let holds = self.state.holds(condition, context.source.id);
                self.comes_to_nothing(if holds { then } else { otherwise }, context)
            }
            Effect::OneOf { options, .. } => options.iter().all(|option| {
                !self.is_open(option, context) || self.comes_to_nothing(&option.effects, context)
            }),
            Effect::IfIt(like, then) => {
                !self.it_fits(like, context) || self.comes_to_nothing(then, context)
            }
            Effect::HostFromHq => self.state.players[Side::Corp].hand.is_empty(),
            Effect::HostFromTop => self.state.players[context.side].deck.is_empty(),
            Effect::MoveToAnotherRoot => self.state.other_roots(context.source).is_empty(),
            Effect::MoveToOutermost => !self.can_move_out(context.source.id),
            Effect::EncounterAgain => self.state.run.is_none(),
            Effect::Rez(which) => {
                let card = self.which(*which, context);
                let card = card.and_then(|id| self.state.find_installed(id));
                card.is_none_or(Installed::is_faceup)
            }
            _ => false,
        }
    }

    /// Paid abilities a player can use now. Those that need an encounter are
    /// the Runner's, even on ice.
    pub(super) fn paid_options(&self, side: Side) -> Vec<Choice> {
        let state = &self.state;
        let ice = state.encountered().filter(|_| side == Side::Runner);
        let ice = ice.filter(|ice| !state.is_blank(ice.id));
        let mut options = Vec::new();
        let played = state.play_area.iter().map(|played| played.card);
        let played = played.filter(|card| card.def.side == side);
        let barred = |card: &Card| {
            let mut forbidden = state.forbidden.iter();
            let on_ice = card.def.is_ice() && side == Side::Runner;
            on_ice
                && forbidden.any(|(_, what)| match what {
                    Forbidden::PayingIce(subtype) => card.def.is(*subtype),
                    _ => false,
                })
        };
        let cards = state.active_cards(side).chain(ice).chain(played);
        for card in cards.filter(|card| !barred(card)) {
            for ability in 0..card.def.abilities.len() {
                if self.check_paid(card, side, ability) == Some(Ok(())) {
                    let card = card.id;
                    options.push(Choice::UsePaid { card, ability });
                }
            }
        }
        options
    }

    /// Whether a player can use this ability of a card now. Nothing if it is no
    /// paid ability of theirs.
    pub(super) fn check_paid(
        &self,
        card: Card,
        side: Side,
        index: usize,
    ) -> Option<Result<(), Refusal>> {
        let Ability::Paid {
            costs,
            cheaper,
            timing,
            only_if,
            limit,
            effects,
        } = &card.def.abilities[index]
        else {
            return None;
        };
        if *timing == Timing::Anytime && card.def.side != side {
            return None;
        }
        let state = &self.state;
        let context = Context::new(side, card);
        let check = || {
            self.check_time(*timing, card, side, effects)?;
            if let Some(condition) = only_if {
                ensure(state.holds(condition, card.id), Refusal::Only(condition))?;
            }
            let key = (card.id, index);
            let limit = match limit {
                Limit::OncePerTurn => Some((&state.this_turn.used, Often::OncePerTurn)),
                Limit::OncePerRun => Some((&state.used_this_run, Often::OncePerRun)),
                Limit::OncePerEncounter => {
                    Some((&state.used_this_encounter, Often::OncePerEncounter))
                }
                Limit::None | Limit::FirstEachTurn | Limit::FirstEachRun => None,
            };
            if let Some((used, often)) = limit {
                ensure(!used.contains(&key), Refusal::Used(often))?;
            }
            // The program trashed to pay may be the one to install.
            let trades = costs.contains(&Cost::TrashProgram);
            if !effects.is_empty() && !trades && self.comes_to_nothing(effects, context) {
                return Err(Refusal::NothingToDo);
            }
            self.check_costs(&state.discounted(costs, cheaper.as_ref(), card.id), context)?;
            let mut effects = effects.iter().filter(|_| !trades);
            effects.try_for_each(|effect| self.check_target(effect, context))
        };
        Some(check())
    }

    pub(super) fn use_paid(
        &mut self,
        side: Side,
        id: ObjectId,
        index: usize,
        events: &mut Vec<Event>,
    ) {
        let source = self.usable(id);
        let Ability::Paid {
            costs,
            cheaper,
            limit,
            effects,
            ..
        } = &source.def.abilities[index]
        else {
            unreachable!("only paid abilities are offered");
        };
        let costs = self.state.discounted(costs, cheaper.as_ref(), id);
        match limit {
            Limit::OncePerTurn => self.state.this_turn.used.push((id, index)),
            Limit::OncePerRun => self.state.used_this_run.push((id, index)),
            Limit::OncePerEncounter => self.state.used_this_encounter.push((id, index)),
            Limit::None | Limit::FirstEachTurn | Limit::FirstEachRun => {}
        }
        let context = Context::new(side, source);
        self.note_use(source);
        self.use_ability(context, effects, events);
        // Cards on one that is trashed to pay for this wait for the ability to
        // deal with them [9.5.5].
        if effects.contains(&Effect::ShuffleHostedIn) {
            self.state.set_aside_from = Some(id);
        }
        self.pay_all(&costs, context, events);
    }
}
