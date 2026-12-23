//! Plays the Runner well enough to practise against: builds a rig, watches its
//! money, and runs when what is inside is worth what it costs to get there.
//!
//! Everything is weighed in credits. A click spent on the basic action is worth
//! 1, so anything worth less than that is not done.

use std::collections::HashMap;

use icebreach_engine::ability::{Change, Constant, Stat};
use icebreach_engine::{
    Ability, Candidate, Card, CardDef, CardType, Cards, Choice, Condition, Cost, Counter,
    DamageKind, Decision, DecisionKind, Destination, Effect, Event, Game, IceKind, InstalledView,
    ObjectId, RunPlan, ServerId, ServerView, Side, Subtype, View,
};

use crate::reading;
use crate::scoreboard::Player;
use crate::tactics::Tactic;

/// What being stopped by ice costs beyond what is behind it.
const STOPPED: f32 = 6.0;
/// Agenda points on an average Corp card. Decks must hold about this many
/// [1.4.6a].
const POINTS_PER_CARD: f32 = 0.42;
/// What a card in the grip is worth.
const CARD: f32 = 1.5;
/// What a click is worth beyond the one an action always takes.
const CLICK: f32 = 1.5;
/// What it costs to live with a tag.
const TAG: f32 = 3.5;
/// What an installed program is worth.
const PROGRAM: f32 = 5.0;

/// What kind of Runner this is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Habits {
    /// What an agenda point is worth.
    point: f32,
    /// How much a card the Corp hid in a remote looks like an agenda, where 1
    /// is a fair guess.
    suspicion: f32,
    /// How much it fears ice it has not seen, where 1 is a fair guess.
    fear: f32,
    /// The fewest cards it wants in the grip to face such ice.
    grip: usize,
    /// How much it likes to build its board, where 1 is what that is worth.
    building: f32,
}

impl Habits {
    const BALANCED: Self = Self {
        point: 6.0,
        suspicion: 1.0,
        fear: 1.0,
        grip: 3,
        building: 1.0,
    };
    const BOLD: Self = Self {
        point: 8.0,
        suspicion: 1.25,
        fear: 0.5,
        grip: 2,
        building: 0.85,
    };
    const CAREFUL: Self = Self {
        point: 5.0,
        suspicion: 0.8,
        fear: 1.5,
        grip: 4,
        building: 1.4,
    };
}

impl Default for Habits {
    fn default() -> Self {
        Self::BALANCED
    }
}

/// The practice Runner, and what it remembers from earlier accesses.
#[derive(Clone, Debug, Default)]
pub struct Runner {
    habits: Habits,
    /// Cards seen in remotes, which may be face down again.
    known: HashMap<ObjectId, &'static CardDef>,
    /// How many cards on top of R&D it has already seen and left there.
    seen_in_rd: usize,
    /// How many cards in HQ it has probably already seen.
    seen_in_hq: usize,
    /// The server being breached, and how many cards it accessed from R&D.
    breach: Option<(ServerId, usize)>,
    /// Whether it breached HQ this turn.
    been_to_hq: bool,
    /// What it has made up its mind to do about the ice it is at.
    tactic: Option<Tactic>,
}

impl Player for Runner {
    fn answer(&mut self, game: &Game) -> Option<Choice> {
        let decision = game.decision().filter(|d| d.side == Side::Runner)?;
        if let [only] = decision.options[..] {
            return Some(only);
        }
        let view = game.view(Side::Runner);
        if is_encounter(&view, decision) {
            let run = view.run.as_ref()?;
            let mut tactic = self.tactic.take().or_else(|| {
                let thinking = self.thinking(game, view.clone(), decision);
                let inside = thinking.worth_of_breaching(run.server, 0);
                best_tactic(&view, inside).map(|(tactic, _)| tactic)
            })?;
            let next = tactic.next(&view, decision);
            self.tactic = Some(tactic);
            return Some(next);
        }
        let choice = self.thinking(game, view, decision).choose(decision.kind);
        choice
            .filter(|choice| decision.options.contains(choice))
            .or_else(|| decision.options.first().copied())
    }

    fn saw(&mut self, event: &Event) {
        match event {
            Event::TurnBegan { .. } => self.been_to_hq = false,
            Event::IceEncountered { .. } => self.tactic = None,
            Event::Breached { server } => {
                self.breach = Some((*server, 0));
                self.been_to_hq |= *server == ServerId::Hq;
            }
            Event::RunEnded { .. } => {
                self.breach = None;
                self.tactic = None;
            }
            Event::Accessed { card, server, .. } => {
                if let Some(card) = card.known.filter(|_| server.is_remote()) {
                    self.known.insert(card.id, card.def);
                }
                match &mut self.breach {
                    Some((ServerId::Rd, depth)) => {
                        *depth += 1;
                        self.seen_in_rd = self.seen_in_rd.max(*depth);
                    }
                    Some((ServerId::Hq, _)) => self.seen_in_hq += 1,
                    _ => {}
                }
            }
            Event::Stolen { .. }
            | Event::Trashed {
                side: Side::Corp, ..
            } => match &mut self.breach {
                Some((ServerId::Rd, depth)) => {
                    *depth = depth.saturating_sub(1);
                    self.seen_in_rd = self.seen_in_rd.saturating_sub(1);
                }
                Some((ServerId::Hq, _)) => self.seen_in_hq = self.seen_in_hq.saturating_sub(1),
                _ => {}
            },
            Event::Shuffled { side: Side::Corp } => self.seen_in_rd = 0,
            Event::Drew {
                side: Side::Corp,
                cards,
            } => {
                let drawn = match cards {
                    Cards::Known(cards) => cards.len(),
                    Cards::Hidden(cards) => *cards,
                };
                self.seen_in_rd = self.seen_in_rd.saturating_sub(drawn);
            }
            // Whatever leaves HQ may well be a card it has seen there.
            Event::Installed {
                side: Side::Corp, ..
            }
            | Event::Played {
                side: Side::Corp, ..
            }
            | Event::Discarded {
                side: Side::Corp, ..
            } => self.seen_in_hq = self.seen_in_hq.saturating_sub(1),
            _ => {}
        }
    }
}

