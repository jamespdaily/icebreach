//! The Shaper cards of System Gateway, and the neutral T400 Memory Diamond.

mod common;

use common::{
    HQ, RIG, advance, choose, corp_deck, credits, facing, go_on, in_hand, install, installed, kind,
    meet, next_action, offers, paid, ready_to_act, run, runner_deck, score, started_with, until,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Deck, Destination, Event, Game, ServerId, Side,
};

const TAO: &str = "tao_salonga_telepresence_magician";

/// The Runner's turn, with these cards in both players' hands.
fn runner_turn(runner: Deck, needed: &[&str]) -> Game {
    let mut game = started_with(corp_deck("hedge_fund", 40), runner, needed);
    next_action(&mut game, Side::Runner);
    game
}

#[test]
fn tao_may_swap_two_pieces_of_ice_when_an_agenda_is_scored() {
    let agenda = "offworld_office";
    let mut game = started_with(
        corp_deck(agenda, 15).with("palisade", 15).with("tithe", 15),
        Deck::new(TAO).with("sure_gamble", 40),
        &[agenda, "palisade", "tithe"],
    );
    let card = install(&mut game, agenda, Destination::NewRemote);
    let palisade = install(&mut game, "palisade", HQ);
    let tithe = install(&mut game, "tithe", Destination::Server(ServerId::Rd));
    advance(&mut game, card, 4);
    score(&mut game, card);
    while kind(&game) != Some(DecisionKind::Trigger)
        || game.decision().expect("asked").side == Side::Corp
    {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    let swap = game.decision().expect("Tāo may").options[0];
    choose(&mut game, swap);
    choose(&mut game, Choice::Target(palisade));
    let events = choose(&mut game, Choice::Target(tithe));
    let swapped = |e: &Event| matches!(e, Event::Swapped { .. });
    assert!(events.iter().any(swapped));
    let view = game.view(Side::Corp);
    let ice_at = |id| {
        let server = view.servers.iter().find(|server| server.id == id);
        server.expect("a central server").ice[0].card.id
    };
    assert_eq!(
        (ice_at(ServerId::Hq), ice_at(ServerId::Rd)),
        (tithe, palisade)
    );
}

#[test]
fn dzmz_optimizer_takes_1_off_the_first_program_each_turn() {
    let mut game = runner_turn(
        runner_deck("dzmz_optimizer", 15).with("echelon", 25),
        &["dzmz_optimizer", "echelon", "echelon"],
    );
    choose(&mut game, Choice::GainCredit);
    install(&mut game, "dzmz_optimizer", RIG);
    assert_eq!(game.view(Side::Runner).memory_limit, 5);
    let before = credits(&game, Side::Runner);
    install(&mut game, "echelon", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 2);
    // The next costs the full 3, and only 2 are left.
    ready_to_act(&mut game);
    let card = in_hand(&game, Side::Runner, "echelon");
    assert!(!offers(&game, Choice::Install { card, at: RIG }));
    choose(&mut game, Choice::GainCredit);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    install(&mut game, "echelon", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 2, "a new turn");
}

#[test]
fn pantograph_pays_and_installs_when_an_agenda_is_stolen() {
    let mut game = started_with(
        corp_deck("offworld_office", 40),
        runner_deck("pantograph", 30),
        &["pantograph", "pantograph"],
    );
    next_action(&mut game, Side::Runner);
    install(&mut game, "pantograph", RIG);
    let before = credits(&game, Side::Runner);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Install);
    assert_eq!(credits(&game, Side::Runner), before + 1);
    let decision = game.decision().expect("may install");
    assert_eq!(decision.side, Side::Runner);
    assert!(decision.options.contains(&Choice::Pass));
    // Only one console may be installed at a time [3.8.4].
    let old = game.view(Side::Runner).rig[0].card.id;
    let card = in_hand(&game, Side::Runner, "pantograph");
    choose(&mut game, Choice::Install { card, at: RIG });
    go_on(&mut game, &[Choice::Done]);
    let rig = game.view(Side::Runner).rig;
    assert_eq!(rig.len(), 1);
    assert_ne!(rig[0].card.id, old);
}

#[test]
fn conduit_digs_deeper_the_more_counters_it_has() {
    let mut game = runner_turn(runner_deck("conduit", 30), &["conduit"]);
    let conduit = install(&mut game, "conduit", RIG);
    let mut accessed = Vec::new();
    for _ in 0..3 {
        ready_to_act(&mut game);
        let events = choose(&mut game, Choice::Use(conduit));
        let more = until(&mut game, DecisionKind::Trigger);
        let seen = |e: &&Event| matches!(e, Event::Accessed { .. });
        accessed.push(events.iter().chain(&more).filter(seen).count());
        let place = game.decision().expect("may place").options[0];
        choose(&mut game, place);
    }
    assert_eq!(accessed, [1, 2, 3]);
    let counters = installed(&game, conduit).expect("installed").counters;
    assert_eq!(counters[Counter::Virus], 3);
}

#[test]
fn echelon_is_as_strong_as_the_rig_is_wide() {
    let (mut game, ice) = facing(
        "tithe",
        HQ,
        runner_deck("echelon", 20).with("marjanah", 20),
        &["echelon", "marjanah"],
    );
    let echelon = install(&mut game, "echelon", RIG);
    let strength = |game: &Game| installed(game, echelon).expect("installed").strength;
    assert_eq!(strength(&game), Some(1));
    install(&mut game, "marjanah", RIG);
    assert_eq!(strength(&game), Some(2));
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    let ability = paid(&game, echelon).expect("Tithe has strength 1");
    let events = choose(&mut game, ability);
    let events = [events, go_on(&mut game, &[Choice::Break(0)])].concat();
    let broken = |e: &Event| matches!(e, Event::SubroutineBroken { index: 0, .. });
    assert!(events.iter().any(broken));
}

#[test]
fn t400_memory_diamond_makes_room_in_rig_and_grip() {
    let mut game = runner_turn(runner_deck("t400_memory_diamond", 30), &[]);
    install(&mut game, "t400_memory_diamond", RIG);
    install(&mut game, "t400_memory_diamond", RIG);
    let view = game.view(Side::Runner);
    assert_eq!(view.memory_limit, 6);
    assert_eq!(view.own.maximum_hand_size, 7);
}
