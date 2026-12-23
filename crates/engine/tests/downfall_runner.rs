//! The Runner's cards in Downfall.

mod common;

use common::{
    CORP, RIG, choose, credits, hand_size, install, installed, on_card, paid, play, quietly, rez,
    run, run_through, table, table_for, through,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Destination, Event, Game, ObjectId, ServerId, Side,
};

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

/// The Runner's first turn, with these cards in both hands.
fn runner_turn(corp: &[&str], runner: &[&str]) -> Game {
    let mut game = table(corp, runner);
    quietly(&mut game, Side::Runner);
    game
}

/// The Runner's next turn, with nothing optional done on the way.
fn a_turn_later(game: &mut Game) {
    quietly(game, Side::Corp);
    quietly(game, Side::Runner);
}

#[test]
fn az_pays_a_credit_less_for_the_first_such_card_each_turn() {
    let az = "az_mccaffrey_mechanical_prodigy";
    let mut game = table_for(CORP, &[], az, &["sure_gamble", "the_artist", "demolisher"]);
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let before = credits(&game, Side::Runner);
    install(&mut game, "the_artist", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 3);
    install(&mut game, "demolisher", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 3 - 4);
}

#[test]
fn chisel_wears_its_ice_down_and_then_trashes_it() {
    let mut game = table(&["afshar"], &["chisel"]);
    let ice = install(&mut game, "afshar", Destination::Server(ServerId::Archives));
    quietly(&mut game, Side::Runner);
    let chisel = install(&mut game, "chisel", Destination::On(ice));
    run_through(&mut game, ServerId::Archives, &[Choice::Rez(ice)]);
    assert_eq!(on_card(&game, chisel, Counter::Virus), 1);
    assert_eq!(strength(&game, ice), Some(0));
    run_through(&mut game, ServerId::Archives, &[]);
    assert!(installed(&game, ice).is_none());
    assert!(installed(&game, chisel).is_none());
}

#[test]
fn gauss_is_strong_only_on_the_turn_it_is_installed() {
    let mut game = runner_turn(&[], &["gauss"]);
    let gauss = install(&mut game, "gauss", RIG);
    assert_eq!(strength(&game, gauss), Some(4));
    a_turn_later(&mut game);
    assert_eq!(strength(&game, gauss), Some(1));
}

#[test]
fn isolation_trades_a_resource_for_credits() {
    let mut game = runner_turn(&[], &["sure_gamble", "the_artist", "isolation"]);
    play(&mut game, "sure_gamble");
    let artist = install(&mut game, "the_artist", RIG);
    let before = credits(&game, Side::Runner);
    play(&mut game, "isolation");
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Runner), before - 2 + 7);
    assert!(installed(&game, artist).is_none());
}

#[test]
fn spec_work_trades_a_program_for_credits_and_cards() {
    let mut game = runner_turn(&[], &["rezeki", "spec_work"]);
    let rezeki = install(&mut game, "rezeki", RIG);
    let (before, hand) = (credits(&game, Side::Runner), hand_size(&game, Side::Runner));
    play(&mut game, "spec_work");
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Runner), before - 1 + 4);
    assert_eq!(hand_size(&game, Side::Runner), hand - 1 + 2);
    assert!(installed(&game, rezeki).is_none());
}

#[test]
fn utae_breaks_as_much_as_it_pays_for_once_a_run() {
    let mut game = table(&["afshar"], &["utae"]);
    let ice = install(&mut game, "afshar", Destination::Server(ServerId::Rd));
    quietly(&mut game, Side::Runner);
    let utae = install(&mut game, "utae", RIG);
    let before = credits(&game, Side::Runner);
    run(&mut game, ServerId::Rd);
    let mut events = Vec::new();
    while paid(&game, utae).is_none() {
        let rez = common::offers(&game, Choice::Rez(ice));
        let next = if rez {
            Choice::Rez(ice)
        } else {
            Choice::Continue
        };
        events.extend(choose(&mut game, next));
    }
    let abilities = |game: &Game| {
        let decision = game.decision().expect("running");
        let of_utae = |c: &&Choice| matches!(c, Choice::UsePaid { card, .. } if *card == utae);
        decision.options.iter().filter(of_utae).count()
    };
    // Strengthening it is always possible, and breaking for X only once.
    assert_eq!(abilities(&game), 2);
    let breaking = paid(&game, utae).expect("it can break");
    events.extend(choose(&mut game, breaking));
    while common::kind(&game) == Some(DecisionKind::Break) {
        let first = game.decision().expect("breaking").options[0];
        events.extend(choose(&mut game, first));
    }
    assert_eq!(credits(&game, Side::Runner), before - 2);
    assert_eq!(abilities(&game), 1);
    events.extend(through(&mut game, &[]));
    let broken = |event: &&Event| matches!(event, Event::SubroutineBroken { .. });
    assert_eq!(events.iter().filter(broken).count(), 2);
}