impl Runner {
    /// One of each kind.
    #[must_use]
    pub fn kinds() -> [Self; 3] {
        [Self::default(), Self::bold(), Self::careful()]
    }

    /// The same memories, but another kind of Runner.
    pub(crate) fn as_kind(&self, kind: usize) -> Self {
        let kinds = [Habits::BALANCED, Habits::BOLD, Habits::CAREFUL];
        Self {
            habits: kinds[kind % kinds.len()],
            ..self.clone()
        }
    }

    /// Runs early and often, and believes that everything is an agenda.
    #[must_use]
    pub fn bold() -> Self {
        Self {
            habits: Habits::BOLD,
            ..Self::default()
        }
    }

    /// Builds its board first, and is slow to run into the unknown.
    #[must_use]
    pub fn careful() -> Self {
        Self {
            habits: Habits::CAREFUL,
            ..Self::default()
        }
    }

    const fn thinking<'a>(
        &'a self,
        game: &'a Game,
        view: View,
        decision: &'a Decision,
    ) -> Thinking<'a> {
        Thinking {
            memory: self,
            game,
            view,
            options: decision.options.as_slice(),
        }
    }
}

/// Whether the Runner is to break ice or let its subroutines fire.
fn is_encounter(view: &View, decision: &Decision) -> bool {
    let kinds = [
        DecisionKind::Window,
        DecisionKind::Break,
        DecisionKind::SplitPayment,
    ];
    let encounter = view.run.as_ref().and_then(|run| run.encounter.as_ref());
    encounter.is_some() && decision.side == Side::Runner && kinds.contains(&decision.kind)
}

/// One decision.
struct Thinking<'a> {
    memory: &'a Runner,
    game: &'a Game,
    view: View,
    options: &'a [Choice],
}

/// What it takes to get to a server past the ice that is already rezzed.
struct Way {
    /// Everything spent and lost on the way.
    cost: f32,
    /// Credits left on arrival.
    credits: u32,
    /// Cards left in the grip on arrival.
    grip: usize,
}

