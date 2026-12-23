//! The Criminal cards of Elevation, and Side Hustle.

mod common;

use common::{
    HQ, RIG, choose, corp_deck, credits, facing, go_on, in_hand, install, installed, kind, meet,
    next_action, offers, paid, play, ready_to_act, run, runner_deck, started_with, until,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Deck, Destination, Event, Game, ObjectId, ServerId, Side,
};

/// The Runner's first turn against a Corp with nothing installed.
fn against_an_open_corp(runner: Deck, needed: &[&str]) -> Game {
    let mut game = started_with(corp_deck("hedge_fund", 40), runner, needed);
    next_action(&mut game, Side::Runner);
    game
}

/// Takes the ability on offer.
fn take_trigger(game: &mut Game) -> Vec<Event> {
    let decision = game.decision().expect("there is a choice");
    assert_eq!(decision.kind, DecisionKind::Trigger);
    let trigger = decision.options[0];
    assert_ne!(trigger, Choice::Pass);
    choose(game, trigger)
}

fn counters(game: &Game, card: ObjectId, counter: Counter) -> u32 {
    installed(game, card).expect("installed").counters[counter]
}

#[test]
fn baz_may_install_a_resource_or_hardware_when_ice_is_rezzed() {
    let (mut game, ice) = facing(
        "palisade",
        HQ,
        Deck::new("barry_baz_wong_tri_maf_veteran")
            .with("side_hustle", 25)
            .with("cleaver", 25),
        &["side_hustle", "cleaver"],
    );
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    let card = in_hand(&game, Side::Runner, "cleaver");
    assert!(!offers(&game, Choice::Install { card, at: RIG }));
    let clicks = game.view(Side::Runner).own.clicks;
    let card = in_hand(&game, Side::Runner, "side_hustle");
    let events = choose(&mut game, Choice::Install { card, at: RIG });
    let view = game.view(Side::Runner);
    assert_eq!((view.rig.len(), view.own.credits), (1, 3));
    assert_eq!(view.own.clicks, clicks, "no click is spent");
    let met = |event: &Event| matches!(event, Event::IceEncountered { .. });
    assert!(events.iter().any(met), "the run goes on");
}

#[test]
fn muslihat_may_take_an_icebreaker_or_run_event_from_the_top() {
    let mut taken = 0;
    for (card, wanted) in [
        ("cleaver", true),
        ("clean_getaway", true),
        ("vrcation", false),
    ] {
        let mut game = started_with(
            corp_deck("hedge_fund", 40),
            Deck::new("muslihat_multifarious_marketeer").with(card, 45),
            &[],
        );
        // The rest of the Corp's turn.
        while game.view(Side::Corp).active == Side::Corp {
            let choice = game.decision().expect("the game goes on").options[0];
            choose(&mut game, choice);
        }
        while kind(&game) == Some(DecisionKind::Window) {
            choose(&mut game, Choice::Pass);
        }
        assert_eq!(kind(&game) == Some(DecisionKind::Search), wanted, "{card}");
        if wanted {
            let own = game.view(Side::Runner).own;
            assert_eq!(own.searching.len(), 1, "only the top card");
            let events = choose(&mut game, Choice::Target(own.searching[0].id));
            assert!(events.iter().any(|e| matches!(e, Event::Found { .. })));
            assert!(!events.iter().any(|e| matches!(e, Event::Shuffled { .. })));
            assert_eq!(game.view(Side::Runner).own.hand.len(), own.hand.len() + 1);
            assert!(game.view(Side::Runner).own.searching.is_empty());
            taken += 1;
        }
    }
    assert_eq!(taken, 2);
}

#[test]
fn clean_getaway_gains_6_after_a_successful_run() {
    let mut game = against_an_open_corp(runner_deck("clean_getaway", 40), &[]);
    play(&mut game, "clean_getaway");
    choose(&mut game, Choice::Run(ServerId::Rd));
    until(&mut game, DecisionKind::Action);
    assert_eq!(credits(&game, Side::Runner), 5 - 3 + 6);
}

