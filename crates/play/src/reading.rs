//! Reading what a card does from its definition.

use icebreach_engine::ability::{Amount, Condition, Count, Do, Filter, Pick, Trigger, Zone};
use icebreach_engine::{Ability, CardDef, Effect, InstalledView, Side, View};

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
        Count::PointsScoredThisTurn => view.scored_this_turn,
        // Only counted once the run is over, when nobody has to guess.
        Count::AccessedThisRun => 0,
    })
}

/// The kind of card this has the Corp trash from the Runner's rig, if it does.
pub fn trashes_from_rig(effect: &Effect) -> Option<&Filter> {
    match effect {
        Effect::Pick(Pick {
            from,
            like,
            then: Do::Trash,
            ..
        }) if from[..] == [Zone::Installed(Side::Runner)] => Some(like),
        _ => None,
    }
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
    set_off_by(def, &Trigger::AccessedWhileInstalled).filter_map(|effect| match effect {
        Effect::Damage(_, amount) => Some(*amount),
        _ => None,
    })
}

/// Whether the card is trashed at the end of a run in which it was used.
pub fn wears_out(def: &CardDef) -> bool {
    let mut effects = def.abilities.iter().flat_map(Ability::effects);
    effects.any(
        |effect| matches!(effect, Effect::AfterRun(after) if after.contains(&Effect::TrashThis)),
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

/// Whether ice can keep out a Runner who breaks nothing, whatever the Corp
/// picks and whichever card damage hits.
pub fn stops_runs(def: &CardDef) -> bool {
    let mut effects = def.subroutines().flatten();
    effects.any(|effect| {
        *effect == Effect::EndRun
            || matches!(ends_run_if(effect), Some(Condition::RunnerCreditsAtMost(_)))
    })
}
