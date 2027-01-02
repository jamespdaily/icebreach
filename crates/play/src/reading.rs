//! Reading what a card does from its definition.

use std::collections::HashSet;

use icebreach_engine::ability::{
    Amount, Condition, Constant, Count, Counter, Do, Filter, Forbidden, Pick, Purpose, Trigger,
    Which, Zone,
};
use icebreach_engine::{
    Ability, CardDef, CardType, Choice, Cost, Effect, IceKind, InstalledView, Side, Subtype, View,
};

/// What an amount on this card comes to now, as far as a player can tell. A
/// card that is not installed has no counters.
pub fn amount(view: &View, amount: Amount, on: Option<&InstalledView>) -> u32 {
    amount.count(|count| match count {
        Count::Counters(counter) => on.map_or(0, |on| on.counters[counter]),
        Count::Icebreakers => {
            let known = view.rig.iter().filter_map(|installed| installed.card.known);
            let icebreakers = known.filter(|card| card.def.is_icebreaker()).count();
            u32::try_from(icebreakers).unwrap_or(0)
        }
        Count::InHeap(subtype) => {
            let heap = match view.own.identity.def.side {
                Side::Runner => &view.own.discard,
                Side::Corp => &view.opponent.discard,
            };
            let like_it = heap.iter().filter(|card| card.def.is(subtype)).count();
            u32::try_from(like_it).unwrap_or(0)
        }
        // The card that counts them has yet to be played, which takes one.
        Count::ClicksLeft => {
            let own = view.active == view.own.identity.def.side;
            let clicks = if own {
                view.own.clicks
            } else {
                view.opponent.clicks
            };
            clicks.saturating_sub(1)
        }
        Count::PointsScoredThisTurn => view.scored_this_turn,
        // Whoever removes any number of tags may as well remove them all.
        Count::TagsJustRemoved => view.tags,
        Count::Tags => view.tags,
        Count::UniqueResources(subtype) => {
            let known = view.rig.iter().filter_map(|installed| installed.card.known);
            let resources = known.filter(|card| card.def.card_type == CardType::Resource);
            let like_it = resources.filter(|card| card.def.unique && card.def.is(subtype));
            u32::try_from(like_it.count()).unwrap_or(0)
        }
        Count::IceProtecting(server) => {
            let server = view.servers.iter().find(|it| it.id == server);
            server.map_or(0, |server| u32::try_from(server.ice.len()).unwrap_or(0))
        }
        Count::GuardedRemotes => {
            let remotes = view.servers.iter().filter(|server| server.id.is_remote());
            let guarded = remotes.filter(|it| !it.ice.is_empty() && !it.root.is_empty());
            u32::try_from(guarded.count()).unwrap_or(0)
        }
        Count::OtherUnrezzedIce => {
            let ice = view.servers.iter().flat_map(|server| &server.ice);
            let unrezzed = ice.filter(|ice| !ice.faceup).count();
            let itself = usize::from(on.is_some_and(|on| !on.faceup));
            u32::try_from(unrezzed.saturating_sub(itself)).unwrap_or(0)
        }
        Count::TypesInArchives => {
            let archives = match view.own.identity.def.side {
                Side::Corp => &view.own.discard,
                Side::Runner => &view.opponent.discard,
            };
            let types = archives
                .iter()
                .map(|card| std::mem::discriminant(&card.def.card_type));
            let types: HashSet<_> = types.collect();
            u32::try_from(types.len()).unwrap_or(0)
        }
        Count::CardsInGrip => u32::try_from(grip_size(view)).unwrap_or(0),
        // Outside a run, the server a run is made on has some ice.
        Count::IcePassed => view.run.as_ref().map_or(1, |run| {
            let server = view.servers.iter().find(|it| it.id == run.server);
            let ice = server.map_or(0, |server| server.ice.len());
            let ahead = run.ice_ahead + usize::from(run.ice.is_some());
            u32::try_from(ice.saturating_sub(ahead)).unwrap_or(0)
        }),
        // The card that counts them has yet to leave HQ.
        Count::CardsInHq => {
            let cards = match view.own.identity.def.side {
                Side::Corp => view.own.hand.len().saturating_sub(1),
                Side::Runner => view.opponent.hand_size,
            };
            u32::try_from(cards).unwrap_or(0)
        }
        Count::HardwareInRig(subtype) => {
            let known = view.rig.iter().filter_map(|installed| installed.card.known);
            let like_it = known.filter(|card| {
                matches!(card.def.card_type, CardType::Hardware { .. }) && card.def.is(subtype)
            });
            u32::try_from(like_it.count()).unwrap_or(0)
        }
        Count::RezzedIce(subtype) => {
            let ice = view.servers.iter().flat_map(|server| &server.ice);
            let known = ice
                .filter(|ice| ice.faceup)
                .filter_map(|ice| ice.card.known);
            let like_it = known.filter(|card| card.def.is(subtype)).count();
            u32::try_from(like_it).unwrap_or(0)
        }
        Count::CoreDamage => view.core_damage,
        Count::BadPublicity => view.bad_publicity,
        // Few cards cost more or less than this.
        Count::CostOfLookedAt | Count::CostOfPicked | Count::JustPaid => 2,
        // As many as anyone is likely to pick.
        Count::JustPicked => 3,
        Count::AgendasPicked | Count::AboutToDraw => 1,
        // The Runner will pick the cost that most of their cards have.
        Count::RigAtCostPicked => {
            let known = view.rig.iter().filter_map(|installed| installed.card.known);
            let costs: Vec<u32> = known.map(|card| card.def.cost).collect();
            let alike = |cost: &u32| costs.iter().filter(|other| *other == cost).count();
            let most = costs.iter().filter(|cost| **cost > 0).map(alike).max();
            u32::try_from(most.unwrap_or(0)).unwrap_or(0)
        }
        // A grip holds about as many of each type.
        Count::InGrip(_) => u32::try_from(grip_size(view).div_ceil(3)).unwrap_or(0),
        // Only counted once it has happened, when nobody has to guess.
        Count::AccessedThisRun
        | Count::ExcessAdvancements
        | Count::CreditsJustLost
        | Count::CopiesAcross
        | Count::CostOfTrashed => 0,
    })
}

