mod effects;
mod run;

use self::effects::Context;
use self::run::{AccessStep, RunStep};
use crate::ability::{Alternative, Constant, Counter, Duration, Forbidden, Pick};
use crate::happening::Happening;
use crate::run::RunPlan;
use crate::server::Installed;
use crate::setup::ResolvedDeck;
use crate::state::{Installing, STARTING_HAND, State};
use crate::{
    Ability, Card, CardType, Choice, Decision, DecisionKind, Destination, Effect, Event,
    Instruction, ObjectId, Side, Subtype, WinReason,
};

/// What either player's basic action about tags costs, on top of a click
/// [10.5.3, 10.5.4].
const TAG_ACTION_COST: u32 = 2;

/// Clicks the Corp spends to purge virus counters [5.2.6h].
const PURGE_CLICKS: u32 = 3;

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
        kind: WindowKind,
        passes: u8,
    },
    /// Conditional abilities waiting to resolve [9.2.8].
    Reaction(Vec<Pending>),
    /// Instructions still to carry out.
    Resolve {
        context: Context,
        effects: &'static [Effect],
    },
    /// Options for someone to pick one of.
    Options {
        context: Context,
        options: &'static [Alternative],
    },
    /// Cards a player still has to trash from their hand to pay a cost.
    TrashFromHand {
        side: Side,
        cards: usize,
        chosen: Vec<ObjectId>,
    },
    /// Cards to pick before something happens to them all.
    Pick {
        context: Context,
        effect: &'static Effect,
        pick: &'static Pick,
        chosen: Vec<ObjectId>,
    },
    /// Someone is looking through their deck for a card.
    Search,
    /// A card allows its controller to install one.
    MayInstall,
    /// The next step of the run in progress. Everything above it belongs to
    /// the run and goes if the run ends.
    Run(RunStep),
    Access(AccessStep),
    /// A server for `source` to run.
    ChooseServer {
        source: Card,
        plan: &'static RunPlan,
    },
    /// Credits the Runner owes during a run.
    Pay(u32),
    /// What happens unless the Runner pays.
    Unless {
        context: Context,
        effects: &'static [Effect],
    },
    /// Subroutines an icebreaker may still break.
    Break {
        left: usize,
        broken_any: bool,
    },
    /// Trash whatever the card being installed replaces, then install it.
    Install,
    TrashPlayed {
        side: Side,
        card: ObjectId,
    },
}

/// What can be done in a paid ability window, besides using paid abilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowKind {
    /// The Corp may rez cards other than ice.
    Rez,
    /// The Corp may also score agendas.
    RezAndScore,
    /// The Corp may also rez the ice being approached.
    RezIce,
    /// Neither. The Runner can break subroutines.
    Encounter,
}