impl Thinking<'_> {
    fn choose(&self, kind: DecisionKind) -> Option<Choice> {
        match kind {
            DecisionKind::Mulligan => Some(self.mulligan()),
            DecisionKind::Action => self.action(),
            DecisionKind::Server => self.best_run(f32::MIN).map(|(choice, _)| choice),
            DecisionKind::JackOut => Some(self.jack_out()),
            DecisionKind::SplitPayment => self.best(|choice| match choice {
                Choice::PayFromCard(amount) => amount as f32,
                _ => -1.0,
            }),
            DecisionKind::Pay => self.pay(),
            DecisionKind::Access => self.access(),
            DecisionKind::TrashAccessed => Some(self.trash_accessed()),
            DecisionKind::Discard | DecisionKind::TrashFromHand => self.best(|choice| {
                let card = self.view.own.hand.iter().find(|card| match choice {
                    Choice::Discard(id) => card.id == id,
                    _ => false,
                });
                card.map_or(0.0, |card| -self.worth_keeping(*card))
            }),
            DecisionKind::MakeRoom => self.make_room(),
            DecisionKind::Install => self.best(|choice| match choice {
                Choice::Install { card: id, at } => {
                    let card = self.view.own.hand.iter().find(|card| card.id == id);
                    card.map_or(0.0, |card| self.worth_of_installing(card.def, at))
                }
                _ => 0.5,
            }),
            DecisionKind::Trigger => self
                .options
                .iter()
                .copied()
                .find(|choice| matches!(choice, Choice::Trigger(_))),
            DecisionKind::EndTurn
            | DecisionKind::Window
            | DecisionKind::Break
            | DecisionKind::Target
            | DecisionKind::Option
            | DecisionKind::Search => None,
        }
    }

    fn best(&self, worth: impl Fn(Choice) -> f32) -> Option<Choice> {
        let weighed = self.options.iter().map(|choice| (*choice, worth(*choice)));
        weighed
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(choice, _)| choice)
    }

    fn credits(&self) -> u32 {
        self.view.own.credits
    }

    fn grip(&self) -> usize {
        self.view.own.hand.len()
    }

    fn installed(&self, card: &str) -> Option<&InstalledView> {
        let mut rig = self.view.rig.iter();
        rig.find(|installed| {
            installed
                .card
                .known
                .is_some_and(|known| known.def.id == card)
        })
    }

    fn rig(&self) -> impl Iterator<Item = &'static CardDef> {
        let known = self.view.rig.iter().filter_map(|card| card.card.known);
        known.map(|card| card.def)
    }

    fn server(&self, id: ServerId) -> Option<&ServerView> {
        self.view.servers.iter().find(|server| server.id == id)
    }

    /// What an installed Corp card is, if it is face up or was seen before.
    fn known(&self, installed: &InstalledView) -> Option<&'static CardDef> {
        let seen = || self.memory.known.get(&installed.card.id).copied();
        installed.card.known.map(|card| card.def).or_else(seen)
    }

    /// Whether the Corp is about to win unless something is done.
    fn is_desperate(&self) -> bool {
        self.view.opponent.points + 2 >= self.game.points_to_win()
    }

    /// Keeps a hand that can pay for itself.
    fn mulligan(&self) -> Choice {
        let hand = || self.view.own.hand.iter().map(|card| card.def);
        let money = hand().filter(|def| is_economy(def)).count();
        let breakers = hand().filter(|def| def.is_icebreaker()).count();
        if money >= 1 && money + breakers >= 2 {
            Choice::Keep
        } else {
            Choice::Mulligan
        }
    }

    fn action(&self) -> Option<Choice> {
        let build = self.best(|choice| self.worth(choice))?;
        let run = self.best_run(self.worth(build));
        run.map(|(run, _)| run).or(Some(build))
    }

    /// What an action that is not a run is worth.
    fn worth(&self, choice: Choice) -> f32 {
        let in_grip = |id| self.view.own.hand.iter().find(|card| card.id == id);
        match choice {
            Choice::GainCredit => 1.0,
            Choice::Draw => self.worth_of_drawing(),
            Choice::RemoveTag => 3.5,
            Choice::Play(id) => in_grip(id).map_or(0.0, |card| self.worth_of_playing(card.def)),
            Choice::Install { card, at } => in_grip(card).map_or(0.0, |card| {
                self.worth_of_installing(card.def, at) * self.memory.habits.building
            }),
            Choice::Use(id) => {
                let mut rig = self.view.rig.iter();
                rig.find(|installed| installed.card.id == id)
                    .map_or(0.0, |installed| self.worth_of_using(installed))
            }
            _ => 0.0,
        }
    }

    /// Drawing is worth less the more there is to do already.
    fn worth_of_drawing(&self) -> f32 {
        if self.view.own.deck_size == 0 {
            return 0.0;
        }
        let each = match self.grip() {
            0 | 1 => 3.0,
            2 => 2.2,
            3 => 1.6,
            4 => 1.1,
            _ => 0.3,
        };
        // Verbal Plasticity draws 2 the first time each turn, and drawing
        // first is as good a guess as any at whether it has been used.
        let doubled = self.installed("verbal_plasticity").is_some() && self.view.own.clicks == 4;
        if doubled { each * 1.7 } else { each }
    }

    /// Whether this many more cards would still fit in the hand.
    fn has_space(&self, cards: usize) -> bool {
        let limit = usize::try_from(self.view.own.maximum_hand_size).unwrap_or(0);
        self.grip() - 1 + cards <= limit + 1
    }

    fn worth_of_playing(&self, def: &CardDef) -> f32 {
        let last_click = self.view.own.clicks == 1;
        match def.id {
            "sure_gamble" => 5.0,
            "wildcat_strike" if self.has_space(4) => 4.0,
            "wildcat_strike" => 2.5,
            "creative_commission" if last_click => 4.0,
            "creative_commission" => 2.6,
            "vrcation" if self.has_space(4) && last_click => 4.5,
            "vrcation" if self.has_space(4) => 3.0,
            _ => 0.0,
        }
    }

    fn worth_of_using(&self, installed: &InstalledView) -> f32 {
        let Some(card) = installed.card.known else {
            return 0.0;
        };
        let virus = installed.counters[Counter::Virus];
        match card.def.id {
            "telework_contract" => 3.2,
            "pennyshaver" => installed.counters[Counter::Credit] as f32 + 1.0,
            "smartware_distributor" if installed.counters[Counter::Credit] < 4 => 2.0,
            // Every turn it waits is worth 2 credits, until the Corp purges.
            "fermenter" if virus >= 4 || self.credits() < 3 => 2.0 * virus as f32 - 2.0,
            _ => 0.0,
        }
    }

    fn worth_of_installing(&self, def: &CardDef, at: Destination) -> f32 {
        if def.unique && self.installed(def.id).is_some() {
            return 0.0;
        }
        let memory = match def.card_type {
            CardType::Program { memory, .. } => memory,
            _ => 0,
        };
        if self.view.memory_used + memory > self.view.memory_limit {
            return 0.0;
        }
        if def.is_icebreaker() {
            return self.worth_of_a_breaker(def);
        }
        let turns_left = if self.view.turn < 16 { 1.0 } else { 0.5 };
        match def.id {
            "telework_contract" => 4.0,
            "smartware_distributor" => 2.6 * turns_left,
            "red_team" => 4.0 * turns_left,
            "fermenter" => 3.0,
            "cookbook" => 2.0 * turns_left,
            "verbal_plasticity" => 3.0 * turns_left,
            "docklands_pass" => 2.8 * turns_left,
            "pennyshaver" => 4.0 * turns_left,
            "carnivore" => 2.2 * turns_left,
            "leech" => 2.4 * turns_left,
            "botulus" => self.worth_of_a_trojan(at),
            _ => 1.5,
        }
    }

    fn worth_of_a_breaker(&self, def: &CardDef) -> f32 {
        let mut rig = self.rig().filter(|def| def.is_icebreaker());
        let kinds = broken_kinds(def);
        let [kind] = kinds[..] else {
            // Mayfly breaks anything, but only once. It waits for a run that
            // needs it now.
            let has_one = rig.any(|other| broken_kinds(other).len() > 1);
            let stuck = self.stuck_at().is_some();
            return if stuck && !has_one && self.credits() >= 5 {
                3.0
            } else {
                0.0
            };
        };
        if rig.any(|other| broken_kinds(other) == [kind]) {
            return 0.0;
        }
        let ice = self.view.servers.iter().flat_map(|server| &server.ice);
        let met = ice.filter(|ice| {
            ice.card
                .known
                .is_some_and(|card| ice_kind(card.def) == kind)
        });
        // Carmen is cheaper after a successful run, so it can wait a little.
        3.0 + 2.0 * met.count().min(3) as f32
    }

    /// Botulus belongs on ice that nothing else can break.
    fn worth_of_a_trojan(&self, at: Destination) -> f32 {
        let Destination::On(id) = at else {
            return 0.0;
        };
        let hosted = self.view.rig.iter().any(|card| card.host == Some(id));
        let mut servers = self.view.servers.iter();
        let Some((server, ice)) = servers.find_map(|server| {
            let ice = server.ice.iter().find(|ice| ice.card.id == id)?;
            Some((server, ice))
        }) else {
            return 0.0;
        };
        if hosted || server.id == ServerId::Archives {
            return 0.0;
        }
        let unbreakable = self.stuck_at() == Some(id);
        let remote = server.id.is_remote() && !server.root.is_empty();
        let strength = ice.strength.unwrap_or(2) as f32;
        1.0 + 0.3 * strength + if unbreakable { 1.5 } else { 0.0 } + if remote { 0.7 } else { 0.0 }
    }

    /// Rezzed ice that ends the run and that no installed icebreaker breaks.
    fn stuck_at(&self) -> Option<ObjectId> {
        let breaks = |kind| self.rig().any(|def| broken_kinds(def) == [kind]);
        let ice = self.view.servers.iter().flat_map(|server| &server.ice);
        ice.filter_map(|ice| ice.card.known)
            .find(|card| !breaks(ice_kind(card.def)))
            .map(|card| card.id)
    }

    /// The run most worth making among everything that could start one, and
    /// what it is worth, if that is `more_than` this.
    fn best_run(&self, more_than: f32) -> Option<(Choice, f32)> {
        let mut best: Option<(Choice, f32)> = None;
        for choice in self.options {
            let plan = match choice {
                Choice::Run(_) => None,
                Choice::Play(id) => {
                    let mut hand = self.view.own.hand.iter();
                    let Some(plan) = hand.find(|card| card.id == *id).and_then(run_plan) else {
                        continue;
                    };
                    Some(plan)
                }
                Choice::Use(id) => {
                    let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
                    let card = rig.find(|card| card.id == *id);
                    let Some(plan) = card.as_ref().and_then(run_plan) else {
                        continue;
                    };
                    Some(plan)
                }
                _ => continue,
            };
            let least = |best: Option<(Choice, f32)>| best.map_or(more_than, |(_, most)| most);
            // Getting in is never better than free, so most runs need no more
            // thought.
            let servers = self.view.servers.iter().map(|server| server.id);
            let goals = servers.filter(|server| match choice {
                Choice::Run(id) => id == server,
                _ => true,
            });
            let goals = goals.map(|server| (server, self.prize(server, plan)));
            let goals: Vec<_> = goals.filter(|(_, prize)| *prize > least(best)).collect();
            if goals.is_empty() {
                continue;
            }
            let mut start = self.game.fork();
            if start.choose(*choice).is_err() {
                continue;
            }
            let to_choose = start
                .decision()
                .is_some_and(|decision| decision.kind == DecisionKind::Server);
            for (server, prize) in goals {
                if prize <= least(best) {
                    continue;
                }
                let mut start = start.fork();
                if to_choose && start.choose(Choice::Run(server)).is_err() {
                    continue;
                }
                let run = start.view(Side::Runner).run;
                if run.is_none_or(|run| run.server != server) {
                    continue;
                }
                let worth = self.worth_of_running(server, plan, start, prize);
                if let Some(worth) = worth.filter(|worth| *worth > least(best)) {
                    best = Some((*choice, worth));
                }
            }
        }
        best
    }

    /// What a run would be worth if it cost nothing and nothing went wrong.
    fn prize(&self, server: ServerId, plan: Option<&RunPlan>) -> f32 {
        let effects = || plan.into_iter().flat_map(|plan| &plan.if_successful);
        let extra: f32 = effects()
            .map(|effect| match effect {
                Effect::TakeCredits(amount) => *amount as f32,
                Effect::Draw(cards) => cards.least() as f32 * CARD,
                _ => 0.0,
            })
            .sum();
        // The card that starts the run could have been kept for later.
        let card = if self.is_playing_a_card(plan) {
            CARD
        } else {
            0.0
        };
        self.worth_of_breaching(server, more_accesses(plan)) + extra + self.worth_of_success(server)
            - card
    }

    /// What a run is worth that has got as far as `start`, or nothing if it
    /// should not be made at all.
    fn worth_of_running(
        &self,
        server: ServerId,
        plan: Option<&RunPlan>,
        start: Game,
        prize: f32,
    ) -> Option<f32> {
        let inside = self.worth_of_breaching(server, more_accesses(plan));
        let during = plan.into_iter().flat_map(|plan| &plan.during);
        let dearer = during.filter(|change| change.stat == Stat::RezCost);
        let dearer = dearer.map(|change| change.by.least()).sum();
        let way = self.way_in(start, inside)?;
        let (through, trouble) = self.unknown_ice(self.server(server)?, &way, dearer)?;
        if self.might_be_flatlined(server, way.grip) {
            return None;
        }
        // Failing loses all of it, along with any card that was played.
        let lost = if self.is_playing_a_card(plan) {
            CARD
        } else {
            0.0
        };
        Some(through * (prize + lost) - lost - way.cost - trouble)
    }

    fn is_playing_a_card(&self, plan: Option<&RunPlan>) -> bool {
        plan.is_some_and(|plan| self.view.own.hand.iter().any(|c| run_plan(c) == Some(plan)))
    }

    /// What the Runner's own cards give for getting in at all.
    fn worth_of_success(&self, server: ServerId) -> f32 {
        let mut worth = 0.0;
        if self.installed("pennyshaver").is_some() {
            worth += 1.0;
        }
        if self.installed("leech").is_some() && !server.is_remote() {
            worth += 1.0;
        }
        let waiting = self.view.own.hand.iter().any(|card| {
            let cheaper = |ability: &Ability| {
                matches!(
                    ability,
                    Ability::Always(Constant::Change(Change {
                        stat: Stat::InstallCost,
                        only_if: Some(Condition::SuccessfulRunThisTurn),
                        ..
                    }))
                )
            };
            card.def.abilities.iter().any(cheaper) && self.worth_of_a_breaker(card.def) > 0.0
        });
        if waiting && self.view.own.clicks > 1 {
            worth += 2.0;
        }
        worth
    }

    /// What the Runner can expect to find in a server.
    fn worth_of_breaching(&self, server: ServerId, extra: usize) -> f32 {
        let opponent = &self.view.opponent;
        match server {
            ServerId::Hq if opponent.hand_size == 0 => 0.0,
            ServerId::Hq => {
                let pass = self.installed("docklands_pass").is_some() && !self.memory.been_to_hq;
                let cards = (1 + extra + usize::from(pass)).min(opponent.hand_size) as f32;
                let hand = opponent.hand_size as f32;
                let unseen = (hand - self.memory.seen_in_hq as f32).max(0.0) / hand;
                cards * unseen * POINTS_PER_CARD * self.memory.habits.point
            }
            ServerId::Rd => {
                let cards = (1 + extra).min(opponent.deck_size);
                let unseen = cards.saturating_sub(self.memory.seen_in_rd);
                unseen as f32 * POINTS_PER_CARD * self.memory.habits.point
            }
            ServerId::Archives => {
                let agendas = opponent.discard.iter().filter_map(|card| points(card.def));
                // The Corp seldom lets an agenda go there.
                let hidden = opponent.facedown_discards as f32 * 0.15;
                (agendas.sum::<u32>() as f32 + hidden) * self.memory.habits.point
            }
            ServerId::Remote(_) => self.server(server).map_or(0.0, |server| {
                let guarded = !server.ice.is_empty();
                let cards = server.root.iter();
                cards.map(|card| self.worth_in_remote(card, guarded)).sum()
            }),
        }
    }

    fn worth_in_remote(&self, card: &InstalledView, guarded: bool) -> f32 {
        let urgent = if self.is_desperate() { 2.0 } else { 1.0 };
        let Some(def) = self.known(card) else {
            // Most Corps only advance or hide away what matters.
            let agenda = match (card.counters[Counter::Advancement], guarded) {
                (1.., _) => 0.75,
                (0, true) => 0.5,
                (0, false) => 0.2,
            };
            let agenda = (agenda * self.memory.habits.suspicion).min(1.0);
            return agenda * 2.1 * self.memory.habits.point * urgent + (1.0 - agenda) * 1.5;
        };
        if let Some(points) = points(def) {
            return points as f32 * self.memory.habits.point * urgent;
        }
        self.worth_of_trashing(def, card.counters[Counter::Credit], card.faceup)
    }

    /// What it is worth to be rid of a Corp card, after paying to trash it.
    fn worth_of_trashing(&self, def: &CardDef, credits: u32, faceup: bool) -> f32 {
        let (CardType::Asset { trash_cost } | CardType::Upgrade { trash_cost }) = def.card_type
        else {
            return 0.0;
        };
        if trash_cost > self.credits() {
            return 0.0;
        }
        let gone = match def.id {
            "nico_campaign" | "regolith_mining_license" if faceup => credits as f32 * 0.8,
            "nico_campaign" | "regolith_mining_license" => 6.0,
            "clearinghouse" => 6.0,
            "manegarm_skunkworks" => 5.0,
            "malapert_data_vault" => 3.5,
            _ => 2.0,
        };
        (gone - trash_cost as f32).max(0.0)
    }

    /// Whether a trap in there could do more damage than the Runner has cards.
    /// A Corp about to win has to be stopped all the same.
    fn might_be_flatlined(&self, server: ServerId, grip: usize) -> bool {
        let Some(server) = self.server(server).filter(|server| server.id.is_remote()) else {
            return false;
        };
        let damage = |card: &InstalledView| {
            let advanced = 2 + card.counters[Counter::Advancement] as usize;
            match self.known(card) {
                Some(def) if def.id == "urtica_cipher" => advanced,
                Some(_) => 0,
                None if self.is_desperate() => 0,
                None => advanced,
            }
        };
        server.root.iter().any(|card| damage(card) > grip)
    }

    /// Plays a run on a copy of the game, up to the server itself, as if the
    /// Corp rezzes nothing more. Nothing that depends on chance or on hidden
    /// cards is looked at.
    fn way_in(&self, mut game: Game, inside: f32) -> Option<Way> {
        let mut at: Option<(ObjectId, Tactic)> = None;
        loop {
            let view = game.view(Side::Runner);
            let run = view.run.as_ref()?;
            let decision = game.decision()?;
            if decision.kind == DecisionKind::JackOut && run.ice_ahead == 0 {
                return Some(self.arrival(&view));
            }
            let next = match (decision.side, decision.kind) {
                (Side::Runner, DecisionKind::JackOut) => Choice::Continue,
                (Side::Runner, _) if is_encounter(&view, decision) => {
                    let ice = run.ice?;
                    let known = at.take().filter(|(id, _)| *id == ice);
                    let mut tactic = if let Some((_, tactic)) = known {
                        tactic
                    } else {
                        let (tactic, cost) = best_tactic(&view, inside)?;
                        if cost >= inside + STOPPED || leaves_it_to_chance(&view, &tactic) {
                            return None;
                        }
                        tactic
                    };
                    let next = tactic.next(&view, decision);
                    at = Some((ice, tactic));
                    next
                }
                (Side::Corp, DecisionKind::Window) => Choice::Pass,
                // Something on the ice for the Corp to decide. Take the first.
                (Side::Corp, _) => decision.options[0],
                (Side::Runner, _) => return None,
            };
            game.choose(next).ok()?;
        }
    }

    fn arrival(&self, view: &View) -> Way {
        let lost = |before: u32, after: u32| before.saturating_sub(after) as f32;
        let programs = |view: &View| view.rig.len() as f32;
        let virus = |view: &View| {
            let counters = view.rig.iter().map(|card| card.counters[Counter::Virus]);
            counters.sum::<u32>()
        };
        let in_action = self.view.run.is_none();
        // The first click is what every action costs.
        let clicks = lost(self.view.own.clicks, view.own.clicks) - f32::from(u8::from(in_action));
        let grip = self.grip().saturating_sub(view.own.hand.len()) as f32;
        let mayfly = self.installed("mayfly").is_some() && self.stuck_at().is_some();
        Way {
            cost: self.credits() as f32 - view.own.credits as f32
                + clicks.max(0.0) * CLICK
                + grip * CARD
                + (programs(&self.view) - programs(view)).max(0.0) * PROGRAM
                + lost(virus(&self.view), virus(view)) * 0.7
                + (view.tags.saturating_sub(self.view.tags)) as f32 * TAG
                + if mayfly { 2.0 } else { 0.0 },
            credits: view.own.credits,
            grip: view.own.hand.len(),
        }
    }

    /// The chance of getting past the ice nobody has seen yet, and what it is
    /// likely to cost. Nothing if the Runner has too few cards to risk it.
    fn unknown_ice(&self, server: &ServerView, way: &Way, dearer: u32) -> Option<(f32, f32)> {
        let ahead = self
            .view
            .run
            .as_ref()
            .map_or(server.ice.len(), |run| run.ice_ahead);
        let hidden = server.ice.iter().take(ahead).filter(|ice| !ice.faceup);
        let hidden = i32::try_from(hidden.count()).unwrap_or(i32::MAX);
        let rezzes = match self.view.opponent.credits.saturating_sub(dearer) {
            0 => 0.0,
            1 | 2 => 0.3,
            3..=5 => 0.6,
            _ => 0.85_f32,
        };
        if hidden == 0 || rezzes == 0.0 {
            return Some((1.0, 0.0));
        }
        if way.grip < self.memory.habits.grip && !self.is_desperate() {
            return None;
        }
        let kinds = [IceKind::Barrier, IceKind::CodeGate, IceKind::Sentry];
        let breaks = |kind: &&IceKind| self.rig().any(|def| broken_kinds(def).contains(kind));
        let ready = kinds.iter().filter(breaks).count() as f32 / 3.0;
        let ready = ready * (way.credits as f32 / 5.0).min(1.0);
        let through = (1.0 - rezzes * 0.8 * (1.0 - ready)).powi(hidden);
        let each = rezzes * (3.0 * ready + 1.5);
        let fear = self.memory.habits.fear;
        // Making the Corp pay for its ice is worth something in itself.
        let trouble = hidden as f32 * (each * fear - rezzes * 1.5);
        Some((through.powf(fear), trouble))
    }

    /// Carries on for as long as the rest of the way is worth it.
    fn jack_out(&self) -> Choice {
        let Some(run) = &self.view.run else {
            return Choice::Continue;
        };
        if run.ice_ahead == 0 {
            return if self.might_be_flatlined(run.server, self.grip()) {
                Choice::JackOut
            } else {
                Choice::Continue
            };
        }
        let inside = self.worth_of_breaching(run.server, 0);
        let mut start = self.game.fork();
        let carries_on = start.choose(Choice::Continue).is_ok();
        let worth = || {
            let way = self.way_in(start, inside)?;
            let (through, trouble) = self.unknown_ice(self.server(run.server)?, &way, 0)?;
            Some(through * (inside + 1.0) - way.cost - trouble)
        };
        if carries_on && worth().is_some_and(|worth| worth > 0.0) {
            Choice::Continue
        } else {
            Choice::JackOut
        }
    }

    /// Pays to get in if what is inside is worth it.
    fn pay(&self) -> Option<Choice> {
        let run = self.view.run.as_ref()?;
        let inside = self.worth_of_breaching(run.server, 0);
        let price = |cost: Cost| match cost {
            Cost::Credits(amount) => amount as f32,
            Cost::Clicks(amount) | Cost::LoseClicks(amount) => amount as f32 * CLICK,
            Cost::Counters(_, amount) => amount as f32,
            Cost::TakeTags(amount) => amount as f32 * TAG,
            Cost::TrashFromHand(cards) => cards as f32 * CARD,
            Cost::TrashThis | Cost::RemoveThis => CARD,
        };
        self.best(|choice| match choice {
            Choice::Pay(cost) => inside - price(cost),
            _ => 0.0,
        })
    }

    /// Takes the cards on the table first, and saves known traps for last.
    fn access(&self) -> Option<Choice> {
        let installed = self.view.servers.iter().flat_map(|server| &server.root);
        let installed: Vec<&InstalledView> = installed.collect();
        self.best(|choice| match choice {
            Choice::Access(Candidate::Card(id)) => {
                let card = installed.iter().find(|card| card.card.id == id);
                let trap = card
                    .and_then(|card| self.known(card))
                    .is_some_and(|def| def.id == "urtica_cipher");
                if trap { -1.0 } else { 1.0 }
            }
            _ => 0.0,
        })
    }

    fn trash_accessed(&self) -> Choice {
        let accessing = self.view.run.as_ref().and_then(|run| run.accessing);
        let Some(card) = accessing.and_then(|card| card.known) else {
            return Choice::Pass;
        };
        // An agenda is better stolen than trashed.
        if points(card.def).is_some() {
            return Choice::Pass;
        }
        let installed = self.view.servers.iter().flat_map(|server| &server.root);
        let installed = installed.clone().find(|i| i.card.id == card.id);
        let (credits, faceup) =
            installed.map_or((0, false), |i| (i.counters[Counter::Credit], i.faceup));
        let worth = self.worth_of_trashing(card.def, credits, faceup);
        let with = self
            .options
            .iter()
            .find(|choice| matches!(choice, Choice::TrashAccessedWith(_)));
        if let Some(with) = with {
            // Two cards nobody will miss are cheaper than most credits.
            let trouble = card.def.is_ice() || worth > 0.0 || is_economy(card.def);
            if trouble && self.grip() >= 5 {
                return *with;
            }
        }
        if worth > 0.5 && self.options.contains(&Choice::TrashAccessed) {
            Choice::TrashAccessed
        } else {
            Choice::Pass
        }
    }

    /// Lets go of whatever is worth least, and only when it has to.
    fn make_room(&self) -> Option<Choice> {
        if self.options.contains(&Choice::Done) {
            return Some(Choice::Done);
        }
        self.best(|choice| {
            let Choice::Trash(id) = choice else {
                return f32::MIN;
            };
            let mut rig = self.view.rig.iter().filter_map(|card| card.card.known);
            let def = rig.find(|card| card.id == id).map(|card| card.def);
            match def {
                Some(def) if broken_kinds(def).len() == 1 => -3.0,
                Some(def) if def.is_icebreaker() => -2.0,
                _ => -1.0,
            }
        })
    }

    /// How much a card in the grip would be missed.
    fn worth_keeping(&self, card: Card) -> f32 {
        let def = card.def;
        let same = |other: &&Card| other.def.id == def.id && other.id != card.id;
        let copies = self.view.own.hand.iter().filter(same).count() as f32;
        let useless = def.unique && self.installed(def.id).is_some();
        let spare = def.is_icebreaker()
            && self
                .rig()
                .any(|other| broken_kinds(other) == broken_kinds(def));
        let worth = match def.card_type {
            _ if useless || spare => 0.0,
            CardType::Program { .. } if def.is_icebreaker() => 5.0,
            _ if def.id == "sure_gamble" => 5.0,
            _ if is_economy(def) => 4.0,
            CardType::Event => 3.0,
            _ => 2.5,
        };
        worth - copies
    }
}

