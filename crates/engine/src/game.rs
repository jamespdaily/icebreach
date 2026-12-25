use std::sync::Arc;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::position::Position;
use crate::{
    Candidate, Card, CardName, Cost, DamageKind, Destination, Effect, Event, ObjectId, Outcome,
    RULES_VERSION, Refusal, ServerId, Setup, SetupError, Side, View,
};

/// A game in progress or finished.
#[derive(Clone, Debug)]
pub struct Game {
    setup: Arc<Setup>,
    choices: Vec<Choice>,
    position: Position,
    /// Earlier positions that may still be returned to, unless this is only a
    /// copy to try things on.
    undo: Option<Vec<Position>>,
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
    /// The instruction that asks for it, if a card does.
    pub asked_by: Option<Instruction>,
    /// The abilities that wait, when the question is which happens next. Never
    /// two of one card.
    pub waiting: Vec<Waiting>,
}

/// An ability that waits to happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// The card it is on, which may have left play since.
    pub card: Card,
    /// What it does.
    pub effects: &'static [Effect],
}

/// An instruction being carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// The card it is on.
    pub card: Card,
    /// What it says.
    pub effect: &'static Effect,
}

/// The kinds of decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionKind {
    /// Keep the starting hand or draw another.
    Mulligan,
    /// Spend a click on an action.
    Action,
    /// Agree that the turn is over. Only asked once every click is spent: a
    /// player with clicks left must take an action [5.6.2b, 5.7.1f].
    EndTurn,
    /// Pick a card to discard. Asked once per card.
    Discard,
    /// Rez or score something, or pass. A player who could only pass is not
    /// asked.
    Window,
    /// Pick which of several abilities happens next, or whether an optional
    /// one happens at all.
    Trigger,
    /// Pick a card an effect applies to. Asked once per card. The player may
    /// pass if it can apply to none, and stop once there are enough.
    Target,
    /// Play a card because another card allows it, or pass.
    Play,
    /// Rez a card because another card allows it, or pass.
    Rez,
    /// Score an agenda because a card allows it, or pass.
    Score,
    /// Pick a subroutine on another piece of ice to resolve.
    Subroutine,
    /// Pick how many tags to remove.
    Tags,
    /// Pick an agenda to forfeit.
    Forfeit,
    /// Trash cards the new one would replace, or carry on. Asked until the
    /// player carries on. The Runner is also asked, and cannot carry on, when
    /// their programs no longer fit in their memory [3.9.3c].
    MakeRoom,
    /// Pick which of an ability's options to carry out.
    Option,
    /// Pick a card from the player's own deck, or pass and find nothing.
    Search,
    /// Trash a card from hand to pay for something. Asked once per card.
    TrashFromHand,
    /// Install a card because another card allows it, or pass.
    Install,
    /// Pick the server a card will run, or pass if it allows that.
    Server,
    /// Pay to go to another server at the last moment, or pass.
    Detour,
    /// Pick the server whose root a card moves to.
    Root,
    /// Choose a server for a card, or pass.
    NameServer,
    /// Break a subroutine, or stop if one is already broken. Asked once per
    /// subroutine.
    Break,
    /// Jack out or carry on with the run.
    JackOut,
    /// Pay one of the costs, or pass and face what happens otherwise.
    Pay,
    /// Pick how much of a cost to pay with the credits on a card.
    SplitPayment,
    /// Pick the next card to access. The Runner may pass if every card left was
    /// installed after the breach began.
    Access,
    /// Trash the accessed card, by paying or with a card, or put it on a card,
    /// or pass.
    TrashAccessed,
    /// Pay what it takes to steal the accessed agenda, or pass.
    Steal,
    /// Bid credits in secret.
    Bid,
    /// Spend credits on a trace, for all to see.
    Trace {
        /// The trace strength for the Corp, or the link strength for the Runner,
        /// before spending anything.
        own: u32,
        /// The same for the other player. Theirs may still go up if they are the
        /// Runner.
        other: u32,
    },
    /// Prevent some of this much damage, or pass.
    PreventDamage(DamageKind, u32),
    /// Keep an ability from resolving, or pass.
    PreventAbility,
    /// Name a card.
    Name,
    /// Choose how many credits to pay, with [`Choice::Bid`].
    PayAsMany,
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
    /// Name this card.
    Name(CardName),
    /// Play this card. It is an action, unless a card allows it.
    Play(ObjectId),
    /// End the turn, with no clicks left.
    EndTurn,
    /// Discard this card from hand, or trash it from there to pay for
    /// something.
    Discard(ObjectId),
    /// Install this card. From hand it is an action, unless a card allows it.
    Install {
        /// The card.
        card: ObjectId,
        /// Where it goes.
        at: Destination,
    },
    /// Install this agenda face up, in the same way.
    InstallFaceup {
        /// The agenda.
        card: ObjectId,
        /// Where it goes.
        at: Destination,
    },
    /// Action: pay 2 credits to remove 1 tag.
    RemoveTag,
    /// Action: pay 2 credits to trash this resource of a tagged Runner.
    TrashResource(ObjectId),
    /// Action, for 3 clicks: remove every virus counter.
    Purge,
    /// Action: advance this installed card for 1 credit.
    Advance(ObjectId),
    /// Action: use an action printed on this card.
    Use {
        /// The card.
        card: ObjectId,
        /// Which of the card's abilities.
        ability: usize,
    },
    /// Use this card to prevent something.
    Prevent(ObjectId),
    /// Trash this installed card to make room.
    Trash(ObjectId),
    /// Finish making room, breaking subroutines or picking cards.
    Done,
    /// Pay to turn this installed card face up.
    Rez(ObjectId),
    /// Turn this installed card face up, and pay this as part of what it
    /// costs.
    RezWith {
        /// The card.
        card: ObjectId,
        /// What else is paid, or paid in place of some credits.
        cost: Cost,
    },
    /// Forfeit this agenda.
    Forfeit(ObjectId),
    /// Score this agenda.
    Score(ObjectId),
    /// Let this card's ability happen next.
    Trigger(ObjectId),
    /// Apply the effect to this card.
    Target(ObjectId),
    /// Carry out this one of the options. They count from 0.
    Option(usize),
    /// Run this server. As an action it costs a click.
    Run(ServerId),
    /// Use a paid ability of this card.
    UsePaid {
        /// The card.
        card: ObjectId,
        /// Which of the card's abilities.
        ability: usize,
    },
    /// Resolve this subroutine of another piece of ice.
    Resolve {
        /// The ice.
        card: ObjectId,
        /// Which subroutine. They count from 0.
        subroutine: usize,
    },
    /// Remove this many tags.
    RemoveTags(u32),
    /// Break this subroutine. They count from 0.
    Break(usize),
    /// End the run.
    JackOut,
    /// Carry on with the run.
    Continue,
    /// Pay this cost.
    Pay(Cost),
    /// Pay this much with the credits on a card, and the rest from other cards
    /// or the pool.
    PayFromCard {
        /// The card.
        card: ObjectId,
        /// How many of its credits.
        credits: u32,
    },
    /// Access this next.
    Access(Candidate),
    /// Put this card from Archives on a card of the Runner's, and do not access
    /// it.
    HostInstead {
        /// The card.
        card: ObjectId,
        /// What it goes on.
        on: ObjectId,
    },
    /// Bid this many credits.
    Bid(u32),
    /// Pay to trash the card being accessed.
    TrashAccessed,
    /// Use the ability of this card on the one being accessed, to trash it or
    /// to put it on this one.
    TrashAccessedWith(ObjectId),
    /// Steal the agenda being accessed, for whatever that costs.
    Steal,
    /// Move the card to the root of this server.
    Server(ServerId),
    /// Do nothing more now.
    Pass,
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
        let mut events = Vec::new();
        let position = Position::start(setup.seed, setup.points_to_win, corp, runner, &mut events);
        let game = Self {
            setup: Arc::new(setup),
            choices: Vec::new(),
            position,
            undo: Some(Vec::new()),
        };
        Ok((game, events))
    }

    /// Plays a saved game back to where it stopped.
    pub fn from_replay(replay: Replay) -> Result<Self, ReplayError> {
        Self::from_replay_telling(replay, |_, _| ())
    }

    /// As [`Game::from_replay`], and tells what happened after every choice.
    pub fn from_replay_telling(
        replay: Replay,
        mut tell: impl FnMut(&Self, &[Event]),
    ) -> Result<Self, ReplayError> {
        if replay.rules != RULES_VERSION {
            return Err(ReplayError::RulesVersion(replay.rules));
        }
        let (mut game, _) = Self::new(replay.setup)?;
        for choice in replay.choices {
            let events = game.choose(choice)?;
            tell(&game, &events);
        }
        Ok(game)
    }

    /// A copy to try things on. Nothing done to it can be taken back, which
    /// makes it much quicker than a clone.
    #[must_use]
    pub fn fork(&self) -> Self {
        Self {
            setup: Arc::clone(&self.setup),
            choices: self.choices.clone(),
            position: self.position.clone(),
            undo: None,
        }
    }

    /// A fork in which everything the player to move cannot see is dealt again
    /// at random: the order of both decks, the other side's hand and facedown
    /// cards, and what chance does next. Every such game looks the same to that
    /// player, so one who plans with these cannot cheat.
    ///
    /// The cards themselves stay the same, as if both decklists were open. The
    /// result cannot be replayed.
    #[must_use]
    pub fn imagine(&self, seed: u64) -> Self {
        let mut game = self.fork();
        if let Some(decision) = self.decision() {
            game.position.state.redeal(decision.side, seed);
        }
        game
    }

    /// The game so far, ready to save.
    #[must_use]
    pub fn replay(&self) -> Replay {
        Replay {
            rules: RULES_VERSION.to_owned(),
            setup: (*self.setup).clone(),
            choices: self.choices.clone(),
        }
    }

    /// What the game is waiting for, or `None` once it is over.
    #[must_use]
    pub const fn decision(&self) -> Option<&Decision> {
        self.position.decision.as_ref()
    }

    /// The turn number, counted across both players.
    #[must_use]
    pub const fn turn(&self) -> u32 {
        self.position.state.turn
    }

    /// How many choices both players have made.
    #[must_use]
    pub const fn choices_made(&self) -> usize {
        self.choices.len()
    }

    /// What the game began with.
    #[must_use]
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// How many agenda points win.
    #[must_use]
    pub fn points_to_win(&self) -> u32 {
        self.setup.points_to_win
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

    /// Why `side` cannot use a card they can see, for each thing they might have
    /// wanted to do with it, with the most telling first. What they can do is
    /// left out, and nothing is left for a card that only works by itself.
    #[must_use]
    pub fn refusals(&self, side: Side, card: ObjectId) -> Vec<Refusal> {
        self.position.refusals(side, card)
    }

    /// Why the Runner cannot take an action to run this server now, if they
    /// cannot.
    #[must_use]
    pub fn no_run_on(&self, server: ServerId) -> Option<Refusal> {
        self.position.no_run_on(server)
    }

    /// Answers the current decision and plays on to the next one. An illegal
    /// choice changes nothing.
    pub fn choose(&mut self, choice: Choice) -> Result<Vec<Event>, IllegalChoice> {
        let side = match self.decision() {
            Some(decision) if decision.options.contains(&choice) => decision.side,
            _ => return Err(IllegalChoice(choice)),
        };
        let before = self.undo.is_some().then(|| self.position.clone());
        let mut events = Vec::new();
        self.position.answer(side, choice, &mut events);
        self.position.run(&mut events);
        self.choices.push(choice);
        if let Some(undo) = &mut self.undo {
            if events.iter().any(Event::prevents_undo) {
                undo.clear();
            } else {
                undo.extend(before);
            }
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
        let Some(undo) = &mut self.undo else {
            return false;
        };
        let undone = undo.len() - index;
        self.choices.truncate(self.choices.len() - undone);
        self.position = undo.swap_remove(index);
        undo.truncate(index);
        true
    }

    fn undo_index(&self, side: Side) -> Option<usize> {
        self.undo.as_ref()?.iter().rposition(|position| {
            position
                .decision
                .as_ref()
                .is_some_and(|decision| decision.side == side)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::place::Place;
    use crate::{CardDef, CardType, Deck, cards};

    /// A small generator, so the test chooses independently of the game's own.
    fn next(random: &mut u64, among: usize) -> usize {
        *random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
        usize::try_from(*random >> 33).expect("31 bits fit") % among
    }

    fn any_deck(side: Side, random: &mut u64) -> Deck {
        let is_identity = |def: &&CardDef| matches!(def.card_type, CardType::Identity { .. });
        let own = cards::all().iter().filter(|def| def.side == side);
        let (identities, others): (Vec<_>, Vec<_>) = own.partition(is_identity);
        let fronts: Vec<_> = identities.iter().filter(|def| !def.back).collect();
        let deck = Deck::new(fronts[next(random, fronts.len())].id);
        (0..18).fold(deck, |deck, _| {
            deck.with(others[next(random, others.len())].id, 3)
        })
    }

    #[test]
    fn every_card_is_always_in_exactly_one_place() {
        for seed in 1..=1_000 {
            let mut random = seed * 7_919;
            let setup = Setup {
                corp: any_deck(Side::Corp, &mut random),
                runner: any_deck(Side::Runner, &mut random),
                points_to_win: 7,
                seed,
            };
            let (mut game, _) = Game::new(setup).expect("they can be played");
            let cards = game.position.state.everywhere().count();
            while let Some(decision) = game.decision() {
                let choice = decision.options[next(&mut random, decision.options.len())];
                game.choose(choice).expect("it was offered");
                let state = &game.position.state;
                let mut ids = HashSet::new();
                for found in state.everywhere() {
                    assert!(ids.insert(found.card.id), "{found:?} is there twice");
                    let owner = found.card.def.side;
                    let suits = match found.place {
                        Place::Rig => owner == Side::Runner,
                        Place::Server(_) => owner == Side::Corp,
                        _ => true,
                    };
                    assert!(suits, "{found:?} is on the wrong side, seed {seed}");
                }
                assert_eq!(ids.len(), cards, "after {choice:?}, seed {seed}");
                for side in [Side::Corp, Side::Runner] {
                    let player = &state.players[side];
                    let discard = player.discard.iter().map(|discarded| &discarded.card);
                    let mut piles = player.hand.iter().chain(&player.deck).chain(discard);
                    let stray = piles.find(|card| card.def.side != side);
                    assert_eq!(stray, None, "after {choice:?}, seed {seed}");
                }
            }
        }
    }
}
