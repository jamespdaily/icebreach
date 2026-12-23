//! How instructions on cards are carried out, and how abilities are paid for.

use super::{Frame, Pending, Position};
use crate::ability::{
    Ability, Alternative, Amount, Condition, Counter, Do, Filter, Install, Limit, Pick, Stat,
    Which, Zone,
};
use crate::happening::Happening;
use crate::{Card, Choice, Cost, DecisionKind, Destination, Effect, Event, ObjectId, Side};

/// Whose ability is being carried out, and about what.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    /// Who carries it out.
    pub side: Side,
    /// The card it is on.
    pub source: Card,
    /// The card that set it off, or that it just found.
    pub it: Option<ObjectId>,
}

impl Context {
    pub const fn new(side: Side, source: Card) -> Self {
        Self {
            side,
            source,
            it: None,
        }
    }
}

impl Position {
    /// Lets every ability that was waiting for this happen next.
    pub(super) fn announce(&mut self, happening: Happening) {
        let pending = self.hear(happening);
        if !pending.is_empty() {
            self.frames.push(Frame::Reaction(pending));
        }
    }

    /// Notes that something happened. Returns the abilities it sets off.
    pub(super) fn hear(&mut self, happening: Happening) -> Vec<Pending> {
        let state = &self.state;
        let mut set_off = Vec::new();
        for source in state.listeners(happening) {
            for (index, ability) in source.def.abilities.iter().enumerate() {
                let Ability::When {
                    triggers,
                    limit,
                    optional,
                    effects,
                    ..
                } = ability
                else {
                    continue;
                };
                let waiting_for = |what| triggers.iter().any(|t| state.sets_off(t, what, source));
                let allowed = || match limit {
                    Limit::None => true,
                    Limit::FirstEachTurn => !state.history.iter().any(|past| waiting_for(*past)),
                    Limit::OncePerTurn => !state.used.contains(&(source.id, index)),
                };
                if waiting_for(happening) && allowed() {
                    set_off.push(Pending {
                        context: Context {
                            side: source.def.side,
                            source,
                            it: happening.subject(),
                        },
                        once: (*limit == Limit::OncePerTurn).then_some(index),
                        optional: *optional,
                        effects,
                    });
                }
            }
        }
        self.state.history.push(happening);
        set_off
    }

    pub(super) fn use_ability(
        &mut self,
        context: Context,
        effects: &'static [Effect],
        events: &mut Vec<Event>,
    ) {
        events.push(Event::AbilityUsed {
            side: context.side,
            card: context.source,
        });
        self.resolve(context, effects);
    }

    pub(super) fn resolve(&mut self, context: Context, effects: &'static [Effect]) {
        self.frames.push(Frame::Resolve { context, effects });
    }

    fn amount(&self, amount: Amount, context: Context) -> u32 {
        self.state.amount(amount, context.source.id)
    }

    fn cards(&self, amount: Amount, context: Context) -> usize {
        usize::try_from(self.amount(amount, context)).expect("cards are counted in small numbers")
    }

    fn which(&self, which: Which, context: Context) -> Option<ObjectId> {
        match which {
            Which::This => Some(context.source.id),
            Which::It => context.it,
            Which::Host => self.state.find_installed(context.source.id)?.host,
        }
    }