/// The way to deal with the ice being encountered that costs least all told,
/// and what it costs. Being stopped costs whatever is `inside`.
fn best_tactic(view: &View, inside: f32) -> Option<(Tactic, f32)> {
    Tactic::lightest(view, |tactic| {
        let credits = view.own.credits.saturating_sub(tactic.credits);
        let left = unbroken(view, tactic);
        tactic.credits as f32
            + tactic.clicks as f32 * CLICK
            + tactic.virus as f32 * 0.7
            // Mayfly is gone once it has been used.
            + if tactic.trashes { 3.0 } else { 0.0 }
            + trouble(left, view, credits, view.own.hand.len(), inside)
    })
}

/// The subroutines that would still fire.
fn unbroken<'a>(view: &'a View, tactic: &Tactic) -> impl Iterator<Item = &'a [Effect]> {
    let breaks = tactic.breaks;
    let run = view.run.as_ref();
    let mut ice = view.servers.iter().flat_map(|server| &server.ice);
    let ice = ice.find(|ice| run.is_some_and(|run| run.ice == Some(ice.card.id)));
    let subroutines = ice.and_then(|ice| ice.card.known);
    let subroutines = subroutines.map(|card| card.def.subroutines());
    let broken = run.and_then(|run| run.encounter.as_ref());
    let broken = broken.map_or(&[][..], |encounter| &encounter.broken);
    let subroutines = subroutines.into_iter().flatten().zip(broken).enumerate();
    subroutines
        .filter(move |(index, (_, broken))| !**broken && breaks & (1 << index) == 0)
        .map(|(_, (effects, _))| effects)
}

