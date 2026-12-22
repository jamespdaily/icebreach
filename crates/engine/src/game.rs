use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::state::{MAXIMUM_HAND_SIZE, STARTING_HAND, State};
use crate::{Effect, Event, ObjectId, Outcome, RULES_VERSION, Setup, SetupError, Side, View};

/// A game in progress or finished.
#[derive(Clone, Debug)]
pub struct Game {
    setup: Setup,
    choices: Vec<Choice>,
    position: Position,
    /// Earlier positions that may still be returned to.
    undo: Vec<Position>,
}

/// Everything that changes as the game goes on.
#[derive(Clone, Debug)]
struct Position {
    state: State,
    /// What is left to do, most urgent last. Work pushed while resolving
    /// something finishes before the rest of it [9.1.2a].
    frames: Vec<Frame>,
    decision: Option<Decision>,
}

#[derive(Clone, Debug)]
enum Frame {
    OfferMulligan(Side),
    Turn(Side, TurnStep),
    DiscardDownTo {
        side: Side,
        limit: usize,
        chosen: Vec<ObjectId>,
    },
    Resolve {
        side: Side,
        effects: &'static [Effect],
    },
    TrashPlayed {
        side: Side,
        card: ObjectId,
    },
}

/// The steps of a turn [5.6, 5.7].
#[derive(Clone, Copy, Debug)]
enum TurnStep {
    GainClicks,
    Begin,
    MandatoryDraw,
    Actions,
    Discard,
    End,
}

/// A point where the game waits for a player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    /// Who must choose.
    pub side: Side,
    /// What they are choosing.
    pub kind: DecisionKind,
    /// Every legal answer. Never empty.
    pub options: Vec<Choice>,
}

/// The kinds of decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionKind {
    /// Keep the starting hand or draw another.
    Mulligan,
    /// Spend a click on an action.
    Action,
    /// Pick a card to discard. Asked once per card.
    Discard,
}

/// An answer to a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Choice {
    /// Keep the starting hand.
    Keep,
    /// Replace the starting hand.
    Mulligan,
    /// Action: gain 1 credit.
    GainCredit,
    /// Action: draw 1 card.
    Draw,
    /// Action: play this card from hand.
    Play(ObjectId),
    /// Discard this card from hand.
    Discard(ObjectId),
}

/// The choice was not among the options, or the game is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("{0:?} is not a legal choice now")]
pub struct IllegalChoice(pub Choice);

/// A whole game, small enough to save or attach to a bug report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replay {
    /// The rules version the game was played under.
    pub rules: String,
    /// How the game started.
    pub setup: Setup,
    /// Every choice made, by both players.
    pub choices: Vec<Choice>,
}