/// Whether this ice is of this kind, as printed or because of what is on it.
pub fn is_kind(view: &View, ice: &InstalledView, kind: IceKind) -> bool {
    let printed = ice.card.known.is_some_and(|card| card.def.is_kind(kind));
    let every = |card: &InstalledView| {
        let mut known = card.card.known.into_iter();
        card.host == Some(ice.card.id) && known.any(|card| makes_every_kind(card.def))
    };
    printed || ice.became.has(kind) || view.rig.iter().any(every)
}

/// Whether the ice this is on becomes every kind of ice.
pub fn makes_every_kind(def: &CardDef) -> bool {
    let every = |ability: &Ability| matches!(ability, Ability::Always(Constant::HostIsEveryKind));
    def.abilities.iter().any(every)
}

/// Something between 0 and `most` that nobody can guess, but that is the same
/// every time it is asked.
pub fn whim(view: &View, most: u32) -> u32 {
    let own = &view.own;
    let cards = own.hand.iter().map(|card| u64::from(card.def.cost) + 1);
    let mixed = [
        u64::from(view.turn),
        u64::from(own.credits),
        own.deck_size as u64,
        own.discard.len() as u64,
    ];
    let mixed = mixed.into_iter().chain(cards).fold(7, |all: u64, next| {
        (all ^ next).wrapping_mul(0x0100_0000_01b3).rotate_left(23)
    });
    u32::try_from((mixed >> 7) % u64::from(most + 1)).unwrap_or(0)
}

/// The kind of card this has the Corp trash from the Runner's rig, if it does.
pub fn trashes_from_rig(effect: &Effect) -> Option<&Filter> {
    match effect {
        Effect::Pick(Pick {
            from,
            like,
            then: Do::Trash | Do::Remove,
            ..
        }) if from[..] == [Zone::Installed(Side::Runner)] => Some(like),
        _ => None,
    }
}

