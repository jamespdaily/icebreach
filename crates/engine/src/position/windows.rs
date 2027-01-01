//! Windows in which either side can rez and use cards, and abilities that wait to
//! be resolved.

use super::effects::Context;
use super::{Frame, Pending, Position, Threat, WindowKind};
use crate::ability::{Constant, Cost};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::{Card, Choice, Decision, DecisionKind, Event, ObjectId, Side, Waiting};

impl Position {
    /// Offers the player with priority what they can do, or passes for them if
    /// there is nothing.
    pub(super) fn window_step(&mut self, priority: Side, kind: WindowKind, passes: u8) {
        if passes == 2 {
            return;
        }
        let options = self.window_options(priority, kind);
        self.frames.push(Frame::Window {
            priority,
            kind,
            passes,
        });
        if options.is_empty() {
            self.pass_priority();
        } else {
            let options = [Choice::Pass].into_iter().chain(options).collect();
            self.ask(priority, DecisionKind::Window, options);
        }
    }

    fn window_options(&self, side: Side, kind: WindowKind) -> Vec<Choice> {
        let mut options = self.paid_options(side);
        if side == Side::Runner || kind == WindowKind::Encounter {
            return options;
        }
        let approached = match (&self.state.run, kind) {
            (Some(run), WindowKind::RezIce) => run.ice,
            _ => None,
        };
        let may_score = kind == WindowKind::RezAndScore;
        for installed in self.state.installed(side) {
            let Card { id, def } = installed.card;
            if def.is_agenda() {
                if may_score && self.can_score(installed) {
                    options.push(Choice::Score(id));
                }
            } else if !installed.is_faceup()
                && (def.rezzes_in_a_window()
                    || approached == Some(id)
                    || self.rezzes_like_others(installed.card))
            {
                options.extend(self.ways_to_rez(installed.card, 0));
            }
        }
        options
    }

    /// Whether this is ice that can be rezzed at any time during the run in
    /// progress.
    fn rezzes_like_others(&self, card: Card) -> bool {
        let mut constants = card.def.constants();
        let attacked = self.state.run.as_ref().map(|run| run.server);
        attacked.is_some()
            && constants.any(|constant| *constant == Constant::RezzedLikeOthers)
            && self.state.whereabouts(card.id) == attacked
    }

    /// Every way the Corp could pay to rez a card for so many credits less.
    pub(super) fn ways_to_rez(&self, card: Card, less: u32) -> Vec<Choice> {
        let side = Side::Corp;
        if self.state.check_rezzable(card).is_err() {
            return Vec::new();
        }
        let price = self.state.rez_cost(card).saturating_sub(less);
        let funds = self.state.funds(side, Spending::Rezzing(card));
        let can_pay = |cost: Cost| self.state.can_pay(side, cost, card.id);
        let mut plain = price <= funds;
        let mut ways = Vec::new();
        for constant in self.state.constants_of(card) {
            match constant {
                Constant::RezAlsoCosts(costs) => {
                    let costs = costs
                        .iter()
                        .filter(|cost| price <= funds && can_pay(**cost));
                    ways.extend(costs);
                    plain = false;
                }
                Constant::RezForLess(cost, less) => {
                    ways.extend((price <= funds + less && can_pay(*cost)).then_some(cost));
                }
                _ => {}
            }
        }
        let card = card.id;
        let ways = ways.into_iter().map(|&cost| Choice::RezWith { card, cost });
        let plain = plain.then_some(Choice::Rez(card));
        plain.into_iter().chain(ways).collect()
    }

    /// Charges for rezzing a card, then turns it face up.
    pub(super) fn begin_rez(&mut self, id: ObjectId, with: Option<Cost>, events: &mut Vec<Event>) {
        let mut allowance = 0;
        if let Some(Frame::MayRez(less)) = self.frames.last() {
            allowance = *less;
            self.frames.pop();
        }
        self.acted();
        let card = self.installed_mut(id).card;
        let less = card.def.constants().find_map(|constant| match constant {
            Constant::RezForLess(cost, less) if Some(*cost) == with => Some(*less),
            _ => None,
        });
        let less = less.unwrap_or(0).saturating_add(allowance);
        let price = self.state.rez_cost(card).saturating_sub(less);
        self.frames.push(Frame::Rez(id));
        self.owe(Side::Corp, price, Spending::Rezzing(card));
        if let Some(cost) = with {
            self.pay(cost, Context::new(Side::Corp, card), events);
        }
    }