#[test]
fn lie_low_takes_two_clicks_to_draw_4_or_remove_2_tags() {
    let deck = runner_deck("lie_low", 20).with("transfer_of_wealth", 20);
    let mut game = against_an_open_corp(deck, &["lie_low", "transfer_of_wealth"]);
    play(&mut game, "transfer_of_wealth");
    until(&mut game, DecisionKind::Action);
    assert_eq!(game.view(Side::Runner).tags, 1);
    let mut drawing = game.clone();

    play(&mut game, "lie_low");
    choose(&mut game, Choice::Option(1));
    assert_eq!(game.view(Side::Runner).tags, 0, "as many as there are");
    ready_to_act(&mut game);
    assert_eq!(game.view(Side::Runner).own.clicks, 1);

    let hand = drawing.view(Side::Runner).own.hand.len();
    play(&mut drawing, "lie_low");
    choose(&mut drawing, Choice::Option(0));
    assert_eq!(drawing.view(Side::Runner).own.hand.len(), hand - 1 + 4);
}

#[test]
fn a_double_cannot_be_played_with_one_click() {
    let mut game = against_an_open_corp(runner_deck("lie_low", 40), &[]);
    for clicks in (1..=4).rev() {
        ready_to_act(&mut game);
        assert_eq!(game.view(Side::Runner).own.clicks, clicks);
        let card = in_hand(&game, Side::Runner, "lie_low");
        assert_eq!(offers(&game, Choice::Play(card)), clicks > 1);
        choose(&mut game, Choice::GainCredit);
    }
}

#[test]
fn maintenance_access_goes_through_archives_into_hq() {
    let (mut game, ice) = facing(
        "palisade",
        HQ,
        runner_deck("maintenance_access", 40),
        &["maintenance_access"],
    );
    play(&mut game, "maintenance_access");
    assert_eq!(
        game.view(Side::Runner).run.expect("it began").server,
        ServerId::Archives
    );
    let events = until(&mut game, DecisionKind::Action);
    let moved = events.iter().position(|e| {
        matches!(
            e,
            Event::RunMoved {
                server: ServerId::Hq
            }
        )
    });
    let approached = events.iter().position(|e| {
        matches!(
            e,
            Event::ServerApproached {
                server: ServerId::Hq
            }
        )
    });
    assert!(moved.expect("it moved") < approached.expect("then approached"));
    assert!(events.contains(&Event::RunSucceeded {
        server: ServerId::Hq
    }));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::IceApproached { .. }))
    );
    assert!(!installed(&game, ice).expect("still there").faceup);
}

#[test]
fn transfer_of_wealth_pays_for_what_the_corp_actually_loses() {
    for advanced in [0, 4] {
        let mut game = started_with(
            corp_deck("urtica_cipher", 40),
            runner_deck("transfer_of_wealth", 40),
            &[],
        );
        let card = install(&mut game, "urtica_cipher", Destination::NewRemote);
        common::advance(&mut game, card, advanced);
        next_action(&mut game, Side::Runner);
        let corp = credits(&game, Side::Corp);
        assert_eq!(corp < 3, advanced > 0);
        let runner = credits(&game, Side::Runner);
        play(&mut game, "transfer_of_wealth");
        until(&mut game, DecisionKind::Action);
        let lost = corp.min(3);
        assert_eq!(credits(&game, Side::Corp), corp - lost);
        assert_eq!(credits(&game, Side::Runner), runner + 2 * lost);
        assert_eq!(game.view(Side::Runner).tags, 1);
    }
}

/// A Détente with this many cards from HQ on it, on the Runner's turn.
fn detente_with(cards: usize) -> (Game, ObjectId) {
    let mut game = against_an_open_corp(runner_deck("detente", 40), &["detente"]);
    let console = install(&mut game, "detente", RIG);
    for hosted in 1..=cards {
        run(&mut game, ServerId::Hq);
        until(&mut game, DecisionKind::Trigger);
        take_trigger(&mut game);
        let view = game.view(Side::Runner);
        assert_eq!(view.hosted.len(), hosted);
        assert!(view.hosted.iter().all(|card| card.on == console));
        until(&mut game, DecisionKind::Action);
        if hosted < cards {
            next_action(&mut game, Side::Corp);
            next_action(&mut game, Side::Runner);
        }
    }
    (game, console)
}

