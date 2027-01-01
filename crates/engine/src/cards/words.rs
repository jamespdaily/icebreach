//! Short words for writing down what cards do, so that a card reads much like
//! its text.

use super::card;
use crate::ability::{
    Agendas, Alternative, Amount, Change, Condition, Constant, Cost, Count, Counter, Do, Duration,
    Effect, Filter, Install, Pick, Price, Purpose, Scope, Stat, Trigger, Where, Which, Zone,
};
use crate::{CardDef, DamageKind, Deed, IceKind, RunPlan, Servers, Side, Span};

pub(super) fn gain(credits: impl Into<Amount>) -> Effect {
    Effect::GainCredits(credits.into())
}

pub(super) fn draw(cards: impl Into<Amount>) -> Effect {
    Effect::Draw(cards.into())
}

pub(super) fn tag(tags: u32) -> Effect {
    Effect::GiveTags(tags.into())
}

pub(super) fn net_damage(amount: impl Into<Amount>) -> Effect {
    Effect::Damage(DamageKind::Net, amount.into())
}

pub(super) fn meat_damage(amount: impl Into<Amount>) -> Effect {
    Effect::Damage(DamageKind::Meat, amount.into())
}

pub(super) fn core_damage(amount: u32) -> Effect {
    Effect::Damage(DamageKind::Core, amount.into())
}

pub(super) const BAD_PUBLICITY: Effect = Effect::TakeBadPublicity(1);

/// A trace that does something if it succeeds.
pub(super) fn trace(base: u32, then: impl Into<Vec<Effect>>) -> Effect {
    Effect::Trace {
        base,
        then: then.into(),
    }
}

/// A card that comes with this many counters once it is installed or rezzed, and
/// is trashed with none left.
pub(super) fn stocked(id: &'static str, once: Trigger, with: Counter, amount: u32) -> CardDef {
    card(id)
        .when([once], [place(with, amount)])
        .when([Trigger::Emptied(with)], [Effect::Trash(Which::This)])
}

/// To access that many more cards for as many power counters.
pub(super) fn access_for(counters: u32) -> Vec<Effect> {
    vec![pay(
        Cost::Counters(Counter::Power, counters),
        [Effect::AccessMore(counters.into())],
    )]
}

/// A resource that gathers credits for something, and is trouble once it has
/// too many.
pub(super) fn companion(id: &'static str, pays_for: Purpose, trouble: Effect) -> CardDef {
    card(id)
        .when(
            [Trigger::TurnBegan, Trigger::Stolen(Agendas::Any)],
            [place(Counter::Credit, 1)],
        )
        .always(Constant::PaysFor(pays_for))
        .when(
            [Trigger::DiscardPhaseEnded],
            [when_true(
                Condition::Counters(Counter::Credit, 3),
                [trouble],
            )],
        )
}

/// The Corp chooses whether to do this.
pub(super) fn corp_may(effects: impl Into<Vec<Effect>>) -> Effect {
    one_of(Side::Corp, [effects.into(), Vec::new()])
}

/// The Runner chooses whether to do this.
pub(super) fn runner_may(effects: impl Into<Vec<Effect>>) -> Effect {
    one_of(Side::Runner, [effects.into(), Vec::new()])
}

/// Places counters on this card.
pub(super) fn place(counter: Counter, amount: u32) -> Effect {
    Effect::Place(counter, amount.into(), Which::This)
}

pub(super) fn break_up_to(up_to: usize, kind: impl Into<Option<IceKind>>) -> Effect {
    Effect::Break {
        up_to,
        kind: kind.into(),
        each: 0,
    }
}

/// This icebreaker gets stronger for the rest of the encounter.
pub(super) fn strengthen(by: impl Into<Amount>) -> Effect {
    Effect::Change(Duration::Encounter, more(Stat::Strength, by))
}

/// The ice being encountered gets weaker for the rest of the encounter.
pub(super) fn weaken_ice(by: u32) -> Effect {
    weaken(None, by)
}

/// The same, but only if the ice is of this kind.
pub(super) fn weaken(kind: impl Into<Option<IceKind>>, by: u32) -> Effect {
    let change = Change {
        of: Scope::EncounteredIce(kind.into()),
        ..less(Stat::Strength, by)
    };
    Effect::Change(Duration::Encounter, change)
}

pub(super) fn when_true(condition: Condition, then: impl Into<Vec<Effect>>) -> Effect {
    Effect::If {
        condition,
        then: then.into(),
        otherwise: Vec::new(),
    }
}

/// This is not true.
pub(super) fn not_true(condition: Condition) -> Condition {
    Condition::Not(Box::new(condition))
}

/// This has happened this turn.
pub(super) const fn this_turn(deed: Deed) -> Condition {
    Condition::Happened(Span::ThisTurn, deed)
}

