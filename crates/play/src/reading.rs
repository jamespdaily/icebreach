//! Reading what a card does from its definition.

use icebreach_engine::ability::{Amount, Condition, Count, Do, Filter, Pick, Zone};
use icebreach_engine::{Effect, InstalledView, Side, View};

/// What an amount on this card comes to now, as far as a player can tell.
pub fn amount(view: &View, amount: Amount, on: &InstalledView) -> u32 {
    amount.count(|count| match count {
        Count::Counters(counter) => on.counters[counter],
        Count::Icebreakers => {
            let known = view.rig.iter().filter_map(|installed| installed.card.known);
            let icebreakers = known.filter(|card| card.def.is_icebreaker()).count();
            u32::try_from(icebreakers).unwrap_or(0)
        }
        // Nobody keeps count of these from a view yet.
        Count::PointsScoredThisTurn | Count::AccessedThisRun => 0,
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