#[test]
fn demolisher_makes_trashing_cheaper_and_pays_once_a_turn() {
    let mut game = table(&["nanoetching_matrix"], &["sure_gamble", "demolisher"]);
    let asset = install(&mut game, "nanoetching_matrix", Destination::NewRemote);
    rez(&mut game, asset);
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    install(&mut game, "demolisher", RIG);
    let before = credits(&game, Side::Runner);
    run_through(&mut game, ServerId::Remote(1), &[Choice::TrashAccessed]);
    assert_eq!(credits(&game, Side::Runner), before - 2 + 1);
    assert!(installed(&game, asset).is_none());
}

#[test]
fn lat_may_draw_when_both_hands_are_the_same_size() {
    // Both players end up with five cards, unless the Runner plays one.
    for (played, drawn) in [(0, 1), (1, 0)] {
        let lat = "lat_ethical_freelancer";
        let mut game = table_for(CORP, &[], lat, &["sure_gamble"]);
        quietly(&mut game, Side::Runner);
        for _ in 0..played {
            play(&mut game, "sure_gamble");
        }
        while game.view(Side::Runner).active == Side::Runner {
            let decision = game.decision().expect("the game goes on");
            let next = match decision.kind {
                DecisionKind::Trigger => decision.options[0],
                _ if decision.options.contains(&Choice::Pass) => Choice::Pass,
                _ => decision.options[0],
            };
            choose(&mut game, next);
        }
        assert_eq!(hand_size(&game, Side::Runner), 5 - played + drawn);
    }
}

#[test]
fn blueberry_diesel_sinks_a_card_and_draws_two() {
    let mut game = runner_turn(&[], &["blueberry_diesel"]);
    let view = game.view(Side::Runner).own;
    let (hand, deck) = (view.hand.len(), view.deck_size);
    play(&mut game, "blueberry_diesel");
    let decision = game.decision().expect("there is a card to sink");
    assert_eq!(decision.kind, DecisionKind::Target);
    let sunk = decision.options[0];
    let events = choose(&mut game, sunk);
    let bottom = |event: &Event| {
        matches!(
            event,
            Event::PutOnBottom {
                side: Side::Runner,
                ..
            }
        )
    };
    assert!(events.iter().any(bottom));
    let view = game.view(Side::Runner).own;
    assert_eq!((view.hand.len(), view.deck_size), (hand - 1 + 2, deck - 2));
}

#[test]
fn supercorridor_pays_when_both_players_are_as_rich() {
    for spare in [0, 1] {
        let mut game = runner_turn(&[], &["sure_gamble", "supercorridor"]);
        play(&mut game, "sure_gamble");
        let console = install(&mut game, "supercorridor", RIG);
        assert_eq!(game.view(Side::Runner).own.maximum_hand_size, 6);
        let corp = credits(&game, Side::Corp);
        let start = credits(&game, Side::Runner);
        // The last clicks go to matching the Corp, or to missing by one.
        assert_eq!(start, 5);
        let mut events = Vec::new();
        while game.view(Side::Runner).active == Side::Runner {
            let short = credits(&game, Side::Runner) < corp + spare;
            let trigger = Choice::Trigger(console);
            let wanted = [
                trigger,
                if short {
                    Choice::GainCredit
                } else {
                    Choice::Draw
                },
                Choice::Pass,
            ];
            let decision = game.decision().expect("the game goes on");
            let next = wanted.into_iter().find(|it| decision.options.contains(it));
            let next = next.unwrap_or(decision.options[0]);
            events.push(next);
            choose(&mut game, next);
        }
        let paid = events.contains(&Choice::Trigger(console));
        assert_eq!(
            paid,
            credits(&game, Side::Runner) == corp + 2,
            "corp {corp}"
        );
    }
}