#[test]
fn detente_takes_one_card_a_turn_and_trades_two_for_an_access() {
    let (mut game, console) = detente_with(1);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Action);
    assert_eq!(game.view(Side::Runner).hosted.len(), 1, "once a turn");
    assert!(!offers(&game, Choice::Use(console)), "it takes two");

    let (mut game, console) = detente_with(2);
    let hand = game.view(Side::Corp).own.hand.len();
    choose(&mut game, Choice::Use(console));
    assert!(game.view(Side::Runner).hosted.is_empty());
    assert_eq!(game.view(Side::Corp).own.hand.len(), hand + 2);
    let events = choose(&mut game, Choice::Option(0));
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Accessed {
            server: ServerId::Hq,
            ..
        }
    )));
    assert!(game.view(Side::Runner).run.is_none(), "without a run");
}

#[test]
fn the_corp_can_use_detente_and_the_runner_decides() {
    let (mut game, console) = detente_with(2);
    next_action(&mut game, Side::Corp);
    let clicks = game.view(Side::Corp).own.clicks;
    choose(&mut game, Choice::Use(console));
    assert_eq!(game.view(Side::Corp).own.clicks, clicks - 1);
    let decision = game.decision().expect("the Runner decides");
    assert_eq!(
        (decision.side, decision.kind),
        (Side::Runner, DecisionKind::Option)
    );
    let events = choose(&mut game, Choice::Option(1));
    assert!(!events.iter().any(|e| matches!(e, Event::Accessed { .. })));
}

#[test]
fn cards_on_detente_go_to_archives_with_it() {
    let (mut game, _) = detente_with(1);
    // A second one replaces the first.
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    let archives = game.view(Side::Runner).opponent.discard.len();
    install(&mut game, "detente", RIG);
    let view = game.view(Side::Runner);
    assert!(view.hosted.is_empty());
    assert_eq!(view.opponent.discard.len(), archives + 1, "face up");
}

#[test]
fn maglectric_rapid_derezzes_a_corp_card() {
    let (mut game, asset) = facing(
        "nico_campaign",
        Destination::NewRemote,
        runner_deck("maglectric_rapid_748_mod", 40),
        &[],
    );
    let weapon = install(&mut game, "maglectric_rapid_748_mod", RIG);
    go_on(&mut game, &[Choice::Rez(asset)]);
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(asset), Choice::Continue]);
    until(&mut game, DecisionKind::Trigger);
    assert!(installed(&game, asset).expect("there").faceup);
    take_trigger(&mut game);
    go_on(&mut game, &[Choice::Target(asset)]);
    assert!(!installed(&game, asset).expect("there").faceup);
    assert!(installed(&game, weapon).is_none());
}

#[test]
fn sang_kancil_gets_stronger_for_less_during_a_run_event() {
    for event in [false, true] {
        let deck = runner_deck("sang_kancil", 20)
            .with("clean_getaway", 20)
            .with("sure_gamble", 5);
        let needed = ["sang_kancil", "clean_getaway", "sure_gamble"];
        let (mut game, ice) = facing("whitespace", HQ, deck, &needed);
        play(&mut game, "sure_gamble");
        let breaker = install(&mut game, "sang_kancil", RIG);
        if event {
            play(&mut game, "clean_getaway");
            choose(&mut game, Choice::Run(ServerId::Hq));
        } else {
            run(&mut game, ServerId::Hq);
        }
        meet(&mut game, ice);
        let before = credits(&game, Side::Runner);
        let boost = Choice::UsePaid {
            card: breaker,
            ability: 1,
        };
        assert!(paid(&game, breaker).is_some());
        choose(&mut game, boost);
        assert_eq!(
            before - credits(&game, Side::Runner),
            if event { 1 } else { 3 }
        );
        assert_eq!(installed(&game, breaker).expect("there").strength, Some(4));
    }
}

