//! What can be done with a click, and why not.

use super::effects::Context;
use super::{Frame, Position};
use crate::ability::{Constant, Cost, Counter, Forbidden, Price, Users};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::refusal::{Often, Refusal, ensure};
use crate::server::Installed;
use crate::{Ability, Card, CardType, Choice, Event, ObjectId, Servers, Side, SpentOn};

impl Position {
    /// Every action the player can take now [5.2.6, 5.2.7].
    pub(super) fn actions(&self, side: Side) -> Vec<Choice> {
        let state = &self.state;
        let player = &state.players[side];
        let mut actions = vec![Choice::GainCredit, Choice::Draw];
        match side {
            Side::Runner => {
                let servers = state.affordable_runs(Servers::Any, 1);
                actions.extend(servers.into_iter().map(Choice::Run));
                if state.tags > 0 && player.credits >= TAG_ACTION_COST {
                    actions.push(Choice::RemoveTag);
                }
            }
            Side::Corp => {
                if player.clicks >= PURGE_CLICKS {
                    actions.push(Choice::Purge);
                }
                let cards = state.rig.iter().map(|installed| installed.card);
                let resources = cards.filter(|card| {
                    card.def.card_type == CardType::Resource
                        && self.check_trash_resource(*card).is_ok()
                });
                actions.extend(resources.map(|card| Choice::TrashResource(card.id)));
            }
        }
        let from_hand = player.hand.iter();
        actions.extend(from_hand.flat_map(|card| self.actions_on(*card, side)));
        for card in player.hand.iter().copied().chain(state.as_in_hand(side)) {
            if card.def.is_playable() {
                if self.can_play(card, 1) {
                    actions.push(Choice::Play(card.id));
                }
            } else {
                actions.extend(self.ways_to_install(card, Price::Full));
            }
        }
        let is_installed = |card: &Card| state.find_installed(card.id).is_some();
        let elsewhere = state.active_cards(side).filter(|card| !is_installed(card));
        actions.extend(elsewhere.flat_map(|card| self.actions_on(card, side)));
        let again = player.discard.iter().map(|discarded| discarded.card);
        let again = again.filter(|card| {
            let mut constants = card.def.constants();
            constants.any(|c| *c == Constant::PlayableFromDiscard) && self.can_play(*card, 1)
        });
        actions.extend(again.map(|card| Choice::Play(card.id)));
        for installed in [Side::Corp, Side::Runner]
            .into_iter()
            .flat_map(|owner| state.installed(owner))
        {
            let card = installed.card;
            if installed.is_faceup() && !state.is_blank(card.id) {
                actions.extend(self.actions_on(card, side));
            }
            if side == Side::Corp
                && card.def.side == side
                && self.check_advance().is_ok()
                && state.is_advanceable(card)
            {
                actions.push(Choice::Advance(card.id));
            }
        }
        actions
    }

    /// The actions on an active card, or one in hand, that a player can take
    /// with a click to spend.
    fn actions_on(&self, card: Card, side: Side) -> Vec<Choice> {
        let abilities = 0..card.def.abilities.len();
        let usable = abilities.filter(|it| self.check_action(card, side, *it) == Some(Ok(())));
        let card = card.id;
        let choices = usable.map(|ability| Choice::Use { card, ability });
        choices.collect()
    }

    /// Whether a player with a click to spend can take the action with this
    /// number on a card. Nothing if it is not one they may ever take from where
    /// the card is.
    pub(super) fn check_action(
        &self,
        card: Card,
        side: Side,
        index: usize,
    ) -> Option<Result<(), Refusal>> {
        let Ability::Action {
            costs,
            once_per_turn,
            users,
            only_if,
            from_hand,
            effects,
        } = &card.def.abilities[index]
        else {
            return None;
        };
        let may_use = match users {
            Users::Controller => card.def.side == side,
            Users::Opponent => card.def.side != side,
            Users::Either => true,
        };
        let player = &self.state.players[side];
        if !may_use || *from_hand != player.hand.contains(&card) {
            return None;
        }
        let check = || {
            if let Some(condition) = only_if {
                let holds = self.state.holds(condition, card.id);
                ensure(holds, Refusal::Only(condition))?;
            }
            let used = *once_per_turn && self.state.this_turn.used.contains(&(card.id, index));
            ensure(!used, Refusal::Used(Often::OncePerTurn))?;
            // Told together with the click for the action itself.
            let more = costs.iter().map(|cost| match cost {
                Cost::Clicks(clicks) => *clicks,
                _ => 0,
            });
            let (needs, has) = (1 + more.sum::<u32>(), player.clicks);
            ensure(needs <= has, Refusal::Clicks { needs, has })?;
            let context = Context::new(side, card);
            self.check_costs(costs, context)?;
            effects
                .iter()
                .try_for_each(|effect| self.check_target(effect, context))
        };
        Some(check())
    }

    /// Whether the Corp can spend a click to trash this resource.
    pub(super) fn check_trash_resource(&self, resource: Card) -> Result<(), Refusal> {
        ensure(self.state.tags > 0, Refusal::NotTagged)?;
        let player = &self.state.players[Side::Corp];
        let (needs, has) = (TAG_ACTION_COST, player.credits);
        ensure(needs <= has, Refusal::Credits { needs, has })?;
        let tax = self.state.trashing_tax(resource);
        ensure(
            tax <= player.hand.len(),
            Refusal::Cost(Cost::TrashFromHand(tax)),
        )
    }

