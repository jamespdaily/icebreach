//! Where the game goes on by itself, and where it waits for the player.

use icebreach_engine::{
    Ability, CardDef, Choice, Decision, DecisionKind, Effect, Event, Game, InstalledView, ObjectId,
    Side, View,
};

use super::find;
use crate::reading;
use crate::show;

/// The answer when the player has nothing to decide. Ending the turn is
/// always left to them, because nothing can be taken back afterwards.
pub(super) fn obvious(game: &Game) -> Option<Choice> {
    let options = &game.decision()?.options;
    // Credits on a card are gone after the run, so they are spent first.
    if let Some(most) = reading::most_from_card(options) {
        return Some(most);
    }
    match options.as_slice() {
        [Choice::EndTurn] => None,
        [only] => Some(*only),
        _ if options.contains(&Choice::Done) && !picks_more(game) => Some(Choice::Done),
        [first, ..] if copies_of_one_card(game, options) => Some(*first),
        [first @ Choice::Trigger(_), ..] if in_any_order(game, options) => Some(*first),
        [Choice::Trigger(card), Choice::Pass] if comes_to_nothing(game, *card) => {
            Some(Choice::Pass)
        }
        _ => None,
    }
}

/// Whether this is a window for the player to use abilities in, other than when
/// they encounter ice themselves.
pub(super) fn is_between(game: &Game, you: Side) -> bool {
    let asked = game
        .decision()
        .is_some_and(|decision| decision.side == you && decision.kind == DecisionKind::Window);
    asked
        && (you == Side::Corp || {
            let run = game.view(you).run;
            run.is_none_or(|run| run.encounter.is_none())
        })
}

/// Whether this is such a window for the Runner once the Corp has no clicks left.
pub(super) fn ends_the_corps_turn(game: &Game) -> bool {
    is_between(game, Side::Runner) && {
        let view = game.view(Side::Runner);
        view.active == Side::Corp && view.opponent.clicks == 0
    }
}

/// Whether the player is picking cards, and may well want to pick more.
fn picks_more(game: &Game) -> bool {
    let decision = game.decision();
    decision.is_some_and(|decision| decision.kind == DecisionKind::Target)
}

/// The card with this ability waiting.
pub(super) fn waiting(game: &Game, id: ObjectId) -> Option<&'static CardDef> {
    let mut waiting = game.decision()?.waiting.iter();
    let found = waiting.find(|waiting| waiting.card.id == id);
    found.map(|waiting| waiting.card.def)
}

/// Whether the only question is which copy of the same card acts first.
fn copies_of_one_card(game: &Game, options: &[Choice]) -> bool {
    let name = |choice: &Choice| match choice {
        Choice::Trigger(card) => waiting(game, *card).map(|def| def.id),
        _ => None,
    };
    let first = options.first().and_then(name);
    first.is_some() && options.iter().all(|choice| name(choice) == first)
}

/// Whether using this card's ability now would do nothing at all.
fn comes_to_nothing(game: &Game, card: ObjectId) -> bool {
    let mut game = game.clone();
    let events = game.choose(Choice::Trigger(card)).unwrap_or_default();
    let asked = game.decision().and_then(|decision| decision.asked_by);
    let nothing = |event: &Event| matches!(event, Event::AbilityUsed { .. });
    events.iter().all(nothing) && asked.is_none_or(|asked| asked.card.id != card)
}

/// Whether every ability waiting only puts something on a card or takes it
/// off. They come to the same in any order, and the Runner has no reason to
/// decline one.
fn in_any_order(game: &Game, options: &[Choice]) -> bool {
    let small = |effect: &Effect| matches!(effect, Effect::Place(..) | Effect::TakeCredits(_));
    let only_small = |def: &CardDef| {
        def.abilities.iter().all(|ability| match ability {
            Ability::When { effects, .. } => effects.iter().all(small),
            _ => true,
        })
    };
    options.iter().all(|choice| match choice {
        Choice::Trigger(card) => waiting(game, *card).is_some_and(only_small),
        choice => *choice == Choice::Pass,
    })
}

/// Whether the player is free to do what they like, rather than asked for one
/// thing.
pub(super) const fn is_open_question(decision: &Decision) -> bool {
    matches!(
        decision.kind,
        DecisionKind::Action | DecisionKind::EndTurn | DecisionKind::Window | DecisionKind::JackOut
    )
}

/// What there is to say of a card that nothing can be done with, and that has
/// no better reason.
pub(super) fn nothing_to_do(view: &View, id: ObjectId) -> &'static str {
    let by_itself = |ability: &Ability| {
        matches!(
            ability,
            Ability::When { .. } | Ability::Always(_) | Ability::Subroutine(_)
        )
    };
    match find(view, id) {
        Some(def) if def.abilities.iter().all(by_itself) => "It works by itself.",
        _ => "There is nothing to do with it now.",
    }
}

/// The player's cards that they may want to use.
pub(super) fn own_cards(view: &View) -> Vec<ObjectId> {
    let known = |installed: &InstalledView| installed.card.known.map(|card| card.id);
    let installed: Vec<ObjectId> = match show::reader(view) {
        Side::Corp => view.in_servers().filter_map(known).collect(),
        Side::Runner => view.rig.iter().filter_map(known).collect(),
    };
    let hand = view.own.hand.iter().map(|card| card.id);
    hand.chain(installed).collect()
}