#[test]
fn fransofia_ward_makes_ice_dearer_and_bypasses_it_against_a_rich_corp() {
    for rich in [false, true] {
        let corp = corp_deck("hedge_fund", 30).with("biawak", 10);
        let needed = ["hedge_fund", "hedge_fund", "hedge_fund", "palisade"];
        let mut game = started_with(
            corp.with("palisade", 10),
            runner_deck("fransofia_ward", 40),
            &needed,
        );
        if rich {
            play(&mut game, "hedge_fund");
            play(&mut game, "hedge_fund");
        }
        let ice = install(&mut game, "palisade", HQ);
        next_action(&mut game, Side::Runner);
        let ward = install(&mut game, "fransofia_ward", RIG);
        if rich {
            next_action(&mut game, Side::Corp);
            play(&mut game, "hedge_fund");
            next_action(&mut game, Side::Runner);
        }
        run(&mut game, ServerId::Hq);
        let before = credits(&game, Side::Corp);
        choose(&mut game, Choice::Rez(ice));
        assert_eq!(credits(&game, Side::Corp), before - 4, "Palisade costs 3");
        let mut events = Vec::new();
        while kind(&game) != Some(DecisionKind::Trigger)
            && game
                .view(Side::Runner)
                .run
                .is_some_and(|run| run.encounter.is_none())
        {
            events.extend(go_on_once(&mut game));
        }
        assert_eq!(kind(&game) == Some(DecisionKind::Trigger), rich);
        if rich {
            let events = take_trigger(&mut game);
            assert!(events.contains(&Event::IceBypassed { card: ice }));
            assert!(installed(&game, ward).is_none());
            let events = until(&mut game, DecisionKind::Action);
            assert!(events.contains(&Event::RunSucceeded {
                server: ServerId::Hq
            }));
        }
    }
}

fn go_on_once(game: &mut Game) -> Vec<Event> {
    let choices = [Choice::Continue, Choice::Pass];
    let choice = choices.into_iter().find(|choice| offers(game, *choice));
    choose(game, choice.expect("the run goes on"))
}

#[test]
fn open_market_pays_for_connections_and_jobs_only() {
    let deck = runner_deck("open_market", 15)
        .with("side_hustle", 15)
        .with("detente", 15);
    let mut game = against_an_open_corp(deck, &["open_market", "side_hustle", "detente"]);
    let market = install(&mut game, "open_market", RIG);
    assert_eq!(counters(&game, market, Counter::Credit), 6);

    let card = in_hand(&game, Side::Runner, "side_hustle");
    ready_to_act(&mut game);
    choose(&mut game, Choice::Install { card, at: RIG });
    assert_eq!(kind(&game), Some(DecisionKind::SplitPayment));
    let all = Choice::PayFromCard {
        card: market,
        credits: 2,
    };
    choose(&mut game, all);
    assert_eq!(counters(&game, market, Counter::Credit), 4);
    assert_eq!(credits(&game, Side::Runner), 3);

    install(&mut game, "detente", RIG);
    assert_eq!(
        credits(&game, Side::Runner),
        0,
        "it does not pay for hardware"
    );
    assert_eq!(counters(&game, market, Counter::Credit), 4);

    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    assert_eq!(counters(&game, market, Counter::Credit), 3);
}

#[test]
fn open_market_is_trashed_when_its_last_credits_are_spent() {
    let deck = runner_deck("open_market", 20).with("fransofia_ward", 20);
    let needed = ["open_market", "fransofia_ward", "fransofia_ward"];
    let mut game = against_an_open_corp(deck, &needed);
    let market = install(&mut game, "open_market", RIG);
    for left in [3, 0] {
        ready_to_act(&mut game);
        let card = in_hand(&game, Side::Runner, "fransofia_ward");
        choose(&mut game, Choice::Install { card, at: RIG });
        if kind(&game) == Some(DecisionKind::MakeRoom) {
            choose(&mut game, Choice::Done);
        }
        let all = Choice::PayFromCard {
            card: market,
            credits: 3,
        };
        choose(&mut game, all);
        let there = installed(&game, market);
        assert_eq!(there.map_or(0, |card| card.counters[Counter::Credit]), left);
    }
    assert!(installed(&game, market).is_none());
}

#[test]
fn side_hustle_pays_out_on_its_sixth_credit() {
    let deck = runner_deck("side_hustle", 40);
    let mut game = against_an_open_corp(deck, &[]);
    let card = install(&mut game, "side_hustle", RIG);
    assert_eq!(counters(&game, card, Counter::Credit), 1);
    for runs in 2..=5 {
        next_action(&mut game, Side::Runner);
        run(&mut game, ServerId::Archives);
        assert_eq!(counters(&game, card, Counter::Credit), runs);
        go_on(&mut game, &[Choice::Continue, Choice::Pass]);
    }
    next_action(&mut game, Side::Runner);
    let own = game.view(Side::Runner).own;
    run(&mut game, ServerId::Archives);
    let after = game.view(Side::Runner).own;
    assert_eq!(after.credits, own.credits + 6);
    assert_eq!(after.hand.len(), own.hand.len() + 1);
    assert!(installed(&game, card).is_none());
}