/// Whether a filter lets a card through, as far as its printed side goes.
pub fn fits(filter: &Filter, def: &CardDef) -> bool {
    match filter {
        Filter::Any
        | Filter::Rezzed
        | Filter::Unrezzed
        | Filter::NotInstalledThisTurn
        | Filter::With(_) => true,
        Filter::TrashesItself => def.abilities.iter().any(Ability::trashes_itself),
        Filter::PointsAtMost(most) => {
            matches!(def.card_type, CardType::Agenda { points, .. } if points <= *most)
        }
        Filter::Agenda => def.is_agenda(),
        Filter::Asset => matches!(def.card_type, CardType::Asset { .. }),
        Filter::Upgrade => matches!(def.card_type, CardType::Upgrade { .. }),
        Filter::Unique => def.unique,
        Filter::CostAtLeast(least) => def.cost >= *least,
        Filter::Called(id) => def.id == *id,
        Filter::Operation => matches!(def.card_type, CardType::Operation { .. }),
        Filter::Event => def.card_type == CardType::Event,
        Filter::Advanceable => def.is_advanceable(),
        Filter::Ice => def.is_ice(),
        Filter::Program => matches!(def.card_type, CardType::Program { .. }),
        Filter::Hardware => matches!(def.card_type, CardType::Hardware { .. }),
        Filter::Resource => matches!(def.card_type, CardType::Resource),
        Filter::Is(subtype) => def.is(*subtype),
        Filter::Not(filter) => !fits(filter, def),
        Filter::Either(filters) => filters.iter().any(|filter| fits(filter, def)),
        Filter::Both(filters) => filters.iter().all(|filter| fits(filter, def)),
    }
}

/// Whether something on the card can do damage.
pub fn does_damage(def: &CardDef) -> bool {
    let damages = |effect: &Effect| matches!(effect, Effect::Damage(..));
    let mut abilities = def.abilities.iter();
    abilities.any(|ability| ability.effects().iter().flat_map(Effect::all).any(damages))
}

/// Whether the Runner has a card like this installed.
pub fn in_rig(view: &View, like: &Filter) -> bool {
    installed(view, Side::Runner).any(|def| fits(like, def))
}

/// The cards a side has installed, as far as a player can see.
fn installed(view: &View, side: Side) -> impl Iterator<Item = &CardDef> {
    let rig = view.rig.iter().filter(move |_| side == Side::Runner);
    let servers = view.in_servers().filter(move |_| side == Side::Corp);
    let cards = rig.chain(servers);
    cards.filter_map(|installed| installed.card.known.map(|card| card.def))
}

/// Credits on cards that only pay to use others, of which it may have to be a
/// certain one.
pub fn kept_for_using(view: &View, used: Option<&CardDef>) -> u32 {
    kept_for(view, |purpose| match purpose {
        Purpose::Using(like) | Purpose::UsingInRuns(like) => {
            used.is_none_or(|used| fits(like, used))
        }
        _ => false,
    })
}

/// Credits on cards that only pay for certain things.
pub fn kept_for(view: &View, wanted: impl Fn(&Purpose) -> bool) -> u32 {
    let pays = |def: &CardDef| {
        def.constants()
            .any(|constant| matches!(constant, Constant::PaysFor(purpose) if wanted(purpose)))
    };
    let rig = view.rig.iter();
    let paying = rig.filter(|on| on.card.known.is_some_and(|card| pays(card.def)));
    paying.map(|on| on.counters[Counter::Credit]).sum()
}

/// The most that can be paid with the credits on a card, if that is what is
/// being asked. Those credits are good for less than the ones in the pool, so
/// they are spent first.
pub fn most_from_card(options: &[Choice]) -> Option<Choice> {
    let credits = |choice: &Choice| match choice {
        Choice::PayFromCard { credits, .. } => Some(*credits),
        _ => None,
    };
    let best = options.iter().max_by_key(|choice| credits(choice))?;
    credits(best).map(|_| *best)
}

