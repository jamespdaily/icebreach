//! What ice does to the Runner with these subroutines broken, in a sentence.

use icebreach_engine::ability::{Filter, Zone};
use icebreach_engine::{Condition, DamageKind, Effect, Game, View};

use super::options::outcome;
use crate::plan;
use crate::reading;
use crate::show;
use crate::text::{self, count};

pub(super) const ORDINALS: [&str; 4] = ["first", "second", "third", "rest"];

/// What the subroutines left unbroken will do.
pub(super) fn consequence(game: &Game, view: &View, broken: &[bool]) -> String {
    let subroutines = plan::encountered(game);
    let fires = subroutines
        .iter()
        .zip(broken)
        .filter(|(_, broken)| !**broken);
    let effects: Vec<&Effect> = fires.flat_map(|(effects, _)| effects.iter()).collect();
    let tags = effects.iter().map(|effect| match effect {
        Effect::GiveTags(amount) => reading::amount(view, *amount, None),
        _ => 0,
    });
    let tags: u32 = tags.sum();
    // What depends on something that will be true by then happens as well.
    let true_by_then = |condition: &Condition| match condition {
        Condition::TagsAtLeast(least) => view.tags + tags >= *least,
        Condition::Threat(_) => reading::holds(view, condition) == Some(true),
        _ => false,
    };
    let effects = effects.into_iter().flat_map(|effect| match effect {
        Effect::If {
            condition, then, ..
        } if true_by_then(condition) => then.iter().collect(),
        effect => vec![effect],
    });
    let effects: Vec<&Effect> = effects.collect();
    let damage_of = |wanted: DamageKind| {
        let amounts = effects.iter().map(|effect| match effect {
            Effect::Damage(kind, amount) if *kind == wanted => reading::amount(view, *amount, None),
            _ => 0,
        });
        amounts.sum::<u32>()
    };
    let kinds = [
        (damage_of(DamageKind::Net), "net"),
        (damage_of(DamageKind::Meat), "meat"),
        (damage_of(DamageKind::Core), "core"),
    ];
    let damage: u32 = kinds.iter().map(|(amount, _)| amount).sum();
    let kinds = kinds.iter().filter(|(amount, _)| *amount > 0);
    let kinds: Vec<String> = kinds
        .map(|(n, kind)| format!("{n} {kind} damage"))
        .collect();
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    let mut lines = Vec::new();
    if damage as usize > view.own.hand.len() {
        lines.push(format!("{} would flatline you.", show::list(&kinds)));
    } else if damage > 0 {
        lines.push(format!("You take {}.", show::list(&kinds)));
    }
    let (trashed, mut ends) = losses(&effects, |like| reading::in_rig(view, like));
    lines.extend(trashed);
    if tags > 0 {
        lines.push(format!("You take {}.", count(tags as usize, "tag")));
    }
    lines.extend(effects.iter().filter_map(|effect| match effect {
        Effect::UnlessRunnerPays { costs, effects } => {
            let costs: Vec<String> = costs.iter().map(|cost| text::cost(*cost)).collect();
            let otherwise = text::sentence(&outcome(effects));
            Some(format!("{otherwise} unless you {}.", costs.join(" or ")))
        }
        _ => None,
    }));
    let corp_acts = |effect: &&Effect| {
        let from_archives =
            |effect: &Effect| matches!(effect, Effect::Install(i) if i.from == [Zone::Discard]);
        matches!(effect, Effect::MayRez(..) | Effect::ResolveSubroutine(_)) || from_archives(effect)
    };
    if effects.iter().any(corp_acts) {
        lines.push("The Corp may install or rez ice, or resolve other subroutines.".to_owned());
    }
    if effects.iter().any(|e| reading::installs_inward(e)) {
        lines.push("The Corp may install ice in your path.".to_owned());
    }
    if view.tags > 0 {
        let tagged = |e: &&Effect| reading::ends_run_if(e) == Some(&Condition::Tagged);
        ends |= effects.iter().any(tagged);
    }
    if ends {
        lines.push("The run ends.".to_owned());
    }
    if !plan::plans(game).iter().any(|plan| !plan.using.is_empty()) {
        lines.push("You can't break it now.".to_owned());
    }
    lines.join(" ")
}

/// What the Corp trashes from the rig, given what there is in it, and whether the
/// run is sure to end.
pub(super) fn losses(effects: &[&Effect], in_rig: impl Fn(&Filter) -> bool) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut ends = effects.contains(&&Effect::EndRun);
    let mut tell = |line: String| {
        if !lines.contains(&line) {
            lines.push(line);
        }
    };
    for effect in effects {
        if let Some(like) = reading::trashes_from_rig(effect).filter(|like| in_rig(like)) {
            tell(format!("The Corp trashes {}.", one_of_yours(like)));
        }
        let Effect::OneOf { options, .. } = effect else {
            continue;
        };
        let picked = || options.iter().flat_map(|option| &option.effects);
        let may_end = picked().any(|effect| *effect == Effect::EndRun);
        let mut trashed = picked().filter_map(reading::trashes_from_rig);
        match trashed.find(|like| in_rig(like)) {
            Some(like) if may_end => {
                let one = one_of_yours(like);
                tell(format!("The Corp trashes {one} or ends the run."));
            }
            Some(like) => tell(format!("The Corp may trash {}.", one_of_yours(like))),
            None => ends |= may_end,
        }
    }
    (lines, ends)
}

/// One of the Runner's installed cards, such as "one of your programs".
pub(super) fn one_of_yours(like: &Filter) -> String {
    match like {
        Filter::Any => "one of your cards".to_owned(),
        Filter::Program => "one of your programs".to_owned(),
        Filter::Resource => "one of your resources".to_owned(),
        like => text::a(like),
    }
}
