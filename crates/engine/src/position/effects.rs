//! How instructions on cards are carried out, and how abilities are paid for.

use super::run::{AccessStep, RunStep};
use super::{Frame, Pending, Position, Threat, TurnStep};
use crate::ability::{
    Ability, Alternative, Amount, Condition, Constant, Counter, Do, Duration, Filter, Forbidden,
    Install, Limit, Pick, Preventable, Price, Stat, Timing, Trigger, Where, Which, Zone,
};
use crate::happening::Happening;
use crate::ongoing::{Spending, is_gear};
use crate::past::Span;
use crate::place::Place;
use crate::refusal::{Often, Refusal, ensure};
use crate::run::Promise;
use crate::server::{Installed, Server};
use crate::state::{Looking, State};
use crate::{
    Card, CardDef, CardType, Cards, Choice, Cost, DamageKind, DecisionKind, Destination, Effect,
    Event, IceKind, Instruction, ObjectId, Pile, ServerId, Side, Subtype, Waiting, cards,
};

/// The most either player can bid in a Psi Game [10.14.6b].
const HIGHEST_BID: u32 = 2;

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
                    Limit::FirstEachTurn => !state.history.iter().any(|past| waiting_for(*past)),
                    Limit::FirstEachRun => {
                        let mut past = state.past(Span::ThisRun).iter();
                        state.run.is_some() && !past.any(|past| waiting_for(*past))
                    }
                    Limit::OncePerTurn => !state.used.contains(&(source.id, index)),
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
                self.state.unscorable.extend(card);
            }
            Effect::CannotRez(which) => {
                let card = self.which(*which, context);
                self.state.unrezzable.extend(card);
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
            Effect::SkipDiscard => self.state.skips_discard = true,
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
    fn it_fits(&self, like: &Filter, context: Context) -> bool {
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

    /// Lets something happen once either player has had the chance to prevent
    /// it.
    pub(super) fn threaten(&mut self, threat: Threat) {
        self.frames.push(Frame::Threatened {
            threat,
            side: self.state.active,
            chances: 2,
            used: Vec::new(),
        });
    }

    /// Asks whether someone prevents what is about to happen, or carries it
    /// out if nobody will.
    pub(super) fn threat_step(
        &mut self,
        threat: Threat,
        side: Side,
        chances: u8,
        used: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        if matches!(threat, Threat::Damage { amount: 0, .. }) {
            return;
        }
        if chances == 0 {
            match threat {
                Threat::Damage {
                    context,
                    kind,
                    amount,
                    ..
                } => {
                    self.state.damage(context.side, kind, amount, events);
                    self.announce(Happening::DidDamage(context.side));
                }
                Threat::Ability { context, effects } => {
                    self.use_ability(context, effects, events);
                }
                Threat::Trace { context, effect } => {
                    let Effect::Trace { base, .. } = effect else {
                        unreachable!("only this traces, not {effect:?}");
                    };
                    self.frames.push(Frame::Trace {
                        context,
                        effect,
                        base: *base,
                        strength: None,
                    });
                }
                Threat::EndRun { .. } => self.corp_ends_the_run(events),
            }
            return;
        }
        let usable = self.state.active_cards(side);
        let usable = usable.filter(|card| !used.contains(&card.id));
        let usable = usable.filter(|card| self.way_to_prevent(threat, *card).is_some());
        let mut options: Vec<Choice> = usable.map(|card| Choice::Prevent(card.id)).collect();
        if options.is_empty() {
            self.frames.push(Frame::Threatened {
                threat,
                side: side.opponent(),
                chances: chances - 1,
                used,
            });
            return;
        }
        options.push(Choice::Pass);
        self.frames.push(Frame::Threatened {
            threat,
            side,
            chances,
            used,
        });
        match threat {
            Threat::Damage {
                context,
                effect,
                kind,
                amount,
            } => {
                let kind = DecisionKind::PreventDamage(kind, amount);
                self.ask_for(context.source, effect, side, kind, options);
            }
            Threat::Ability { context, effects } => {
                self.ask_to_prevent(side, context, effects, options);
            }
            Threat::Trace { context, effect } | Threat::EndRun { context, effect } => {
                self.ask_to_prevent(side, context, std::slice::from_ref(effect), options);
            }
        }
    }

    /// What it costs to prevent this with a card, if that can be done now.
    fn way_to_prevent(
        &self,
        threat: Threat,
        card: Card,
    ) -> Option<(&'static [Cost], &'static [Effect])> {
        let stops = |what: Preventable| match threat {
            Threat::Damage { kind, context, .. } => match what {
                Preventable::NetDamage => kind == DamageKind::Net,
                Preventable::OwnNetDamage => {
                    kind == DamageKind::Net && context.side == card.def.side
                }
                _ => false,
            },
            Threat::Ability { .. } => what == Preventable::WhenEncountered,
            Threat::Trace { .. } => what == Preventable::TraceStrength,
            Threat::EndRun { .. } => what == Preventable::EndingTheRun && self.state.run.is_some(),
        };
        let context = Context::new(card.def.side, card);
        card.def.abilities.iter().find_map(|ability| match ability {
            Ability::Prevents {
                what,
                costs,
                only_if,
                then,
            } if stops(*what)
                && only_if
                    .as_ref()
                    .is_none_or(|condition| self.state.holds(condition, card.id))
                && self.can_pay_all(costs, context) =>
            {
                Some((costs.as_slice(), then.as_slice()))
            }
            _ => None,
        })
    }

    /// Prevents some of what is about to happen with a card.
    pub(super) fn prevent(&mut self, id: ObjectId, events: &mut Vec<Event>) {
        let Some(&Frame::Threatened { threat, .. }) = self.frames.last() else {
            unreachable!("only a threat can be prevented");
        };
        let card = self.usable(id);
        let costs = self.way_to_prevent(threat, card);
        let (costs, then) = costs.expect("only cards that can prevent it are offered");
        match self.frames.last_mut() {
            Some(Frame::Threatened {
                threat: Threat::Damage { amount, .. },
                chances,
                used,
                ..
            }) => {
                if costs.is_empty() {
                    used.push(id);
                }
                *amount -= 1;
                *chances = 2;
            }
            _ => {
                self.frames.pop();
                if let Threat::Trace { context, effect } = threat {
                    self.frames.push(Frame::Trace {
                        context,
                        effect,
                        base: 0,
                        strength: None,
                    });
                }
            }
        }
        let side = card.def.side;
        self.note_use(card);
        events.push(Event::AbilityUsed { side, card });
        self.resolve(Context::new(side, card), then);
        self.pay_all(costs, Context::new(side, card), events);
    }

    /// Asks someone to pick one more option, unless none would do anything.
    /// Those that begin with a price they cannot pay are left out.
    pub(super) fn one_of_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        taken: Vec<usize>,
    ) {
        let Effect::OneOf { by, times, options } = effect else {
            unreachable!("only this offers options, not {effect:?}");
        };
        let source = context.source;
        if taken.len() >= self.cards(*times, context) {
            return;
        }
        let open = (0..options.len())
            .filter(|index| !taken.contains(index) && self.is_open(&options[*index], context));
        let open: Vec<usize> = open.collect();
        let mut useful = open.iter().map(|index| &options[*index].effects);
        if useful.all(|effects| self.comes_to_nothing(effects, context)) {
            return;
        }
        if let [only] = open[..] {
            self.take_option(context, effect, taken, only);
            return;
        }
        let choices = open.into_iter().map(Choice::Option).collect();
        self.frames.push(Frame::OneOf {
            context,
            effect,
            taken,
        });
        self.ask_for(source, effect, *by, DecisionKind::Option, choices);
    }

    /// Whether an option can be picked now.
    fn is_open(&self, option: &Alternative, context: Context) -> bool {
        let holds = |condition: &Condition| self.state.holds(condition, context.source.id);
        let affordable = match option.effects.first() {
            Some(Effect::Pay { costs, .. }) => self.can_pay_all(costs, context),
            Some(Effect::As(side, effects)) => match effects.first() {
                Some(Effect::Pay { costs, .. }) => {
                    let side = *side;
                    self.can_pay_all(costs, Context { side, ..context })
                }
                _ => true,
            },
            _ => true,
        };
        affordable && option.only_if.as_ref().is_none_or(holds)
    }

    /// Whether ice can move to the outermost position of the attacked server,
    /// and is not there yet.
    fn can_move_out(&self, ice: ObjectId) -> bool {
        self.state.find_installed(ice).is_some()
            && self.state.run.as_ref().is_some_and(|run| {
                let outermost = self.state.server(run.server).ice.last();
                outermost.is_none_or(|outermost| outermost.card.id != ice)
            })
    }

    /// Shows both players an installed card, or one in hand or a discard pile,
    /// that stays where it is.
    fn reveal_in_place(&mut self, side: Side, id: ObjectId, events: &mut Vec<Event>) {
        let card = self.installed_or_in_pile(id);
        self.state.reveal(side, card.into_iter().collect(), events);
    }

    /// Asks the next player for their bid.
    pub(super) fn psi_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        corp: Option<u32>,
        events: &mut Vec<Event>,
    ) {
        let side = match corp {
            None => Side::Corp,
            Some(_) => Side::Runner,
        };
        let most = self.state.funds(side, Spending::Other).min(HIGHEST_BID);
        if most == 0 {
            self.bid(context, effect, corp, 0, events);
            return;
        }
        self.frames.push(Frame::Psi {
            context,
            effect,
            corp,
        });
        let options = (0..=most).map(Choice::Bid).collect();
        self.ask_for(context.source, effect, side, DecisionKind::Bid, options);
    }

    /// Takes a bid. After the second, both are revealed and spent.
    pub(super) fn bid(
        &mut self,
        context: Context,
        effect: &'static Effect,
        corp: Option<u32>,
        credits: u32,
        events: &mut Vec<Event>,
    ) {
        let Effect::Psi { differ, same } = effect else {
            unreachable!("only this asks for bids, not {effect:?}");
        };
        let Some(corp) = corp else {
            self.frames.push(Frame::Psi {
                context,
                effect,
                corp: Some(credits),
            });
            return;
        };
        let runner = credits;
        events.push(Event::BidsRevealed { corp, runner });
        self.resolve(context, if corp == runner { same } else { differ });
        let runs_up = Context {
            side: Side::Runner,
            ..context
        };
        self.owe_for(runs_up, runner);
        self.owe(Side::Corp, corp, Spending::Other);
    }

    /// Asks the next player what they spend on a trace. Unlike bids, both can
    /// see what the other does [10.8].
    pub(super) fn trace_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        base: u32,
        strength: Option<u32>,
        events: &mut Vec<Event>,
    ) {
        let link = self.state.link();
        let (side, own, other) = match strength {
            None => (Side::Corp, base, link),
            Some(strength) => (Side::Runner, link, strength),
        };
        let most = self.state.funds(side, Spending::Other);
        if most == 0 {
            self.spend_on_trace(context, effect, base, strength, 0, events);
            return;
        }
        self.frames.push(Frame::Trace {
            context,
            effect,
            base,
            strength,
        });
        let options = (0..=most).map(Choice::Bid).collect();
        let kind = DecisionKind::Trace { own, other };
        self.ask_for(context.source, effect, side, kind, options);
    }

    /// Settles the trace strength, then whether it beats the link strength.
    pub(super) fn spend_on_trace(
        &mut self,
        context: Context,
        effect: &'static Effect,
        base: u32,
        strength: Option<u32>,
        credits: u32,
        events: &mut Vec<Event>,
    ) {
        let Effect::Trace { then, .. } = effect else {
            unreachable!("only this traces, not {effect:?}");
        };
        let Some(strength) = strength else {
            let strength = base + credits;
            events.push(Event::TraceSet { strength });
            self.frames.push(Frame::Trace {
                context,
                effect,
                base,
                strength: Some(strength),
            });
            self.owe(Side::Corp, credits, Spending::Other);
            return;
        };
        let link = self.state.link() + credits;
        events.push(Event::Traced { strength, link });
        if strength > link {
            self.resolve(context, then);
        }
        let runs_up = Context {
            side: Side::Runner,
            ..context
        };
        self.owe_for(runs_up, credits);
    }

    pub(super) fn take_option(
        &mut self,
        context: Context,
        effect: &'static Effect,
        mut taken: Vec<usize>,
        index: usize,
    ) {
        let Effect::OneOf { options, .. } = effect else {
            unreachable!("only this offers options, not {effect:?}");
        };
        taken.push(index);
        // Choosing to do nothing is choosing to stop.
        if options[index].effects.is_empty() {
            return;
        }
        self.frames.push(Frame::OneOf {
            context,
            effect,
            taken,
        });
        self.resolve(context, &options[index].effects);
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
                self.state.give_back(id, Pile::Hand, events);
            }
        } else if left > 0 {
            let options = hosted.into_iter().map(Choice::Target).collect();
            self.frames.push(Frame::ReturnHosted { side, host, left });
            self.ask(side, DecisionKind::Target, options);
        }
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

    fn give_tags(&mut self, amount: u32, events: &mut Vec<Event>) {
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
    fn choose_tags(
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

    /// The Corp derezzes another piece of ice with this subtype, and picks
    /// which if there are several.
    pub(super) fn derez_other_step(
        &mut self,
        subtype: Subtype,
        but: ObjectId,
        events: &mut Vec<Event>,
    ) {
        let ice = self.state.rezzed_ice(subtype).map(|ice| ice.id);
        let ice: Vec<ObjectId> = ice.filter(|id| *id != but).collect();
        if let [only] = ice[..] {
            self.state.derez(only, events);
        } else {
            self.frames.push(Frame::DerezOther { subtype, but });
            let options = ice.into_iter().map(Choice::Target).collect();
            self.ask(Side::Corp, DecisionKind::Target, options);
        }
    }

    fn ask_to_prevent(
        &mut self,
        side: Side,
        context: Context,
        effects: &'static [Effect],
        options: Vec<Choice>,
    ) {
        self.ask(side, DecisionKind::PreventAbility, options);
        if let Some(decision) = &mut self.decision {
            decision.waiting.push(Waiting {
                card: context.source,
                effects,
            });
        }
    }

    /// Asks the Runner which cards to save next, for as long as they can pay.
    pub(super) fn save_cards_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        saved: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        let Effect::TrashUnlessPaid(like, credits) = effect else {
            unreachable!("only this lets cards be saved, not {effect:?}");
        };
        let mut options: Vec<Choice> = Vec::new();
        if self.state.funds(Side::Runner, Spending::Other) >= *credits {
            let cards = like.among(&self.state.rig, self.state.turn);
            let unsaved = cards.filter(|card| !saved.contains(&card.id));
            options.extend(unsaved.map(|card| Choice::Target(card.id)));
        }
        if options.is_empty() {
            self.trash_unsaved(context, effect, &saved, events);
            return;
        }
        options.push(Choice::Done);
        self.frames.push(Frame::SaveCards {
            context,
            effect,
            saved,
        });
        let kind = DecisionKind::Target;
        self.ask_for(context.source, effect, Side::Runner, kind, options);
    }

    /// Trashes the cards the Runner did not save.
    pub(super) fn trash_unsaved(
        &mut self,
        context: Context,
        effect: &'static Effect,
        saved: &[ObjectId],
        events: &mut Vec<Event>,
    ) {
        let Effect::TrashUnlessPaid(like, _) = effect else {
            unreachable!("only this lets cards be saved, not {effect:?}");
        };
        let cards = like.among(&self.state.rig, self.state.turn);
        let doomed: Vec<ObjectId> = cards
            .map(|card| card.id)
            .filter(|id| !saved.contains(id))
            .collect();
        self.do_to(Do::Trash, &doomed, context, events);
    }

    /// Has a player draw cards. Something may happen before the Runner draws for
    /// the first time each turn.
    pub(super) fn draw(&mut self, side: Side, cards: usize, events: &mut Vec<Event>) {
        if side == Side::Corp || cards == 0 {
            self.state.draw(side, cards, events);
            return;
        }
        let drew = |happening: &Happening| matches!(happening, Happening::Drew);
        let first = !self.state.history.iter().any(drew);
        self.state.history.push(Happening::Drew);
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

    /// Every card a player could have that is worth naming, by title. An agenda
    /// is only in decks of its own faction, unless either is neutral.
    fn nameable(&self, whose: Side, like: &Filter) -> Vec<Choice> {
        let identity = self.state.players[whose].identity;
        let possible = |def: &&'static CardDef| {
            let is_agenda = def.is_agenda();
            let own = def.faction == identity.def.faction || def.faction.is_neutral();
            let own = own || identity.def.faction.is_neutral();
            let card = Card { def, ..identity };
            def.side == whose
                && !matches!(def.card_type, CardType::Identity { .. })
                && (own || !is_agenda)
                && like.fits(card, None, self.state.turn)
        };
        let mut names: Vec<_> = cards::all().iter().filter(possible).collect();
        names.sort_by_key(|def| &def.title);
        names
            .into_iter()
            .map(|def| Choice::Name(def.name()))
            .collect()
    }

    /// Asks a player which program or piece of hardware goes back to their hand.
    pub(super) fn take_back_gear_step(&mut self, side: Side) {
        let cards = self.state.installed(side).map(|installed| installed.card);
        let options = cards.filter(|card| is_gear(*card));
        let options = options.map(|card| Choice::Target(card.id)).collect();
        self.frames.push(Frame::TakeBackGear(side));
        self.ask(side, DecisionKind::Target, options);
    }

    /// Asks a player where the next virus counter comes from, if there is a
    /// choice.
    pub(super) fn spend_virus_step(&mut self, side: Side, left: u32, events: &mut Vec<Event>) {
        let on = |card: &Installed| card.counters[Counter::Virus];
        let cards = self.state.installed(side).filter(|card| on(card) > 0);
        let cards: Vec<_> = cards.map(|card| (card.card.id, on(card))).collect();
        if left == 0 {
            return;
        }
        if let [(only, _)] = cards[..] {
            self.spend_counters(only, Counter::Virus, left, events);
        } else {
            let options = cards.iter().map(|(card, _)| Choice::Target(*card));
            let options = options.collect();
            self.frames.push(Frame::SpendVirus { side, left });
            self.ask(side, DecisionKind::Target, options);
        }
    }

    /// The Corp trashes a rezzed card like this where the run is, and picks
    /// which if there are several.
    pub(super) fn trash_where_attacked_step(&mut self, subtype: Subtype, events: &mut Vec<Event>) {
        let cards = self.state.rezzed_where_attacked(subtype);
        if let [only] = cards[..] {
            self.state.trash_own(only.id, events);
        } else {
            self.frames.push(Frame::TrashWhereAttacked(subtype));
            let options = cards.into_iter().map(|card| Choice::Target(card.id));
            self.ask(Side::Corp, DecisionKind::Target, options.collect());
        }
    }

    /// Trashes cards the Corp picked from HQ, and the rest from R&D.
    pub(super) fn sabotage(
        &mut self,
        from_hq: &[ObjectId],
        from_rd: usize,
        events: &mut Vec<Event>,
    ) {
        self.state.sabotage(from_hq, from_rd, events);
        if from_rd > 0 {
            self.announce(Happening::TrashedFromRd);
        }
        if !from_hq.is_empty() {
            self.announce(Happening::TrashedFromHand(Side::Corp));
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
            let mut departed = self.state.departed.iter_mut();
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

    /// Asks for one card at a time, then does what is to be done with them.
    pub(super) fn pick_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        pick: &'static Pick,
        chosen: Vec<ObjectId>,
        events: &mut Vec<Event>,
    ) {
        self.look_through(&pick.from, context.side);
        let exactly = pick.exactly.map(|count| Amount::Each(1, count));
        let exactly = exactly.map(|amount| self.cards(amount, context));
        let at_least = exactly.unwrap_or(pick.at_least);
        let mut options = if chosen.len() < exactly.unwrap_or(pick.at_most) {
            self.to_pick_from(pick, context)
        } else {
            Vec::new()
        };
        let names = options.iter().filter(|card| chosen.contains(&card.id));
        let names: Vec<&str> = names.map(|card| card.def.id).collect();
        options.retain(|card| {
            !chosen.contains(&card.id) && !(pick.distinct && names.contains(&card.def.id))
        });
        if let (Do::Arrange, [last]) = (pick.then, &options[..]) {
            let chosen: Vec<_> = chosen.into_iter().chain([last.id]).collect();
            self.finish_pick(pick, &chosen, context, events);
            return;
        }
        if options.is_empty() {
            self.finish_pick(pick, &chosen, context, events);
            return;
        }
        let stop = (chosen.len() >= at_least).then_some(if chosen.is_empty() {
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

    /// Everything that could be picked first.
    pub(super) fn to_pick_from(&self, pick: &Pick, context: Context) -> Vec<Card> {
        let mut options = self.candidates(&pick.from, &pick.like, context);
        if let Some(except) = pick.except.and_then(|which| self.which(which, context)) {
            options.retain(|card| card.id != except);
        }
        match pick.then {
            Do::Trash if context.side == Side::Runner => {
                options.retain(|card| !self.state.resists_trashing(*card));
            }
            Do::Attach(which) => {
                let moved = self.which(which, context);
                let host = moved.and_then(|id| self.state.host_of(id));
                options.retain(|card| Some(card.id) != host);
            }
            Do::SwapWith(which) => {
                let other = self.which(which, context);
                let there = other.is_some_and(|id| self.state.find_installed(id).is_some());
                options.retain(|card| there && Some(card.id) != other);
            }
            Do::Access { .. } => {
                options.retain(|card| !self.state.picked_accesses.contains(&card.id));
            }
            Do::SwapInFor(which) => {
                let old = self.which(which, context);
                options.retain(|card| old.is_some_and(|old| self.state.could_replace(*card, old)));
            }
            Do::MoveToAnotherRoot => {
                options.retain(|card| !self.state.other_roots(*card).is_empty());
            }
            _ => {}
        }
        options
    }

    /// Does what is to be done with the cards that were picked, and then
    /// whatever follows from that.
    pub(super) fn finish_pick(
        &mut self,
        pick: &'static Pick,
        chosen: &[ObjectId],
        context: Context,
        events: &mut Vec<Event>,
    ) {
        self.state.just_picked = chosen.len();
        let from = self.candidates(&pick.from, &pick.like, context);
        let first = from.iter().find(|card| Some(&card.id) == chosen.first());
        self.state.cost_of_picked = first.map_or(0, |card| card.def.cost);
        let is_agenda = |id: &&ObjectId| {
            let like = Context {
                it: Some(**id),
                ..context
            };
            self.it_fits(&Filter::Agenda, like)
        };
        self.state.agendas_picked = chosen.iter().filter(is_agenda).count();
        if pick.revealed {
            for id in chosen {
                self.reveal_in_place(context.side, *id, events);
            }
        }
        if let Some(first) = chosen.first()
            && !pick.after.is_empty()
        {
            let it = Some(*first);
            self.resolve(Context { it, ..context }, &pick.after);
        }
        self.do_to(pick.then, chosen, context, events);
        if searches(&pick.from) {
            self.state.looking = None;
            self.state.shuffle(context.side, events);
        } else if chosen.is_empty() && pick.then == Do::ShuffleIntoDeck {
            // Shuffling no cards into a deck still shuffles it.
            let owner = owner_of(&pick.from[0], context.side);
            self.state.shuffle(owner, events);
        }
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
                Zone::LookedAt => cards.extend(state.looked_at(context.side)),
                Zone::StolenForTags => cards.extend(
                    state.players[Side::Runner]
                        .score_area
                        .iter()
                        .filter(|agenda| agenda.def.points() == state.just_removed_tags),
                ),
                Zone::Grip => cards.extend(&state.players[Side::Runner].hand),
                Zone::Heap => {
                    let heap = state.players[Side::Runner].discard.iter();
                    cards.extend(heap.map(|discarded| discarded.card));
                }
                Zone::Deck => cards.extend(&player.deck),
                Zone::DeckJustBelow => {
                    let cause = context.cause;
                    let cause = cause.and_then(|id| self.state.in_hand_or_discard(id));
                    let price = cause.map_or(0, |cause| cause.def.cost);
                    let below = |card: &&Card| card.def.cost + 1 == price;
                    cards.extend(player.deck.iter().filter(below));
                }
                Zone::OtherRoots => {
                    let attacked = state.run.as_ref().map(|run| run.server);
                    let others = state.servers.iter();
                    let others = others.filter(|server| Some(server.id) != attacked);
                    cards.extend(others.flat_map(|server| like.among(&server.root, state.turn)));
                }
                Zone::FacedownArchives => {
                    let archives = state.players[Side::Corp].discard.iter();
                    let facedown = archives.filter(|discarded| !discarded.faceup);
                    cards.extend(facedown.map(|discarded| discarded.card));
                }
                Zone::Revealed => {
                    let mut hands = Vec::new();
                    hands.extend(&state.players[Side::Corp].hand);
                    hands.extend(&state.players[Side::Runner].hand);
                    cards.extend(hands.iter().filter(|card| state.revealed.contains(card)));
                }
                Zone::IceWhereRun => {
                    cards.extend(like.among(state.ice_where_run(context.server), state.turn));
                }
                Zone::IceWhereChosen => {
                    let mut chosen = state.chosen_servers.iter();
                    let chosen = chosen.find(|(card, _)| *card == context.source.id);
                    if let Some((_, server)) = chosen {
                        cards.extend(like.among(&state.server(*server).ice, state.turn));
                    }
                }
                Zone::ReplaceableWhereRun => {
                    let there = state.attacked().into_iter().flat_map(Server::cards);
                    let there = there.map(|installed| installed.card);
                    cards.extend(there.filter(|old| {
                        let mut hand = player.hand.iter();
                        hand.any(|card| state.could_replace(*card, old.id))
                    }));
                }
                Zone::IceElsewhere => {
                    let attacked = state.run.as_ref().map(|run| run.server);
                    let others = state.servers.iter();
                    let others = others.filter(|server| Some(server.id) != attacked);
                    cards.extend(others.flat_map(|server| like.among(&server.ice, state.turn)));
                }
                Zone::RootHere | Zone::IceHere => {
                    let here = state.last_whereabouts(context.source.id);
                    let mut servers = state.servers.iter();
                    if let Some(server) = servers.find(|server| Some(server.id) == here) {
                        let there = match zone {
                            Zone::IceHere => &server.ice,
                            _ => &server.root,
                        };
                        cards.extend(like.among(there, state.turn));
                    }
                }
                Zone::OnThis => cards.extend(state.hosted_on(context.source.id)),
                Zone::RigWithinTrashed => {
                    let rig = state.rig.iter().map(|installed| installed.card);
                    cards.extend(rig.filter(|card| card.def.cost <= state.cost_of_trashed));
                }
                Zone::CopiesOfAccessed => {
                    let accessed = &state.accessed_in_archives;
                    let copies = state.installed(Side::Corp);
                    let copies = copies.filter(|copy| accessed.contains(&copy.card.def.id));
                    let rezzed = copies
                        .filter(|copy| Filter::Rezzed.fits(copy.card, Some(copy), state.turn));
                    cards.extend(rezzed.map(|installed| installed.card));
                }
            }
        }
        cards.retain(|card| {
            state.find_installed(card.id).is_some() || like.fits(*card, None, state.turn)
        });
        if like.requires(&Filter::Advanceable) {
            cards.retain(|card| state.is_advanceable(*card));
        }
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
            Do::Choose => {}
            Do::Uncount(counter, most) => {
                for id in cards {
                    let on = self.state.counters(*id).map_or(0, |on| on[counter]);
                    if on > 0 {
                        self.spend_counters(*id, counter, on.min(most), events);
                    }
                }
            }
            Do::MoveCounter(counter, from) => {
                let from = self.which(from, context);
                for id in cards {
                    let on = from.and_then(|from| self.state.counters(from));
                    if let Some(from) = from.filter(|_| on.is_some_and(|on| on[counter] > 0)) {
                        self.spend_counters(from, counter, 1, events);
                        self.state.place(*id, counter, 1, events);
                    }
                }
            }
            Do::TurnUp => {
                self.state.turn_up(cards, events);
                self.announce(Happening::ArchivesTurnedUp(cards.len()));
            }
            Do::Claim => {
                for id in cards {
                    self.state.claim(side, *id, events);
                }
            }
            Do::Trash => {
                let installed = |id: &ObjectId| self.state.find_installed(*id).is_some();
                let (mut installed, elsewhere): (Vec<_>, Vec<_>) =
                    cards.iter().copied().partition(installed);
                if side == Side::Runner {
                    installed.retain(|id| {
                        let card = self.state.find_installed(*id).map(|card| card.card);
                        !card.is_some_and(|card| self.state.resists_trashing(card))
                    });
                }
                let is_own = |state: &State, id: ObjectId| {
                    let found = state.locate(id);
                    found.is_some_and(|found| found.card.def.side == side)
                };
                let looked_at: Vec<_> = self.state.looked_at(side).map(|card| card.id).collect();
                let (from_deck, in_hand): (Vec<_>, Vec<_>) =
                    elsewhere.iter().partition(|id| looked_at.contains(id));
                for id in installed {
                    let is_own = is_own(&self.state, id);
                    let robbed = side == Side::Runner && self.state.whereabouts(id).is_some();
                    let card = self.state.find_installed(id);
                    let cost = card.map_or(0, |card| card.card.def.cost);
                    let rezzed = card
                        .filter(|card| card.is_faceup() && !self.state.is_blank(id))
                        .map(|card| card.card);
                    self.state.cost_of_trashed = cost;
                    if side == Side::Corp
                        && !is_own
                        && self.state.encountered() == Some(source)
                        && let Some(encounter) = &mut self.state.encounter
                    {
                        encounter.trashed = true;
                    }
                    if is_own {
                        self.state.trash_own(id, events);
                    } else {
                        self.state.trash_installed(id, events);
                    }
                    if robbed {
                        self.announce(Happening::RunnerTrashed {
                            accessing: false,
                            installed: true,
                            rezzed,
                        });
                    }
                }
                if !from_deck.is_empty() {
                    for id in from_deck {
                        self.state.trash_looked_at(side, id, events);
                    }
                    self.announce(match side {
                        Side::Corp => Happening::TrashedFromRd,
                        Side::Runner => Happening::RunnerTrashed {
                            accessing: false,
                            installed: false,
                            rezzed: None,
                        },
                    });
                }
                let (own, theirs): (Vec<_>, Vec<_>) =
                    in_hand.into_iter().partition(|id| is_own(&self.state, *id));
                if !theirs.is_empty() {
                    let owner = side.opponent();
                    self.state
                        .trash_from_hand(owner, side, &theirs, false, events);
                }
                if !own.is_empty() {
                    self.trash_from_hand(side, &own, false, events);
                }
            }
            Do::Remove => {
                for id in cards {
                    self.state.remove_from_game(*id, events);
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
            Do::DerezForCost => {
                for id in cards {
                    let cost = self.installed_mut(*id).card.def.cost;
                    self.state.gain_credits(side, cost, Some(source), events);
                    self.state.derez(*id, events);
                }
                self.announce(Happening::GainedCredits(source));
            }
            Do::Place(counter, amount) => {
                let amount = self.amount(amount, context);
                for id in cards {
                    self.state.place(*id, counter, amount, events);
                }
            }
            Do::AddToHand => {
                for id in cards {
                    self.state.give_back(*id, Pile::Hand, events);
                }
            }
            Do::ShuffleIntoDeck => {
                let first = self.state.locate(cards[0]);
                let owner = first.map_or(side, |found| found.card.def.side);
                for id in cards {
                    self.state.give_back(*id, Pile::Deck, events);
                }
                self.state.shuffle(owner, events);
            }
            Do::PutOnTop => {
                for id in cards {
                    self.state.put_on_top(*id, events);
                }
            }
            Do::Reveal => {
                let looked_at = |id| self.state.looked_at(side).find(|card| card.id == id);
                let shown = cards.iter().filter_map(|id| {
                    let held = self.state.in_hand_or_discard(*id);
                    held.or_else(|| looked_at(*id))
                });
                let shown = shown.collect();
                self.state.reveal(side, shown, events);
            }
            Do::RevealOthers => {
                let mut others = self.state.players[side].hand.clone();
                others.retain(|card| !cards.contains(&card.id));
                self.state.reveal(side, others, events);
            }
            Do::SwapWithApproached => {
                let approached = self.state.run.as_ref().and_then(|run| run.ice);
                if let Some(ice) = approached {
                    self.state.swap_in(ice, cards[0], events);
                }
            }
            Do::SwapInFor(which) => {
                let old = self.which(which, context);
                if let Some(old) = old.filter(|id| self.state.find_installed(*id).is_some()) {
                    self.leave_ice(old);
                    self.state.swap_in(old, cards[0], events);
                }
            }
            Do::PutOnBottom => {
                for id in cards {
                    self.state.put_on_bottom(*id, events);
                }
            }
            Do::Host => {
                for id in cards {
                    self.state.put_onto(*id, source.id, true, events);
                }
            }
            Do::Attach(which) => {
                if let Some(moved) = self.which(which, context) {
                    self.state.attach(moved, cards[0], events);
                }
            }
            Do::InstallInward => {
                let Some((server, position)) = self.state.ice_position(source.id) else {
                    return;
                };
                let at = Destination::Server(server);
                let installing = self.state.begin_install(side, cards[0], at, Price::Free);
                installing.position = Some(position);
                self.frames.push(Frame::Install);
            }
            Do::Swap => {
                if let [a, b] = cards {
                    self.state.swap_ice([*a, *b], events);
                }
            }
            Do::SwapWith(which) => {
                if let Some(other) = self.which(which, context) {
                    self.state.swap_ice([other, cards[0]], events);
                }
            }
            Do::KeepOnly => {
                let others: Vec<ObjectId> =
                    self.state.looked_at(side).map(|card| card.id).collect();
                for id in others.iter().filter(|id| !cards.contains(id)) {
                    self.state.remove_from_game(*id, events);
                }
            }
            Do::Arrange => self.state.arrange(side, cards, events),
            Do::MoveToAnotherRoot => {
                self.frames
                    .extend(cards.iter().map(|id| Frame::MoveToRoot(*id)));
            }
            Do::Blank => {
                // The Corp's next turn is the next one, or the one after that.
                let until = match self.state.active {
                    Side::Corp => self.state.turn + 2,
                    Side::Runner => self.state.turn + 1,
                };
                let blank = cards.iter().map(|id| (*id, until));
                self.state.blank.extend(blank);
            }
            Do::CannotBreak => {
                if let Some(run) = &mut self.state.run {
                    run.cannot_break.extend(cards);
                }
            }
            Do::Remember => {
                self.state.chosen_cards.retain(|(by, _)| *by != source.id);
                let chosen = cards.iter().map(|id| (source.id, *id));
                self.state.chosen_cards.extend(chosen);
                events.extend(cards.iter().map(|card| Event::CardChosen {
                    by: source.id,
                    card: *card,
                }));
            }
            Do::Access { spares_agendas } => {
                self.access_picked(cards[0], spares_agendas, events);
            }
            Do::Protect => {
                let hand = self.state.players[side].hand.iter();
                let shown: Vec<Card> = hand.filter(|c| cards.contains(&c.id)).copied().collect();
                self.state
                    .protected
                    .extend(shown.iter().map(|card| card.def.id));
                self.state.reveal(side, shown, events);
            }
        }
    }

    /// Shows a player their own deck if they are searching it. Nobody else sees
    /// it.
    fn look_through(&mut self, from: &[Zone], side: Side) {
        if searches(from) {
            self.state.looking = Some(Looking {
                by: side,
                deck: side,
                cards: self.state.players[side].deck.len(),
            });
        }
    }

    /// Asks for one more card to install, if the player wants to and can.
    pub(super) fn install_from_step(
        &mut self,
        context: Context,
        effect: &'static Effect,
        install: &'static Install,
        left: usize,
        events: &mut Vec<Event>,
    ) {
        if left == 0 {
            return;
        }
        let mut options = self.installs(install, context);
        self.look_through(&install.from, context.side);
        if options.is_empty() {
            self.stop_searching(install, context.side, events);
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

    /// Shuffles the deck a player was searching for a card to install, if they
    /// were.
    pub(super) fn stop_searching(
        &mut self,
        install: &Install,
        side: Side,
        events: &mut Vec<Event>,
    ) {
        if searches(&install.from) {
            self.state.looking = None;
            self.state.shuffle(side, events);
        }
    }

    /// Lets the rest of an ability go on to use a card that it searched a deck
    /// for and is having installed.
    pub(super) fn note_found(&mut self, install: &Install, card: ObjectId) {
        if let [
            ..,
            Frame::Resolve { context: rest, .. },
            Frame::InstallFrom { context, .. },
        ] = &mut self.frames[..]
            && rest.source.id == context.source.id
            && searches(&install.from)
        {
            rest.it = Some(card);
        }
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
            self.sabotage(&chosen, from_deck, events);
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
        let only = install.only.map(|which| self.which(which, context));
        let source = context.source.id;
        // The server it cannot go in, if it has to go in another.
        let here = match install.to {
            Where::AnotherRemote => context.cause.and_then(|card| self.state.whereabouts(card)),
            _ => self.state.last_whereabouts(source),
        };
        let here = here.map(Destination::Server);
        cards
            .into_iter()
            .filter(|card| only.is_none_or(|only| only == Some(card.id)))
            .flat_map(|card| {
                let in_root = !card.def.is_ice();
                self.ways_to_install(card, self.state.settled(install.price, source))
                    .into_iter()
                    .filter_map(move |way| way_to(way, install.to, source, here, in_root))
            })
            .collect()
    }

    /// Finishes searching a deck. The rest of the ability can go on to use the
    /// card that was found.
    pub(super) fn found(
        &mut self,
        side: Side,
        id: Option<ObjectId>,
        to_top: bool,
        events: &mut Vec<Event>,
    ) {
        let found = self.state.finish_search(side, id, to_top, events);
        if let Some(Frame::Resolve { context, .. }) = self.frames.last_mut() {
            context.it = found.map(|card| card.id);
        }
    }

    pub(super) fn can_pay_all(&self, costs: &[Cost], context: Context) -> bool {
        self.check_costs(costs, context).is_ok()
    }

    pub(super) fn pay_all(&mut self, costs: &[Cost], context: Context, events: &mut Vec<Event>) {
        for cost in costs {
            self.pay(*cost, context, events);
        }
    }

    /// Has someone pay credits for an ability of a card.
    fn owe_for(&mut self, context: Context, credits: u32) {
        if context.side == Side::Runner && credits > 0 {
            self.note_corp_cost(context.source);
        }
        self.owe(context.side, credits, Spending::Using(context.source));
    }

    /// Lets the Corp's cards hear that this card had the Runner spend or lose
    /// credits, if it is one of the Corp's and there is a run.
    fn note_corp_cost(&mut self, source: Card) {
        if source.def.side == Side::Corp && self.state.run.is_some() {
            self.announce(Happening::CorpCostRunnerInRun);
        }
    }

    /// Charges for an ability. Some costs are paid only once whatever is on the
    /// stack above them is done, so push the result first.
    pub(super) fn pay(&mut self, cost: Cost, context: Context, events: &mut Vec<Event>) {
        let Context { side, source, .. } = context;
        match (cost, side) {
            (Cost::Credits(amount), _) => self.owe_for(context, amount),
            (Cost::CreditsPerAdvancedIce(each), _) => {
                let ice = self.state.advanced_ice_around(source.id);
                self.owe_for(context, each * ice);
            }
            (Cost::Clicks(amount), _) => {
                for _ in 0..amount {
                    self.state.spend_click(side, events);
                }
            }
            (Cost::LoseClicks(amount), _) => self.state.lose_clicks(side, amount, events),
            (Cost::Counters(counter, amount), _) => {
                self.spend_counters(source.id, counter, amount, events);
            }
            (Cost::CreditPerSubroutine, _) => {
                let credits = self.state.credits_for_subroutines();
                self.owe(side, credits, Spending::Using(source));
            }
            (Cost::DerezThis, _) => self.state.derez(source.id, events),
            (Cost::AddThisToHand, _) => self.state.give_back(source.id, Pile::Hand, events),
            (Cost::TrashTopOfDeck, Side::Corp) => self.sabotage(&[], 1, events),
            (Cost::TrashTopOfDeck, Side::Runner) => self.state.trash_from_top(side, 1, events),
            (Cost::TakeBadPublicity(amount), _) => self.take_bad_publicity(amount, events),
            (Cost::StealthCredits(amount), _) => {
                self.owe(side, amount, Spending::Stealth(Some(source)));
            }
            (Cost::StealthForAccessed, _) => {
                let accessed = self.state.accessing.map_or(0, |a| a.card.def.cost);
                self.owe(side, accessed, Spending::Stealth(Some(source)));
            }
            (Cost::TrashAnother | Cost::TrashResource | Cost::TrashProgram, _) => {
                let like = match cost {
                    Cost::TrashResource => &Filter::Resource,
                    Cost::TrashProgram => &Filter::Program,
                    _ => &Filter::Any,
                };
                let but = source.id;
                self.frames.push(Frame::TrashOwn { side, like, but });
            }
            (Cost::TakeBackGear, _) => self.frames.push(Frame::TakeBackGear(side)),
            (Cost::VirusCounters(left), _) => self.frames.push(Frame::SpendVirus { side, left }),
            (Cost::RevealAndTrashThis, _) => {
                self.state.showed.push(side);
                self.trash_from_hand(side, &[source.id], true, events);
            }
            (Cost::HostFacedown(_), _) => {
                let on = source.id;
                self.frames.push(Frame::HostFacedown { side, on });
            }
            (Cost::HostBadPublicity, _) => {
                self.state.remove_bad_publicity(1, events);
                self.state
                    .place(source.id, Counter::BadPublicity, 1, events);
            }
            (Cost::JackOut, _) => self.jack_out(events),
            (Cost::TrashAtRandom(cards), _) => {
                let cards = self.state.at_random(side, cards);
                let cards: Vec<ObjectId> = cards.iter().map(|card| card.id).collect();
                self.trash_from_hand(side, &cards, true, events);
            }
            (Cost::BottomAtRandom(cards), _) => {
                for card in self.state.at_random(side, cards) {
                    self.state.put_on_bottom(card.id, events);
                }
            }
            (Cost::TrashThis, _) => self.state.trash_own(source.id, events),
            (Cost::TrashWhileAccessed, _) => self.state.trash_accessed(events),
            (Cost::RemoveThis, _) => self.state.remove_from_game(source.id, events),
            (Cost::TrashHardwareFromHand, _) => self.frames.push(Frame::TrashFromHand {
                side,
                cards: 1,
                like: &Filter::Hardware,
                revealed: false,
                chosen: Vec::new(),
            }),
            (Cost::TrashFromHand(cards) | Cost::RevealAndTrash(cards), _) => {
                self.frames.push(Frame::TrashFromHand {
                    side,
                    cards,
                    like: &Filter::Any,
                    revealed: matches!(cost, Cost::RevealAndTrash(_)),
                    chosen: Vec::new(),
                });
            }
            (Cost::Forfeit, _) => self.frames.push(Frame::Forfeit(side)),
            (Cost::ForfeitThis, _) => self.forfeit(side, context.source.id, events),
            (Cost::ReturnHosted(cards), _) => self.frames.push(Frame::ReturnHosted {
                side,
                host: source.id,
                left: cards,
            }),
            (Cost::TakeTags(amount), _) => self.give_tags(amount, events),
            (Cost::RemoveTags(tags), _) => self.remove_tags(side, tags, events),
            (Cost::TagsForStolen, _) => {
                let tags = self.state.tags_for_stolen();
                self.choose_tags(tags, None, events);
            }
            (Cost::Suffer(kind, amount), _) => {
                self.state.damage(side, kind, amount, events);
            }
            (Cost::TurnHostedDown, _) => {
                let faceup = self.state.hosted_faceup(source.id);
                let first = &faceup[..faceup.len().min(1)];
                self.state.turn_hosted(first, true, events);
            }
            (Cost::DerezOther(subtype), _) => {
                let but = source.id;
                self.frames.push(Frame::DerezOther { subtype, but });
            }
            (Cost::TrashWhereAttacked(subtype), _) => {
                self.frames.push(Frame::TrashWhereAttacked(subtype));
            }
        }
    }

    /// Whether an ability that may be declined would do nothing at all, so
    /// that nobody need be asked about it.
    pub(super) fn is_pointless(&self, pending: &Pending) -> bool {
        pending.optional && self.comes_to_nothing(pending.effects, pending.context)
    }

    fn comes_to_nothing(&self, effects: &[Effect], context: Context) -> bool {
        effects
            .iter()
            .all(|effect| self.does_nothing(effect, context))
    }

    fn does_nothing(&self, effect: &Effect, context: Context) -> bool {
        match effect {
            Effect::Pay { costs, then } => {
                // With nothing after them, the costs are the point.
                !self.can_pay_all(costs, context)
                    || (!then.is_empty() && self.comes_to_nothing(then, context))
            }
            Effect::Pick(pick) => self.to_pick_from(pick, context).is_empty(),
            // Nobody knows before they search.
            Effect::Install(install) if install.from.contains(&Zone::DeckJustBelow) => {
                let cause = context.cause;
                let cause = cause.and_then(|id| self.state.in_hand_or_discard(id));
                cause.is_none_or(|cause| cause.def.cost == 0)
            }
            Effect::Install(install) => {
                !searches(&install.from) && self.installs(install, context).is_empty()
            }
            Effect::GainCredits(amount) => self.amount(*amount, context) == 0,
            Effect::RemoveTags(_) => self.state.tags == 0,
            Effect::If {
                condition,
                then,
                otherwise,
            } => {
                let holds = self.state.holds(condition, context.source.id);
                self.comes_to_nothing(if holds { then } else { otherwise }, context)
            }
            Effect::OneOf { options, .. } => options.iter().all(|option| {
                !self.is_open(option, context) || self.comes_to_nothing(&option.effects, context)
            }),
            Effect::IfIt(like, then) => {
                !self.it_fits(like, context) || self.comes_to_nothing(then, context)
            }
            Effect::HostFromHq => self.state.players[Side::Corp].hand.is_empty(),
            Effect::HostFromTop => self.state.players[context.side].deck.is_empty(),
            Effect::MoveToAnotherRoot => self.state.other_roots(context.source).is_empty(),
            Effect::MoveToOutermost => !self.can_move_out(context.source.id),
            Effect::EncounterAgain => self.state.run.is_none(),
            Effect::Rez(which) => {
                let card = self.which(*which, context);
                let card = card.and_then(|id| self.state.find_installed(id));
                card.is_none_or(Installed::is_faceup)
            }
            _ => false,
        }
    }

    /// Paid abilities a player can use now. Those that need an encounter are
    /// the Runner's, even on ice.
    pub(super) fn paid_options(&self, side: Side) -> Vec<Choice> {
        let state = &self.state;
        let ice = state.encountered().filter(|_| side == Side::Runner);
        let ice = ice.filter(|ice| !state.is_blank(ice.id));
        let mut options = Vec::new();
        let played = state.play_area.iter().map(|played| played.card);
        let played = played.filter(|card| card.def.side == side);
        let barred = |card: &Card| {
            let mut forbidden = state.forbidden.iter();
            let on_ice = card.def.is_ice() && side == Side::Runner;
            on_ice
                && forbidden.any(|(_, what)| match what {
                    Forbidden::PayingIce(subtype) => card.def.is(*subtype),
                    _ => false,
                })
        };
        let cards = state.active_cards(side).chain(ice).chain(played);
        for card in cards.filter(|card| !barred(card)) {
            for ability in 0..card.def.abilities.len() {
                if self.check_paid(card, side, ability) == Some(Ok(())) {
                    let card = card.id;
                    options.push(Choice::UsePaid { card, ability });
                }
            }
        }
        options
    }

    /// Whether a player can use this ability of a card now. Nothing if it is no
    /// paid ability of theirs.
    pub(super) fn check_paid(
        &self,
        card: Card,
        side: Side,
        index: usize,
    ) -> Option<Result<(), Refusal>> {
        let Ability::Paid {
            costs,
            cheaper,
            timing,
            only_if,
            limit,
            effects,
        } = &card.def.abilities[index]
        else {
            return None;
        };
        if *timing == Timing::Anytime && card.def.side != side {
            return None;
        }
        let state = &self.state;
        let context = Context::new(side, card);
        let check = || {
            self.check_time(*timing, card, side, effects)?;
            if let Some(condition) = only_if {
                ensure(state.holds(condition, card.id), Refusal::Only(condition))?;
            }
            let key = (card.id, index);
            let limit = match limit {
                Limit::OncePerTurn => Some((&state.used, Often::OncePerTurn)),
                Limit::OncePerRun => Some((&state.used_this_run, Often::OncePerRun)),
                Limit::OncePerEncounter => {
                    Some((&state.used_this_encounter, Often::OncePerEncounter))
                }
                Limit::None | Limit::FirstEachTurn | Limit::FirstEachRun => None,
            };
            if let Some((used, often)) = limit {
                ensure(!used.contains(&key), Refusal::Used(often))?;
            }
            // The program trashed to pay may be the one to install.
            let trades = costs.contains(&Cost::TrashProgram);
            if !effects.is_empty() && !trades && self.comes_to_nothing(effects, context) {
                return Err(Refusal::NothingToDo);
            }
            self.check_costs(&state.discounted(costs, cheaper.as_ref(), card.id), context)?;
            let mut effects = effects.iter().filter(|_| !trades);
            effects.try_for_each(|effect| self.check_target(effect, context))
        };
        Some(check())
    }

    pub(super) fn use_paid(
        &mut self,
        side: Side,
        id: ObjectId,
        index: usize,
        events: &mut Vec<Event>,
    ) {
        let source = self.usable(id);
        let Ability::Paid {
            costs,
            cheaper,
            limit,
            effects,
            ..
        } = &source.def.abilities[index]
        else {
            unreachable!("only paid abilities are offered");
        };
        let costs = self.state.discounted(costs, cheaper.as_ref(), id);
        match limit {
            Limit::OncePerTurn => self.state.used.push((id, index)),
            Limit::OncePerRun => self.state.used_this_run.push((id, index)),
            Limit::OncePerEncounter => self.state.used_this_encounter.push((id, index)),
            Limit::None | Limit::FirstEachTurn | Limit::FirstEachRun => {}
        }
        let context = Context::new(side, source);
        self.note_use(source);
        self.use_ability(context, effects, events);
        // Cards on one that is trashed to pay for this wait for the ability to
        // deal with them [9.5.5].
        if effects.contains(&Effect::ShuffleHostedIn) {
            self.state.set_aside_from = Some(id);
        }
        self.pay_all(&costs, context, events);
    }
}

/// Whose cards are in this place, for a player who picks from it.
fn owner_of(zone: &Zone, picker: Side) -> Side {
    match zone {
        Zone::Grip | Zone::Heap => Side::Runner,
        Zone::Installed(whose) => *whose,
        _ => picker,
    }
}

/// Whether any of these places is a deck that has to be searched.
fn searches(from: &[Zone]) -> bool {
    let deck = |zone: &Zone| matches!(zone, Zone::Deck | Zone::DeckJustBelow);
    from.iter().any(deck)
}

/// This way to install a card if it goes where it may, for an ability of
/// `source` in the server `here`. Only ice goes anywhere but in the root.
fn way_to(
    way: Choice,
    to: Where,
    source: ObjectId,
    here: Option<Destination>,
    in_root: bool,
) -> Option<Choice> {
    let (Choice::Install { at, .. } | Choice::InstallFaceup { at, .. }) = way else {
        return None;
    };
    let suits = match to {
        Where::Anywhere => true,
        Where::Remote => match at {
            Destination::Server(server) => server.is_remote(),
            Destination::NewRemote => true,
            _ => false,
        },
        Where::Central => matches!(at, Destination::Server(server) if !server.is_remote()),
        Where::NewRemote => at == Destination::NewRemote,
        Where::AnotherServer => Some(at) != here,
        Where::NotInThisRoot => !in_root || Some(at) != here,
        Where::AnotherRemote => {
            let remote = match at {
                Destination::Server(server) => server.is_remote(),
                at => at == Destination::NewRemote,
            };
            remote && Some(at) != here
        }
        // A trojan goes on ice as ever, and anything else on the card itself.
        Where::OnThis => match (way, at) {
            (Choice::Install { card, .. }, Destination::Rig) => {
                let at = Destination::On(source);
                return Some(Choice::Install { card, at });
            }
            (_, Destination::On(host)) => host != source,
            _ => false,
        },
    };
    suits.then_some(way)
}
