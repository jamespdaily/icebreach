//! The Criminal cards of System Gateway.

mod common;

use common::{
    HQ, RIG, choose, corp_deck, credits, facing, go_on, in_hand, install, installed, kind, meet,
    next_action, offers, paid, play, ready_to_act, run, runner_deck, started_with, until,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Deck, Destination, Event, ServerId, Side, Subtype,
};

const ZAHYA: &str = "zahya_sadeghi_versatile_smuggler";

#[test]
fn zahya_is_paid_for_accesses_once_a_turn_when_they_like() {
    let mut game = started_with(
        corp_deck("hedge_fund", 40),
        Deck::new(ZAHYA).with("sure_gamble", 40),
        &[],
    );
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Trigger);
    choose(&mut game, Choice::Pass);
    assert_eq!(credits(&game, Side::Runner), before, "they declined");
    run(&mut game, ServerId::Rd);
    until(&mut game, DecisionKind::Trigger);
    let take = game.decision().expect("offered again").options[0];
    choose(&mut game, take);
    assert_eq!(credits(&game, Side::Runner), before + 1);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Action);
    assert_eq!(credits(&game, Side::Runner), before + 1, "once a turn");
}

#[test]
fn mutual_favor_installs_only_after_a_successful_run() {
    for ran in [false, true] {
        let mut game = started_with(
            corp_deck("hedge_fund", 40),
            runner_deck("mutual_favor", 20).with("cleaver", 20),
            &["mutual_favor"],
        );
        next_action(&mut game, Side::Runner);
        if ran {
            run(&mut game, ServerId::Rd);
            until(&mut game, DecisionKind::Action);
        }
        play(&mut game, "mutual_favor");
        assert_eq!(kind(&game), Some(DecisionKind::Search));
        let own = game.view(Side::Runner).own;
        let breaker = |choice: &&Choice| {
            matches!(choice, Choice::Target(id) if own.searching.iter()
                .any(|card| card.id == *id && card.def.subtypes.contains(&Subtype::Icebreaker)))
        };
        let options = &game.decision().expect("searching").options;
        let found = *options.iter().find(breaker).expect("a Cleaver");
        choose(&mut game, found);
        assert_eq!(kind(&game) == Some(DecisionKind::Install), ran);
        if ran {
            let options = &game.decision().expect("may install").options;
            let into_rig = |c: &&Choice| {
                matches!(
                    c,
                    Choice::Install {
                        at: Destination::Rig,
                        ..
                    }
                )
            };
            assert_eq!(options.iter().filter(into_rig).count(), 1, "only that one");
            let choice = *options.iter().find(into_rig).expect("offered");
            choose(&mut game, choice);
            go_on(&mut game, &[Choice::Done]);
            assert_eq!(game.view(Side::Runner).rig.len(), 1);
            assert_eq!(credits(&game, Side::Runner), 2);
        }
    }
}

#[test]
fn marjanah_breaks_for_less_after_a_successful_run() {
    for ran in [false, true] {
        let (mut game, ice) = facing("palisade", HQ, runner_deck("marjanah", 30), &["marjanah"]);
        let marjanah = install(&mut game, "marjanah", RIG);
        if ran {
            run(&mut game, ServerId::Rd);
            until(&mut game, DecisionKind::Action);
        }
        run(&mut game, ServerId::Hq);
        meet(&mut game, ice);
        // Palisade has strength 2 on a central server.
        let boost = paid(&game, marjanah).expect("it can get stronger");
        choose(&mut game, boost);
        let before = credits(&game, Side::Runner);
        let breaks = Choice::UsePaid {
            card: marjanah,
            ability: 0,
        };
        choose(&mut game, breaks);
        let cost = if ran { 1 } else { 2 };
        assert_eq!(credits(&game, Side::Runner), before - cost);
    }
}

#[test]
fn tranquilizer_derezzes_its_ice_from_the_third_counter_on() {
    let (mut game, ice) = facing(
        "palisade",
        HQ,
        runner_deck("tranquilizer", 30),
        &["tranquilizer"],
    );
    let virus = install(&mut game, "tranquilizer", Destination::On(ice));
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    go_on(&mut game, &[Choice::Continue, Choice::Pass]);
    for counters in 2..=3 {
        assert!(installed(&game, ice).expect("still there").faceup);
        next_action(&mut game, Side::Corp);
        next_action(&mut game, Side::Runner);
        let now = installed(&game, virus).expect("still there").counters[Counter::Virus];
        assert_eq!(now, counters);
    }
    assert!(!installed(&game, ice).expect("still there").faceup);
    // The Corp may rez it again, until the Runner's next turn.
    run(&mut game, ServerId::Hq);
    assert!(offers(&game, Choice::Rez(ice)));
}

#[test]
fn tranquilizer_goes_only_on_ice() {
    let (mut game, ice) = facing("palisade", HQ, runner_deck("tranquilizer", 30), &[]);
    ready_to_act(&mut game);
    let card = in_hand(&game, Side::Runner, "tranquilizer");
    assert!(!offers(&game, Choice::Install { card, at: RIG }));
    let at = Destination::On(ice);
    let events = choose(&mut game, Choice::Install { card, at });
    assert!(!events.iter().any(|e| matches!(e, Event::Derezzed { .. })));
}
