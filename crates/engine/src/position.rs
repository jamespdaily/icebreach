use crate::card::{Ability, CardType};
use crate::setup::ResolvedDeck;
use crate::state::{Installing, STARTING_HAND, State};
use crate::{
    Card, Choice, Decision, DecisionKind, Destination, Effect, Event, ObjectId, Side, Trigger,
};

/// Everything that changes as the game goes on.
#[derive(Clone, Debug)]
pub(crate) struct Position {
    pub state: State,
    /// What is left to do, most urgent last. Work pushed while resolving
    /// something finishes before the rest of it [9.1.2a].
    frames: Vec<Frame>,
    pub decision: Option<Decision>,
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
    /// A paid ability window [9.2.7]. It closes once both players pass in a row.
    Window {
        priority: Side,
        scoring: bool,
        passes: u8,
    },
    /// Conditional abilities waiting to resolve [9.2.8].
    Reaction(Vec<Pending>),
    /// Instructions of `source` still to carry out.
    Resolve {
        side: Side,
        source: ObjectId,
        effects: &'static [Effect],
    },
    /// An instruction waiting for its target.
    Target(Effect),
    /// Trash whatever the card being installed replaces, then install it.
    Install,
    TrashPlayed {
        side: Side,
        card: ObjectId,
    },
}

/// A conditional ability whose condition has been met.
#[derive(Clone, Copy, Debug)]
struct Pending {
    side: Side,
    source: Card,
    optional: bool,
    effects: &'static [Effect],
}

/// The steps of a turn [5.6, 5.7].
#[derive(Clone, Copy, Debug)]
enum TurnStep {
    GainClicks,
    Begin,
    MandatoryDraw,
    /// The window before each action.
    BeforeAction,
    Action,
    Discard,
    AfterDiscard,
    End,
}

impl Position {
    /// Sets up a game and plays to the first decision.
    pub fn start(
        seed: u64,
        points_to_win: u32,
        corp: ResolvedDeck,
        runner: ResolvedDeck,
        events: &mut Vec<Event>,
    ) -> Self {
        let mut position = Self {
            state: State::new(seed, points_to_win, corp, runner),
            frames: vec![
                Frame::Turn(Side::Corp, TurnStep::GainClicks),
                Frame::OfferMulligan(Side::Runner),
                Frame::OfferMulligan(Side::Corp),
            ],
            decision: None,
        };
        for side in [Side::Corp, Side::Runner] {
            position.state.shuffle(side, events);
            position.state.draw(side, STARTING_HAND, events);
        }
        position.run(events);
        position
    }

    /// Plays until someone must choose or the game ends.
    pub fn run(&mut self, events: &mut Vec<Event>) {
        self.decision = None;
        loop {
            // Drawing from an empty R&D ends the game before any checkpoint.
            if self.state.outcome.is_none() {
                self.state.checkpoint(events);
            }
            if self.state.outcome.is_some() {
                return;
            }
            let frame = self.frames.pop().expect("a turn is always in progress");
            self.step(frame, events);
            if self.decision.is_some() {
                return;
            }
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
            Frame::Window {
                priority,
                scoring,
                passes,
            } => self.window_step(priority, scoring, passes),
            Frame::Reaction(pending) => self.reaction_step(pending, events),
            Frame::Resolve {
                side,
                source,
                effects,
            } => {
                if let [first, rest @ ..] = effects {
                    self.frames.push(Frame::Resolve {
                        side,
                        source,
                        effects: rest,
                    });
                    self.apply(*first, side, source, events);
                }
            }
            Frame::Target(effect) => {
                unreachable!("{effect:?} is answered before the game goes on")
            }
            Frame::Install => self.install_step(events),
            Frame::TrashPlayed { side, card } => self.state.trash_from_play(side, card, events),
        }
    }

