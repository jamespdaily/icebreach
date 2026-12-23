mod run;

use self::run::{AccessStep, RunStep};
use crate::card::{Ability, CardType, Subtype};
use crate::run::RunPlan;
use crate::setup::ResolvedDeck;
use crate::state::{Installing, STARTING_HAND, State};
use crate::{
    Card, Choice, Constant, DamageKind, Decision, DecisionKind, Destination, Effect, Event,
    ObjectId, Side, Trigger, WinReason,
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
    /// Instructions of `source` still to carry out.
    Resolve {
        side: Side,
        source: ObjectId,
        effects: &'static [Effect],
    },
    /// Options of `source` for the Corp to pick one of. `side` carries it out.
    Options {
        side: Side,
        source: ObjectId,
        options: &'static [&'static [Effect]],
    },
    /// Cards the Runner still has to trash from their grip to pay a cost.
    TrashFromGrip {
        cards: usize,
        chosen: Vec<ObjectId>,
    },
    /// An instruction waiting for its target.
    Target(Effect),
    /// The next step of the run in progress. Everything above it belongs to
    /// the run and goes if the run ends.
    Run(RunStep),
    Access(AccessStep),
    /// A server for `source` to run.
    ChooseServer {
        source: ObjectId,
        plan: RunPlan,
    },
    /// Credits the Runner owes during a run.
    Pay(u32),
    /// The run ends unless the Runner pays for this card's ability.
    PayOrEndRun(ObjectId),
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
            Frame::Run(step) => self.run_step(step, events),
            Frame::Access(step) => self.access_step(step, events),
            Frame::Pay(amount) => self.pay_step(amount, events),
            Frame::Break { left, broken_any } => self.break_step(left, broken_any, events),
            Frame::TrashFromGrip { cards, chosen } => {
                self.trash_from_grip_step(cards, chosen, events);
            }
            Frame::Options { .. } | Frame::ChooseServer { .. } | Frame::PayOrEndRun(_) => {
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
                self.state.active = side;
                self.state.turn += 1;
                self.state.run_this_turn.clear();
                self.state.gain_clicks(side, side.clicks_per_turn(), events);
                (TurnStep::Begin, Some(window(main)))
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
            TurnStep::AfterDiscard => (TurnStep::End, Some(window(WindowKind::Rez))),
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
                let forbidden = |constant| constant == Constant::OnlyIfTagged && state.tags == 0;
                if card.def.cost <= player.credits && !card.def.constants().any(forbidden) {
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
                let Ability::Action {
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
                has_server && (!once_per_turn || installed.used_on != state.turn)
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
                let affordable = self.rig_cost(card) <= state.players[Side::Runner].credits;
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
            (Side::Runner, _) => self.rig_cost(installing.card),
            (Side::Corp, Destination::Server(id)) if installing.card.def.is_ice() => {
                let ice = self.state.server(id).ice.len();
                u32::try_from(ice).expect("a server never has that much ice")
            }
            (Side::Corp, _) => 0,
        }
    }

    /// What a Runner card costs to install now.
    fn rig_cost(&self, card: Card) -> u32 {
        let ran = self.state.successful_run_on == self.state.turn;
        let discount = |constant| match constant {
            Constant::CheaperAfterSuccessfulRun(credits) if ran => credits,
            _ => 0,
        };
        let discounts: u32 = card.def.constants().map(discount).sum();
        card.def.cost.saturating_sub(discounts)
    }

    fn finish_install(&mut self, events: &mut Vec<Event>) {
        let installing = self.state.installing.expect("a card is on its way");
        let cost = self.install_cost(installing);
        self.state.spend_credits(installing.side, cost, events);
        let card = self.state.finish_install(events);
        if installing.side == Side::Runner {
            let mut abilities: Vec<Pending> = pending(card, Trigger::Installed).collect();
            if card.def.is(Subtype::Virus) {
                let active = self.state.active_cards(Side::Runner);
                abilities.extend(active.flat_map(|card| pending(card, Trigger::VirusInstalled)));
            }
            self.frames.push(Frame::Reaction(abilities));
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
        match (side, kind) {
            (Side::Runner, WindowKind::Encounter) => return self.encounter_options(),
            (Side::Runner, _) | (Side::Corp, WindowKind::Encounter) => return Vec::new(),
            (Side::Corp, _) => {}
        }
        let credits = self.state.players[side].credits;
        let approached = match (&self.state.run, kind) {
            (Some(run), WindowKind::RezIce) => run.ice,
            _ => None,
        };
        self.state
            .installed(side)
            .filter(|installed| !installed.is_faceup())
            .filter_map(|installed| {
                let Card { id, def } = installed.card;
                if let CardType::Agenda { requirement, .. } = def.card_type {
                    let scorable =
                        kind == WindowKind::RezAndScore && installed.advancement >= requirement;
                    return scorable.then_some(Choice::Score(id));
                }
                let rezzable = def.rezzes_in_a_window() || approached == Some(id);
                (rezzable && self.state.rez_cost(def) <= credits).then_some(Choice::Rez(id))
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
                } else if let Some(played) = self
                    .state
                    .play_area
                    .iter_mut()
                    .find(|p| p.card.id == source)
                {
                    played.credits += amount;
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
            Effect::PlaceVirus(amount) => self.state.place_virus(source, amount, events),
            Effect::PlaceVirusOnInstalled(amount) => {
                if let Some(card) = self.state.just_installed {
                    self.state.place_virus(card, amount, events);
                }
            }
            Effect::TrashSelfForCredits(each) => {
                if let Some(installed) = self.state.find_installed(source) {
                    let credits = installed.virus * each;
                    self.state.trash_installed(source, events);
                    self.state.gain_credits(side, credits, events);
                }
            }
            Effect::TrashSelfForMeatDamage => {
                if let Some(installed) = self.state.find_installed(source) {
                    let damage = installed.advancement;
                    self.state.trash_installed(source, events);
                    if damage > 0 {
                        self.state.damage(DamageKind::Meat, damage, events);
                    }
                }
            }
            // Either player's options may be ones that do nothing: picking is
            // not using an ability, so it need not change anything.
            Effect::CorpPicks(options) => {
                self.frames.push(Frame::Options {
                    side,
                    source,
                    options,
                });
                let options = (0..options.len()).map(Choice::Option).collect();
                self.ask(Side::Corp, DecisionKind::Option, options);
            }
            // The player may find nothing even if there is something [8.7.2e].
            Effect::SearchForNonAgenda => {
                self.state.searching = Some(side);
                let deck = self.state.players[side].deck.iter();
                let suits = |card: &&Card| !matches!(card.def.card_type, CardType::Agenda { .. });
                let found = deck.filter(suits).map(|card| Choice::Target(card.id));
                let options = found.chain([Choice::Pass]).collect();
                self.frames.push(Frame::Target(effect));
                self.ask(side, DecisionKind::Search, options);
            }
            Effect::GiveTags(amount) => self.state.give_tags(amount, events),
            Effect::PlaceAdvancement(_)
            | Effect::RezIceForFree
            | Effect::TrashProgram
            | Effect::TrashProgramOrHardware
            | Effect::TrashResource
            | Effect::TrashTrojan => {
                let targets = self.targets(effect);
                if !targets.is_empty() {
                    self.frames.push(Frame::Target(effect));
                    self.ask(side, DecisionKind::Target, targets);
                }
            }
            Effect::MayInstallIceInward => {
                let corp = &self.state.players[Side::Corp];
                let discard = corp.discard.iter().map(|discarded| &discarded.card);
                let mut options: Vec<Choice> = corp
                    .hand
                    .iter()
                    .chain(discard)
                    .filter(|card| card.def.is_ice())
                    .map(|card| Choice::Target(card.id))
                    .collect();
                if !options.is_empty() {
                    options.push(Choice::Pass);
                    self.frames.push(Frame::Target(effect));
                    self.ask(side, DecisionKind::Target, options);
                }
            }
            _ => self.apply_in_run(effect, source, events),
        }
    }

    /// The cards an effect could apply to.
    fn targets(&self, effect: Effect) -> Vec<Choice> {
        let whose = match effect {
            Effect::PlaceAdvancement(_) | Effect::RezIceForFree => Side::Corp,
            _ => Side::Runner,
        };
        self.state
            .installed(whose)
            .filter(|installed| match effect {
                // The text allows the Runner's cards too, where the counters
                // would do nothing. They are left out.
                Effect::PlaceAdvancement(_) => installed.installed_on != self.state.turn,
                Effect::RezIceForFree => installed.card.def.is_ice() && !installed.is_faceup(),
                Effect::TrashProgram => is_program(installed.card),
                Effect::TrashProgramOrHardware => matches!(
                    installed.card.def.card_type,
                    CardType::Program { .. } | CardType::Hardware { .. }
                ),
                Effect::TrashResource => installed.card.def.card_type == CardType::Resource,
                Effect::TrashTrojan => installed.card.def.is(Subtype::Trojan),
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
            Effect::TrashProgram
            | Effect::TrashProgramOrHardware
            | Effect::TrashResource
            | Effect::TrashTrojan => self.state.trash_installed(target, events),
            Effect::SearchForNonAgenda => {
                let side = self.state.searching.expect("a deck is being searched");
                self.state.finish_search(side, Some(target), events);
            }
            Effect::MayInstallIceInward => {
                self.state.begin_inward_install(target);
                self.frames.push(Frame::Install);
            }
            _ => unreachable!("{effect:?} has no target"),
        }
    }

    fn rez(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        self.state.rez(id, events);
        let card = self.installed_mut(id).card;
        // The server being run on is gone if its last card was just stolen.
        let here = self.state.run.as_ref().is_some_and(|run| {
            let mut servers = self.state.servers.iter();
            servers.any(|server| {
                server.id == run.server && server.ice.iter().any(|ice| ice.card.id == id)
            })
        });
        let during_run = here.then(|| pending(card, Trigger::RezzedDuringRunHere));
        let abilities = pending(card, Trigger::Rezzed).chain(during_run.into_iter().flatten());
        self.frames.push(Frame::Reaction(abilities.collect()));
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
                let untouched = installed.advancement == 0;
                installed.advancement += 1;
                events.push(Event::Advanced { card: id });
                if untouched {
                    self.trigger(
                        self.state.players[side].identity,
                        Trigger::AdvancedUntouched,
                    );
                }
            }
            Choice::Use(id) => {
                self.state.spend_click(side, events);
                let turn = self.state.turn;
                let installed = self.installed_mut(id);
                installed.used_on = turn;
                let card = installed.card;
                let effects = card.def.abilities.iter().find_map(|ability| match ability {
                    Ability::Action { effects, .. } => Some(effects),
                    _ => None,
                });
                let effects = effects.expect("only cards with an action are offered");
                self.use_ability(side, card, effects, events);
            }
            Choice::Discard(id) => match self.frames.last_mut() {
                Some(Frame::DiscardDownTo { chosen, .. } | Frame::TrashFromGrip { chosen, .. }) => {
                    chosen.push(id);
                }
                other => unreachable!("cards leave a hand for a reason, not {other:?}"),
            },
            Choice::Trash(id) => self.state.trash_installed(id, events),
            Choice::Done => {
                if let Some(Frame::Install) = self.frames.pop() {
                    self.finish_install(events);
                }
            }
            Choice::Rez(id) => {
                self.acted();
                let def = self.installed_mut(id).card.def;
                let cost = self.state.rez_cost(def);
                self.state.spend_credits(side, cost, events);
                self.rez(id, events);
            }
            Choice::Score(id) => {
                self.acted();
                let mut servers = self.state.servers.iter();
                let scored = |card: &crate::server::Installed| card.card.id == id;
                let server = servers.find(|server| server.root.iter().any(scored));
                let beside = server.map_or(&[][..], |server| &server.root);
                let here: Vec<Pending> = beside
                    .iter()
                    .filter(|card| card.is_faceup() && !scored(card))
                    .flat_map(|card| pending(card.card, Trigger::ScoredHere))
                    .collect();
                let card = self.state.score(id, events);
                let abilities = pending(card, Trigger::Scored).chain(here);
                self.frames.push(Frame::Reaction(abilities.collect()));
            }
            Choice::Trigger(id) => self.resolve_pending(id, events),
            Choice::Target(id) => match self.frames.pop() {
                Some(Frame::Target(effect)) => self.apply_to(effect, id, events),
                other => unreachable!("targets are chosen for an effect, not {other:?}"),
            },
            Choice::Option(index) => match self.frames.pop() {
                Some(Frame::Options {
                    side,
                    source,
                    options,
                }) => self.frames.push(Frame::Resolve {
                    side,
                    source,
                    effects: options[index],
                }),
                other => unreachable!("options are picked for an effect, not {other:?}"),
            },
            Choice::Run(server) => match self.frames.pop() {
                Some(Frame::ChooseServer { source, plan }) => {
                    let card = self.running_card(source);
                    self.begin_run(server, Some((card, plan)), events);
                }
                turn => {
                    self.frames.extend(turn);
                    self.state.spend_click(side, events);
                    self.begin_run(server, None, events);
                }
            },
            Choice::UsePaid { card, ability } => {
                self.acted();
                self.use_paid(card, ability, events);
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
                let Some(Frame::PayOrEndRun(source)) = self.frames.pop() else {
                    unreachable!("only a run asks for one of several costs");
                };
                self.pay(cost, source, events);
            }
            Choice::PayFromCard(from_card) => match self.frames.pop() {
                Some(Frame::Pay(amount)) => self.pay_split(amount, from_card, events),
                other => unreachable!("only costs are split, not {other:?}"),
            },
            Choice::Access(candidate) => self.access(candidate, events),
            Choice::TrashAccessed => self.pay_to_trash(),
            Choice::TrashAccessedWith(id) => self.trash_accessed_with(id, events),
            Choice::Pass => match self.frames.last() {
                Some(Frame::Reaction(_)) => self.reaction().retain(|p| p.side != side),
                Some(Frame::Target(effect)) => {
                    if *effect == Effect::SearchForNonAgenda {
                        self.state.finish_search(side, None, events);
                    }
                    self.frames.pop();
                }
                Some(Frame::PayOrEndRun(_)) => self.end_the_run(),
                Some(Frame::Access(_)) => {}
                _ => self.pass_priority(),
            },
        }
    }

    /// The card starting a run: an event in play or an installed card.
    fn running_card(&self, id: ObjectId) -> Card {
        let played = self.state.play_area.iter().map(|played| played.card);
        played
            .chain(self.state.active_cards(Side::Runner))
            .find(|card| card.id == id)
            .expect("a card stays put while its server is chosen")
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