/// What it costs to let these subroutines fire.
fn trouble<'a>(
    subroutines: impl Iterator<Item = &'a [Effect]>,
    view: &View,
    mut credits: u32,
    grip: usize,
    inside: f32,
) -> f32 {
    let stopped = inside + STOPPED;
    let has_program = view.rig.iter().any(|card| {
        let def = card.card.known.map(|card| card.def.card_type);
        matches!(def, Some(CardType::Program { .. }))
    });
    let mut damage = 0;
    let mut cost = 0.0;
    for effect in subroutines.flatten() {
        cost += match effect {
            Effect::EndRun | Effect::UnlessRunnerPays { .. } => stopped,
            Effect::If { condition, .. } => match condition {
                Condition::RunnerCreditsAtMost(most) if credits <= *most => stopped,
                Condition::RunnerCreditsAtMost(_) => 0.0,
                _ => stopped / 2.0,
            },
            Effect::OneOf { .. } => stopped.min(if has_program { PROGRAM } else { stopped }),
            Effect::RunnerLosesCredits(amount) => {
                let lost = credits.min(amount.least());
                credits -= lost;
                lost as f32
            }
            Effect::Damage(kind, amount) => {
                damage += amount.least() as usize;
                let each = match kind {
                    DamageKind::Net | DamageKind::Meat => CARD,
                    DamageKind::Core => 6.0,
                };
                amount.least() as f32 * each
            }
            Effect::GiveTags(amount) => amount.least() as f32 * TAG,
            Effect::GainCredits(amount) => amount.least() as f32 * 0.7,
            effect if reading::installs_inward(effect) => 5.0,
            effect if reading::trashes_from_rig(effect).is_some() && has_program => PROGRAM,
            _ => 0.0,
        };
    }
    match grip.checked_sub(damage) {
        None => 1_000.0,
        Some(0 | 1) if damage > 0 => cost + 3.0,
        Some(_) => cost,
    }
}

