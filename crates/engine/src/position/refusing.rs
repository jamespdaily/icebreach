//! Why a player cannot use something, for those who ask. What is on offer goes
//! by the same checks.

use super::effects::Context;
use super::{Position, TAG_ACTION_COST};
use crate::ability::{Constant, Price, Users};
use crate::ongoing::Spending;
use crate::refusal::Refusal;
use crate::run::Servers;
use crate::server::Installed;
use crate::{
    Ability, Card, CardType, Choice, Condition, Cost, DecisionKind, ObjectId, ServerId, Side,
    Subtype,
};

impl Position {
    /// Why this side cannot use a card they can see, for each thing they might
    /// have wanted to do with it, with the most telling first. Leaves out what
    /// they can do.
    pub fn refusals(&self, side: Side, id: ObjectId) -> Vec<Refusal> {
        let mut refusals = Vec::new();
        let hand = self.state.players[side].hand.iter().copied();
        let mut in_hand = hand.chain(self.state.as_in_hand(side));
        if let Some(card) = in_hand.find(|card| card.id == id) {
            refusals.extend(self.not_from_hand(card));
            refusals.extend(self.not_acting_on(card, side));
        } else if let Some(installed) = self.state.find_installed(id) {
            refusals.extend(self.not_with_installed(installed, side));
        } else if let Some(card) = self.state.active_cards(side).find(|card| card.id == id) {
            refusals.extend(self.not_acting_on(card, side));
            refusals.extend(self.not_paying_on(card, side));
        }
        refusals.sort_by_key(|refusal| std::cmp::Reverse(refusal.telling()));
        refusals
    }

    /// Why the Runner cannot run this server now, if they cannot.
    pub fn no_run_on(&self, server: ServerId) -> Option<Refusal> {
        let check = || {
            if !self.state.servers_to_run(Servers::Any).contains(&server) {
                return Err(Refusal::Barred);
            }
            let cost = self.state.cost_to_run(server);
            let has = self.state.funds(Side::Runner, Spending::Other);
            within(cost.credits, has, |needs, has| Refusal::Credits {
                needs,
                has,
            })?;
            let has = self.state.players[Side::Runner].clicks;
            within(cost.clicks + 1, has, |needs, has| Refusal::Clicks {
                needs,
                has,
            })
        };
        self.not_taking(Side::Runner, &[Choice::Run(server)], check)
    }

    /// Why a player cannot take an action, which is any of these choices. The
    /// check only has to hold for one who is about to act.
    fn not_taking(
        &self,
        side: Side,
        choices: &[Choice],
        check: impl FnOnce() -> Result<(), Refusal>,
    ) -> Option<Refusal> {
        let acting = self.decision.as_ref();
        let acting = acting.filter(|it| it.side == side && it.kind == DecisionKind::Action);
        if acting.is_some() {
            let same = || (!self.offers(choices)).then_some(Refusal::SameAction);
            return check().err().or_else(same);
        }
        let clicks = self.state.players[side].clicks;
        Some(match () {
            () if self.state.active != side => Refusal::NotYourTurn,
            () if self.state.run.is_some() => Refusal::RunInProgress,
            () if clicks == 0 => Refusal::Clicks { needs: 1, has: 0 },
            () => Refusal::NotNow,
        })
    }

    /// Whether any of these choices can be taken now.
    fn offers(&self, choices: &[Choice]) -> bool {
        let decision = self.decision.as_ref();
        decision.is_some_and(|it| choices.iter().any(|choice| it.options.contains(choice)))
    }

    fn not_from_hand(&self, card: Card) -> Option<Refusal> {
        let side = card.def.side;
        if card.def.is_playable() {
            let play = Choice::Play(card.id);
            return self.not_taking(side, &[play], || self.check_play(card, 1));
        }
        let ways = self.ways_to_install(card, Price::Full);
        self.not_taking(side, &ways, || match ways[..] {
            [] => Err(self.no_way_to_install(card)),
            _ => Ok(()),
        })
    }

