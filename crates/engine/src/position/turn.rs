//! The steps of a turn.

use super::{Frame, Pending, Position, WindowKind, is_same_action};
use crate::ability::Duration;
use crate::happening::Happening;
use crate::{Card, Choice, DecisionKind, Event, Side, WinReason};

impl Position {
    pub(super) fn turn_step(&mut self, side: Side, step: TurnStep, events: &mut Vec<Event>) {
        // Agendas are scored only in some windows of the Corp's own turn.
        let main = match side {
            Side::Corp => WindowKind::RezAndScore,
            Side::Runner => WindowKind::Rez,
        };
        let window = |kind| Frame::Window {
            priority: side,
            kind,
            passes: 0,
        };
        let (next, first) = match step {
            TurnStep::GainClicks => {
                self.state.begin_turn(side);
                let clicks = self.state.allotment(side);
                self.state.gain_clicks(side, clicks, events);
                (TurnStep::Begin, Some(window(main)))
            }
            TurnStep::Begin => {
                let turn = self.state.turn;
                events.push(Event::TurnBegan { side, turn });
                // Before anything can hear that the turn began [8.6.6c].
                let lingering: Vec<Card> = self.state.lingering().collect();
                for card in lingering.iter().filter(|card| card.def.side == side) {
                    self.state.trash_from_play(side, card.id, events);
                }
                let active: Vec<Card> = self.state.active_cards(side).collect();
                for card in active {
                    self.state.refill(card, events);
                }
                let pending = self.hear(Happening::TurnBegan(side));
                let next = match side {
                    Side::Corp => TurnStep::MandatoryDraw,
                    Side::Runner => TurnStep::BeforeAction,
                };
                (next, Some(Frame::Reaction(pending)))
            }
            TurnStep::MandatoryDraw => {
                self.state.draw(side, 1, events);
                (TurnStep::BeforeAction, None)
            }
            TurnStep::BeforeAction if self.state.this_turn.action_phase_over => {
                let left = self.state.players[side].clicks;
                self.state.lose_clicks(side, left, events);
                (TurnStep::ActionPhaseEnds, None)
            }
            TurnStep::BeforeAction => {
                self.state.this_turn.in_action_phase = true;
                (TurnStep::Action, Some(window(main)))
            }
            TurnStep::Action if self.state.players[side].clicks > 0 => {
                self.ask(side, DecisionKind::Action, self.actions(side));
                (TurnStep::AfterAction, None)
            }
            TurnStep::DifferentAction if self.state.this_turn.action_phase_over => {
                (TurnStep::BeforeAction, None)
            }
            TurnStep::DifferentAction => {
                self.state.gain_clicks(side, 1, events);
                let mut actions = self.actions(side);
                actions.retain(|action| {
                    let mut taken = self.state.this_turn.actions.iter();
                    taken.all(|taken| !is_same_action(*taken, *action))
                });
                if actions.is_empty() {
                    self.state.lose_clicks(side, 1, events);
                    (TurnStep::BeforeAction, None)
                } else {
                    self.ask(side, DecisionKind::Action, actions);
                    (TurnStep::AfterAction, None)
                }
            }
            TurnStep::AfterAction => {
                self.state.this_turn.finished_action = true;
                let taken = self.state.this_turn.actions.split_last();
                let times = taken.map_or(0, |(last, before)| {
                    1 + before.iter().filter(|b| is_same_action(**b, *last)).count()
                });
                let pending = self.hear(Happening::ActionTaken { side, times });
                (TurnStep::BeforeAction, Some(Frame::Reaction(pending)))
            }
            // Nothing is left to choose, but the turn does not slip away: once
            // it ends the opponent may act, and nothing can be taken back.
            TurnStep::Action => {
                self.ask(side, DecisionKind::EndTurn, vec![Choice::EndTurn]);
                (TurnStep::ActionPhaseEnds, None)
            }
            TurnStep::ActionPhaseEnds => {
                self.state.this_turn.in_action_phase = false;
                let pending = self.hear(Happening::ActionPhaseEnded(side));
                (TurnStep::Discard, Some(Frame::Reaction(pending)))
            }
            TurnStep::Discard if self.state.this_turn.skips_discard => {
                (TurnStep::AfterDiscard, None)
            }
            TurnStep::Discard => {
                let Ok(limit) = usize::try_from(self.state.maximum_hand_size(side)) else {
                    self.state
                        .end(side.opponent(), WinReason::Flatlined, events);
                    return;
                };
                let over = self.state.players[side].hand.len() > limit;
                let discard = over.then(|| Frame::DiscardDownTo {
                    side,
                    limit,
                    chosen: Vec::new(),
                });
                (TurnStep::AfterDiscard, discard)
            }
            TurnStep::AfterDiscard => {
                let window = window(WindowKind::Rez);
                (TurnStep::DiscardPhaseEnds, Some(window))
            }
            TurnStep::DiscardPhaseEnds => {
                let mut pending = self.hear(Happening::DiscardPhaseEnded(side));
                let promised = std::mem::take(&mut self.state.at_turn_end);
                pending.extend(promised.into_iter().map(Pending::promised));
                (TurnStep::End, Some(Frame::Reaction(pending)))
            }
            TurnStep::End => {
                self.state.expire(Duration::Turn);
                let turn = self.state.turn;
                events.push(Event::TurnEnded { side, turn });
                self.frames
                    .push(Frame::Turn(side.opponent(), TurnStep::GainClicks));
                return;
            }
        };
        self.frames.push(Frame::Turn(side, next));
        self.frames.extend(first);
    }

    /// Notes that the player with priority did something, so their opponent
    /// gets another chance to respond.
    pub(super) fn acted(&mut self) {
        if let Some(Frame::Window { passes, .. }) = self.frames.last_mut() {
            *passes = 0;
        }
    }
}

/// The steps of a turn [5.6, 5.7].
#[derive(Clone, Copy, Debug)]
pub(super) enum TurnStep {
    GainClicks,
    Begin,
    MandatoryDraw,
    /// The window before each action.
    BeforeAction,
    Action,
    /// An action more, unlike any other this turn.
    DifferentAction,
    AfterAction,
    ActionPhaseEnds,
    Discard,
    AfterDiscard,
    DiscardPhaseEnds,
    End,
}