/// Whether what happens next cannot be known: the Corp picks, or it depends on
/// which card the damage hits.
fn leaves_it_to_chance(view: &View, tactic: &Tactic) -> bool {
    unbroken(view, tactic).any(|effects| {
        effects.iter().any(|effect| {
            matches!(effect, Effect::EndRun | Effect::OneOf { .. })
                || reading::ends_run_if(effect) == Some(&Condition::DamageTrashedOddCost)
        })
    })
}

/// How many more cards a card lets the Runner access in the run it starts.
fn more_accesses(plan: Option<&RunPlan>) -> usize {
    let effects = plan.into_iter().flat_map(|plan| &plan.if_successful);
    let more = effects.map(|effect| match effect {
        Effect::AccessMore(cards) => cards.least() as usize,
        _ => 0,
    });
    more.sum()
}

/// The run a card starts, if it does.
fn run_plan(card: &Card) -> Option<&'static RunPlan> {
    let mut effects = card.def.abilities.iter().flat_map(|ability| match ability {
        Ability::Play(effects) | Ability::Action { effects, .. } => effects.as_slice(),
        _ => &[],
    });
    effects.find_map(|effect| match effect {
        Effect::Run(plan) => Some(plan),
        _ => None,
    })
}

/// The kinds of ice an icebreaker works on.
fn broken_kinds(def: &CardDef) -> Vec<IceKind> {
    let effects = def.abilities.iter().flat_map(|ability| match ability {
        Ability::Paid { effects, .. } if def.is_icebreaker() => effects.as_slice(),
        _ => &[],
    });
    let mut kinds = Vec::new();
    for effect in effects {
        match effect {
            Effect::Break {
                kind: Some(kind), ..
            } => kinds.push(*kind),
            Effect::Break { kind: None, .. } => {
                kinds.extend([IceKind::Barrier, IceKind::CodeGate, IceKind::Sentry]);
            }
            _ => {}
        }
    }
    kinds
}