    fn turn_step(&mut self, side: Side, step: TurnStep, events: &mut Vec<Event>) {
        // Agendas are scored only in some windows of the Corp's own turn.
        let on_corp_turn = side == Side::Corp;
        let window = |scoring| Frame::Window {
            priority: side,
            scoring,
            passes: 0,
        };
        let (next, first) = match step {
            TurnStep::GainClicks => {
                self.state.active = side;
                self.state.turn += 1;
                self.state.gain_clicks(side, side.clicks_per_turn(), events);
                (TurnStep::Begin, Some(window(on_corp_turn)))
            }
            TurnStep::Begin => {
                let turn = self.state.turn;
                events.push(Event::TurnBegan { side, turn });
                let pending = self
                    .state
                    .active_cards(side)
                    .flat_map(|card| pending(card, Trigger::TurnBegan))
                    .collect();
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
            TurnStep::BeforeAction => (TurnStep::Action, Some(window(on_corp_turn))),
            TurnStep::Action if self.state.players[side].clicks > 0 => {
                self.ask(side, DecisionKind::Action, self.actions(side));
                (TurnStep::BeforeAction, None)
            }
            TurnStep::Action => (TurnStep::Discard, None),
            TurnStep::Discard => {
                let limit = self.state.maximum_hand_size(side);
                let over = self.state.players[side].hand.len() > limit;
                let discard = over.then(|| Frame::DiscardDownTo {
                    side,
                    limit,
                    chosen: Vec::new(),
                });
                (TurnStep::AfterDiscard, discard)
            }
            TurnStep::AfterDiscard => (TurnStep::End, Some(window(false))),
            TurnStep::End => {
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

    /// Every action the player can take now [5.2.6, 5.2.7].
    fn actions(&self, side: Side) -> Vec<Choice> {
        let state = &self.state;
        let player = &state.players[side];
        let mut actions = vec![Choice::GainCredit, Choice::Draw];
        for card in &player.hand {
            if card.def.is_playable() {
                if card.def.cost <= player.credits {
                    actions.push(Choice::Play(card.id));
                }
            } else {
                let install = |at| Choice::Install { card: card.id, at };
                actions.extend(self.destinations(*card).into_iter().map(install));
            }
        }
        for installed in state.installed(side) {
            let id = installed.card.id;
            let usable = installed.card.def.abilities.iter().any(|ability| {
                matches!(ability, Ability::Action { once_per_turn, .. }
                    if !once_per_turn || installed.action_used_on != state.turn)
            });
            if usable && installed.is_faceup() {
                actions.push(Choice::Use(id));
            }
            if side == Side::Corp && player.credits > 0 && installed.card.def.is_advanceable() {
                actions.push(Choice::Advance(id));
            }
        }
        actions
    }

    /// Where a card in hand could be installed, if anywhere [8.5.2].
    fn destinations(&self, card: Card) -> Vec<Destination> {
        let state = &self.state;
        match card.def.card_type {
            CardType::Identity { .. } | CardType::Event | CardType::Operation => Vec::new(),
            CardType::Hardware { .. } | CardType::Program { .. } | CardType::Resource => {
                let affordable = card.def.cost <= state.players[Side::Runner].credits;
                let fits = card.def.memory() <= state.memory_limit();
                (affordable && fits)
                    .then_some(Destination::Rig)
                    .into_iter()
                    .collect()
            }
            // Ice costs credits, but trashing the ice already there brings the
            // cost down to 0, so it can go anywhere [8.5.6b].
            CardType::Agenda { .. } | CardType::Asset | CardType::Upgrade | CardType::Ice => state
                .servers
                .iter()
                .filter(|server| server.is_remote() || !card.def.fills_a_remote())
                .map(|server| Destination::Server(server.id))
                .chain([Destination::NewRemote])
                .collect(),
        }
    }

    fn install_step(&mut self, events: &mut Vec<Event>) {
        let installing = self.state.installing.expect("a card is on its way");
        let mut options: Vec<Choice> = self
            .replaceable(installing)
            .into_iter()
            .map(|card| Choice::Trash(card.id))
            .collect();
        if options.is_empty() {
            self.finish_install(events);
            return;
        }
        if self.has_room(installing) {
            options.insert(0, Choice::Done);
        }
        self.frames.push(Frame::Install);
        self.ask(installing.side, DecisionKind::MakeRoom, options);
    }

    /// Cards that may be trashed to make way for the new one [8.5.6].
    fn replaceable(&self, installing: Installing) -> Vec<Card> {
        let cards = match installing.at {
            Destination::NewRemote => &[],
            Destination::Rig => self.state.rig.as_slice(),
            Destination::Server(id) => {
                let server = self.state.server(id);
                if installing.card.def.card_type == CardType::Ice {
                    server.ice.as_slice()
                } else {
                    server.root.as_slice()
                }
            }
        };
        let is_program = |card: &Card| matches!(card.def.card_type, CardType::Program { .. });
        cards
            .iter()
            .map(|installed| installed.card)
            .filter(|card| {
                installing.at != Destination::Rig
                    || (is_program(&installing.card) && is_program(card))
            })
            .collect()
    }

    /// Whether the card can go in without trashing anything more.
    fn has_room(&self, installing: Installing) -> bool {
        let def = installing.card.def;
        let slot_free = !def.fills_a_remote()
            || !self
                .replaceable(installing)
                .iter()
                .any(|card| card.def.fills_a_remote());
        slot_free
            && self.install_cost(installing) <= self.state.players[installing.side].credits
            && self.state.memory_used() + def.memory() <= self.state.memory_limit()
    }

    /// Ice costs 1 credit for each piece already there. Other Corp cards are
    /// free to install [8.5.11a].
    fn install_cost(&self, installing: Installing) -> u32 {
        match (installing.side, installing.at) {
            (Side::Runner, _) => installing.card.def.cost,
            (Side::Corp, Destination::Server(id))
                if installing.card.def.card_type == CardType::Ice =>
            {
                let ice = self.state.server(id).ice.len();
                u32::try_from(ice).expect("a server never has that much ice")
            }
            (Side::Corp, _) => 0,
        }
    }

    fn finish_install(&mut self, events: &mut Vec<Event>) {
        let installing = self.state.installing.expect("a card is on its way");
        let cost = self.install_cost(installing);
        self.state.spend_credits(installing.side, cost, events);
        let card = self.state.finish_install(events);
        if installing.side == Side::Runner {
            self.trigger(card, Trigger::Installed);
        }
    }

    /// Offers the player with priority what they can do, or passes for them if
    /// there is nothing.
    fn window_step(&mut self, priority: Side, scoring: bool, passes: u8) {
        if passes == 2 {
            return;
        }
        let options = self.window_options(priority, scoring);
        self.frames.push(Frame::Window {
            priority,
            scoring,
            passes,
        });
        if options.is_empty() {
            self.pass_priority();
        } else {
            let options = [Choice::Pass].into_iter().chain(options).collect();
            self.ask(priority, DecisionKind::Window, options);
        }
    }

    fn window_options(&self, side: Side, scoring: bool) -> Vec<Choice> {
        if side == Side::Runner {
            return Vec::new();
        }
        let credits = self.state.players[side].credits;
        self.state
            .installed(side)
            .filter(|installed| !installed.is_faceup())
            .filter_map(|installed| {
                let Card { id, def } = installed.card;
                match def.card_type {
                    CardType::Agenda { requirement, .. } => (scoring
                        && installed.advancement >= requirement)
                        .then_some(Choice::Score(id)),
                    _ => {
                        (def.rezzes_in_a_window() && def.cost <= credits).then_some(Choice::Rez(id))
                    }
                }
            })
            .collect()
    }

    fn pass_priority(&mut self) {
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

    /// Makes a card's abilities with this trigger resolve next.
    fn trigger(&mut self, source: Card, trigger: Trigger) {
        self.frames
            .push(Frame::Reaction(pending(source, trigger).collect()));
    }

    /// Resolves the active player's abilities, then their opponent's.
    fn reaction_step(&mut self, pending: Vec<Pending>, events: &mut Vec<Event>) {
        let active = self.state.active;
        let Some(side) = [active, active.opponent()]
            .into_iter()
            .find(|side| pending.iter().any(|p| p.side == *side))
        else {
            return;
        };
        let theirs: Vec<Pending> = pending.iter().filter(|p| p.side == side).copied().collect();
        self.frames.push(Frame::Reaction(pending));
        if let [only] = theirs[..]
            && !only.optional
        {
            self.resolve_pending(only.source.id, events);
            return;
        }
        let mut options: Vec<Choice> = theirs
            .iter()
            .map(|pending| Choice::Trigger(pending.source.id))
            .collect();
        if theirs.iter().all(|pending| pending.optional) {
            options.push(Choice::Pass);
        }
        self.ask(side, DecisionKind::Trigger, options);
    }

    fn reaction(&mut self) -> &mut Vec<Pending> {
        match self.frames.last_mut() {
            Some(Frame::Reaction(pending)) => pending,
            other => unreachable!("abilities resolve in a reaction window, not {other:?}"),
        }
    }

    fn resolve_pending(&mut self, source: ObjectId, events: &mut Vec<Event>) {
        let pending = self.reaction();
        let index = pending
            .iter()
            .position(|pending| pending.source.id == source)
            .expect("only pending abilities are offered");
        let Pending {
            side,
            source,
            effects,
            ..
        } = pending.remove(index);
        self.use_ability(side, source, effects, events);
    }

    fn use_ability(
        &mut self,
        side: Side,
        card: Card,
        effects: &'static [Effect],
        events: &mut Vec<Event>,
    ) {
        events.push(Event::AbilityUsed { side, card });
        self.frames.push(Frame::Resolve {
            side,
            source: card.id,
            effects,
        });
    }

    /// Carries out one instruction. An instruction about a card that has left
    /// play does nothing.
    fn apply(&mut self, effect: Effect, side: Side, source: ObjectId, events: &mut Vec<Event>) {
        match effect {
            Effect::GainCredits(amount) => self.state.gain_credits(side, amount, events),
            Effect::Draw(count) => self.state.draw(side, count, events),
            Effect::LoseClicks(amount) => self.state.lose_clicks(side, amount, events),
            Effect::PlaceCredits(amount) => {
                if let Some(installed) = self.state.find_installed_mut(source) {
                    installed.credits += amount;
                    events.push(Event::CreditsPlaced {
                        card: source,
                        amount,
                    });
                }
            }
            Effect::TakeCredits(amount) => {
                let Some(installed) = self.state.find_installed_mut(source) else {
                    return;
                };
                let amount = amount.min(installed.credits);
                if amount == 0 {
                    return;
                }
                installed.credits -= amount;
                let (card, emptied) = (installed.card, installed.credits == 0);
                self.state.players[side].credits += amount;
                events.push(Event::CreditsTaken {
                    side,
                    card: source,
                    amount,
                });
                if emptied {
                    self.trigger(card, Trigger::Emptied);
                }
            }
            Effect::TrashSelf => {
                if self.state.find_installed(source).is_some() {
                    self.state.trash_installed(source, events);
                }
            }
            Effect::PlaceAdvancement(_) | Effect::RezIceForFree => {
                let targets = self.targets(effect);
                if !targets.is_empty() {
                    self.frames.push(Frame::Target(effect));
                    self.ask(side, DecisionKind::Target, targets);
                }
            }
        }
    }

    /// The cards an effect could apply to.
    fn targets(&self, effect: Effect) -> Vec<Choice> {
        self.state
            .installed(Side::Corp)
            .filter(|installed| match effect {
                // The text allows the Runner's cards too, where the counters
                // would do nothing. They are left out.
                Effect::PlaceAdvancement(_) => installed.installed_on != self.state.turn,
                Effect::RezIceForFree => {
                    installed.card.def.card_type == CardType::Ice && !installed.is_faceup()
                }
                _ => false,
            })
            .map(|installed| Choice::Target(installed.card.id))
            .collect()
    }

    fn apply_to(&mut self, effect: Effect, target: ObjectId, events: &mut Vec<Event>) {
        match effect {
            Effect::PlaceAdvancement(amount) => {
                self.installed_mut(target).advancement += amount;
                events.push(Event::AdvancementPlaced {
                    card: target,
                    amount,
                });
            }
            Effect::RezIceForFree => self.rez(target, events),
            _ => unreachable!("{effect:?} has no target"),
        }
    }

    fn rez(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        self.state.rez(id, events);
        let card = self.installed_mut(id).card;
        self.trigger(card, Trigger::Rezzed);
    }

    fn installed_mut(&mut self, id: ObjectId) -> &mut crate::server::Installed {
        self.state
            .find_installed_mut(id)
            .expect("choices name only cards that are installed")
    }

    fn ask(&mut self, side: Side, kind: DecisionKind, options: Vec<Choice>) {
        self.decision = Some(Decision {
            side,
            kind,
            options,
        });
    }

    /// Carries out a legal choice.
    pub fn answer(&mut self, side: Side, choice: Choice, events: &mut Vec<Event>) {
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
                self.state.basic_draw(side, events);
            }
            Choice::Play(id) => {
                self.state.spend_click(side, events);
                let card = self.state.put_into_play(side, id, events);
                self.state.spend_credits(side, card.def.cost, events);
                self.frames.push(Frame::TrashPlayed {
                    side,
                    card: card.id,
                });
                let effects = card
                    .def
                    .abilities
                    .iter()
                    .filter_map(|ability| match ability {
                        Ability::Play(effects) => Some(effects),
                        _ => None,
                    });
                self.frames.extend(effects.map(|effects| Frame::Resolve {
                    side,
                    source: card.id,
                    effects,
                }));
            }
            Choice::Install { card, at } => {
                self.state.spend_click(side, events);
                self.state.begin_install(side, card, at);
                self.frames.push(Frame::Install);
            }
            Choice::Advance(id) => {
                self.state.spend_click(side, events);
                self.state.spend_credits(side, 1, events);
                self.installed_mut(id).advancement += 1;
                events.push(Event::Advanced { card: id });
            }
            Choice::Use(id) => {
                self.state.spend_click(side, events);
                let turn = self.state.turn;
                let installed = self.installed_mut(id);
                installed.action_used_on = turn;
                let card = installed.card;
                let effects = card.def.abilities.iter().find_map(|ability| match ability {
                    Ability::Action { effects, .. } => Some(effects),
                    _ => None,
                });
                let effects = effects.expect("only cards with an action are offered");
                self.use_ability(side, card, effects, events);
            }
            Choice::Discard(id) => match self.frames.last_mut() {
                Some(Frame::DiscardDownTo { chosen, .. }) => chosen.push(id),
                other => unreachable!("discards are chosen for a discard step, not {other:?}"),
            },
            Choice::Trash(id) => self.state.trash_installed(id, events),
            Choice::Done => {
                self.frames.pop();
                self.finish_install(events);
            }
            Choice::Rez(id) => {
                self.acted();
                let cost = self.installed_mut(id).card.def.cost;
                self.state.spend_credits(side, cost, events);
                self.rez(id, events);
            }
            Choice::Score(id) => {
                self.acted();
                let card = self.state.score(id, events);
                self.trigger(card, Trigger::Scored);
            }
            Choice::Trigger(id) => self.resolve_pending(id, events),
            Choice::Target(id) => match self.frames.pop() {
                Some(Frame::Target(effect)) => self.apply_to(effect, id, events),
                other => unreachable!("targets are chosen for an effect, not {other:?}"),
            },
            Choice::Pass => match self.frames.last() {
                Some(Frame::Reaction(_)) => self.reaction().retain(|p| p.side != side),
                _ => self.pass_priority(),
            },
        }
    }

    /// Notes that the player with priority did something, so their opponent
    /// gets another chance to respond.
    fn acted(&mut self) {
        if let Some(Frame::Window { passes, .. }) = self.frames.last_mut() {
            *passes = 0;
        }
    }
}

/// The abilities of a card that this trigger sets off.
fn pending(source: Card, trigger: Trigger) -> impl Iterator<Item = Pending> {
    source
        .def
        .abilities
        .iter()
        .filter_map(move |ability| match ability {
            Ability::When {
                trigger: when,
                optional,
                effects,
            } if *when == trigger => Some(Pending {
                side: source.def.side,
                source,
                optional: *optional,
                effects,
            }),
            _ => None,
        })
}