/// This happened during the Runner's last turn.
pub(super) const fn last_turn(deed: Deed) -> Condition {
    Condition::Happened(Span::RunnersLastTurn, deed)
}

/// This has happened during the run in progress, or did in the one that just
/// ended.
pub(super) const fn this_run(deed: Deed) -> Condition {
    Condition::Happened(Span::ThisRun, deed)
}

/// The Runner has made a successful run this turn.
pub(super) const RAN_SUCCESSFULLY: Condition = this_turn(Deed::RanSuccessfully(Servers::Any));

/// The Runner made a successful run during their last turn.
pub(super) const RAN_SUCCESSFULLY_LAST_TURN: Condition =
    last_turn(Deed::RanSuccessfully(Servers::Any));

/// The run that just ended was successful.
pub(super) const RUN_SUCCESSFUL: Condition = this_run(Deed::RanSuccessfully(Servers::Any));

/// The Runner has made a successful run on each central server this turn.
pub(super) fn ran_every_central() -> Condition {
    let centrals = [Servers::Hq, Servers::Rd, Servers::Archives].into_iter();
    let on_each = centrals.map(|central| this_turn(Deed::RanSuccessfully(central)));
    Condition::All(on_each.collect())
}

/// One of several things to choose from, whatever the state of the game.
pub(super) const fn option(effects: Vec<Effect>) -> Alternative {
    Alternative {
        only_if: None,
        effects,
    }
}

pub(super) fn one_of<const N: usize>(by: Side, options: [Vec<Effect>; N]) -> Effect {
    Effect::OneOf {
        by,
        times: 1.into(),
        options: options.into_iter().map(option).collect(),
    }
}

pub(super) fn unless(costs: impl Into<Vec<Cost>>, effects: impl Into<Vec<Effect>>) -> Effect {
    Effect::UnlessRunnerPays {
        costs: costs.into(),
        effects: effects.into(),
    }
}

pub(super) fn pay(costs: impl Into<Vec<Cost>>, then: impl Into<Vec<Effect>>) -> Effect {
    Effect::Pay {
        costs: costs.into(),
        then: then.into(),
    }
}

pub(super) fn run(servers: Servers, if_successful: impl Into<Vec<Effect>>) -> Effect {
    Effect::Run(RunPlan {
        if_successful: if_successful.into(),
        ..plan(servers)
    })
}

/// A run with nothing special about it yet.
pub(super) const fn plan(servers: Servers) -> RunPlan {
    RunPlan {
        servers,
        optional: false,
        during: Vec::new(),
        at_first: Vec::new(),
        on_ice: Vec::new(),
        detour: None,
        if_successful: Vec::new(),
        wherever: false,
        afterwards: Vec::new(),
        holds_out: false,
        blanks_root: false,
        free: false,
        on_last_ice: Vec::new(),
    }
}

/// Pick exactly this many cards, if there are that many.
pub(super) fn pick(cards: usize, like: Filter, from: impl Into<Vec<Zone>>, then: Do) -> Effect {
    Effect::Pick(Pick {
        from: from.into(),
        like,
        except: None,
        revealed: false,
        at_least: cards,
        at_most: cards,
        exactly: None,
        distinct: false,
        then,
        after: Vec::new(),
    })
}

/// Keep one card from being picked.
pub(super) fn but_not(picking: Effect, except: Which) -> Effect {
    match picking {
        Effect::Pick(pick) => Effect::Pick(Pick {
            except: Some(except),
            ..pick
        }),
        other => unreachable!("{other:?} picks nothing"),
    }
}

/// Reveal the cards that are picked.
pub(super) fn revealing(picking: Effect) -> Effect {
    match picking {
        Effect::Pick(pick) => Effect::Pick(Pick {
            revealed: true,
            ..pick
        }),
        other => unreachable!("{other:?} picks nothing"),
    }
}

/// Pick any number of cards up to this many.
pub(super) fn pick_up_to(
    cards: usize,
    like: Filter,
    from: impl Into<Vec<Zone>>,
    then: Do,
) -> Effect {
    Effect::Pick(Pick {
        from: from.into(),
        like,
        except: None,
        revealed: false,
        at_least: 0,
        at_most: cards,
        exactly: None,
        distinct: false,
        then,
        after: Vec::new(),
    })
}

/// Pick as many cards as you like, but not none.
pub(super) fn pick_any(like: Filter, from: impl Into<Vec<Zone>>, then: Do) -> Effect {
    Effect::Pick(Pick {
        from: from.into(),
        like,
        except: None,
        revealed: false,
        at_least: 1,
        at_most: usize::MAX,
        exactly: None,
        distinct: false,
        then,
        after: Vec::new(),
    })
}

