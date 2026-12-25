//! Why a player cannot use something, for those who ask. What is on offer goes
//! by the same checks.

use super::Position;
use super::effects::Context;
use crate::ability::{Constant, Price};
use crate::ongoing::Spending;
use crate::refusal::{Refusal, ensure};
use crate::run::Servers;
use crate::server::Installed;
use crate::{
    Ability, Card, CardType, Choice, Cost, DecisionKind, ObjectId, ServerId, Side, Subtype,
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
            let servers = self.state.servers_to_run(Servers::Any);
            ensure(servers.contains(&server), Refusal::Barred)?;
            let funds = self.state.funds(Side::Runner, Spending::Other);
            self.state.check_run_cost(server, 1, funds)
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
            let unoffered = || {
                let actions = self.actions(side);
                let may = choices.iter().any(|choice| actions.contains(choice));
                debug_assert!(may, "nothing is said against {choices:?}");
                Refusal::SameAction
            };
            let refusal = check().err();
            return refusal.or_else(|| (!self.offers(choices)).then(unoffered));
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
        if let Err(refusal) = self.check_installable(card) {
            return refusal;
        }
        if card.def.side == Side::Corp {
            return Refusal::NoServer;
        }
        let state = &self.state;
        let (memory, limit) = (card.def.memory(), state.memory_limit());
        if memory > limit {
            return Refusal::Memory {
                needs: memory,
                has: limit,
            };
        }
        if card.def.is(Subtype::Trojan) && state.servers.iter().all(|it| it.ice.is_empty()) {
            return Refusal::NoIce;
        }
        let needs = state.rig_cost(card);
        let has = state.funds(Side::Runner, Spending::Installing(card));
        if needs > has {
            return Refusal::Credits { needs, has };
        }
        // What would have to go to make room has the credits for it, or makes
        // it cheaper.
        Refusal::Memory {
            needs: memory,
            has: limit.saturating_sub(state.memory_used()),
        }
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
        if card.def.side != side {
            let trash = [Choice::TrashResource(card.id)];
            let is_resource = card.def.card_type == CardType::Resource;
            let refusal = is_resource
                .then(|| self.not_taking(side, &trash, || self.check_trash_resource(card)));
            return refusal.flatten().into_iter().collect();
        }
        let mut refusals = Vec::new();
        if card.def.is_advanceable() {
            let advance = [Choice::Advance(card.id)];
            refusals.extend(self.not_taking(side, &advance, || self.check_advance(card)));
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
        if let Err(refusal) = self.state.check_rezzable(card) {
            return refusal;
        }
        let mut constants = self.state.constants_of(card);
        let other_cost = constants.find_map(|constant| match constant {
            Constant::RezAlsoCosts(costs) => costs.first().copied(),
            _ => None,
        });
        let needs = self.state.rez_cost(card);
        let has = self.state.funds(Side::Corp, Spending::Rezzing(card));
        match other_cost {
            Some(cost) if needs <= has => Refusal::Cost(cost),
            _ => Refusal::Credits { needs, has },
        }
    }

    /// Why a player cannot take each of the actions on a card.
    fn not_acting_on(&self, card: Card, side: Side) -> Vec<Refusal> {
        let abilities = 0..card.def.abilities.len();
        let refusals = abilities.filter_map(|ability| {
            let checked = self.check_action(card, side, ability)?;
            let card = card.id;
            self.not_taking(side, &[Choice::Use { card, ability }], || checked)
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

    /// The credits or anything else that a player lacks to pay these costs.
    pub(super) fn check_costs(&self, costs: &[Cost], context: Context) -> Result<(), Refusal> {
        let Context { side, source, .. } = context;
        let state = &self.state;
        let player = &state.players[side];
        for cost in costs {
            match *cost {
                Cost::Credits(needs) => {
                    let user = state.find_installed(source.id).map(|it| it.card);
                    let has = state.funds(side, Spending::by(user));
                    ensure(needs <= has, Refusal::Credits { needs, has })?;
                }
                Cost::Clicks(needs) | Cost::LoseClicks(needs) => {
                    let has = player.clicks;
                    ensure(needs <= has, Refusal::Clicks { needs, has })?;
                }
                cost => ensure(state.can_pay(side, cost, source.id), Refusal::Cost(cost))?,
            }
        }
        // Several of them may take cards from the same hand.
        let cards = costs.iter().map(Cost::cards_from_hand).sum();
        ensure(
            cards <= player.hand.len(),
            Refusal::Cost(Cost::TrashFromHand(cards)),
        )
    }
}