/// Whether this places counters on whichever of the Corp's cards it likes.
pub fn advances(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Pick(Pick {
            then: Do::Place(Counter::Advancement, _),
            ..
        })
    )
}

/// Whether this puts more ice in the Runner's way.
pub fn installs_inward(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Pick(Pick {
            then: Do::InstallInward,
            ..
        })
    )
}

/// What has to be true for this to end the run, if that is all it does.
pub fn ends_run_if(effect: &Effect) -> Option<&Condition> {
    match effect {
        Effect::If {
            condition,
            then,
            otherwise,
        } if then[..] == [Effect::EndRun] && otherwise.is_empty() => Some(condition),
        _ => None,
    }
}

/// Whether something is true that anyone can see is, or not. Nothing if it takes
/// more than a look at the table to know.
pub fn holds(view: &View, condition: &Condition) -> Option<bool> {
    let (corp, runner) = match view.own.identity.def.side {
        Side::Corp => (
            (view.own.points, view.own.credits, view.own.hand.len()),
            (
                view.opponent.points,
                view.opponent.credits,
                view.opponent.hand_size,
            ),
        ),
        Side::Runner => (
            (
                view.opponent.points,
                view.opponent.credits,
                view.opponent.hand_size,
            ),
            (view.own.points, view.own.credits, view.own.hand.len()),
        ),
    };
    match condition {
        Condition::Tagged => Some(view.tags > 0),
        Condition::Untagged => Some(view.tags == 0),
        Condition::TurnOf(side) => Some(view.active == *side),
        Condition::MoreInHqThanGrip => Some(corp.2 > runner.2),
        Condition::SameHandSizes => Some(corp.2 == runner.2),
        Condition::SameCredits => Some(corp.1 == runner.1),
        Condition::TagsAtLeast(least) => Some(view.tags >= *least),
        Condition::Threat(level) => Some(corp.0.max(runner.0) >= *level),
        Condition::CorpCreditsAtLeast(least) => Some(corp.1 >= *least),
        Condition::CardsInHqAtMost(most) => Some(corp.2 <= *most),
        Condition::RunnerCreditsAtMost(most) => Some(runner.1 <= *most),
        Condition::CopiesInScoreArea(card, least) => {
            let area = match view.own.identity.def.side {
                Side::Runner => &view.own.score_area,
                Side::Corp => &view.opponent.score_area,
            };
            let copies = area.iter().filter(|other| other.def.id == *card).count();
            Some(copies >= *least)
        }
        Condition::CorpRicher => Some(corp.1 > runner.1),
        Condition::RunOnMark => {
            let run = view.run.as_ref()?;
            Some(view.mark == Some(run.server))
        }
        Condition::BrokeThisEncounter => {
            let encounter = view.run.as_ref()?.encounter.as_ref()?;
            Some(encounter.broken.contains(&true))
        }
        Condition::GripAtLeast(least) => Some(runner.2 >= *least),
        Condition::Encountering(like) => {
            let ice = view.ice_here()?;
            Some(ice.card.known.is_some_and(|card| fits(like, card.def)))
        }
        Condition::EncounteredHosts(like) => {
            let ice = view.ice_here()?.card.id;
            let mut hosted = view.rig.iter().filter(|card| card.host == Some(ice));
            Some(hosted.any(|on| on.card.known.is_some_and(|card| fits(like, card.def))))
        }
        Condition::Running => Some(view.run.is_some()),
        Condition::RunOn(server) => view.run.as_ref().map(|run| run.server == *server),
        Condition::MemoryFull => Some(view.memory_used >= view.memory_limit),
        Condition::MemoryUnused => Some(view.memory_used < view.memory_limit),
        Condition::Installed(side, like) => Some(installed(view, *side).any(|def| fits(like, def))),
        Condition::InstalledAtLeast(side, least, like) => {
            let alike = installed(view, *side).filter(|def| fits(like, def));
            Some(alike.count() >= *least)
        }
        _ => None,
    }
}

