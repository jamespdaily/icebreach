//! What each card does, and which decks are allowed.

mod common;

use common::{CORP, RUNNER, choose, corp_deck, pass_to, play, runner_deck, started};
use icebreach_engine::{Choice, Deck, Event, Game, ObjectId, Setup, SetupError, Side, SpentOn};

fn runner_turn(card: &str) -> Game {
    let mut game = started(corp_deck("hedge_fund", 30), runner_deck(card, 30));
    pass_to(&mut game, Side::Runner);
    game
}

/// Credits, clicks and hand size.
fn totals(game: &Game, side: Side) -> (u32, u32, usize) {
    let own = game.view(side).own;
    (own.credits, own.clicks, own.hand.len())
}

#[test]
fn hedge_fund_costs_5_and_gains_9() {
    let mut game = started(corp_deck("hedge_fund", 30), runner_deck("sure_gamble", 30));
    play(&mut game, "hedge_fund");
    assert_eq!(totals(&game, Side::Corp), (9, 2, 5));
}

#[test]
fn government_subsidy_costs_10_and_gains_15() {
    let mut game = started(
        corp_deck("government_subsidy", 30),
        runner_deck("sure_gamble", 30),
    );
    for _ in 0..2 {
        pass_to(&mut game, Side::Runner);
        pass_to(&mut game, Side::Corp);
    }
    let (credits, clicks, hand) = totals(&game, Side::Corp);
    assert!(credits >= 10);
    play(&mut game, "government_subsidy");
    assert_eq!(
        totals(&game, Side::Corp),
        (credits + 5, clicks - 1, hand - 1)
    );
}

#[test]
fn sure_gamble_costs_5_and_gains_9() {
    let mut game = runner_turn("sure_gamble");
    play(&mut game, "sure_gamble");
    assert_eq!(totals(&game, Side::Runner), (9, 3, 4));
}

#[test]
fn creative_commission_gains_5_and_loses_a_click() {
    let mut game = runner_turn("creative_commission");
    play(&mut game, "creative_commission");
    assert_eq!(totals(&game, Side::Runner), (9, 2, 4));
}

#[test]
fn creative_commission_can_be_played_with_the_last_click() {
    let mut game = runner_turn("creative_commission");
    for _ in 0..3 {
        choose(&mut game, Choice::GainCredit);
    }
    let events = play(&mut game, "creative_commission");
    assert!(!events.iter().any(|e| matches!(e, Event::ClicksLost { .. })));
    assert_eq!(game.view(Side::Runner).own.credits, 12);
}

#[test]
fn vrcation_draws_4_and_loses_a_click() {
    let mut game = runner_turn("vrcation");
    play(&mut game, "vrcation");
    assert_eq!(totals(&game, Side::Runner), (4, 2, 8));
}

#[test]
fn a_card_the_player_cannot_afford_is_not_offered() {
    let mut game = started(
        corp_deck("government_subsidy", 30),
        runner_deck("sure_gamble", 30),
    );
    let card = game.view(Side::Corp).own.hand[0];
    assert!(game.choose(Choice::Play(card.id)).is_err());
    assert_eq!(totals(&game, Side::Corp), (5, 3, 6));
}

#[test]
fn a_played_card_is_trashed_after_its_effects() {
    let mut game = runner_turn("sure_gamble");
    let events = play(&mut game, "sure_gamble");
    let position = |wanted: fn(&Event) -> bool| events.iter().position(wanted);
    let played = position(|e| matches!(e, Event::Played { .. }));
    let gained = position(|e| matches!(e, Event::CreditsGained { .. }));
    let trashed = position(|e| matches!(e, Event::Trashed { .. }));
    assert!(played.is_some() && played < gained && gained < trashed);
    let heap = game.view(Side::Runner).own.discard;
    assert_eq!(heap.len(), 1);
}