    pub(super) fn rez(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        self.state.rez(id, events);
        let card = self.installed_mut(id).card;
        // The server being run on is gone if its last card was just stolen.
        let run_here = self.state.run.as_ref().is_some_and(|run| {
            let mut servers = self.state.servers.iter();
            servers.any(|server| {
                server.id == run.server && server.ice.iter().any(|ice| ice.card.id == id)
            })
        });
        let during = self.state.run.as_ref().map(|run| run.server);
        self.announce(Happening::Rezzed {
            card,
            run_here,
            during,
        });
    }

    pub(super) fn pass_priority(&mut self) {
        match self.frames.last_mut() {
            Some(Frame::Window {
                priority, passes, ..
            }) => {
                *priority = priority.opponent();
                *passes += 1;
            }
            other => unreachable!("priority is passed in a window, not {other:?}"),
        }
    }

    /// Resolves the active player's abilities, then their opponent's.
    ///
    /// Those that would do nothing are passed over, but stay: something else
    /// that happens here may give them something to do.
    pub(super) fn reaction_step(&mut self, mut pending: Vec<Pending>, events: &mut Vec<Event>) {
        pending.retain(|it| !it.needs_card || self.state.is_active(it.context.source));
        let active = self.state.active;
        let useful: Vec<Pending> = pending
            .iter()
            .filter(|pending| !self.is_pointless(pending))
            .copied()
            .collect();
        let Some(side) = [active, active.opponent()]
            .into_iter()
            .find(|side| useful.iter().any(|p| p.context.side == *side))
        else {
            return;
        };
        let mut theirs = useful;
        theirs.retain(|pending| pending.context.side == side);
        self.frames.push(Frame::Reaction(pending));
        if let [only] = theirs[..]
            && !only.optional
        {
            self.resolve_pending(only.context.source.id, events);
            return;
        }
        // A card with two abilities waiting is asked about one at a time.
        let all_optional = theirs.iter().all(|pending| pending.optional);
        let mut sources = Vec::new();
        theirs.retain(|pending| {
            let source = pending.context.source.id;
            let first = !sources.contains(&source);
            sources.push(source);
            first
        });
        let mut options: Vec<Choice> = theirs
            .iter()
            .map(|pending| Choice::Trigger(pending.context.source.id))
            .collect();
        if all_optional {
            options.push(Choice::Pass);
        }
        self.decision = Some(Decision {
            side,
            kind: DecisionKind::Trigger,
            options,
            asked_by: None,
            paying: None,
            waiting: theirs
                .iter()
                .map(|pending| Waiting {
                    card: pending.context.source,
                    effects: pending.effects,
                })
                .collect(),
        });
    }

    /// Declines the next ability of each card that a player was offered.
    pub(super) fn decline(&mut self, side: Side) {
        let pending = self.reaction().clone();
        let mut sources = Vec::new();
        let kept = pending.into_iter().filter(|pending| {
            let source = pending.context.source.id;
            let offered = pending.context.side == side
                && !sources.contains(&source)
                && !self.is_pointless(pending);
            if offered {
                sources.push(source);
            }
            !offered
        });
        *self.reaction_mut() = kept.collect();
    }

    fn reaction(&self) -> &Vec<Pending> {
        match self.frames.last() {
            Some(Frame::Reaction(pending)) => pending,
            other => unreachable!("abilities resolve in a reaction window, not {other:?}"),
        }
    }

    fn reaction_mut(&mut self) -> &mut Vec<Pending> {
        match self.frames.last_mut() {
            Some(Frame::Reaction(pending)) => pending,
            other => unreachable!("abilities resolve in a reaction window, not {other:?}"),
        }
    }

    pub(super) fn resolve_pending(&mut self, source: ObjectId, events: &mut Vec<Event>) {
        let mut pending = self.reaction().iter();
        let index = pending
            .position(|p| p.context.source.id == source && !self.is_pointless(p))
            .expect("only pending abilities are offered");
        let Pending {
            context,
            once,
            on_encounter,
            effects,
            optional,
            needs_card: _,
        } = self.reaction_mut().remove(index);
        if let Some(ability) = once {
            self.state.this_turn.used.push((source, ability));
        }
        // Something mandatory is not used, but happens [9.1.6].
        if optional {
            self.note_use(context.source);
        }
        if on_encounter {
            self.threaten(Threat::Ability { context, effects });
        } else {
            self.use_ability(context, effects, events);
        }
    }

    /// Lets abilities hear that an installed card was used, if there is a run.
    pub(super) fn note_use(&mut self, card: Card) {
        if self.state.run.is_some() && self.state.find_installed(card.id).is_some() {
            self.announce(Happening::UsedInRun(card));
        }
    }
}
