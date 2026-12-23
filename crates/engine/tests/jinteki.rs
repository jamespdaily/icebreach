//! The Jinteki cards of System Gateway.

mod common;

use common::{
    advance, choose, corp_deck, credits, go_on, install, kind, next_action, offers, play,
    ready_to_act, run, runner_deck, score, started_with, until,
};
use icebreach_engine::{
    Choice, DamageKind, DecisionKind, Deck, Destination, Event, ServerId, Side,
};

const RESTORING_HUMANITY: &str = "jinteki_restoring_humanity";

#[test]
fn restoring_humanity_pays_only_for_a_facedown_card_in_archives() {
    for played in [false, true] {
        // Operations go to Archives face up; a discard goes there face down.
        let mut game = started_with(
            Deck::new(RESTORING_HUMANITY).with("hansei_review", 40),
            runner_deck("sure_gamble", 40),
            &[],
        );
        if played {
            play(&mut game, "hansei_review");
            let card = game.view(Side::Corp).own.hand[0].id;
            choose(&mut game, Choice::Target(card));
        }
        while game.view(Side::Corp).own.clicks > 0 {
            ready_to_act(&mut game);
            choose(&mut game, Choice::GainCredit);
        }
        let before = credits(&game, Side::Corp);
        let discards = game.view(Side::Corp).own.hand.len() > 5;
        next_action(&mut game, Side::Runner);
        let gained = credits(&game, Side::Corp) - before;
        assert_eq!(gained, u32::from(played || discards));
    }
}

#[test]
fn longevity_serum_trades_hand_and_archives() {
    let agenda = "longevity_serum";
    let mut game = started_with(
        corp_deck(agenda, 10).with("hedge_fund", 30),
        runner_deck("sure_gamble", 40),
        &[agenda, "hedge_fund", "hedge_fund"],
    );
    let card = install(&mut game, agenda, Destination::NewRemote);
    advance(&mut game, card, 3);
    score(&mut game, card);
    let hand = game.view(Side::Corp).own.hand;
    for card in &hand[..2] {
        choose(&mut game, Choice::Target(card.id));
    }
    choose(&mut game, Choice::Done);
    let own = game.view(Side::Corp).own;
    assert_eq!(own.hand.len(), hand.len() - 2);
    assert!(own.discard.len() >= 2);
    let back = own.discard[0].id;
    choose(&mut game, Choice::Target(back));
    choose(&mut game, Choice::Done);
    let after = game.view(Side::Corp).own;
    assert_eq!(after.deck_size, own.deck_size + 1);
    assert!(!after.discard.iter().any(|card| card.id == back));
}

#[test]
fn hansei_review_gains_10_and_trashes_a_card() {
    let mut game = started_with(
        corp_deck("hansei_review", 40),
        runner_deck("sure_gamble", 40),
        &[],
    );
    play(&mut game, "hansei_review");
    assert_eq!(credits(&game, Side::Corp), 10);
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    assert!(!offers(&game, Choice::Pass) && !offers(&game, Choice::Done));
    let own = game.view(Side::Corp).own;
    choose(&mut game, Choice::Target(own.hand[0].id));
    assert_eq!(game.view(Side::Corp).own.hand.len(), own.hand.len() - 1);
}

#[test]
fn neurospike_does_as_much_damage_as_was_scored_this_turn() {
    let agenda = "offworld_office";
    let mut game = started_with(
        corp_deck(agenda, 10).with("neurospike", 30),
        runner_deck("sure_gamble", 40),
        &[agenda, "neurospike", "neurospike"],
    );
    let card = install(&mut game, agenda, Destination::NewRemote);
    advance(&mut game, card, 2);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    advance(&mut game, card, 2);
    score(&mut game, card);
    let events = play(&mut game, "neurospike");
    let damage = events.iter().find_map(|event| match event {
        Event::Damaged { kind, amount, .. } => Some((*kind, *amount)),
        _ => None,
    });
    assert_eq!(damage, Some((DamageKind::Net, 2)));
}

#[test]
fn anoetic_void_ends_the_run_for_2_credits_and_2_cards() {
    for pays in [false, true] {
        let mut game = started_with(
            corp_deck("anoetic_void", 40),
            runner_deck("sure_gamble", 40),
            &[],
        );
        let void = install(&mut game, "anoetic_void", Destination::NewRemote);
        next_action(&mut game, Side::Runner);
        run(&mut game, ServerId::Remote(1));
        go_on(&mut game, &[Choice::Rez(void)]);
        until(&mut game, DecisionKind::Trigger);
        let before = game.view(Side::Corp).own;
        let choice = if pays {
            Choice::Trigger(void)
        } else {
            Choice::Pass
        };
        choose(&mut game, choice);
        if pays {
            for _ in 0..2 {
                assert_eq!(kind(&game), Some(DecisionKind::TrashFromHand));
                let first = game.decision().expect("asked").options[0];
                choose(&mut game, first);
            }
            assert!(game.view(Side::Corp).run.is_none(), "the run ended");
            let after = game.view(Side::Corp).own;
            assert_eq!(after.credits, before.credits - 2);
            assert_eq!(after.hand.len(), before.hand.len() - 2);
        } else {
            until(&mut game, DecisionKind::TrashAccessed);
        }
    }
}