    /// Carries out one instruction. An instruction about a card that has left
    /// play does nothing.
    pub(super) fn apply(
        &mut self,
        effect: &'static Effect,
        context: Context,
        events: &mut Vec<Event>,
    ) {
        let Context { side, source, .. } = context;
        match effect {
            Effect::GainCredits(amount) => {
                let amount = self.amount(*amount, context);
                self.state.gain_credits(side, amount, events);
            }
            Effect::RunnerLosesCredits(amount) => {
                let amount = self.amount(*amount, context);
                self.state.lose_credits(Side::Runner, amount, events);
            }
            Effect::Draw(amount) => {
                let cards = self.cards(*amount, context);
                self.state.draw(side, cards, events);
            }
            Effect::GainClicks(amount) => self.state.gain_clicks(side, *amount, events),
            Effect::LoseClicks(amount) => self.state.lose_clicks(side, *amount, events),
            Effect::GiveTags(amount) => {
                let amount = self.amount(*amount, context);
                self.give_tags(amount, events);
            }
            Effect::Damage(kind, amount) => {
                let amount = self.amount(*amount, context);
                if amount > 0 {
                    self.state.damage(*kind, amount, events);
                }
            }
            Effect::Place(counter, amount, which) => {
                let amount = self.amount(*amount, context);
                if let Some(card) = self.which(*which, context) {
                    self.state.place(card, *counter, amount, events);
                }
            }
            Effect::TakeCredits(most) => self.take_credits(*most, context, events),
            Effect::TrashThis => {
                if self.state.find_installed(source.id).is_some() {
                    self.state.trash_installed(source.id, events);
                }
            }
            Effect::Derez(which) => {
                if let Some(card) = self.which(*which, context) {
                    self.state.derez(card, events);
                }
            }
            Effect::Pick(pick) => self.frames.push(Frame::Pick {
                context,
                effect,
                pick,
                chosen: Vec::new(),
            }),
            // The player may find nothing even if there is something [8.7.2e].
            Effect::Search(like) => {
                self.state.searching = Some(side);
                let turn = self.state.turn;
                let deck = self.state.players[side].deck.iter();
                let found = deck.filter(|card| like.fits(**card, None, turn));
                let options = found.map(|card| Choice::Target(card.id));
                let options = options.chain([Choice::Pass]).collect();
                self.frames.push(Frame::Search);
                self.ask_for(source, effect, side, DecisionKind::Search, options);
            }
            Effect::MayInstall(install) => {
                let mut options = self.installs(install, context);
                if !options.is_empty() {
                    options.push(Choice::Pass);
                    self.frames.push(Frame::MayInstall);
                    self.ask_for(source, effect, side, DecisionKind::Install, options);
                }
            }
            Effect::If {
                condition,
                then,
                otherwise,
            } => {
                let holds = self.state.holds(condition, source.id);
                self.resolve(context, if holds { then } else { otherwise });
            }
            // Either player's options may be ones that do nothing: picking is
            // not using an ability, so it need not change anything.
            Effect::OneOf { by, options } => {
                let open = |option: &Alternative| {
                    let holds = |condition: &Condition| self.state.holds(condition, source.id);
                    option.only_if.as_ref().is_none_or(holds)
                };
                let open = (0..options.len()).filter(|index| open(&options[*index]));
                let choices = open.map(Choice::Option).collect();
                self.frames.push(Frame::Options { context, options });
                self.ask_for(source, effect, *by, DecisionKind::Option, choices);
            }
            Effect::Pay { costs, then } => {
                if self.can_pay_all(costs, context) {
                    self.resolve(context, then);
                    self.pay_all(costs, context, events);
                }
            }
            Effect::UnlessRunnerPays { costs, effects } => {
                let options: Vec<Choice> = costs
                    .iter()
                    .filter(|cost| self.state.can_pay(Side::Runner, **cost, source.id))
                    .map(|cost| Choice::Pay(*cost))
                    .collect();
                if options.is_empty() {
                    self.resolve(context, effects);
                } else {
                    self.frames.push(Frame::Unless { context, effects });
                    let options = options.into_iter().chain([Choice::Pass]).collect();
                    self.ask_for(source, effect, Side::Runner, DecisionKind::Pay, options);
                }
            }
            Effect::Change(until, change) => {
                let changed = self.state.change(*until, change, source.id);
                if let (Some((card, amount)), Stat::Strength) = (changed, change.stat) {
                    events.push(if change.less {
                        Event::StrengthLost { card, amount }
                    } else {
                        Event::StrengthGained { card, amount }
                    });
                }
            }
            Effect::Forbid(until, what) => self.state.forbidden.push((*until, *what)),
            Effect::Run(plan) => {
                let servers = self.state.servers_to_run(plan.servers);
                match servers[..] {
                    [] => {}
                    [only] => self.begin_run(only, Some((source, plan)), events),
                    _ => {
                        self.frames.push(Frame::ChooseServer { source, plan });
                        let options = servers.into_iter().map(Choice::Run).collect();
                        self.ask_for(source, effect, Side::Runner, DecisionKind::Server, options);
                    }
                }
            }
            Effect::AccessMore(amount) => {
                let cards = self.cards(*amount, context);
                self.state.access_more(cards);
            }
            Effect::EndRun => self.end_the_run(),
            Effect::MayJackOut => self.ask_to_jack_out(),
            Effect::Break { up_to, .. } => self.frames.push(Frame::Break {
                left: *up_to,
                broken_any: false,
            }),
            Effect::BreakOnHost => self.frames.push(Frame::Break {
                left: 1,
                broken_any: false,
            }),
            Effect::AfterRun(effects) => {
                let after = &mut self.state.run_mut().after;
                let promised =
                    |(card, what): &(Card, &[Effect])| *card == source && *what == effects;
                if !after.iter().any(promised) {
                    after.push((source, effects));
                }
            }
        }
    }

