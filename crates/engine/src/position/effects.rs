//! How instructions on cards are carried out, and how abilities are paid for.

use super::{Frame, Pending, Position};
use crate::ability::{
    Ability, Alternative, Amount, Condition, Constant, Counter, Do, Filter, Install, Limit, Pick,
    Price, Stat, Which, Zone,
};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::{Card, Cards, Choice, Cost, DecisionKind, Destination, Effect, Event, ObjectId, Side};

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
                if amount > 0 {
                    self.announce(Happening::GainedCredits(source));
                }
            }
            Effect::LoseCredits(who, amount) => {
                let amount = self.amount(*amount, context);
                self.state.lose_credits(*who, amount, events);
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
            Effect::RemoveTags(amount) => self.state.remove_tags(*amount, events),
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
            Effect::Purge => self.state.purge(events),
            Effect::Pick(pick) => self.frames.push(Frame::Pick {
                context,
                effect,
                pick,
                chosen: Vec::new(),
            }),
            // The player may find nothing even if there is something [8.7.2e].
            Effect::Search(like) => {
                let cards = self.state.players[side].deck.len();
                self.state.looking = Some((side, cards));
                let turn = self.state.turn;
                let deck = self.state.players[side].deck.iter();
                let found = deck.filter(|card| like.fits(**card, None, turn));
                let options = found.map(|card| Choice::Target(card.id));
                let options = options.chain([Choice::Pass]).collect();
                self.frames.push(Frame::Search);
                self.ask_for(source, effect, side, DecisionKind::Search, options);
            }
            Effect::TakeFromTop(like) => {
                let Some(top) = self.state.players[side].deck.last().copied() else {
                    return;
                };
                events.push(Event::LookedAt {
                    side,
                    cards: Cards::Known(vec![top]),
                });
                if like.fits(top, None, self.state.turn) {
                    self.state.looking = Some((side, 1));
                    self.frames.push(Frame::TakeFromTop);
                    let options = vec![Choice::Target(top.id), Choice::Pass];
                    self.ask_for(source, effect, side, DecisionKind::Search, options);
                }
            }
            Effect::Install(install) => self.frames.push(Frame::InstallFrom {
                context,
                effect,
                install,
                left: install.up_to,
            }),
            Effect::MayPlayFromDiscard(like) => {
                let cards = self.candidates(&[Zone::Discard], like, context).into_iter();
                let playable = cards.filter(|card| self.can_play(*card, 0));
                let mut options: Vec<Choice> = playable.map(|card| Choice::Play(card.id)).collect();
                if !options.is_empty() {
                    options.push(Choice::Pass);
                    self.frames.push(Frame::MayPlay);
                    self.ask_for(source, effect, side, DecisionKind::Play, options);
                }
            }
            Effect::HostFromHq => self.state.host_from_hq(source.id, events),
            Effect::HostFromTop => self.state.host_from_top(side, source.id, events),
            Effect::TrashHosted => self.state.trash_hosted(source.id, events),
            Effect::Flip => self.state.flip(side, events),
            Effect::TrashFromHq(cards) => {
                let cards = (*cards).min(self.state.players[Side::Corp].hand.len());
                if cards > 0 {
                    let cost = Cost::TrashFromHand(cards);
                    self.pay(cost, Context::new(Side::Corp, source), events);
                }
            }
            Effect::Sabotage(cards) => self.frames.push(Frame::Sabotage {
                context,
                effect,
                cards: *cards,
                chosen: Vec::new(),
            }),
            Effect::If {
                condition,
                then,
                otherwise,
            } => {
                let holds = self.state.holds(condition, source.id);
                self.resolve(context, if holds { then } else { otherwise });
            }
            Effect::OneOf { .. } => self.frames.push(Frame::OneOf {
                context,
                effect,
                taken: Vec::new(),
            }),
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
            Effect::AccessHq => self.access_hq(events),
            Effect::Bypass => self.bypass(events),
            Effect::EndRun => match side {
                Side::Corp => self.corp_ends_the_run(events),
                Side::Runner => self.end_the_run(),
            },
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

    /// Asks someone to pick one more option. Theirs may be ones that do
    /// nothing: picking is not using an ability, so it need not change anything.
    pub(super) fn one_of_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        taken: Vec<usize>,
    ) {
        let Effect::OneOf { by, options, .. } = effect else {
            unreachable!("only this offers options, not {effect:?}");
        };
        let source = context.source;
        let open = |option: &Alternative| {
            let holds = |condition: &Condition| self.state.holds(condition, source.id);
            option.only_if.as_ref().is_none_or(holds)
        };
        let open =
            (0..options.len()).filter(|index| !taken.contains(index) && open(&options[*index]));
        let choices = open.map(Choice::Option).collect();
        self.frames.push(Frame::OneOf {
            context,
            effect,
            taken,
        });
        self.ask_for(source, effect, *by, DecisionKind::Option, choices);
    }

    pub(super) fn take_option(
        &mut self,
        context: Context,
        effect: &'static Effect,
        mut taken: Vec<usize>,
        index: usize,
    ) {
        let Effect::OneOf { times, options, .. } = effect else {
            unreachable!("only this offers options, not {effect:?}");
        };
        taken.push(index);
        if taken.len() < *times {
            self.frames.push(Frame::OneOf {
                context,
                effect,
                taken,
            });
        }
        self.resolve(context, &options[index].effects);
    }

    pub(super) fn forfeit_step(&mut self, side: Side, events: &mut Vec<Event>) {
        let agendas = &self.state.players[side].score_area;
        if let [only] = agendas[..] {
            self.forfeit(side, only.id, events);
        } else if !agendas.is_empty() {
            let options = agendas.iter().map(|card| Choice::Forfeit(card.id));
            let options = options.collect();
            self.frames.push(Frame::Forfeit(side));
            self.ask(side, DecisionKind::Forfeit, options);
        }
    }

    pub(super) fn forfeit(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.state.forfeit(side, id, events);
        self.announce(Happening::Forfeited(card));
    }

    pub(super) fn return_hosted_step(
        &mut self,
        side: Side,
        host: ObjectId,
        left: usize,
        events: &mut Vec<Event>,
    ) {
        let hosted: Vec<ObjectId> = self.state.hosted_on(host).map(|card| card.id).collect();
        if hosted.len() <= left {
            for id in hosted {
                self.state.return_hosted(id, events);
            }
        } else if left > 0 {
            let options = hosted.into_iter().map(Choice::Target).collect();
            self.frames.push(Frame::ReturnHosted { side, host, left });
            self.ask(side, DecisionKind::Target, options);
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
            self.candidates(&pick.from, &pick.like, context)
        } else {
            Vec::new()
        };
        options.retain(|card| !chosen.contains(&card.id));
        match pick.then {
            Do::Trash if context.side == Side::Runner => options.retain(|card| {
                let mut constants = card.def.constants();
                constants.all(|constant| *constant != Constant::RunnerCannotTrash)
            }),
            Do::Attach => {
                let host = self.state.host_of(context.source.id);
                options.retain(|card| Some(card.id) != host);
            }
            _ => {}
        }
        if options.is_empty() {
            self.do_to(pick.then, &chosen, context, events);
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
    pub(super) fn candidates(&self, from: &[Zone], like: &Filter, context: Context) -> Vec<Card> {
        let state = &self.state;
        let player = &state.players[context.side];
        let discard = || player.discard.iter().map(|discarded| discarded.card);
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
                Zone::Discard => cards.extend(discard()),
                Zone::JustDiscarded => {
                    cards.extend(discard().filter(|card| state.just_discarded.contains(card)));
                }
                Zone::OnThis => cards.extend(state.hosted_on(context.source.id)),
                Zone::CopiesOfAccessed => {
                    let accessed = &state.accessed_in_archives;
                    let rezzed = state.installed(Side::Corp).filter(|card| card.is_faceup());
                    let rezzed = rezzed.map(|installed| installed.card);
                    cards.extend(rezzed.filter(|card| accessed.contains(&card.def.id)));
                }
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
        context: Context,
        events: &mut Vec<Event>,
    ) {
        let Context { side, source, .. } = context;
        if cards.is_empty() {
            return;
        }
        match what {
            Do::Trash => {
                let installed = |id: &ObjectId| self.state.find_installed(*id).is_some();
                let (installed, in_hand): (Vec<_>, Vec<_>) =
                    cards.iter().copied().partition(installed);
                let is_corps = |id: &ObjectId| self.state.whereabouts(*id).is_some();
                let robbed = side == Side::Runner && installed.iter().any(is_corps);
                for id in installed {
                    self.state.trash_installed(id, events);
                }
                if !in_hand.is_empty() {
                    self.state.trash_from_hand(side, &in_hand, false, events);
                }
                if robbed {
                    self.announce(Happening::RunnerTrashed { accessing: false });
                }
            }
            Do::Rez => {
                for id in cards {
                    self.rez(*id, events);
                }
            }
            Do::Derez => {
                for id in cards {
                    self.state.derez(*id, events);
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
            Do::PutOnBottom => {
                for id in cards {
                    self.state.put_on_bottom(side, *id, events);
                }
            }
            Do::Host => {
                for id in cards {
                    self.state.host_from_hand(side, *id, source.id, events);
                }
            }
            Do::Attach => self.state.attach(source.id, cards[0], events),
            Do::InstallInward => {
                let server = self.state.run_mut().server;
                let at = Destination::Server(server);
                let installing = self.state.begin_install(side, cards[0], at, Price::Free);
                installing.inward = true;
                self.frames.push(Frame::Install);
            }
            Do::Swap => {
                if let [a, b] = cards {
                    self.state.swap_ice([*a, *b], events);
                }
            }
        }
    }

    /// Asks for one more card to install, if the player wants to and can.
    pub(super) fn install_from_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        install: &'static Install,
        left: usize,
    ) {
        if left == 0 {
            return;
        }
        let mut options = self.installs(install, context);
        if options.is_empty() {
            return;
        }
        if install.optional {
            options.push(Choice::Pass);
        }
        self.frames.push(Frame::InstallFrom {
            context,
            effect,
            install,
            left,
        });
        let Context { side, source, .. } = context;
        self.ask_for(source, effect, side, DecisionKind::Install, options);
    }

    /// Asks the Corp for one more card from HQ, and for at least as many as
    /// R&D is short of. Then everything is trashed at once.
    pub(super) fn sabotage_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        cards: usize,
        chosen: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        let corp = &self.state.players[Side::Corp];
        let hand = corp.hand.iter().map(|card| card.id);
        let left: Vec<ObjectId> = hand.filter(|id| !chosen.contains(id)).collect();
        let from_deck = cards - chosen.len();
        if from_deck == 0 || left.is_empty() {
            self.state.sabotage(&chosen, from_deck, events);
            return;
        }
        let stop = (from_deck <= corp.deck.len()).then_some(if chosen.is_empty() {
            Choice::Pass
        } else {
            Choice::Done
        });
        let options = left.into_iter().map(Choice::Target).chain(stop).collect();
        self.frames.push(Frame::Sabotage {
            context,
            effect,
            cards,
            chosen,
        });
        let kind = DecisionKind::Target;
        self.ask_for(context.source, effect, Side::Corp, kind, options);
    }

    /// Every way to install a card that this allows.
    pub(super) fn installs(&self, install: &Install, context: Context) -> Vec<Choice> {
        let mut cards = self.candidates(&install.from, &install.like, context);
        if install.from.contains(&Zone::Hand) {
            let lent = self.state.as_in_hand(context.side).into_iter();
            cards.extend(lent.filter(|card| install.like.fits(*card, None, self.state.turn)));
        }
        cards
            .into_iter()
            .filter(|card| !install.only_it || context.it == Some(card.id))
            .flat_map(|card| self.ways_to_install(card, install.price))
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
            (Cost::Credits(amount), _) => self.owe(side, amount, Spending::Other),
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
            (Cost::TrashAnother, _) => self.frames.push(Frame::TrashAnother(side, source.id)),
            (Cost::TrashAtRandom(cards), _) => self.state.trash_at_random(side, cards, events),
            (Cost::TrashThis, _) => self.state.trash_installed(source.id, events),
            (Cost::RemoveThis, _) => self.state.remove_from_game(source.id, events),
            (Cost::TrashFromHand(cards) | Cost::RevealAndTrash(cards), _) => {
                self.frames.push(Frame::TrashFromHand {
                    side,
                    cards,
                    revealed: matches!(cost, Cost::RevealAndTrash(_)),
                    chosen: Vec::new(),
                });
            }
            (Cost::Forfeit, _) => self.frames.push(Frame::Forfeit(side)),
            (Cost::ReturnHosted(cards), _) => self.frames.push(Frame::ReturnHosted {
                side,
                host: source.id,
                left: cards,
            }),
            (Cost::TakeTags(amount), _) => self.give_tags(amount, events),
        }
    }

    /// Whether an ability that may be declined would do nothing at all, so
    /// that nobody need be asked about it.
    pub(super) fn is_pointless(&self, pending: &Pending) -> bool {
        pending.optional && self.comes_to_nothing(pending.effects, pending.context)
    }

    fn comes_to_nothing(&self, effects: &[Effect], context: Context) -> bool {
        match effects {
            [] => true,
            [Effect::Pay { costs, .. }] => !self.can_pay_all(costs, context),
            [Effect::GainCredits(amount)] => self.amount(*amount, context) == 0,
            [
                Effect::If {
                    condition,
                    then,
                    otherwise,
                },
            ] => {
                let holds = self.state.holds(condition, context.source.id);
                self.comes_to_nothing(if holds { then } else { otherwise }, context)
            }
            [Effect::HostFromHq] => self.state.players[Side::Corp].hand.is_empty(),
            [Effect::HostFromTop] => self.state.players[context.side].deck.is_empty(),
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
                    once_per_turn,
                    effects,
                } = ability
                    && self.is_time_for(*timing, card, side)
                    && !(*once_per_turn && state.used.contains(&(card.id, index)))
                    && effects
                        .iter()
                        .all(|effect| self.has_target(effect, Context::new(side, card)))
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
            once_per_turn,
            effects,
            ..
        } = &source.def.abilities[index]
        else {
            unreachable!("only paid abilities are offered");
        };
        let cost = self.state.discounted(*cost, cheaper.as_ref(), id);
        if *once_per_turn {
            self.state.used.push((id, index));
        }
        let context = Context::new(side, source);
        self.use_ability(context, effects, events);
        self.pay(cost, context, events);
    }
}