    /// Whether the Corp can spend a click to advance a card that can be
    /// advanced.
    pub(super) fn check_advance(&self) -> Result<(), Refusal> {
        let (needs, has) = (1, self.state.players[Side::Corp].credits);
        ensure(needs <= has, Refusal::Credits { needs, has })
    }

    pub(super) fn can_play(&self, card: Card, clicks: u32) -> bool {
        self.check_play(card, clicks).is_ok()
    }

    /// Whether a card can be played now, by spending this many clicks on top of
    /// what it costs itself.
    pub(super) fn check_play(&self, card: Card, clicks: u32) -> Result<(), Refusal> {
        let state = &self.state;
        let side = card.def.side;
        let spared = u32::from(state.double_is_cheaper(card));
        for constant in card.def.constants() {
            match constant {
                Constant::PlayOnlyIf(condition) => {
                    ensure(state.holds(condition, card.id), Refusal::Only(condition))?;
                }
                Constant::PlayAlsoCosts(Cost::Clicks(more)) => {
                    let needs = clicks + more - spared;
                    let has = state.players[side].clicks;
                    ensure(needs <= has, Refusal::Clicks { needs, has })?;
                }
                Constant::PlayAlsoCosts(cost) => {
                    // The card itself is no longer in hand to pay with.
                    let hand = &state.players[side].hand;
                    let others = hand.iter().filter(|it| it.id != card.id).count();
                    let can_pay =
                        cost.cards_from_hand() <= others && state.can_pay(side, *cost, card.id);
                    ensure(can_pay, Refusal::Cost(*cost))?;
                }
                _ => {}
            }
        }
        let needs = state.play_cost(card);
        let has = state.funds(side, Spending::Playing(card));
        ensure(needs <= has, Refusal::Credits { needs, has })
    }

    /// Plays a card from hand or the discard pile.
    pub(super) fn play(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.state.put_into_play(side, id, events);
        let context = Context::new(side, card);
        let price = self.state.play_cost(card);
        let spared = u32::from(self.state.double_is_cheaper(card));
        self.frames.push(Frame::TrashPlayed { side, card });
        for ability in &card.def.abilities {
            if let Ability::Play(effects) = ability {
                self.resolve(context, effects);
            }
        }
        self.announce(Happening::Played(card));
        for constant in card.def.constants() {
            match constant {
                Constant::PlayAlsoCosts(Cost::Clicks(clicks)) => {
                    self.pay(Cost::Clicks(clicks - spared), context, events);
                }
                Constant::PlayAlsoCosts(cost) => self.pay(*cost, context, events),
                _ => {}
            }
        }
        if self.state.purses(side, Spending::Playing(card)).is_empty() {
            // Paid at once, in case the card locks the player's pool.
            self.state
                .spend_credits(side, price, SpentOn::Playing, events);
        } else {
            self.owe(side, price, Spending::Playing(card));
        }
    }

    /// Whether the Corp could score this agenda now, if it had the chance.
    pub(super) fn can_score(&self, agenda: &Installed) -> bool {
        self.check_score(agenda).is_ok()
    }

    pub(super) fn check_score(&self, agenda: &Installed) -> Result<(), Refusal> {
        let card = agenda.card;
        let needs = self.state.requirement(card).ok_or(Refusal::NotNow)?;
        let has = agenda.counters[Counter::Advancement];
        ensure(needs <= has, Refusal::Advancements { needs, has })?;
        let barred = self.state.is_forbidden(Forbidden::Scoring)
            || self.state.this_turn.unscorable.contains(&card.id);
        ensure(!barred, Refusal::Barred)?;
        for constant in card.def.constants() {
            if let Constant::ScoreOnlyIf(condition) = constant {
                let holds = self.state.holds(condition, card.id);
                ensure(holds, Refusal::Only(condition))?;
            }
        }
        self.check_costs(&scoring_costs(card), Context::new(Side::Corp, card))
    }

    /// Scores an agenda. If it was installed this turn, some of the Runner's
    /// cards go to the Corp's score area first.
    pub(super) fn score(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        // What scoring it cost may have led to another card taking its place.
        let Some(from) = self.state.whereabouts(id) else {
            return;
        };
        let fresh = self.installed_mut(id).installed_on == self.state.turn;
        if fresh {
            let burden = |card: &Card| {
                let mut constants = card.def.constants();
                constants.any(|constant| *constant == Constant::BurdensHaste)
            };
            let burdens = self.state.active_cards(Side::Runner).filter(burden);
            let burdens: Vec<ObjectId> = burdens.map(|card| card.id).collect();
            for burden in burdens {
                self.state.make_agenda(burden, Side::Corp, -1, events);
            }
        }
        let advanced =
            self.state.this_turn.history.iter().any(
                |happening| matches!(happening, Happening::Advanced { card, .. } if *card == id),
            );
        let (card, excess) = self.state.score(id, events);
        self.announce(Happening::Scored {
            card,
            from,
            fresh,
            advanced,
            excess,
        });
    }
}

/// Whatever scoring this agenda takes besides its counters.
pub(super) fn scoring_costs(agenda: Card) -> Vec<Cost> {
    let constants = agenda.def.constants();
    let costs = constants.filter_map(|constant| match constant {
        Constant::ScoringAlsoCosts(cost) => Some(*cost),
        _ => None,
    });
    costs.collect()
}

/// What either player's basic action about tags costs, on top of a click
/// [10.5.3, 10.5.4].
pub(super) const TAG_ACTION_COST: u32 = 2;

/// Clicks the Corp spends to purge virus counters [5.2.6h].
pub(super) const PURGE_CLICKS: u32 = 3;
