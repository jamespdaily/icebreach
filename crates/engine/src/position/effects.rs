//! How instructions on cards are carried out, and how abilities are paid for.

use super::run::{AccessStep, RunStep};
use super::{Frame, Pending, Position, Threat, TurnStep};
use crate::ability::{
    Ability, Amount, Constant, Counter, Do, Duration, Filter, Forbidden, Limit, Stat, Trigger,
    Which,
};
use crate::happening::Happening;
use crate::ongoing::Spending;
use crate::past::Span;
use crate::place::Place;
use crate::run::Promise;
use crate::state::Looking;
use crate::{
    Card, CardType, Cards, Choice, Cost, DecisionKind, Effect, Event, IceKind, Instruction,
    ObjectId, Pile, ServerId, Side,
};

/// Whose ability is being carried out, and about what.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    /// Who carries it out.
    pub side: Side,
    /// The card it is on.
    pub source: Card,
    /// The card that set it off, or that it just found.
    pub it: Option<ObjectId>,
    /// The card that set it off, whatever it has found since.
    pub cause: Option<ObjectId>,
    /// The server it is about, if it was promised about one.
    pub server: Option<ServerId>,
}

impl Context {
    pub const fn new(side: Side, source: Card) -> Self {
        Self {
            side,
            source,
            it: None,
            cause: None,
            server: None,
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
            let is_access =
                matches!(happening, Happening::Accessed { card, .. } if card == source.id);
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
                    Limit::FirstEachTurn => !state
                        .this_turn
                        .history
                        .iter()
                        .any(|past| waiting_for(*past)),
                    Limit::FirstEachRun => {
                        let mut past = state.past(Span::ThisRun).iter();
                        state.run.is_some() && !past.any(|past| waiting_for(*past))
                    }
                    Limit::OncePerTurn => !state.this_turn.used.contains(&(source.id, index)),
                    Limit::OncePerRun => !state.used_this_run.contains(&(source.id, index)),
                    Limit::OncePerEncounter => {
                        !state.used_this_encounter.contains(&(source.id, index))
                    }
                };
                if waiting_for(happening) && allowed() {
                    set_off.push(Pending {
                        context: Context {
                            it: happening.subject(),
                            cause: happening.subject(),
                            ..Context::new(source.def.side, source)
                        },
                        once: (*limit == Limit::OncePerTurn).then_some(index),
                        optional: *optional,
                        on_encounter: matches!(
                            happening,
                            Happening::Encountered(ice) if ice.id == source.id
                                || triggers.contains(&Trigger::IceEncounteredHere)
                        ),
                        needs_card: !is_access && state.is_active(source),
                        effects,
                    });
                }
            }
        }
        let mut heard = Vec::new();
        for (source, watch) in &state.watching {
            let mut triggers = watch.triggers.iter();
            if triggers.any(|trigger| state.sets_off(trigger, happening, *source)) {
                heard.push(*watch);
                set_off.push(Pending::promised(Promise {
                    source: *source,
                    it: happening.subject(),
                    server: None,
                    effects: &watch.effects,
                }));
            }
        }
        let spent = |watch| {
            heard
                .iter()
                .any(|heard| heard.once && std::ptr::eq(*heard, watch))
        };
        self.state.watching.retain(|(_, watch)| !spent(*watch));
        self.state.this_turn.history.push(happening);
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

    pub(super) fn amount(&self, amount: Amount, context: Context) -> u32 {
        self.state.amount(amount, context.source.id)
    }

    pub(super) fn cards(&self, amount: Amount, context: Context) -> usize {
        usize::try_from(self.amount(amount, context)).expect("cards are counted in small numbers")
    }

    pub(super) fn which(&self, which: Which, context: Context) -> Option<ObjectId> {
        match which {
            Which::This => Some(context.source.id),
            Which::It => context.it,
            Which::Cause => context.cause,
            Which::Host => self.state.find_installed(context.source.id)?.host,
            Which::Encountered => self.state.encountered().map(|ice| ice.id),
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
                self.state.gain_credits(side, amount, Some(source), events);
                if amount > 0 {
                    self.announce(Happening::GainedCredits(source));
                }
            }
            Effect::LoseCredits(who, amount) => {
                let amount = self.amount(*amount, context);
                self.state.lose_credits(*who, amount, events);
                if *who == Side::Runner && self.state.just_lost > 0 {
                    self.note_corp_cost(source);
                }
            }
            Effect::Draw(amount) => {
                let cards = self.cards(*amount, context);
                self.draw(side, cards, events);
            }
            Effect::GainClicks(amount) => {
                self.state.gain_clicks(side, *amount, events);
                if side == Side::Runner && self.state.run.is_some() {
                    self.announce(Happening::ClicksGainedInRun);
                }
            }
            Effect::LoseClicks(amount) => self.state.lose_clicks(side, *amount, events),
            Effect::ClicksNextTurn(who, more) => self.state.more_clicks.push((*who, *more)),
            Effect::TakeBadPublicity(amount) => self.take_bad_publicity(*amount, events),
            Effect::RemoveBadPublicity(amount) => {
                self.state.remove_bad_publicity(*amount, events);
            }
            Effect::RemoveCounters(counter, most) => {
                let on = self.state.counters(source.id).map_or(0, |on| on[*counter]);
                let amount = on.min(*most);
                if amount > 0 {
                    self.spend_counters(source.id, *counter, amount, events);
                }
            }
            Effect::LookAtRd => {
                let top = self.state.players[Side::Corp].deck.last().copied();
                if let Some(top) = top {
                    events.push(Event::LookedAt {
                        side: Side::Runner,
                        deck: Side::Corp,
                        cards: Cards::Known(vec![top]),
                    });
                }
            }
            Effect::PutOnTop(which) => {
                if let Some(card) = self.which(*which, context)
                    && self.state.find_installed(card).is_some()
                {
                    self.state.give_back(card, Pile::Deck, events);
                }
            }
            Effect::PutOnBottom(which) => {
                if let Some(card) = self.which(*which, context)
                    && self.state.in_hand_or_discard(card).is_some()
                {
                    self.state.put_on_bottom(card, events);
                }
            }
            Effect::AddToHand(which) => {
                let card = self.which(*which, context);
                let found = card.and_then(|card| self.state.locate(card));
                // It may be in hand already, or hidden in a deck again.
                if let Some(found) = found
                    && (found.is_installed()
                        || matches!(found.place, Place::Discard | Place::ScoreArea(_)))
                {
                    self.state.give_back(found.card.id, Pile::Hand, events);
                }
            }
            Effect::ShuffleAllIn => self.state.shuffle_all_in(side, events),
            Effect::Shuffle => self.state.shuffle(side, events),
            Effect::RemoveFromTop(cards) => self.state.remove_from_top(side, *cards, events),
            Effect::Reveal(which) => {
                if let Some(id) = self.which(*which, context) {
                    self.reveal_in_place(side, id, events);
                }
            }
            Effect::RevealAtRandom(who, cards, what) => {
                let cards = self.state.at_random(*who, *cards);
                let ids: Vec<ObjectId> = cards.iter().map(|card| card.id).collect();
                self.state.revealed.clear();
                self.state.reveal(side, cards, events);
                self.do_to(*what, &ids, context, events);
            }
            Effect::RemoveThis => {
                if self.state.find_installed(source.id).is_some()
                    || self.state.is_accessing(source.id)
                {
                    self.state.remove_from_game(source.id, events);
                }
            }
            Effect::Rez(which) => {
                let card = self.which(*which, context);
                let card = card.and_then(|id| self.state.find_installed(id));
                if let Some(card) = card.filter(|card| !card.is_faceup()) {
                    let card = card.card;
                    if card.def.is_agenda() {
                        self.reveal_in_place(side, card.id, events);
                    } else {
                        self.rez(card.id, events);
                    }
                }
            }
            Effect::CannotScore(which) => {
                let card = self.which(*which, context);
                self.state.this_turn.unscorable.extend(card);
            }
            Effect::CannotRez(which) => {
                let card = self.which(*which, context);
                self.state.this_turn.unrezzable.extend(card);
            }
            Effect::MayScore(which) => {
                let card = self.which(*which, context);
                let card = card.and_then(|id| self.state.find_installed(id));
                let card = card.filter(|card| self.can_score(card));
                if let Some(id) = card.map(|installed| installed.card.id) {
                    self.frames.push(Frame::MayScore);
                    let options = vec![Choice::Score(id), Choice::Pass];
                    self.ask_for(source, effect, side, DecisionKind::Score, options);
                }
            }
            Effect::SkipDiscard => self.state.this_turn.skips_discard = true,
            Effect::Repeat(times, effects) => {
                for _ in 0..self.amount(*times, context) {
                    self.resolve(context, effects);
                }
            }
            Effect::SetAside { deck, cards, then } => {
                let cards = self.cards(*cards, context);
                let cards = cards.min(self.state.players[*deck].deck.len());
                self.state.looking = Some(Looking {
                    by: side,
                    deck: *deck,
                    cards,
                });
                self.state.picked_accesses.clear();
                let shown = self.state.looked_at(side).collect();
                self.state.reveal(side, shown, events);
                self.frames.push(Frame::ShuffleBack(*deck));
                self.resolve(context, then);
            }
            Effect::TrashRoot => {
                let server = self.state.run.as_ref().map(|run| run.server);
                let mut servers = self.state.servers.iter();
                let attacked = servers.find(|other| Some(other.id) == server);
                let root = attacked.into_iter().flat_map(|server| &server.root);
                let cards: Vec<ObjectId> = root.map(|installed| installed.card.id).collect();
                self.do_to(Do::Trash, &cards, context, events);
            }
            Effect::BecomeKind(kind) => {
                if let Some(ice) = self.state.find_installed_mut(source.id) {
                    ice.became.add(*kind);
                }
            }
            Effect::MoveToAnotherRoot => self.frames.push(Frame::MoveToRoot(source.id)),
            Effect::MoveToOutermost => {
                if self.can_move_out(source.id) {
                    self.state.move_to_outermost(source.id, events);
                }
            }
            Effect::Win(reason) => self.state.end(side, *reason, events),
            Effect::TrashFromHqAtRandom(cards) => {
                let cards = self.state.at_random(Side::Corp, *cards);
                let cards: Vec<ObjectId> = cards.iter().map(|card| card.id).collect();
                if !cards.is_empty() {
                    self.trash_from_hand(Side::Corp, &cards, false, events);
                }
            }
            Effect::Psi { .. } => self.frames.push(Frame::Psi {
                context,
                effect,
                corp: None,
            }),
            Effect::Trace { .. } => self.threaten(Threat::Trace { context, effect }),
            Effect::Breach(server) => self.frames.push(Frame::Breach(*server)),
            Effect::InsteadOfBreach => {
                if let Some(run) = &mut self.state.run {
                    run.skips_breach = true;
                }
            }
            Effect::BreachInstead(server) => {
                if let Some(run) = &mut self.state.run {
                    run.breaches = Some(*server);
                }
            }
            Effect::AccessOnly(which) => {
                let only = self.which(*which, context);
                if let Some(run) = &mut self.state.run {
                    run.access_only = only;
                }
            }
            Effect::CannotAccess(which) => {
                let card = self.which(*which, context);
                if let Some(run) = &mut self.state.run {
                    run.access_not.extend(card);
                }
            }
            Effect::EncounterIce(which) => {
                if let Some(ice) = self.which(*which, context) {
                    self.force_encounter(ice, events);
                }
            }
            Effect::EncounterAgain => {
                let mut frames = self.frames.iter_mut().rev();
                let run = frames.find_map(|frame| match frame {
                    Frame::Run(step) => Some(step),
                    _ => None,
                });
                if let Some(step) = run {
                    *step = RunStep::Approached;
                }
            }
            Effect::TrashEncountered => {
                if let Some(ice) = self.state.encountered() {
                    self.do_to(Do::Trash, &[ice.id], context, events);
                }
            }
            Effect::GainSubroutine(which, times, effects) => {
                if let Some(ice) = self.which(*which, context) {
                    for _ in 0..self.amount(*times, context) {
                        self.state.gain_for_run(ice, effects, events);
                    }
                }
            }
            Effect::WhenTurnEnds(effects) => self.state.at_turn_end.push(Promise {
                source,
                it: context.it,
                server: context.server.or(self.state.last_run.server),
                effects,
            }),
            Effect::RezIt => self.rez_it(effect, context, events),
            Effect::ShuffleHostedIn => self.state.shuffle_hosted_in(side, source.id, events),
            Effect::SetOtherSide(back) => {
                self.state.other_side = Some(back);
                events.push(Event::OtherSideSet { back: Some(back) });
            }
            Effect::AddToScoreArea(points) => {
                if self.state.locate(source.id).is_some() {
                    self.state.make_agenda(source.id, side, *points, events);
                }
            }
            Effect::As(who, effects) => self.resolve(
                Context {
                    side: *who,
                    ..context
                },
                effects,
            ),
            Effect::IfIt(like, then) => {
                if self.it_fits(like, context) {
                    self.resolve(context, then);
                }
            }
            Effect::ResolveOn { which, optional } => {
                let card = self.which(*which, context);
                let card = card.and_then(|id| self.installed_or_in_pile(id));
                let mut options = card.map_or_else(Vec::new, |ice| self.subroutines_of(ice));
                if !options.is_empty() {
                    options.extend(optional.then_some(Choice::Pass));
                    self.frames
                        .push(Frame::ChooseSubroutine { trash_first: false });
                    self.ask_for(source, effect, side, DecisionKind::Subroutine, options);
                }
            }
            Effect::TrashToResolve => {
                let ice = self.state.encountered();
                let mut options = ice.map_or_else(Vec::new, |ice| self.subroutines_of(ice));
                if !options.is_empty() {
                    options.push(Choice::Pass);
                    self.frames
                        .push(Frame::ChooseSubroutine { trash_first: true });
                    self.ask_for(source, effect, side, DecisionKind::Subroutine, options);
                }
            }
            Effect::LimitBreaks => {
                if let Some(run) = &mut self.state.run {
                    run.limited.push(source.id);
                }
            }
            Effect::IdentifyMark => self.state.identify_mark(events),
            Effect::ChooseServer { optional, guarded } => {
                let servers = self.state.servers.iter();
                let servers = servers.filter(|server| !guarded || !server.ice.is_empty());
                let options = servers.map(|server| Choice::Server(server.id));
                let options = options.chain(optional.then_some(Choice::Pass));
                let options: Vec<Choice> = options.collect();
                if options.is_empty() {
                    return;
                }
                self.frames.push(Frame::NameServer(source));
                self.ask_for(source, effect, side, DecisionKind::NameServer, options);
            }
            Effect::TurnHostedUp => {
                let hosted: Vec<ObjectId> = self.state.hosted_on(source.id).map(|c| c.id).collect();
                self.state.turn_hosted(&hosted, false, events);
            }
            Effect::IceGains(effects) => self.state.gain_subroutine(effects, events),
            Effect::GiveTags(amount) => {
                let amount = self.amount(*amount, context);
                self.give_tags(amount, events);
            }
            Effect::RemoveTags(amount) => self.remove_tags(side, *amount, events),
            Effect::RemoveAnyTags => {
                let tags = (1..=self.state.tags).collect();
                let asked_by = Instruction {
                    card: source,
                    effect,
                };
                self.choose_tags(tags, Some(asked_by), events);
            }
            Effect::TurnArchivesDown => self.state.turn_archives_down(events),
            Effect::EncounteredBecomes(kind) => {
                if let Some(encounter) = &mut self.state.encounter {
                    encounter.became.add(*kind);
                }
            }
            Effect::Whenever(watch) => self.state.watching.push((source, watch)),
            Effect::RepeatWhile(_, effects) => {
                self.frames.push(Frame::Again { context, effect });
                self.resolve(context, effects);
            }
            Effect::PayAsMany(count, _) => {
                let most = self.state.count(*count, source.id);
                let most = most.min(self.state.funds(side, Spending::Other));
                if most > 0 {
                    let options = (0..=most).map(Choice::Bid).collect();
                    self.frames.push(Frame::PayAsMany { context, effect });
                    self.ask_for(source, effect, side, DecisionKind::PayAsMany, options);
                }
            }
            Effect::TrashUnlessPaid(..) => self.frames.push(Frame::SaveCards {
                context,
                effect,
                saved: Vec::new(),
            }),
            Effect::TakeDifferentAction => {
                let mut frames = self.frames.iter_mut();
                if let Some(Frame::Turn(_, step)) = frames.find(|f| matches!(f, Frame::Turn(..))) {
                    *step = TurnStep::DifferentAction;
                }
            }
            Effect::NameCard(like) => {
                let names = self.nameable(side.opponent(), like);
                self.frames.push(Frame::Name);
                self.ask_for(source, effect, side, DecisionKind::Name, names);
            }
            Effect::StealAccessed => {
                let accessed = self.state.accessing.map(|accessed| accessed.card);
                let mut frames = self.frames.iter();
                let access = frames.rposition(|frame| matches!(frame, Frame::Access(_)));
                if let Some(access) = access
                    && accessed.is_some_and(|agenda| self.state.may_take(agenda))
                {
                    self.frames[access] = Frame::Access(AccessStep::Take);
                    // It is not being accessed any more, so nothing else that
                    // was waiting for that happens.
                    if let Some(Frame::Reaction(pending)) = self.frames.get_mut(access + 1) {
                        pending.clear();
                    }
                }
            }
            Effect::NameType(named) => {
                if let Some(encounter) = &mut self.state.encounter {
                    encounter.named = Some(*named);
                }
            }
            Effect::RevealGrip => {
                let grip = self.state.players[Side::Runner].hand.clone();
                self.state.reveal(side, grip, events);
            }
            Effect::Damage(kind, amount) => {
                // All of it may be prevented.
                self.state.damaged.clear();
                let amount = self.amount(*amount, context);
                self.threaten(Threat::Damage {
                    context,
                    effect,
                    kind: *kind,
                    amount,
                });
            }
            Effect::Place(counter, amount, which) => {
                let amount = self.amount(*amount, context);
                if let Some(card) = self.which(*which, context) {
                    self.state.place(card, *counter, amount, events);
                }
            }
            Effect::TakeCredits(most) => self.take_credits(*most, context, events),
            Effect::Trash(which) => {
                let card = self.which(*which, context);
                let card = card.filter(|card| self.state.find_installed(*card).is_some());
                self.do_to(Do::Trash, card.as_slice(), context, events);
            }
            Effect::TrashFromTop(cards) => self.state.trash_from_top(side, *cards, events),
            Effect::ShuffleThisIn => {
                self.state.give_back(source.id, Pile::Deck, events);
                self.state.shuffle(source.def.side, events);
            }
            Effect::Derez(which) => {
                if let Some(card) = self.which(*which, context) {
                    self.state.derez(card, events);
                }
            }
            Effect::Purge => self.purge(events),
            Effect::Pick(pick) => self.frames.push(Frame::Pick {
                context,
                effect,
                pick,
                chosen: Vec::new(),
            }),
            // The player may find nothing even if there is something [8.7.2e].
            Effect::Search(like) | Effect::SearchToTop(like) => {
                let to_top = matches!(effect, Effect::SearchToTop(_));
                let cards = self.state.players[side].deck.len();
                self.state.looking = Some(Looking {
                    by: side,
                    deck: side,
                    cards,
                });
                let turn = self.state.turn;
                let deck = self.state.players[side].deck.iter();
                let found = deck.filter(|card| like.fits(**card, None, turn));
                let options = found.map(|card| Choice::Target(card.id));
                let options = options.chain([Choice::Pass]).collect();
                self.frames.push(Frame::Search { to_top });
                self.ask_for(source, effect, side, DecisionKind::Search, options);
            }
            Effect::LookAtTop { deck, cards, then } => {
                let deck = *deck;
                let cards = self.cards(*cards, context);
                let cards = cards.min(self.state.players[deck].deck.len());
                self.state.looking = Some(Looking {
                    by: side,
                    deck,
                    cards,
                });
                let seen = self.state.looked_at(side).collect();
                events.push(Event::LookedAt {
                    side,
                    deck,
                    cards: Cards::Known(seen),
                });
                self.frames.push(Frame::LookedAt);
                self.resolve(context, then);
            }
            Effect::Dig { like, cards, then } => {
                let turn = self.state.turn;
                let deck = self.state.players[side].deck.iter().rev();
                let found = deck
                    .enumerate()
                    .filter(|(_, card)| like.fits(**card, None, turn));
                let last = found.map(|(index, _)| index + 1).take(*cards).last();
                let cards = last.unwrap_or(self.state.players[side].deck.len());
                self.state.looking = Some(Looking {
                    by: side,
                    deck: side,
                    cards,
                });
                let shown = self.state.looked_at(side).collect();
                self.state.reveal(side, shown, events);
                self.frames.push(Frame::LookedAt);
                self.resolve(context, then);
            }
            Effect::RevealLookedAt => {
                let shown = self.state.looked_at(side).collect();
                self.state.reveal(side, shown, events);
            }
            Effect::TakeLookedAt => self.state.take_all_looked_at(side, events),
            Effect::MayRez(like, less) => {
                let corps = self.state.installed(Side::Corp);
                let facedown = corps.filter(|installed| {
                    !installed.is_faceup()
                        && like.fits(installed.card, Some(installed), self.state.turn)
                });
                let ways = facedown.flat_map(|installed| self.ways_to_rez(installed.card, *less));
                let mut options: Vec<Choice> = ways.collect();
                if !options.is_empty() {
                    options.push(Choice::Pass);
                    self.frames.push(Frame::MayRez(*less));
                    self.ask_for(source, effect, side, DecisionKind::Rez, options);
                }
            }
            Effect::MoveToServerOf(which) => {
                let card = self.which(*which, context);
                if let Some(server) = card.and_then(|card| self.state.whereabouts(card)) {
                    self.move_to_root(source.id, server, events);
                }
            }
            Effect::TakeFromTop(like) => {
                let Some(top) = self.state.players[side].deck.last().copied() else {
                    return;
                };
                events.push(Event::LookedAt {
                    side,
                    deck: side,
                    cards: Cards::Known(vec![top]),
                });
                if like.fits(top, None, self.state.turn) {
                    self.state.looking = Some(Looking {
                        by: side,
                        deck: side,
                        cards: 1,
                    });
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
            Effect::MayPlay(from, like) => {
                let cards = self.candidates(&[*from], like, context).into_iter();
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
            Effect::Flip => {
                self.state.flip(side, events);
                let during = self.state.run.as_ref().map(|run| run.server);
                self.announce(Happening::Flipped(side, during));
            }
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
            // Nothing can last for the rest of a run that is not going on. Only
            // subroutines resolved out of turn try to.
            Effect::Change(Duration::Run, _) | Effect::Forbid(Duration::Run, _)
                if self.state.run.is_none() => {}
            Effect::Change(until, change) => {
                let cause = context.cause;
                let changed = self.state.change(*until, change, source.id, cause);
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
                let servers = if plan.free {
                    self.state.servers_to_run(plan.servers)
                } else {
                    self.state.affordable_runs(plan.servers, 0)
                };
                match servers[..] {
                    [] => {}
                    [only] if !plan.optional => {
                        self.announce_run(only, Some((source, context.it, plan)), events);
                    }
                    _ => {
                        self.frames.push(Frame::ChooseServer { context, plan });
                        let options = servers.into_iter().map(Choice::Run);
                        let options = options.chain(plan.optional.then_some(Choice::Pass));
                        let options = options.collect();
                        self.ask_for(source, effect, Side::Runner, DecisionKind::Server, options);
                    }
                }
            }
            Effect::AccessMore(amount) => {
                let cards = self.cards(*amount, context);
                self.state.access_more(cards, source.id);
            }
            Effect::AccessHq => self.access_hq(events),
            Effect::Bypass => self.bypass(events),
            Effect::EndRun if self.is_harmless(source) => {}
            Effect::EndRun => match side {
                Side::Corp => self.threaten(Threat::EndRun { context, effect }),
                Side::Runner => self.end_the_run(),
            },
            Effect::MoveRunner(server) => self.move_runner(*server, events),
            Effect::ResolveSubroutine(kind) => {
                let options = self.subroutines_on(*kind, source.id);
                if !options.is_empty() {
                    self.frames
                        .push(Frame::ChooseSubroutine { trash_first: false });
                    self.ask_for(source, effect, side, DecisionKind::Subroutine, options);
                }
            }
            Effect::MayJackOut => self.ask_to_jack_out(),
            Effect::BackToOutermost => {
                let server = self.state.last_whereabouts(source.id);
                let mut servers = self.state.servers.iter();
                if !servers.any(|there| Some(there.id) == server) {
                    // It was the last card there [8.5.8].
                    self.end_the_run();
                } else if let Some(server) = server {
                    self.move_runner(server, events);
                    // With no ice there, the run asks anyway.
                    if matches!(self.frames.last(), Some(Frame::Run(RunStep::Approach))) {
                        self.ask_to_jack_out();
                    }
                }
            }
            Effect::Break { up_to, each, .. } => self.frames.push(Frame::Break {
                with: source,
                left: *up_to,
                each: *each,
                broken_any: false,
            }),
            Effect::BreakOnHost => self.frames.push(Frame::Break {
                with: source,
                left: 1,
                each: 0,
                broken_any: false,
            }),
            Effect::AfterRun(effects) => {
                // Ice can also be encountered while there is no run.
                let Some(run) = &mut self.state.run else {
                    return;
                };
                let promised = |promise: &Promise| {
                    promise.source == source && promise.effects == effects.as_slice()
                };
                if !run.after.iter().any(promised) {
                    run.after.push(Promise {
                        source,
                        it: context.it,
                        server: Some(run.server),
                        effects,
                    });
                }
            }
        }
    }

    /// Whether subroutines of this ice, which are resolving, cannot end the run.
    fn is_harmless(&self, ice: Card) -> bool {
        self.state.resolving() == Some(ice) && self.state.is_forbidden(Forbidden::EndingTheRunHere)
    }

    /// Whether [`Which::It`] is like this, wherever it is.
    pub(super) fn it_fits(&self, like: &Filter, context: Context) -> bool {
        let turn = self.state.turn;
        context.it.is_some_and(|id| {
            self.state.find_installed(id).map_or_else(
                || {
                    let card = self.state.in_hand_or_discard(id);
                    card.is_some_and(|card| like.fits(card, None, turn))
                },
                |it| like.fits(it.card, Some(it), turn),
            )
        })
    }

    /// Whether ice can move to the outermost position of the attacked server,
    /// and is not there yet.
    pub(super) fn can_move_out(&self, ice: ObjectId) -> bool {
        self.state.find_installed(ice).is_some()
            && self.state.run.as_ref().is_some_and(|run| {
                let outermost = self.state.server(run.server).ice.last();
                outermost.is_none_or(|outermost| outermost.card.id != ice)
            })
    }

    /// Shows both players an installed card, or one in hand or a discard pile,
    /// that stays where it is.
    pub(super) fn reveal_in_place(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.installed_or_in_pile(id);
        self.state.reveal(side, card.into_iter().collect(), events);
    }

    pub(super) fn forfeit_step(&mut self, side: Side, events: &mut Vec<Event>) {
        let agendas = self.state.forfeitable(side);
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

    /// Rezzes the card that was just installed, if the Corp can pay what is left
    /// of its price. If not, the Corp reveals it.
    fn rez_it(&mut self, effect: &'static Effect, context: Context, events: &mut Vec<Event>) {
        let spare = std::mem::take(&mut self.state.spare);
        let ice = context.it.and_then(|id| self.state.find_installed(id));
        let Some(ice) = ice.filter(|ice| !ice.is_faceup()) else {
            return;
        };
        let card = ice.card;
        let ways = match card.def.card_type {
            CardType::Agenda { .. } => Vec::new(),
            _ => self.ways_to_rez(card, spare),
        };
        if ways.is_empty() {
            self.reveal_in_place(context.side, card.id, events);
            return;
        }
        self.frames.push(Frame::MayRez(spare));
        if let [Choice::Rez(id)] = ways[..] {
            self.begin_rez(id, None, events);
        } else {
            let Context { side, source, .. } = context;
            self.ask_for(source, effect, side, DecisionKind::Rez, ways);
        }
    }

    pub(super) fn take_bad_publicity(&mut self, amount: u32, events: &mut Vec<Event>) {
        if amount > 0 {
            self.state.take_bad_publicity(amount, events);
            self.announce(Happening::BadPublicityTaken);
        }
    }

    pub(super) fn give_tags(&mut self, amount: u32, events: &mut Vec<Event>) {
        if amount > 0 {
            let first = self.state.tags == 0;
            self.state.give_tags(amount, events);
            self.announce(Happening::TagsTaken { first });
        }
    }

    /// Has a player remove this many tags, or as many as there are.
    pub(super) fn remove_tags(&mut self, side: Side, amount: u32, events: &mut Vec<Event>) {
        if amount.min(self.state.tags) > 0 {
            self.state.remove_tags(amount, events);
            self.announce(Happening::TagsRemoved(side));
        }
    }

    pub(super) fn purge(&mut self, events: &mut Vec<Event>) {
        self.state.purge(events);
        self.announce(Happening::Purged);
    }

    /// Removes counters from a card, and notes if it is empty then.
    pub(super) fn spend_counters(
        &mut self,
        id: ObjectId,
        counter: Counter,
        amount: u32,
        events: &mut Vec<Event>,
    ) {
        self.state.spend_counters(id, counter, amount, events);
        if let Some(installed) = self.state.find_installed(id)
            && installed.counters[counter] == 0
        {
            let card = installed.card;
            self.announce(Happening::Emptied(card, counter));
        }
    }

    /// Removes tags to pay for something, which can depend on how many.
    pub(super) fn remove_tags_for(&mut self, tags: u32, events: &mut Vec<Event>) {
        self.state.just_removed_tags = tags;
        self.remove_tags(Side::Corp, tags, events);
    }

    /// Asks the Corp how many tags to remove, if there is a choice.
    pub(super) fn choose_tags(
        &mut self,
        tags: Vec<u32>,
        asked_by: Option<Instruction>,
        events: &mut Vec<Event>,
    ) {
        match tags[..] {
            [] => self.state.just_removed_tags = 0,
            [only] => self.remove_tags_for(only, events),
            _ => self.frames.push(Frame::RemoveTags { tags, asked_by }),
        }
    }

    /// Every subroutine on other rezzed ice of this kind.
    fn subroutines_on(&self, kind: IceKind, but: ObjectId) -> Vec<Choice> {
        let state = &self.state;
        let ice = state.servers.iter().flat_map(|server| &server.ice);
        let rezzed = ice.filter(|ice| ice.is_faceup() && ice.card.id != but);
        rezzed
            .map(|ice| ice.card)
            .filter(|ice| state.is_kind(*ice, kind))
            .flat_map(|ice| self.subroutines_of(ice))
            .collect()
    }

    /// Every subroutine of this ice, to pick one to resolve.
    fn subroutines_of(&self, ice: Card) -> Vec<Choice> {
        let resolve = |subroutine| Choice::Resolve {
            card: ice.id,
            subroutine,
        };
        let subroutines = 0..self.state.subroutines_now(ice).len();
        subroutines.map(resolve).collect()
    }

    /// An installed card, or one in a hand or discard pile.
    fn installed_or_in_pile(&self, id: ObjectId) -> Option<Card> {
        let installed = self.state.find_installed(id).map(|found| found.card);
        installed.or_else(|| self.state.in_hand_or_discard(id))
    }

    /// Resolves a subroutine out of turn, on ice that is installed or in
    /// Archives. The ice may have to be trashed for that.
    pub(super) fn resolve_subroutine(
        &mut self,
        ice: ObjectId,
        index: usize,
        trash_first: bool,
        events: &mut Vec<Event>,
    ) {
        let card = self.installed_or_in_pile(ice);
        let card = card.expect("only ice that is there is offered");
        let effects = self.state.subroutines_now(card).get(index).copied();
        let effects = effects.expect("only subroutines on the ice are offered");
        let effects = self.state.softened().unwrap_or(effects);
        let context = Context::new(Side::Corp, card);
        self.resolve(context, effects);
        if trash_first {
            self.do_to(Do::Trash, &[ice], context, events);
        }
        events.push(Event::SubroutineResolved {
            card,
            index,
            effects,
        });
        self.state.note_subroutine(events);
    }

    /// Has a player draw cards. Something may happen before the Runner draws for
    /// the first time each turn.
    pub(super) fn draw(&mut self, side: Side, cards: usize, events: &mut Vec<Event>) {
        if side == Side::Corp || cards == 0 {
            self.state.draw(side, cards, events);
            return;
        }
        let drew = |happening: &Happening| matches!(happening, Happening::Drew);
        let first = !self.state.this_turn.history.iter().any(drew);
        self.state.this_turn.history.push(Happening::Drew);
        self.frames.push(Frame::Draw(cards));
        if !first {
            return;
        }
        self.state.about_to_draw = u32::try_from(cards).expect("hands are small");
        let active: Vec<Card> = self.state.active_cards(Side::Runner).collect();
        for card in active {
            for constant in card.def.constants() {
                if let Constant::BeforeFirstDraw(effects) = constant {
                    self.resolve(Context::new(Side::Runner, card), effects);
                }
            }
        }
    }

    fn take_credits(&mut self, most: u32, context: Context, events: &mut Vec<Event>) {
        let Context { side, source, .. } = context;
        // They can still be taken from a card that has just left play to pay
        // for that.
        let installed = self.state.find_installed(source.id).is_some();
        let counters = if installed {
            self.state.counters_mut(source.id)
        } else {
            let mut departed = self.state.this_turn.departed.iter_mut();
            let last = departed.find(|(id, ..)| *id == source.id);
            last.map(|(_, counters, _)| counters)
        };
        let Some(counters) = counters else {
            return;
        };
        let credits = &mut counters[Counter::Credit];
        let amount = most.min(*credits);
        if amount == 0 {
            return;
        }
        *credits -= amount;
        let emptied = installed && *credits == 0;
        self.state.players[side].credits += amount;
        events.push(Event::CreditsTaken {
            side,
            card: source,
            amount,
        });
        if emptied {
            self.announce(Happening::Emptied(source, Counter::Credit));
        }
    }
}