    /// Why there is no way to install this card, if there is none.
    fn no_way_to_install(&self, card: Card) -> Refusal {
        let state = &self.state;
        let conditions = card.def.constants().filter_map(|constant| match constant {
            Constant::InstallOnlyIf(condition) => Some(condition),
            _ => None,
        });
        for condition in conditions {
            if !state.holds(condition, card.id) {
                return Refusal::Only(condition);
            }
        }
        if card.def.side == Side::Corp {
            return Refusal::NoServer;
        }
        let needs = card.def.memory();
        if needs > state.memory_limit() {
            let has = state.memory_limit();
            return Refusal::Memory { needs, has };
        }
        let mut ice = state.servers.iter().flat_map(|server| &server.ice);
        if card.def.is(Subtype::Trojan) && ice.next().is_none() {
            return Refusal::NoIce;
        }
        let needs = state.rig_cost(card);
        let has = state.funds(Side::Runner, Spending::Installing(card));
        if needs > has {
            return Refusal::Credits { needs, has };
        }
        // What would have to go to make room has the credits for it, or makes
        // it cheaper.
        let has = state.memory_limit().saturating_sub(state.memory_used());
        let needs = card.def.memory();
        Refusal::Memory { needs, has }
    }

    fn not_with_installed(&self, installed: &Installed, side: Side) -> Vec<Refusal> {
        let card = installed.card;
        let own = card.def.side == side;
        let mut refusals = Vec::new();
        if installed.is_faceup() && !self.state.is_blank(card.id) {
            refusals.extend(self.not_acting_on(card, side));
            if own {
                refusals.extend(self.not_paying_on(card, side));
            }
        } else if installed.is_faceup() && own {
            refusals.push(Refusal::Barred);
        }
        if side == Side::Corp {
            refusals.extend(self.not_as_corp(installed));
        }
        refusals
    }

    /// Why the Corp cannot rez, score, advance or trash this card.
    fn not_as_corp(&self, installed: &Installed) -> Vec<Refusal> {
        let side = Side::Corp;
        let card = installed.card;
        let mut refusals = Vec::new();
        let credits = self.state.players[side].credits;
        if card.def.side != side {
            if card.def.card_type == CardType::Resource {
                refusals.extend(
                    self.not_taking(side, &[Choice::TrashResource(card.id)], || {
                        if self.state.tags == 0 {
                            return Err(Refusal::NotTagged);
                        }
                        let too_dear = |needs, has| Refusal::Credits { needs, has };
                        within(TAG_ACTION_COST, credits, too_dear)?;
                        let tax = self.state.trashing_tax(card);
                        match tax <= self.state.players[side].hand.len() {
                            true => Ok(()),
                            false => Err(Refusal::Cost(Cost::TrashFromHand(tax))),
                        }
                    }),
                );
            }
            return refusals;
        }
        if card.def.is_advanceable() {
            let advance = [Choice::Advance(card.id)];
            refusals.extend(self.not_taking(side, &advance, || {
                if card.def.is_ice() && self.state.is_blank(card.id) {
                    return Err(Refusal::Barred);
                }
                let too_dear = |needs, has| Refusal::Credits { needs, has };
                within(1, credits, too_dear)
            }));
        }
        if matches!(card.def.card_type, CardType::Agenda { .. }) {
            if self.state.active == side && !self.offers(&[Choice::Score(card.id)]) {
                refusals.push(self.check_score(installed).err().unwrap_or(Refusal::NotNow));
            }
        } else if !installed.is_faceup() {
            refusals.extend(self.not_rezzing(card));
        }
        refusals
    }

    /// Why the Corp cannot rez this card.
    fn not_rezzing(&self, card: Card) -> Option<Refusal> {
        let ways = self.ways_to_rez(card, 0);
        if self.offers(&ways) {
            return None;
        }
        Some(match ways[..] {
            [] => self.no_way_to_rez(card),
            _ if card.def.is_ice() => Refusal::NotApproached,
            _ => Refusal::NotNow,
        })
    }