/// Why a replay could not be loaded.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ReplayError {
    /// It was played under other rules, so it could play out differently.
    #[error("the replay uses rules {0}, and this engine uses {RULES_VERSION}")]
    RulesVersion(String),
    /// Its decks are not valid.
    #[error(transparent)]
    Setup(#[from] SetupError),
    /// One of its choices is not legal.
    #[error(transparent)]
    Choice(#[from] IllegalChoice),
}

impl Game {
    /// Starts a game and plays up to the first decision.
    pub fn new(setup: Setup) -> Result<(Self, Vec<Event>), SetupError> {
        let corp = setup.corp.resolve(Side::Corp)?;
        let runner = setup.runner.resolve(Side::Runner)?;
        let mut position = Position {
            state: State::new(setup.seed, corp, runner),
            frames: vec![
                Frame::Turn(Side::Corp, TurnStep::GainClicks),
                Frame::OfferMulligan(Side::Runner),
                Frame::OfferMulligan(Side::Corp),
            ],
            decision: None,
        };
        let mut events = Vec::new();
        for side in [Side::Corp, Side::Runner] {
            position.state.shuffle(side, &mut events);
            position.state.draw(side, STARTING_HAND, &mut events);
        }
        position.run(&mut events);
        let game = Self {
            setup,
            choices: Vec::new(),
            position,
            undo: Vec::new(),
        };
        Ok((game, events))
    }

    /// Plays a saved game back to where it stopped.
    pub fn from_replay(replay: Replay) -> Result<Self, ReplayError> {
        if replay.rules != RULES_VERSION {
            return Err(ReplayError::RulesVersion(replay.rules));
        }
        let (mut game, _) = Self::new(replay.setup)?;
        for choice in replay.choices {
            game.choose(choice)?;
        }
        Ok(game)
    }

    /// The game so far, ready to save.
    #[must_use]
    pub fn replay(&self) -> Replay {
        Replay {
            rules: RULES_VERSION.to_owned(),
            setup: self.setup.clone(),
            choices: self.choices.clone(),
        }
    }

    /// What the game is waiting for, or `None` once it is over.
    #[must_use]
    pub const fn decision(&self) -> Option<&Decision> {
        self.position.decision.as_ref()
    }

    /// How the game ended, if it has.
    #[must_use]
    pub const fn outcome(&self) -> Option<Outcome> {
        self.position.state.outcome
    }

    /// The game as `side` is allowed to see it.
    #[must_use]
    pub fn view(&self, side: Side) -> View {
        View::new(&self.position.state, side)
    }

    /// Answers the current decision and plays on to the next one. An illegal
    /// choice changes nothing.
    pub fn choose(&mut self, choice: Choice) -> Result<Vec<Event>, IllegalChoice> {
        let side = match self.decision() {
            Some(decision) if decision.options.contains(&choice) => decision.side,
            _ => return Err(IllegalChoice(choice)),
        };
        let before = self.position.clone();
        let mut events = Vec::new();
        self.position.answer(side, choice, &mut events);
        self.position.run(&mut events);
        self.choices.push(choice);
        if events.iter().any(Event::prevents_undo) {
            self.undo.clear();
        } else {
            self.undo.push(before);
        }
        Ok(events)
    }

    /// Whether [`Game::undo`] would take anything back for `side`.
    #[must_use]
    pub fn can_undo(&self, side: Side) -> bool {
        self.undo_index(side).is_some()
    }

    /// Takes back `side`'s last choice and anything after it, unless hidden
    /// information or chance has come into play since. Returns whether it did.
    pub fn undo(&mut self, side: Side) -> bool {
        let Some(index) = self.undo_index(side) else {
            return false;
        };
        let undone = self.undo.len() - index;
        self.choices.truncate(self.choices.len() - undone);
        self.position = self.undo.swap_remove(index);
        self.undo.truncate(index);
        true
    }

    fn undo_index(&self, side: Side) -> Option<usize> {
        self.undo.iter().rposition(|position| {
            position
                .decision
                .as_ref()
                .is_some_and(|decision| decision.side == side)
        })
    }
}

impl Position {
    /// Plays until someone must choose or the game ends.
    fn run(&mut self, events: &mut Vec<Event>) {
        self.decision = None;
        while self.decision.is_none() && self.state.outcome.is_none() {
            let frame = self.frames.pop().expect("a turn is always in progress");
            self.step(frame, events);
        }
    }

    fn step(&mut self, frame: Frame, events: &mut Vec<Event>) {
        match frame {
            Frame::OfferMulligan(side) => self.ask(
                side,
                DecisionKind::Mulligan,
                vec![Choice::Keep, Choice::Mulligan],
            ),
            Frame::Turn(side, step) => self.turn_step(side, step, events),
            Frame::DiscardDownTo {
                side,
                limit,
                chosen,
            } => {
                let hand = &self.state.players[side].hand;
                if hand.len() - chosen.len() <= limit {
                    self.state.discard(side, &chosen, events);
                } else {
                    let options = hand
                        .iter()
                        .filter(|card| !chosen.contains(&card.id))
                        .map(|card| Choice::Discard(card.id))
                        .collect();
                    self.frames.push(Frame::DiscardDownTo {
                        side,
                        limit,
                        chosen,
                    });
                    self.ask(side, DecisionKind::Discard, options);
                }
            }
            Frame::Resolve { side, effects } => {
                if let [first, rest @ ..] = effects {
                    self.frames.push(Frame::Resolve {
                        side,
                        effects: rest,
                    });
                    self.state.apply(*first, side, events);
                }
            }
            Frame::TrashPlayed { side, card } => self.state.trash_from_play(side, card, events),
        }
    }

    fn turn_step(&mut self, side: Side, step: TurnStep, events: &mut Vec<Event>) {
        let next = match step {
            TurnStep::GainClicks => {
                self.state.active = side;
                self.state.turn += 1;
                self.state.gain_clicks(side, side.clicks_per_turn(), events);
                TurnStep::Begin
            }
            TurnStep::Begin => {
                let turn = self.state.turn;
                events.push(Event::TurnBegan { side, turn });
                match side {
                    Side::Corp => TurnStep::MandatoryDraw,
                    Side::Runner => TurnStep::Actions,
                }
            }
            TurnStep::MandatoryDraw => {
                self.state.draw(side, 1, events);
                TurnStep::Actions
            }
            TurnStep::Actions if self.state.players[side].clicks > 0 => {
                self.ask(side, DecisionKind::Action, self.actions(side));
                TurnStep::Actions
            }
            TurnStep::Actions => TurnStep::Discard,
            TurnStep::Discard => {
                self.frames.push(Frame::Turn(side, TurnStep::End));
                if self.state.players[side].hand.len() > MAXIMUM_HAND_SIZE {
                    self.frames.push(Frame::DiscardDownTo {
                        side,
                        limit: MAXIMUM_HAND_SIZE,
                        chosen: Vec::new(),
                    });
                }
                return;
            }
            TurnStep::End => {
                let turn = self.state.turn;
                events.push(Event::TurnEnded { side, turn });
                self.frames
                    .push(Frame::Turn(side.opponent(), TurnStep::GainClicks));
                return;
            }
        };
        self.frames.push(Frame::Turn(side, next));
    }

    /// Every action the player can take now [5.2.6, 5.2.7].
    fn actions(&self, side: Side) -> Vec<Choice> {
        let player = &self.state.players[side];
        let playable = player
            .hand
            .iter()
            .filter(|card| card.def.is_playable() && card.def.cost <= player.credits)
            .map(|card| Choice::Play(card.id));
        [Choice::GainCredit, Choice::Draw]
            .into_iter()
            .chain(playable)
            .collect()
    }

    fn ask(&mut self, side: Side, kind: DecisionKind, options: Vec<Choice>) {
        self.decision = Some(Decision {
            side,
            kind,
            options,
        });
    }

    fn answer(&mut self, side: Side, choice: Choice, events: &mut Vec<Event>) {
        match choice {
            Choice::Keep => {}
            Choice::Mulligan => {
                self.state.return_hand_to_deck(side, events);
                self.state.draw(side, STARTING_HAND, events);
            }
            Choice::GainCredit => {
                self.state.spend_click(side, events);
                self.state.gain_credits(side, 1, events);
            }
            Choice::Draw => {
                self.state.spend_click(side, events);
                self.state.draw(side, 1, events);
            }
            Choice::Play(id) => {
                self.state.spend_click(side, events);
                let card = self.state.put_into_play(side, id, events);
                self.state.spend_credits(side, card.def.cost, events);
                self.frames.push(Frame::TrashPlayed {
                    side,
                    card: card.id,
                });
                self.frames.push(Frame::Resolve {
                    side,
                    effects: &card.def.on_play,
                });
            }
            Choice::Discard(id) => match self.frames.last_mut() {
                Some(Frame::DiscardDownTo { chosen, .. }) => chosen.push(id),
                other => unreachable!("discards are chosen for a discard step, not {other:?}"),
            },
        }
    }
}