/// A conditional ability whose condition has been met.
#[derive(Clone, Copy, Debug)]
struct Pending {
    context: Context,
    /// Which of the card's abilities it is, if using it uses it up this turn.
    once: Option<usize>,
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
    DiscardPhaseEnds,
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
            if self.state.outcome.is_some() || self.ask_to_fit_memory() {
                return;
            }
            let frame = self.frames.pop().expect("a turn is always in progress");
            self.step(frame, events);
            if self.decision.is_some() {
                return;
            }
        }
    }

    /// Asks the Runner to trash a program if they have too little memory for
    /// what is installed [3.9.3c]. Returns whether it did.
    ///
    /// They may not trash more than they must [10.3.1e]. Nothing takes away
    /// more than 1 at a time, so any program that uses memory will do.
    fn ask_to_fit_memory(&mut self) -> bool {
        if self.state.memory_used() <= self.state.memory_limit() {
            return false;
        }
        let programs = self.state.rig.iter().map(|installed| installed.card);
        let options = programs
            .filter(|card| card.def.memory() > 0)
            .map(|card| Choice::Trash(card.id))
            .collect();
        self.ask(Side::Runner, DecisionKind::MakeRoom, options);
        true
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
                kind,
                passes,
            } => self.window_step(priority, kind, passes),
            Frame::Reaction(pending) => self.reaction_step(pending, events),
            Frame::Resolve { context, effects } => {
                if let [first, rest @ ..] = effects {
                    self.resolve(context, rest);
                    self.apply(first, context, events);
                }
            }
            Frame::Pick {
                context,
                effect,
                pick,
                chosen,
            } => self.pick_step(context, effect, pick, chosen, events),
            Frame::Run(step) => self.run_step(step, events),
            Frame::Access(step) => self.access_step(step, events),
            Frame::Pay(amount) => self.pay_step(amount, events),
            Frame::Break { left, broken_any } => self.break_step(left, broken_any, events),
            Frame::TrashFromHand {
                side,
                cards,
                chosen,
            } => self.trash_from_hand_step(side, cards, chosen, events),
            Frame::Options { .. }
            | Frame::ChooseServer { .. }
            | Frame::Unless { .. }
            | Frame::Search
            | Frame::MayInstall => {
                unreachable!("{frame:?} is answered before the game goes on")
            }
            Frame::Install => self.install_step(events),
            Frame::TrashPlayed { side, card } => self.state.trash_from_play(side, card, events),
        }
    }

    fn turn_step(&mut self, side: Side, step: TurnStep, events: &mut Vec<Event>) {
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
                self.state.gain_clicks(side, side.clicks_per_turn(), events);
                (TurnStep::Begin, Some(window(main)))
            }
            TurnStep::Begin => {
                let turn = self.state.turn;
                events.push(Event::TurnBegan { side, turn });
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
            TurnStep::BeforeAction => (TurnStep::Action, Some(window(main))),
            TurnStep::Action if self.state.players[side].clicks > 0 => {
                self.ask(side, DecisionKind::Action, self.actions(side));
                (TurnStep::BeforeAction, None)
            }
            // Nothing is left to choose, but the turn does not slip away: once
            // it ends the opponent may act, and nothing can be taken back.
            TurnStep::Action => {
                self.ask(side, DecisionKind::EndTurn, vec![Choice::EndTurn]);
                (TurnStep::Discard, None)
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
                let pending = self.hear(Happening::DiscardPhaseEnded(side));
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

    /// Every action the player can take now [5.2.6, 5.2.7].
    fn actions(&self, side: Side) -> Vec<Choice> {
        let state = &self.state;
        let player = &state.players[side];
        let mut actions = vec![Choice::GainCredit, Choice::Draw];
        if side == Side::Runner {
            actions.extend(state.servers.iter().map(|server| Choice::Run(server.id)));
        }
        if side == Side::Corp && player.clicks >= PURGE_CLICKS {
            actions.push(Choice::Purge);
        }
        if state.tags > 0 && player.credits >= TAG_ACTION_COST {
            match side {
                Side::Runner => actions.push(Choice::RemoveTag),
                Side::Corp => {
                    let cards = state.rig.iter().map(|installed| installed.card);
                    let resources = cards.filter(|card| card.def.card_type == CardType::Resource);
                    actions.extend(resources.map(|card| Choice::TrashResource(card.id)));
                }
            }
        }
        for card in &player.hand {
            if card.def.is_playable() {
                let allowed = card.def.constants().all(|constant| match constant {
                    Constant::PlayOnlyIf(condition) => state.holds(condition, card.id),
                    _ => true,
                });
                if card.def.cost <= player.credits && allowed {
                    actions.push(Choice::Play(card.id));
                }
            } else {
                let install = |at| Choice::Install { card: card.id, at };
                actions.extend(self.destinations(*card).into_iter().map(install));
            }
        }
        for installed in state.installed(side) {
            let id = installed.card.id;
            let mut abilities = installed.card.def.abilities.iter().enumerate();
            let usable = abilities.any(|(index, ability)| {
                let Ability::Action {
                    costs,
                    once_per_turn,
                    effects,
                } = ability
                else {
                    return false;
                };
                let has_server = effects.iter().all(|effect| match effect {
                    Effect::Run(plan) => !state.servers_to_run(plan.servers).is_empty(),
                    _ => true,
                });
                has_server
                    && self.can_pay_all(costs, Context::new(side, installed.card))
                    && !(*once_per_turn && state.used.contains(&(id, index)))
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

    /// Where a card could be installed, if anywhere [8.5.2].
    fn destinations(&self, card: Card) -> Vec<Destination> {
        let state = &self.state;
        match card.def.card_type {
            CardType::Identity { .. } | CardType::Event | CardType::Operation => Vec::new(),
            CardType::Hardware { .. } | CardType::Program { .. } | CardType::Resource => {
                let affordable = state.rig_cost(card) <= state.players[Side::Runner].credits;
                let fits = card.def.memory() <= state.memory_limit();
                if !(affordable && fits) {
                    Vec::new()
                } else if card.def.is(Subtype::Trojan) {
                    let ice = state.servers.iter().flat_map(|server| &server.ice);
                    ice.map(|ice| Destination::On(ice.card.id)).collect()
                } else {
                    vec![Destination::Rig]
                }
            }
            // Ice costs credits, but trashing the ice already there brings the
            // cost down to 0, so it can go anywhere [8.5.6b].
            CardType::Agenda { .. }
            | CardType::Asset { .. }
            | CardType::Upgrade { .. }
            | CardType::Ice { .. } => state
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
            Destination::Rig | Destination::On(_) => self.state.rig.as_slice(),
            Destination::Server(id) => {
                let server = self.state.server(id);
                if installing.card.def.is_ice() {
                    server.ice.as_slice()
                } else {
                    server.root.as_slice()
                }
            }
        };
        cards
            .iter()
            .map(|installed| installed.card)
            .filter(|card| {
                installing.side == Side::Corp || (is_program(installing.card) && is_program(*card))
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
            _ if installing.inward => 0,
            (Side::Runner, _) => self.state.rig_cost(installing.card),
            (Side::Corp, Destination::Server(id)) if installing.card.def.is_ice() => {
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
        // The Corp's cards go in face down, where nothing can react to them.
        if installing.side == Side::Runner {
            self.announce(Happening::Installed(card));
        }
    }

    /// Offers the player with priority what they can do, or passes for them if
    /// there is nothing.
    fn window_step(&mut self, priority: Side, kind: WindowKind, passes: u8) {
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
        let credits = self.state.players[side].credits;
        let approached = match (&self.state.run, kind) {
            (Some(run), WindowKind::RezIce) => run.ice,
            _ => None,
        };
        let may_score =
            kind == WindowKind::RezAndScore && !self.state.is_forbidden(Forbidden::Scoring);
        let facedown = self.state.installed(side).filter(|card| !card.is_faceup());
        options.extend(facedown.filter_map(|installed| {
            let Card { id, def } = installed.card;
            if let CardType::Agenda { requirement, .. } = def.card_type {
                let ready = installed.counters[Counter::Advancement] >= requirement;
                return (may_score && ready).then_some(Choice::Score(id));
            }
            let rezzable = def.rezzes_in_a_window() || approached == Some(id);
            let affordable = || self.state.rez_cost(installed.card) <= credits;
            (rezzable && affordable()).then_some(Choice::Rez(id))
        }));
        options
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

    /// Resolves the active player's abilities, then their opponent's.
    fn reaction_step(&mut self, mut pending: Vec<Pending>, events: &mut Vec<Event>) {
        pending.retain(|pending| !self.is_pointless(pending));
        let active = self.state.active;
        let Some(side) = [active, active.opponent()]
            .into_iter()
            .find(|side| pending.iter().any(|p| p.context.side == *side))
        else {
            return;
        };
        let theirs: Vec<Pending> = pending
            .iter()
            .filter(|p| p.context.side == side)
            .copied()
            .collect();
        self.frames.push(Frame::Reaction(pending));
        if let [only] = theirs[..]
            && !only.optional
        {
            self.resolve_pending(only.context.source.id, events);
            return;
        }
        let mut options: Vec<Choice> = theirs
            .iter()
            .map(|pending| Choice::Trigger(pending.context.source.id))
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
            .position(|pending| pending.context.source.id == source)
            .expect("only pending abilities are offered");
        let Pending {
            context,
            once,
            effects,
            ..
        } = pending.remove(index);
        if let Some(ability) = once {
            self.state.used.push((source, ability));
        }
        self.use_ability(context, effects, events);
    }

    fn rez(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        self.state.rez(id, events);
        let card = self.installed_mut(id).card;
        // The server being run on is gone if its last card was just stolen.
        let run_here = self.state.run.as_ref().is_some_and(|run| {
            let mut servers = self.state.servers.iter();
            servers.any(|server| {
                server.id == run.server && server.ice.iter().any(|ice| ice.card.id == id)
            })
        });
        self.announce(Happening::Rezzed { card, run_here });
    }

    fn installed_mut(&mut self, id: ObjectId) -> &mut Installed {
        self.state
            .find_installed_mut(id)
            .expect("choices name only cards that are installed")
    }

    fn ask(&mut self, side: Side, kind: DecisionKind, options: Vec<Choice>) {
        self.decision = Some(Decision {
            side,
            kind,
            options,
            asked_by: None,
        });
    }

    /// Asks for something that an instruction needs to know.
    fn ask_for(
        &mut self,
        card: Card,
        effect: &'static Effect,
        side: Side,
        kind: DecisionKind,
        options: Vec<Choice>,
    ) {
        self.decision = Some(Decision {
            side,
            kind,
            options,
            asked_by: Some(Instruction { card, effect }),
        });
    }

    /// Carries out a legal choice.
    pub fn answer(&mut self, side: Side, choice: Choice, events: &mut Vec<Event>) {
        match choice {
            Choice::Keep | Choice::EndTurn => {}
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
                for effects in effects {
                    self.resolve(Context::new(side, card), effects);
                }
            }
            Choice::Install { card, at } => {
                if matches!(self.frames.last(), Some(Frame::MayInstall)) {
                    self.frames.pop();
                } else {
                    self.state.spend_click(side, events);
                }
                self.state.begin_install(side, card, at, false);
                self.frames.push(Frame::Install);
            }
            Choice::RemoveTag => {
                self.state.spend_click(side, events);
                self.state.spend_credits(side, TAG_ACTION_COST, events);
                self.state.remove_tag(events);
            }
            Choice::TrashResource(id) => {
                self.state.spend_click(side, events);
                self.state.spend_credits(side, TAG_ACTION_COST, events);
                self.state.trash_installed(id, events);
            }
            Choice::Purge => {
                for _ in 0..PURGE_CLICKS {
                    self.state.spend_click(side, events);
                }
                self.state.purge(events);
            }
            Choice::Advance(id) => {
                self.state.spend_click(side, events);
                self.state.spend_credits(side, 1, events);
                let installed = self.installed_mut(id);
                let counters = &mut installed.counters[Counter::Advancement];
                let untouched = *counters == 0;
                *counters += 1;
                events.push(Event::Advanced { card: id });
                if untouched {
                    self.announce(Happening::AdvancedUntouched);
                }
            }
            Choice::Use(id) => {
                self.state.spend_click(side, events);
                let card = self.installed_mut(id).card;
                let mut abilities = card.def.abilities.iter().enumerate();
                let action = abilities.find_map(|(index, ability)| match ability {
                    Ability::Action { costs, effects, .. } => Some((index, costs, effects)),
                    _ => None,
                });
                let (index, costs, effects) = action.expect("only cards with one are offered");
                self.state.used.push((id, index));
                let context = Context::new(side, card);
                self.use_ability(context, effects, events);
                self.pay_all(costs, context, events);
            }
            Choice::Discard(id) => match self.frames.last_mut() {
                Some(Frame::DiscardDownTo { chosen, .. } | Frame::TrashFromHand { chosen, .. }) => {
                    chosen.push(id);
                }
                other => unreachable!("cards leave a hand for a reason, not {other:?}"),
            },
            Choice::Trash(id) => self.state.trash_installed(id, events),
            Choice::Done => match self.frames.pop() {
                Some(Frame::Install) => self.finish_install(events),
                Some(Frame::Pick { pick, chosen, .. }) => {
                    self.do_to(pick.then, &chosen, side, events);
                }
                _ => {}
            },
            Choice::Rez(id) => {
                self.acted();
                let card = self.installed_mut(id).card;
                let cost = self.state.rez_cost(card);
                self.state.spend_credits(side, cost, events);
                self.rez(id, events);
            }
            Choice::Score(id) => {
                self.acted();
                let from = self.state.whereabouts(id);
                let from = from.expect("agendas are scored from a server");
                let card = self.state.score(id, events);
                self.announce(Happening::Scored { card, from });
            }
            Choice::Trigger(id) => self.resolve_pending(id, events),
            Choice::Target(id) => match self.frames.last_mut() {
                Some(Frame::Pick { chosen, .. }) => chosen.push(id),
                Some(Frame::Search) => {
                    self.frames.pop();
                    self.found(side, Some(id), events);
                }
                other => unreachable!("cards are picked for an effect, not {other:?}"),
            },
            Choice::Option(index) => match self.frames.pop() {
                Some(Frame::Options { context, options }) => {
                    self.resolve(context, &options[index].effects);
                }
                other => unreachable!("options are picked for an effect, not {other:?}"),
            },
            Choice::Run(server) => match self.frames.pop() {
                Some(Frame::ChooseServer { source, plan }) => {
                    self.begin_run(server, Some((source, plan)), events);
                }
                turn => {
                    self.frames.extend(turn);
                    self.state.spend_click(side, events);
                    self.begin_run(server, None, events);
                }
            },
            Choice::UsePaid { card, ability } => {
                self.acted();
                self.use_paid(side, card, ability, events);
            }
            Choice::Break(index) => {
                self.state.break_subroutine(index, events);
                match self.frames.last_mut() {
                    Some(Frame::Break { left, broken_any }) => {
                        *left -= 1;
                        *broken_any = true;
                    }
                    other => unreachable!("an icebreaker breaks subroutines, not {other:?}"),
                }
            }
            Choice::JackOut => self.jack_out(events),
            Choice::Continue => {}
            Choice::Pay(cost) => {
                let Some(Frame::Unless { context, .. }) = self.frames.pop() else {
                    unreachable!("only a threat asks for one of several costs");
                };
                let side = Side::Runner;
                self.pay(cost, Context { side, ..context }, events);
            }
            Choice::PayFromCard(from_card) => match self.frames.pop() {
                Some(Frame::Pay(amount)) => self.pay_split(amount, from_card, events),
                other => unreachable!("only costs are split, not {other:?}"),
            },
            Choice::Access(candidate) => self.access(candidate, events),
            Choice::TrashAccessed => self.pay_to_trash(),
            Choice::TrashAccessedWith(id) => self.trash_accessed_with(id, events),
            Choice::Pass => match self.frames.last() {
                Some(Frame::Reaction(_)) => self.reaction().retain(|p| p.context.side != side),
                Some(Frame::Search) => {
                    self.frames.pop();
                    self.found(side, None, events);
                }
                Some(Frame::Pick { .. } | Frame::MayInstall) => {
                    self.frames.pop();
                }
                Some(Frame::Unless { context, effects }) => {
                    let (context, effects) = (*context, *effects);
                    self.frames.pop();
                    self.resolve(context, effects);
                }
                Some(Frame::Access(_)) => {}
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

const fn is_program(card: Card) -> bool {
    matches!(card.def.card_type, CardType::Program { .. })
}