/// Pick as many cards as were picked last, if there are that many.
pub(super) fn pick_as_many(like: Filter, from: impl Into<Vec<Zone>>, then: Do) -> Effect {
    match pick(0, like, from, then) {
        Effect::Pick(pick) => Effect::Pick(Pick {
            exactly: Some(Count::JustPicked),
            ..pick
        }),
        other => unreachable!("{other:?} picks nothing"),
    }
}

/// Pick no two cards with the same name.
pub(super) fn all_different(picking: Effect) -> Effect {
    match picking {
        Effect::Pick(pick) => Effect::Pick(Pick {
            distinct: true,
            ..pick
        }),
        other => unreachable!("{other:?} picks nothing"),
    }
}

/// You may charge one of your installed cards, which has a power counter to
/// begin with [10.10].
pub(super) fn charge() -> Effect {
    let charged = Filter::With(Counter::Power);
    let then = Do::Place(Counter::Power, 1.into());
    pick_up_to(1, charged, [Zone::Installed(Side::Runner)], then)
}

/// Do something more if any cards were picked.
pub(super) fn and_then(picking: Effect, after: impl Into<Vec<Effect>>) -> Effect {
    match picking {
        Effect::Pick(pick) => Effect::Pick(Pick {
            after: after.into(),
            ..pick
        }),
        other => unreachable!("{other:?} picks nothing"),
    }
}

/// You trash an installed card of the Runner's.
pub(super) fn trash_from_rig(like: Filter) -> Effect {
    pick(1, like, [Zone::Installed(Side::Runner)], Do::Trash)
}

/// Place advancement counters on an installed card of the Corp's like this.
pub(super) fn advance(like: Filter, counters: impl Into<Amount>) -> Effect {
    let then = Do::Place(Counter::Advancement, counters.into());
    pick(1, like, [Zone::Installed(Side::Corp)], then)
}

/// Do this if the threat level is at least this high.
pub(super) fn threat(level: u32, effects: impl Into<Vec<Effect>>) -> Effect {
    when_true(Condition::Threat(level), effects)
}

/// Install a card like this from one of these places.
pub(super) fn install(from: impl Into<Vec<Zone>>, like: Filter) -> Install {
    Install {
        from: from.into(),
        like,
        only: None,
        price: Price::Full,
        optional: false,
        up_to: 1,
        to: Where::Anywhere,
        revealed: false,
        then: Vec::new(),
        at_once: false,
    }
}

pub(super) fn may_install(from: impl Into<Vec<Zone>>, like: Filter) -> Effect {
    Effect::Install(Install {
        optional: true,
        ..install(from, like)
    })
}

/// You may install a card like this from one of these places for nothing.
pub(super) fn may_install_free(from: impl Into<Vec<Zone>>, like: Filter) -> Effect {
    Effect::Install(Install {
        optional: true,
        price: Price::Free,
        ..install(from, like)
    })
}

/// You may install the card just found.
pub(super) fn may_install_it(price: Price) -> Effect {
    Effect::Install(Install {
        only: Some(Which::It),
        price,
        optional: true,
        ..install([Zone::Hand], Filter::Any)
    })
}

pub(super) fn either(these: impl Into<Vec<Filter>>) -> Filter {
    Filter::Either(these.into())
}

pub(super) fn both(these: impl Into<Vec<Filter>>) -> Filter {
    Filter::Both(these.into())
}

pub(super) fn not(this: Filter) -> Filter {
    Filter::Not(Box::new(this))
}

/// Something about this card or its controller is higher.
pub(super) fn more(stat: Stat, by: impl Into<Amount>) -> Change {
    Change {
        stat,
        of: Scope::This,
        by: by.into(),
        less: false,
        only_if: None,
        persistent: false,
    }
}

/// Something about this card or its controller is lower.
pub(super) fn less(stat: Stat, by: impl Into<Amount>) -> Change {
    Change {
        less: true,
        ..more(stat, by)
    }
}

impl Change {
    /// Only while this is true.
    pub(super) fn only_if(self, condition: Condition) -> Self {
        Self {
            only_if: Some(condition),
            ..self
        }
    }

    /// For the card that set the ability off.
    pub(super) fn cause(self) -> Self {
        Self {
            of: Scope::Cause,
            ..self
        }
    }

    /// For the card this one is on.
    pub(super) fn host(self) -> Self {
        Self {
            of: Scope::Host,
            ..self
        }
    }

    /// For the other player.
    pub(super) fn opponent(self) -> Self {
        Self {
            of: Scope::Opponent,
            ..self
        }
    }

    /// For every card like this.
    pub(super) fn every(self, like: Filter) -> Self {
        Self {
            of: Scope::Every(like),
            ..self
        }
    }

    /// For every card like this in or protecting this card's server.
    pub(super) fn here(self, like: Filter) -> Self {
        Self {
            of: Scope::Here(like),
            ..self
        }
    }
}

impl From<Change> for Constant {
    fn from(change: Change) -> Self {
        Self::Change(change)
    }
}
