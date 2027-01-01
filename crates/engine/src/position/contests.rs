//! Traces and psi games, in which both sides bid, and picking one of several
//! effects.

use super::effects::Context;
use super::{Frame, Position};
use crate::ability::{Alternative, Condition};
use crate::ongoing::Spending;
use crate::{Choice, DecisionKind, Effect, Event, Side};

impl Position {
    /// Asks the next player for their bid.
    pub(super) fn psi_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        corp: Option<u32>,
        events: &mut Vec<Event>,
    ) {
        let side = match corp {
            None => Side::Corp,
            Some(_) => Side::Runner,
        };
        let most = self.state.funds(side, Spending::Other).min(HIGHEST_BID);
        if most == 0 {
            self.bid(context, effect, corp, 0, events);
            return;
        }
        self.frames.push(Frame::Psi {
            context,
            effect,
            corp,
        });
        let options = (0..=most).map(Choice::Bid).collect();
        self.ask_for(context.source, effect, side, DecisionKind::Bid, options);
    }

    /// Takes a bid. After the second, both are revealed and spent.
    pub(super) fn bid(
        &mut self,
        context: Context,
        effect: &'static Effect,
        corp: Option<u32>,
        credits: u32,
        events: &mut Vec<Event>,
    ) {
        let Effect::Psi { differ, same } = effect else {
            unreachable!("only this asks for bids, not {effect:?}");
        };
        let Some(corp) = corp else {
            self.frames.push(Frame::Psi {
                context,
                effect,
                corp: Some(credits),
            });
            return;
        };
        let runner = credits;
        events.push(Event::BidsRevealed { corp, runner });
        self.resolve(context, if corp == runner { same } else { differ });
        let runs_up = Context {
            side: Side::Runner,
            ..context
        };
        self.owe_for(runs_up, runner);
        self.owe(Side::Corp, corp, Spending::Other);
    }

    /// Asks the next player what they spend on a trace. Unlike bids, both can
    /// see what the other does [10.8].
    pub(super) fn trace_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        base: u32,
        strength: Option<u32>,
        events: &mut Vec<Event>,
    ) {
        let link = self.state.link();
        let (side, own, other) = match strength {
            None => (Side::Corp, base, link),
            Some(strength) => (Side::Runner, link, strength),
        };
        let most = self.state.funds(side, Spending::Other);
        if most == 0 {
            self.spend_on_trace(context, effect, base, strength, 0, events);
            return;
        }
        self.frames.push(Frame::Trace {
            context,
            effect,
            base,
            strength,
        });
        let options = (0..=most).map(Choice::Bid).collect();
        let kind = DecisionKind::Trace { own, other };
        self.ask_for(context.source, effect, side, kind, options);
    }

    /// Settles the trace strength, then whether it beats the link strength.
    pub(super) fn spend_on_trace(
        &mut self,
        context: Context,
        effect: &'static Effect,
        base: u32,
        strength: Option<u32>,
        credits: u32,
        events: &mut Vec<Event>,
    ) {
        let Effect::Trace { then, .. } = effect else {
            unreachable!("only this traces, not {effect:?}");
        };
        let Some(strength) = strength else {
            let strength = base + credits;
            events.push(Event::TraceSet { strength });
            self.frames.push(Frame::Trace {
                context,
                effect,
                base,
                strength: Some(strength),
            });
            self.owe(Side::Corp, credits, Spending::Other);
            return;
        };
        let link = self.state.link() + credits;
        events.push(Event::Traced { strength, link });
        if strength > link {
            self.resolve(context, then);
        }
        let runs_up = Context {
            side: Side::Runner,
            ..context
        };
        self.owe_for(runs_up, credits);
    }

    /// Asks someone to pick one more option, unless none would do anything.
    /// Those that begin with a price they cannot pay are left out.
    pub(super) fn one_of_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        taken: Vec<usize>,
    ) {
        let Effect::OneOf { by, times, options } = effect else {
            unreachable!("only this offers options, not {effect:?}");
        };
        let source = context.source;
        if taken.len() >= self.cards(*times, context) {
            return;
        }
        let open = (0..options.len())
            .filter(|index| !taken.contains(index) && self.is_open(&options[*index], context));
        let open: Vec<usize> = open.collect();
        let mut useful = open.iter().map(|index| &options[*index].effects);
        if useful.all(|effects| self.comes_to_nothing(effects, context)) {
            return;
        }
        if let [only] = open[..] {
            self.take_option(context, effect, taken, only);
            return;
        }
        let choices = open.into_iter().map(Choice::Option).collect();
        self.frames.push(Frame::OneOf {
            context,
            effect,
            taken,
        });
        self.ask_for(source, effect, *by, DecisionKind::Option, choices);
    }

    /// Whether an option can be picked now.
    pub(super) fn is_open(&self, option: &Alternative, context: Context) -> bool {
        let holds = |condition: &Condition| self.state.holds(condition, context.source.id);
        let affordable = match option.effects.first() {
            Some(Effect::Pay { costs, .. }) => self.can_pay_all(costs, context),
            Some(Effect::As(side, effects)) => match effects.first() {
                Some(Effect::Pay { costs, .. }) => {
                    let side = *side;
                    self.can_pay_all(costs, Context { side, ..context })
                }
                _ => true,
            },
            _ => true,
        };
        affordable && option.only_if.as_ref().is_none_or(holds)
    }

    pub(super) fn take_option(
        &mut self,
        context: Context,
        effect: &'static Effect,
        mut taken: Vec<usize>,
        index: usize,
    ) {
        let Effect::OneOf { options, .. } = effect else {
            unreachable!("only this offers options, not {effect:?}");
        };
        taken.push(index);
        // Choosing to do nothing is choosing to stop.
        if options[index].effects.is_empty() {
            return;
        }
        self.frames.push(Frame::OneOf {
            context,
            effect,
            taken,
        });
        self.resolve(context, &options[index].effects);
    }
}

/// The most either player can bid in a Psi Game [10.14.6b].
const HIGHEST_BID: u32 = 2;