    /// Why there is no way to rez this card, if there is none.
    fn no_way_to_rez(&self, card: Card) -> Refusal {
        if self.state.unrezzable.contains(&card.id) {
            return Refusal::Barred;
        }
        let mut other_cost = None;
        for constant in self.state.constants_of(card) {
            match constant {
                Constant::RezOnlyIf(condition) if !self.state.holds(condition, card.id) => {
                    return Refusal::Only(condition);
                }
                Constant::RezAlsoCosts(costs) => other_cost = costs.first().copied(),
                _ => {}
            }
        }
        let needs = self.state.rez_cost(card);
        let has = self.state.funds(Side::Corp, Spending::Rezzing(card));
        let too_dear = Refusal::Credits { needs, has };
        other_cost
            .filter(|_| needs <= has)
            .map_or(too_dear, Refusal::Cost)
    }

    /// Why a player cannot take each of the actions on a card.
    fn not_acting_on(&self, card: Card, side: Side) -> Vec<Refusal> {
        let actions = self.actions_of(card, side);
        let refusals = actions.filter_map(|ability| {
            let choice = Choice::Use {
                card: card.id,
                ability,
            };
            self.not_taking(side, &[choice], || self.check_action(card, side, ability))
        });
        refusals.collect()
    }

    /// Why a player cannot use each of the paid abilities on a card of theirs.
    fn not_paying_on(&self, card: Card, side: Side) -> Vec<Refusal> {
        let abilities = 0..card.def.abilities.len();
        let refusals = abilities.filter_map(|index| match card.def.abilities[index] {
            Ability::TrashAccessed { .. } => Some(Refusal::NotAccessing),
            Ability::Prevents { .. } => Some(Refusal::NothingToPrevent),
            _ => self.check_paid(card, side, index)?.err(),
        });
        refusals.collect()
    }

    /// The actions on a card that this side may ever take from where it is.
    pub(super) fn actions_of(&self, card: Card, side: Side) -> impl Iterator<Item = usize> {
        let in_hand = self.state.players[side].hand.contains(&card);
        let abilities = card.def.abilities.iter().enumerate();
        let theirs = abilities.filter(move |(_, ability)| match ability {
            Ability::Action {
                users, from_hand, ..
            } => {
                let may_use = match users {
                    Users::Controller => card.def.side == side,
                    Users::Opponent => card.def.side != side,
                    Users::Either => true,
                };
                may_use && *from_hand == in_hand
            }
            _ => false,
        });
        theirs.map(|(index, _)| index)
    }

    /// The credits or anything else that a player lacks to pay these costs.
    pub(super) fn check_costs(&self, costs: &[Cost], context: Context) -> Result<(), Refusal> {
        let Context { side, source, .. } = context;
        let player = &self.state.players[side];
        let can_pay = |cost: &&Cost| self.state.can_pay(side, **cost, source.id);
        if let Some(cost) = costs.iter().find(|cost| !can_pay(cost)) {
            return Err(match *cost {
                Cost::Credits(needs) => Refusal::Credits {
                    needs,
                    has: self.state.funds(side, Spending::Using(source)),
                },
                Cost::Clicks(needs) | Cost::LoseClicks(needs) => Refusal::Clicks {
                    needs,
                    has: player.clicks,
                },
                cost => Refusal::Cost(cost),
            });
        }
        // Several of them may take cards from the same hand.
        let cards: usize = costs.iter().map(Cost::cards_from_hand).sum();
        if cards > player.hand.len() {
            return Err(Refusal::Cost(Cost::TrashFromHand(cards)));
        }
        Ok(())
    }
}

/// Refuses what costs more than there is.
pub(super) fn within(
    needs: u32,
    has: u32,
    refusal: impl FnOnce(u32, u32) -> Refusal,
) -> Result<(), Refusal> {
    if needs <= has {
        Ok(())
    } else {
        Err(refusal(needs, has))
    }
}

/// Refuses what is only possible while this is true.
pub(super) const fn only(holds: bool, condition: &'static Condition) -> Result<(), Refusal> {
    if holds {
        Ok(())
    } else {
        Err(Refusal::Only(condition))
    }
}