#[test]
fn a_card_becomes_a_new_object_in_each_zone() {
    let mut game = runner_turn("sure_gamble");
    let events = play(&mut game, "sure_gamble");
    let seen: Vec<ObjectId> = events
        .iter()
        .filter_map(|event| match event {
            Event::Played { card, .. } => Some(card.id),
            Event::Trashed { card, .. } => Some(card.id),
            _ => None,
        })
        .collect();
    assert_eq!(seen.len(), 2);
    assert_ne!(seen[0], seen[1]);
}

#[test]
fn illegal_decks_are_refused() {
    let good_corp = corp_deck("hedge_fund", 30);
    let refused = |corp: Deck, runner: Deck| {
        Game::new(Setup {
            seed: 1,
            points_to_win: 7,
            corp,
            runner,
        })
        .expect_err("the deck is illegal")
    };
    let runner = |deck| refused(good_corp.clone(), deck);
    assert_eq!(
        runner(runner_deck("no_such_card", 30)),
        SetupError::UnknownCard("no_such_card".into())
    );
    assert_eq!(
        runner(runner_deck("hedge_fund", 30)),
        SetupError::WrongSide {
            card: "hedge_fund".into(),
            side: Side::Runner
        }
    );
    assert_eq!(
        runner(runner_deck("sure_gamble", 29)),
        SetupError::DeckTooSmall {
            side: Side::Runner,
            size: 29,
            minimum: 30
        }
    );
    assert_eq!(
        runner(runner_deck(RUNNER, 30)),
        SetupError::IdentityInDeck(RUNNER.into())
    );
    assert_eq!(
        refused(
            Deck::new("hedge_fund").with("hedge_fund", 30),
            runner_deck("sure_gamble", 30)
        ),
        SetupError::NotAnIdentity("hedge_fund".into())
    );
    assert!(
        Game::new(Setup {
            seed: 1,
            points_to_win: 7,
            corp: Deck::new(CORP),
            runner: Deck::new(RUNNER)
        })
        .is_err()
    );
}

#[test]
fn a_deck_can_have_cards_on_top() {
    let order = ["palisade", "hedge_fund", "tithe", "hedge_fund", "palisade"];
    let next = ["superconducting_hub", "diviner"];
    let on_top = [&order[..], &next].concat();
    for seed in 0..20 {
        let mut setup = common::starter_setup(seed);
        setup.corp = setup.corp.topped(&on_top);
        let (mut game, _) = Game::new(setup).expect("those are in it");
        let ids = |game: &Game| -> Vec<&str> {
            let hand = game.view(Side::Corp).own.hand;
            hand.iter().map(|card| card.def.id).collect()
        };
        assert_eq!(ids(&game), order);
        game.choose(Choice::Keep).expect("on offer");
        game.choose(Choice::Keep).expect("on offer");
        assert_eq!(ids(&game).last(), Some(&next[0]), "drawn first");
    }
}

#[test]
fn only_cards_in_a_deck_can_be_on_top_of_it() {
    let mut setup = common::starter_setup(1);
    setup.corp = setup.corp.topped(&["diviner"; 3]);
    let refused = Game::new(setup).expect_err("there are only two");
    assert_eq!(refused, SetupError::NotInDeck("diviner".into()));
}

#[test]
fn events_say_where_credits_came_from_and_went() {
    let mut game = runner_turn("sure_gamble");
    let events = play(&mut game, "sure_gamble");
    let spent = Event::CreditsSpent {
        side: Side::Runner,
        amount: 5,
        on: SpentOn::Playing,
    };
    assert!(events.contains(&spent), "{events:?}");
    let source = |event: &Event| match event {
        Event::CreditsGained { from, .. } => Some(from.map(|card| card.def.title)),
        _ => None,
    };
    assert_eq!(events.iter().find_map(source), Some(Some("Sure Gamble")));
    let clicked = game
        .choose(Choice::GainCredit)
        .expect("there are clicks left");
    assert_eq!(clicked.iter().find_map(source), Some(None));
}
