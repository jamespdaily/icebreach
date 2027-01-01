//! Damage and trashing that can still be prevented, and what comes of it.

use super::effects::Context;
use super::{Frame, Position, Threat};
use crate::ability::{Ability, Do, Preventable};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::{Card, Choice, Cost, DamageKind, DecisionKind, Effect, Event, ObjectId, Side, Waiting};

impl Position {
    /// Lets something happen once either player has had the chance to prevent
    /// it.
    pub(super) fn threaten(&mut self, threat: Threat) {
        self.frames.push(Frame::Threatened {
            threat,
            side: self.state.active,
            chances: 2,
            used: Vec::new(),
        });
    }

    /// Asks whether someone prevents what is about to happen, or carries it
    /// out if nobody will.
    pub(super) fn threat_step(
        &mut self,
        threat: Threat,
        side: Side,
        chances: u8,
        used: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        if matches!(threat, Threat::Damage { amount: 0, .. }) {
            return;
        }
        if chances == 0 {
            match threat {
                Threat::Damage {
                    context,
                    kind,
                    amount,
                    ..
                } => {
                    self.state.damage(context.side, kind, amount, events);
                    self.announce(Happening::DidDamage(context.side));
                }
                Threat::Ability { context, effects } => {
                    self.use_ability(context, effects, events);
                }
                Threat::Trace { context, effect } => {
                    let Effect::Trace { base, .. } = effect else {
                        unreachable!("only this traces, not {effect:?}");
                    };
                    self.frames.push(Frame::Trace {
                        context,
                        effect,
                        base: *base,
                        strength: None,
                    });
                }
                Threat::EndRun { .. } => self.corp_ends_the_run(events),
            }
            return;
        }
        let usable = self.state.active_cards(side);
        let usable = usable.filter(|card| !used.contains(&card.id));
        let usable = usable.filter(|card| self.way_to_prevent(threat, *card).is_some());
        let mut options: Vec<Choice> = usable.map(|card| Choice::Prevent(card.id)).collect();
        if options.is_empty() {
            self.frames.push(Frame::Threatened {
                threat,
                side: side.opponent(),
                chances: chances - 1,
                used,
            });
            return;
        }
        options.push(Choice::Pass);
        self.frames.push(Frame::Threatened {
            threat,
            side,
            chances,
            used,
        });
        match threat {
            Threat::Damage {
                context,
                effect,
                kind,
                amount,
            } => {
                let kind = DecisionKind::PreventDamage(kind, amount);
                self.ask_for(context.source, effect, side, kind, options);
            }
            Threat::Ability { context, effects } => {
                self.ask_to_prevent(side, context, effects, options);
            }
            Threat::Trace { context, effect } | Threat::EndRun { context, effect } => {
                self.ask_to_prevent(side, context, std::slice::from_ref(effect), options);
            }
        }
    }

    /// What it costs to prevent this with a card, if that can be done now.
    fn way_to_prevent(
        &self,
        threat: Threat,
        card: Card,
    ) -> Option<(&'static [Cost], &'static [Effect])> {
        let stops = |what: Preventable| match threat {
            Threat::Damage { kind, context, .. } => match what {
                Preventable::NetDamage => kind == DamageKind::Net,
                Preventable::OwnNetDamage => {
                    kind == DamageKind::Net && context.side == card.def.side
                }
                _ => false,
            },
            Threat::Ability { .. } => what == Preventable::WhenEncountered,
            Threat::Trace { .. } => what == Preventable::TraceStrength,
            Threat::EndRun { .. } => what == Preventable::EndingTheRun && self.state.run.is_some(),
        };
        let context = Context::new(card.def.side, card);
        card.def.abilities.iter().find_map(|ability| match ability {
            Ability::Prevents {
                what,
                costs,
                only_if,
                then,
            } if stops(*what)
                && only_if
                    .as_ref()
                    .is_none_or(|condition| self.state.holds(condition, card.id))
                && self.can_pay_all(costs, context) =>
            {
                Some((costs.as_slice(), then.as_slice()))
            }
            _ => None,
        })
    }

    /// Prevents some of what is about to happen with a card.
    pub(super) fn prevent(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let Some(&Frame::Threatened { threat, .. }) = self.frames.last() else {
            unreachable!("only a threat can be prevented");
        };
        let card = self.usable(id);
        let costs = self.way_to_prevent(threat, card);
        let (costs, then) = costs.expect("only cards that can prevent it are offered");
        match self.frames.last_mut() {
            Some(Frame::Threatened {
                threat: Threat::Damage { amount, .. },
                chances,
                used,
                ..
            }) => {
                if costs.is_empty() {
                    used.push(id);
                }
                *amount -= 1;
                *chances = 2;
            }
            _ => {
                self.frames.pop();
                if let Threat::Trace { context, effect } = threat {
                    self.frames.push(Frame::Trace {
                        context,
                        effect,
                        base: 0,
                        strength: None,
                    });
                }
            }
        }
        let side = card.def.side;
        self.note_use(card);
        events.push(Event::AbilityUsed { side, card });
        self.resolve(Context::new(side, card), then);
        self.pay_all(costs, Context::new(side, card), events);
    }

    fn ask_to_prevent(
        &mut self,
        side: Side,
        context: Context,
        effects: &'static [Effect],
        options: Vec<Choice>,
    ) {
        self.ask(side, DecisionKind::PreventAbility, options);
        if let Some(decision) = &mut self.decision {
            decision.waiting.push(Waiting {
                card: context.source,
                effects,
            });
        }
    }

    /// Asks the Runner which cards to save next, for as long as they can pay.
    pub(super) fn save_cards_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        saved: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        let Effect::TrashUnlessPaid(like, credits) = effect else {
            unreachable!("only this lets cards be saved, not {effect:?}");
        };
        let mut options: Vec<Choice> = Vec::new();
        if self.state.funds(Side::Runner, Spending::Other) >= *credits {
            let cards = like.among(&self.state.rig, self.state.turn);
            let unsaved = cards.filter(|card| !saved.contains(&card.id));
            options.extend(unsaved.map(|card| Choice::Target(card.id)));
        }
        if options.is_empty() {
            self.trash_unsaved(context, effect, &saved, events);
            return;
        }
        options.push(Choice::Done);
        self.frames.push(Frame::SaveCards {
            context,
            effect,
            saved,
        });
        let kind = DecisionKind::Target;
        self.ask_for(context.source, effect, Side::Runner, kind, options);
    }

    /// Trashes the cards the Runner did not save.
    pub(super) fn trash_unsaved(
        &mut self,
        context: Context,
        effect: &'static Effect,
        saved: &[ObjectId],
        events: &mut Vec<Event>,
    ) {
        let Effect::TrashUnlessPaid(like, _) = effect else {
            unreachable!("only this lets cards be saved, not {effect:?}");
        };
        let cards = like.among(&self.state.rig, self.state.turn);
        let doomed: Vec<ObjectId> = cards
            .map(|card| card.id)
            .filter(|id| !saved.contains(id))
            .collect();
        self.do_to(Do::Trash, &doomed, context, events);
    }
}