fn ice_kind(def: &CardDef) -> IceKind {
    match def.card_type {
        CardType::Ice { kind, .. } => kind,
        _ => unreachable!("only ice protects a server"),
    }
}

const fn points(def: &CardDef) -> Option<u32> {
    match def.card_type {
        CardType::Agenda { points, .. } => Some(points),
        _ => None,
    }
}

/// Whether a card is there to make money.
fn is_economy(def: &CardDef) -> bool {
    let pays = |effect: &Effect| match effect {
        Effect::GainCredits(_) | Effect::TakeCredits(_) => true,
        Effect::OneOf { options, .. } => options
            .iter()
            .any(|option| matches!(option.effects[..], [Effect::GainCredits(_)])),
        _ => false,
    };
    def.abilities.iter().any(|ability| match ability {
        Ability::Play(effects)
        | Ability::Action { effects, .. }
        | Ability::When { effects, .. } => effects.iter().any(pays),
        _ => false,
    }) && !def.is(Subtype::Trojan)
}

#[cfg(test)]
mod tests {
    use icebreach_engine::SeenCard;

    use super::*;
    use crate::decks::Matchup;

    fn card(game: &Game, side: Side) -> Card {
        game.view(side).own.hand[0]
    }

    fn accessed(card: Card, server: ServerId) -> Event {
        Event::Accessed {
            card: SeenCard::from(card),
            server,
            from_deck: server == ServerId::Rd,
        }
    }