    fn give_tags(&mut self, amount: u32, events: &mut Vec<Event>) {
        if amount > 0 {
            self.state.give_tags(amount, events);
            self.announce(Happening::TagsTaken);
        }
    }

    fn take_credits(&mut self, most: u32, context: Context, events: &mut Vec<Event>) {
        let Context { side, source, .. } = context;
        let Some(installed) = self.state.find_installed_mut(source.id) else {
            return;
        };
        let credits = &mut installed.counters[Counter::Credit];
        let amount = most.min(*credits);
        if amount == 0 {
            return;
        }
        *credits -= amount;
        let emptied = *credits == 0;
        self.state.players[side].credits += amount;
        events.push(Event::CreditsTaken {
            side,
            card: source.id,
            amount,
        });
        if emptied {
            self.announce(Happening::Emptied(source));
        }
    }

    /// Asks for one card at a time, then does what is to be done with them.
    pub(super) fn pick_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        pick: &'static Pick,
        chosen: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        let mut options = if chosen.len() < pick.at_most {
            self.candidates(&pick.from, &pick.like, context.side)
        } else {
            Vec::new()
        };
        options.retain(|card| !chosen.contains(&card.id));
        if options.is_empty() {
            self.do_to(pick.then, &chosen, context.side, events);
            return;
        }
        let stop = (chosen.len() >= pick.at_least).then_some(if chosen.is_empty() {
            Choice::Pass
        } else {
            Choice::Done
        });
        let options = options.into_iter().map(|card| Choice::Target(card.id));
        let options = options.chain(stop).collect();
        self.frames.push(Frame::Pick {
            context,
            effect,
            pick,
            chosen,
        });
        self.ask_for(
            context.source,
            effect,
            context.side,
            DecisionKind::Target,
            options,
        );
    }

    /// The cards in these places that are like this.
    fn candidates(&self, from: &[Zone], like: &Filter, side: Side) -> Vec<Card> {
        let state = &self.state;
        let player = &state.players[side];
        let mut cards = Vec::new();
        for zone in from {
            match zone {
                Zone::Installed(whose) => cards.extend(
                    state
                        .installed(*whose)
                        .filter(|installed| like.fits(installed.card, Some(installed), state.turn))
                        .map(|installed| installed.card),
                ),
                Zone::Hand => cards.extend(&player.hand),
                Zone::Discard => cards.extend(player.discard.iter().map(|d| d.card)),
            }
        }
        cards.retain(|card| {
            state.find_installed(card.id).is_some() || like.fits(*card, None, state.turn)
        });
        cards
    }

    pub(super) fn do_to(
        &mut self,
        what: Do,
        cards: &[ObjectId],
        side: Side,
        events: &mut Vec<Event>,
    ) {
        if cards.is_empty() {
            return;
        }
        match what {
            Do::Trash => {
                let installed = |id: &ObjectId| self.state.find_installed(*id).is_some();
                let (installed, in_hand): (Vec<_>, Vec<_>) =
                    cards.iter().copied().partition(installed);
                for id in installed {
                    self.state.trash_installed(id, events);
                }
                if !in_hand.is_empty() {
                    self.state.trash_from_hand(side, &in_hand, events);
                }
            }
            Do::Rez => {
                for id in cards {
                    self.rez(*id, events);
                }
            }
            Do::Place(counter, amount) => {
                for id in cards {
                    self.state.place(*id, counter, amount, events);
                }
            }
            Do::AddToHand => {
                for id in cards {
                    self.state.put_back(side, *id, false, events);
                }
            }
            Do::ShuffleIntoDeck => {
                for id in cards {
                    self.state.put_back(side, *id, true, events);
                }
                self.state.shuffle(side, events);
            }
            Do::InstallInward => {
                let server = self.state.run_mut().server;
                let at = Destination::Server(server);
                self.state.begin_install(side, cards[0], at, true);
                self.frames.push(Frame::Install);
            }
            Do::Swap => {
                if let [a, b] = cards {
                    self.state.swap_ice([*a, *b], events);
                }
            }
        }
    }

    /// Every way to install a card that this allows.
    fn installs(&self, install: &Install, context: Context) -> Vec<Choice> {
        let cards = self.candidates(&install.from, &install.like, context.side);
        cards
            .into_iter()
            .filter(|card| !install.only_it || context.it == Some(card.id))
            .flat_map(|card| {
                let at = self.destinations(card).into_iter();
                at.map(move |at| Choice::Install { card: card.id, at })
            })
            .collect()
    }

    /// Finishes searching a deck. The rest of the ability can go on to use the
    /// card that was found.
    pub(super) fn found(&mut self, side: Side, id: Option<ObjectId>, events: &mut Vec<Event>) {
        let found = self.state.finish_search(side, id, events);
        if let Some(Frame::Resolve { context, .. }) = self.frames.last_mut() {
            context.it = found.map(|card| card.id);
        }
    }

    pub(super) fn can_pay_all(&self, costs: &[Cost], context: Context) -> bool {
        let can_pay = |cost: &Cost| self.state.can_pay(context.side, *cost, context.source.id);
        costs.iter().all(can_pay)
    }

    pub(super) fn pay_all(&mut self, costs: &[Cost], context: Context, events: &mut Vec<Event>) {
        for cost in costs {
            self.pay(*cost, context, events);
        }
    }

    /// Charges for an ability. Some costs are paid only once whatever is on the
    /// stack above them is done, so push the result first.
    pub(super) fn pay(&mut self, cost: Cost, context: Context, events: &mut Vec<Event>) {
        let Context { side, source, .. } = context;
        match (cost, side) {
            (Cost::Credits(amount), Side::Runner) => self.frames.push(Frame::Pay(amount)),
            (Cost::Credits(amount), Side::Corp) => {
                self.state.spend_credits(side, amount, events);
            }
            (Cost::Clicks(amount), _) => {
                for _ in 0..amount {
                    self.state.spend_click(side, events);
                }
            }
            (Cost::LoseClicks(amount), _) => self.state.lose_clicks(side, amount, events),
            (Cost::Counters(counter, amount), _) => {
                self.state
                    .spend_counters(source.id, counter, amount, events);
            }
            (Cost::TrashThis, _) => self.state.trash_installed(source.id, events),
            (Cost::RemoveThis, _) => self.state.remove_from_game(source.id, events),
            (Cost::TrashFromHand(cards), _) => self.frames.push(Frame::TrashFromHand {
                side,
                cards,
                chosen: Vec::new(),
            }),
            (Cost::TakeTags(amount), _) => self.give_tags(amount, events),
        }
    }

    /// Whether an ability that may be declined would do nothing at all, so
    /// that nobody need be asked about it.
    pub(super) fn is_pointless(&self, pending: &Pending) -> bool {
        pending.optional
            && match pending.effects {
                [Effect::Pay { costs, .. }] => !self.can_pay_all(costs, pending.context),
                [Effect::GainCredits(amount)] => self.amount(*amount, pending.context) == 0,
                _ => false,
            }
    }

    /// Paid abilities a player can use now. Those that need an encounter are
    /// the Runner's, even on ice.
    pub(super) fn paid_options(&self, side: Side) -> Vec<Choice> {
        let state = &self.state;
        let ice = state.encountered().filter(|_| side == Side::Runner);
        let mut options = Vec::new();
        for card in state.active_cards(side).chain(ice) {
            for (index, ability) in card.def.abilities.iter().enumerate() {
                if let Ability::Paid {
                    cost,
                    cheaper,
                    timing,
                    effects,
                } = ability
                    && self.is_time_for(*timing, card, side)
                    && effects.iter().all(|effect| self.has_target(effect, card))
                    && state.can_pay(
                        side,
                        state.discounted(*cost, cheaper.as_ref(), card.id),
                        card.id,
                    )
                {
                    options.push(Choice::UsePaid {
                        card: card.id,
                        ability: index,
                    });
                }
            }
        }
        options
    }

    pub(super) fn use_paid(
        &mut self,
        side: Side,
        id: ObjectId,
        index: usize,
        events: &mut Vec<Event>,
    ) {
        let source = self.installed_mut(id).card;
        let Ability::Paid {
            cost,
            cheaper,
            effects,
            ..
        } = &source.def.abilities[index]
        else {
            unreachable!("only paid abilities are offered");
        };
        let cost = self.state.discounted(*cost, cheaper.as_ref(), id);
        let context = Context::new(side, source);
        self.use_ability(context, effects, events);
        self.pay(cost, context, events);
    }
}
