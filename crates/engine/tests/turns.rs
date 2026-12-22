//! Turn structure, basic actions and winning by an empty R&D.

mod common;

use common::{choose, corp_deck, mixed_setup, offers, pass_to, runner_deck, started};
use icebreach_engine::{Choice, DecisionKind, Event, Game, Outcome, Side, WinReason};

fn economy_game() -> Game {
    started(corp_deck("hedge_fund", 30), runner_deck("sure_gamble", 30))
}

#[test]
fn players_start_with_5_credits_and_5_cards() {
    let (game, _) = Game::new(mixed_setup(1)).expect("the decks are legal");
    for side in [Side::Corp, Side::Runner] {
        let own = game.view(side).own;
        assert_eq!((own.credits, own.hand.len()), (5, 5));
    }
}

#[test]
fn the_corp_decides_on_a_mulligan_first() {
    let (mut game, _) = Game::new(mixed_setup(1)).expect("the decks are legal");
    for side in [Side::Corp, Side::Runner] {
        let decision = game.decision().expect("a mulligan is offered");
        assert_eq!(
            (decision.side, decision.kind),
            (side, DecisionKind::Mulligan)
        );
        choose(&mut game, Choice::Keep);
    }
}

#[test]
fn a_mulligan_replaces_the_hand_and_is_offered_once() {
    let (mut game, _) = Game::new(mixed_setup(1)).expect("the decks are legal");
    let before = game.view(Side::Corp).own;
    choose(&mut game, Choice::Mulligan);
    let after = game.view(Side::Corp).own;
    assert_eq!((after.hand.len(), after.deck_size), (5, before.deck_size));
    assert!(after.hand.iter().all(|card| !before.hand.contains(card)));
    assert_eq!(game.decision().map(|d| d.side), Some(Side::Runner));
}

#[test]
fn the_corp_draws_then_has_3_clicks() {
    let game = economy_game();
    let own = game.view(Side::Corp).own;
    assert_eq!((own.clicks, own.hand.len()), (3, 6));
}

#[test]
fn the_runner_has_4_clicks_and_no_mandatory_draw() {
    let mut game = economy_game();
    pass_to(&mut game, Side::Runner);
    let own = game.view(Side::Runner).own;
    assert_eq!((own.clicks, own.hand.len()), (4, 5));
}

#[test]
fn basic_actions_cost_a_click() {
    let mut game = economy_game();
    choose(&mut game, Choice::GainCredit);
    choose(&mut game, Choice::Draw);
    let own = game.view(Side::Corp).own;
    assert_eq!((own.clicks, own.credits, own.hand.len()), (1, 6, 7));
}

/// [5.7.1f]: with clicks left the Runner takes an action. There is no stopping
/// early.
#[test]
fn a_turn_ends_only_when_every_click_is_spent() {
    let mut game = economy_game();
    pass_to(&mut game, Side::Runner);
    for _ in 0..4 {
        assert!(!offers(&game, Choice::EndTurn));
        choose(&mut game, Choice::GainCredit);
    }
    let decision = game.decision().expect("the turn has not ended");
    assert_eq!(decision.options, [Choice::EndTurn]);
    // The last click can still be taken back.
    assert!(game.undo(Side::Runner));
    assert_eq!(game.view(Side::Runner).own.clicks, 1);
}

#[test]
fn the_active_player_discards_down_to_5_cards_together() {
    let mut game = economy_game();
    choose(&mut game, Choice::Draw);
    choose(&mut game, Choice::Draw);
    choose(&mut game, Choice::GainCredit);
    choose(&mut game, Choice::EndTurn);
    let mut discards = Vec::new();
    for remaining in (1..=3).rev() {
        let decision = game.decision().expect("the Corp must discard").clone();
        assert_eq!(
            (decision.side, decision.kind),
            (Side::Corp, DecisionKind::Discard)
        );
        assert_eq!(decision.options.len(), 5 + remaining);
        assert_eq!(game.view(Side::Corp).own.hand.len(), 8);
        discards = choose(&mut game, decision.options[0]);
    }
    let events = discards
        .iter()
        .filter(|e| matches!(e, Event::Discarded { .. }));
    assert_eq!(events.count(), 1);
    assert_eq!(game.view(Side::Corp).own.hand.len(), 5);
    assert_eq!(game.decision().map(|d| d.side), Some(Side::Runner));
}

#[test]
fn the_runner_wins_when_the_corp_draws_from_an_empty_deck() {
    let mut game = economy_game();
    while let Some(decision) = game.decision() {
        let choice = decision.options[0];
        choose(&mut game, choice);
    }
    // The 25 cards left after the starting hand last 25 turns. The Corp's 26th
    // turn is the 51st of the game.
    assert_eq!(game.view(Side::Corp).turn, 51);
    let expected = Outcome {
        winner: Side::Runner,
        reason: WinReason::CorpDeckedOut,
    };
    assert_eq!(game.outcome(), Some(expected));
    assert!(game.choose(Choice::GainCredit).is_err());
}

#[test]
fn drawing_from_an_empty_stack_does_not_end_the_game() {
    let mut game = started(corp_deck("hedge_fund", 90), runner_deck("sure_gamble", 30));
    while game.view(Side::Runner).own.deck_size > 0 {
        pass_to(&mut game, Side::Runner);
        choose(&mut game, Choice::Draw);
    }
    pass_to(&mut game, Side::Runner);
    let hand = game.view(Side::Runner).own.hand.len();
    choose(&mut game, Choice::Draw);
    assert_eq!(game.view(Side::Runner).own.hand.len(), hand);
    assert_eq!(game.outcome(), None);
}