    #[test]
    fn it_remembers_what_it_left_in_a_remote() {
        let (game, _) = Game::new(Matchup::Starter.setup(1)).expect("the decks can be played");
        let card = card(&game, Side::Corp);
        let mut runner = Runner::default();
        runner.saw(&accessed(card, ServerId::Hq));
        assert!(runner.known.is_empty(), "cards in HQ are shuffled away");
        runner.saw(&accessed(card, ServerId::Remote(1)));
        assert_eq!(runner.known[&card.id].id, card.def.id);
    }

    #[test]
    fn a_card_it_left_on_rd_is_new_only_once() {
        let (game, _) = Game::new(Matchup::Starter.setup(1)).expect("the decks can be played");
        let card = card(&game, Side::Corp);
        let mut runner = Runner::default();
        let worth = |runner: &Runner| {
            let thinking = Thinking {
                memory: runner,
                game: &game,
                view: game.view(Side::Runner),
                options: &[],
            };
            thinking.worth_of_breaching(ServerId::Rd, 0)
        };
        assert!(worth(&runner) > 0.0);
        for _ in 0..2 {
            runner.saw(&Event::Breached {
                server: ServerId::Rd,
            });
            runner.saw(&accessed(card, ServerId::Rd));
        }
        assert_eq!(runner.seen_in_rd, 1, "it was the same card both times");
        assert!(worth(&runner) <= 0.0);
        runner.saw(&Event::Drew {
            side: Side::Corp,
            cards: Cards::Hidden(1),
        });
        assert!(worth(&runner) > 0.0);
    }
}