fn grip_size(view: &View) -> usize {
    match view.own.identity.def.side {
        Side::Corp => view.opponent.hand_size,
        Side::Runner => view.own.hand.len(),
    }
}

/// Whether the ice this is on protects the attacked server.
pub fn is_run_past(view: &View, on: &InstalledView) -> bool {
    let run = view.run.as_ref().map(|run| run.server);
    let mut servers = view.servers.iter().filter(|it| Some(it.id) == run);
    servers.any(|server| server.ice.iter().any(|ice| on.host == Some(ice.card.id)))
}

/// The kind of ice whose subroutines this keeps from ending the run, if it does
/// that.
pub fn blunts(ability: &Ability) -> Option<IceKind> {
    let Ability::Paid {
        effects,
        only_if: Some(Condition::Encountering(Filter::Is(subtype))),
        ..
    } = ability
    else {
        return None;
    };
    let ends = |effect: &Effect| matches!(effect, Effect::Forbid(_, Forbidden::EndingTheRunHere));
    let kind = match subtype {
        Subtype::Barrier => IceKind::Barrier,
        Subtype::CodeGate => IceKind::CodeGate,
        Subtype::Sentry => IceKind::Sentry,
        _ => return None,
    };
    effects.iter().any(ends).then_some(kind)
}

/// Whether the Corp has played something that keeps all but icebreakers from
/// breaking subroutines.
pub fn only_icebreakers_break(view: &View) -> bool {
    let mut played = view.play_area.iter().map(|played| played.card.def);
    played.any(|def| {
        let mut constants = def.constants();
        constants.any(|constant| *constant == Constant::OnlyIcebreakersBreak)
    })
}

/// The only subtype that can break this ice, if it is so particular.
pub fn only_broken_by(def: &CardDef) -> Option<Subtype> {
    def.abilities.iter().find_map(|ability| match ability {
        Ability::Always(Constant::OnlyBrokenBy(subtype)) => Some(*subtype),
        _ => None,
    })
}

/// The only subtype that can break more than one of this ice's subroutines, if
/// it is so particular.
pub fn breaks_limited_to_one_except(def: &CardDef) -> Option<Subtype> {
    def.abilities.iter().find_map(|ability| match ability {
        Ability::Always(Constant::BreaksLimited(subtype)) => Some(*subtype),
        _ => None,
    })
}

/// Whether a card has credits on it that come back every turn.
pub fn refills(def: &CardDef) -> bool {
    let recurring = |constant: &Constant| matches!(constant, Constant::Recurring(_));
    def.constants().any(recurring)
}

/// Whether its owner wins the game once nothing is left on this.
pub fn wins_when_empty(def: &CardDef) -> bool {
    let wins = |ability: &Ability| {
        matches!(ability, Ability::When { triggers, effects, .. }
            if triggers.iter().any(|trigger| matches!(trigger, Trigger::Emptied(_)))
                && effects.iter().any(|effect| matches!(effect, Effect::Win(_))))
    };
    def.abilities.iter().any(wins)
}

/// Whether accessing this where it is installed hurts the Runner.
pub fn is_trap(def: &CardDef) -> bool {
    springs(def).next().is_some()
}

/// How much damage accessing this now does.
pub fn trap(view: &View, def: &CardDef, installed: &InstalledView) -> u32 {
    let damage = springs(def).map(|damage| amount(view, damage, Some(installed)));
    damage.sum()
}

fn springs(def: &CardDef) -> impl Iterator<Item = Amount> {
    let installed = set_off_by(def, &Trigger::AccessedWhileInstalled);
    let anywhere = set_off_by(def, &Trigger::Accessed);
    let effects = installed.chain(anywhere).flat_map(Effect::all);
    effects.filter_map(|effect| match effect {
        Effect::Damage(_, amount) => Some(*amount),
        _ => None,
    })
}

/// Whether the card is trashed at the end of a run in which it was used.
pub fn wears_out(def: &CardDef) -> bool {
    let mut effects = def.abilities.iter().flat_map(Ability::effects);
    effects.any(
        |effect| matches!(effect, Effect::AfterRun(after) if after.contains(&Effect::Trash(Which::This))),
    )
}

/// What an event or operation does.
pub fn played(def: &CardDef) -> &[Effect] {
    let mut abilities = def.abilities.iter();
    let effects = abilities.find_map(|ability| match ability {
        Ability::Play(effects) => Some(effects.as_slice()),
        _ => None,
    });
    effects.unwrap_or_default()
}

/// Everything that sets off one of the card's abilities.
pub fn triggers(def: &CardDef) -> impl Iterator<Item = &Trigger> {
    let abilities = def.abilities.iter().filter_map(|ability| match ability {
        Ability::When { triggers, .. } => Some(triggers),
        _ => None,
    });
    abilities.flatten()
}

/// Whether a second copy of this icebreaker does nothing that the first does not.
/// One that uses up its counters comes with more of them, one that is trashed
/// after use leaves another, and a trojan goes on other ice.
pub fn is_enough_alone(def: &CardDef) -> bool {
    let is_used_up = def.abilities.iter().any(|ability| match ability {
        Ability::Paid { costs, effects, .. } => {
            costs
                .iter()
                .any(|cost| matches!(cost, Cost::Counters(..) | Cost::TrashThis))
                || effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::AfterRun(_)))
        }
        _ => false,
    });
    def.is_icebreaker() && !def.is(Subtype::Trojan) && !is_used_up
}

/// Whether an asset does nothing face up until a turn of its player begins.
pub fn waits_for_a_turn(def: &CardDef) -> bool {
    let waits = |ability: &Ability| match ability {
        Ability::When { triggers, .. } => triggers.iter().all(|trigger| {
            matches!(
                trigger,
                Trigger::TurnBegan | Trigger::Rezzed | Trigger::Emptied(_)
            )
        }),
        // It is advanced face down as well.
        Ability::Always(Constant::Advanceable) => true,
        _ => false,
    };
    matches!(def.card_type, CardType::Asset { .. })
        && def.abilities.iter().all(waits)
        && set_off_by(def, &Trigger::TurnBegan).next().is_some()
}

/// What the card does when this happens.
pub fn set_off_by<'a>(def: &'a CardDef, by: &'a Trigger) -> impl Iterator<Item = &'a Effect> {
    let abilities = def
        .abilities
        .iter()
        .filter_map(move |ability| match ability {
            Ability::When {
                triggers, effects, ..
            } if triggers.contains(by) => Some(effects),
            _ => None,
        });
    abilities.flatten()
}

/// Every subroutine that ice can have, printed or not.
pub fn subroutines(def: &CardDef) -> impl Iterator<Item = &[Effect]> {
    let gained = def.constants().filter_map(|constant| match constant {
        Constant::SubroutineForEach { effects, .. } | Constant::SubroutineWhile(_, effects) => {
            Some(&effects[..])
        }
        _ => None,
    });
    def.subroutines().chain(gained)
}

/// Whether ice can keep out a Runner who breaks nothing, whatever the Corp
/// picks and whichever card damage hits.
pub fn stops_runs(def: &CardDef) -> bool {
    let mut effects = subroutines(def).flatten();
    effects.any(|effect| {
        *effect == Effect::EndRun
            || matches!(effect, Effect::UnlessRunnerPays { costs, effects }
                if effects[..] == [Effect::EndRun]
                    && matches!(costs[..], [Cost::Suffer(..)]))
            || matches!(ends_run_if(effect), Some(Condition::RunnerCreditsAtMost(_)))
            // It is this kind if the Corp wants it to be.
            || matches!(effect, Effect::If { condition: Condition::IsKind(_), then, .. }
                if then.contains(&Effect::EndRun))
    })
}
