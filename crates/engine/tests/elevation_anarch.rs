//! The Anarch cards of Elevation.

mod common;

use common::{
    HQ, RIG, choose, corp_deck, credits, facing, go_on, in_hand, install, installed, kind, meet,
    next_action, offers, paid, play, ready_to_act, remote, run, runner_deck, started_with, until,
};
use icebreach_engine::{
    Cards, Choice, Cost, Counter, DecisionKind, Deck, Destination, Event, Game, ObjectId, Outcome,
    ServerId, Side, WinReason,
};

/// The Runner's first turn against a Corp with nothing installed.
fn against_an_open_corp(runner: Deck, needed: &[&str]) -> Game {
    let mut game = started_with(corp_deck("hedge_fund", 40), runner, needed);
    next_action(&mut game, Side::Runner);
    game
}

fn counters(game: &Game, card: ObjectId, counter: Counter) -> u32 {
    installed(game, card).expect("installed").counters[counter]
}

fn hand(game: &Game, side: Side) -> usize {
    game.view(side).own.hand.len()
}

/// Has the Runner discard until their turn is over.
fn end_turn(game: &mut Game) -> Vec<Event> {
    let mut events = Vec::new();
    while !offers(game, Choice::EndTurn) {
        let choice = game.decision().expect("the game goes on").options[0];
        events.extend(choose(game, choice));
    }
    events.extend(choose(game, Choice::EndTurn));
    events
}

#[test]
fn ryo_has_the_corp_trash_from_hq_after_a_subroutine_resolved() {
    let runner = Deck::new("ryo_phoenix_ono_out_of_the_ashes").with("sure_gamble", 45);
    let (mut game, ice) = facing("tithe", HQ, runner, &[]);
    let before = (credits(&game, Side::Runner), hand(&game, Side::Corp));
    // Nothing resolves on the way into R&D.
    run(&mut game, ServerId::Rd);
    until(&mut game, DecisionKind::Action);
    assert_eq!(credits(&game, Side::Runner), before.0);

    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    let events = until(&mut game, DecisionKind::TrashFromHand);
    assert!(events.contains(&Event::RunSucceeded {
        server: ServerId::Hq
    }));
    assert_eq!(credits(&game, Side::Runner), before.0 + 1);
    let decision = game.decision().expect("the Corp picks").clone();
    assert_eq!(
        (decision.side, decision.options.len()),
        (Side::Corp, before.1)
    );
    choose(&mut game, decision.options[0]);
    let view = game.view(Side::Runner);
    assert_eq!(view.opponent.facedown_discards, 1);
    until(&mut game, DecisionKind::Action);

    // Once a turn.
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Action);
    assert_eq!(credits(&game, Side::Runner), before.0 + 1);
    assert_eq!(hand(&game, Side::Corp), before.1 - 1);
}

#[test]
fn topan_installs_for_2_less_and_takes_a_meat_damage() {
    let runner = Deck::new("topan_ormas_leader").with("hantu", 45);
    let mut game = against_an_open_corp(runner, &[]);
    let topan = game.view(Side::Runner).own.identity.id;
    ready_to_act(&mut game);
    choose(&mut game, Choice::Use(topan));
    let card = in_hand(&game, Side::Runner, "hantu");
    choose(&mut game, Choice::Install { card, at: RIG });
    // Hantu gets its counters at the same time, so the Runner picks the order.
    let events = choose(&mut game, Choice::Trigger(topan));
    let hurt = |e: &Event| matches!(e, Event::Damaged { amount: 1, .. });
    assert!(events.iter().any(hurt));
    let view = game.view(Side::Runner);
    assert_eq!((view.own.credits, view.rig.len()), (5 - 1, 1));
    assert_eq!((view.own.hand.len(), view.own.discard.len()), (3, 1));
    assert_eq!(view.own.clicks, 3);
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Use(topan)), "once per turn");
}

#[test]
fn topan_is_flatlined_by_installing_their_last_card() {
    let runner = Deck::new("topan_ormas_leader").with("gourmand", 45);
    let mut game = against_an_open_corp(runner, &[]);
    let topan = game.view(Side::Runner).own.identity.id;
    let install_with_topan = |game: &mut Game| {
        ready_to_act(game);
        choose(game, Choice::Use(topan));
        let card = in_hand(game, Side::Runner, "gourmand");
        choose(game, Choice::Install { card, at: RIG });
        if kind(game) == Some(DecisionKind::MakeRoom) {
            choose(game, Choice::Done);
        }
    };
    install_with_topan(&mut game);
    install(&mut game, "gourmand", RIG);
    install(&mut game, "gourmand", RIG);
    assert_eq!(hand(&game, Side::Runner), 1);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    install_with_topan(&mut game);
    let flatlined = Outcome {
        winner: Side::Corp,
        reason: WinReason::Flatlined,
    };
    assert_eq!(game.outcome(), Some(flatlined));
}

/// Accesses everything, using nothing.
fn access_all(game: &mut Game) {
    loop {
        go_on(game, &[Choice::Continue, Choice::Pass]);
        if kind(game) != Some(DecisionKind::Access) {
            return;
        }
        let next = game.decision().expect("accessing").options[0];
        choose(game, next);
    }
}

/// A Corp that installs this card in a new remote and rezzes it, with another
/// copy face down in Archives.
fn with_a_copy_in_archives(card: &str, at: Destination, runner: Deck) -> (Game, ObjectId) {
    let corp = corp_deck("hedge_fund", 4).with(card, 40);
    let mut game = started_with(corp, runner, &["hedge_fund", card]);
    play(&mut game, "hedge_fund");
    let copy = install(&mut game, card, at);
    // Holding 6 cards at the end of the turn, one has to go.
    while game.view(Side::Corp).own.discard.len() < 2 {
        let options = &game.decision().expect("the game goes on").options;
        let rez = options.iter().find(|c| matches!(c, Choice::Rez(_)));
        let choice = *rez.unwrap_or(options.last().expect("something to do"));
        let choice = if kind(&game) == Some(DecisionKind::Action) {
            Choice::Draw
        } else {
            choice
        };
        choose(&mut game, choice);
    }
    next_action(&mut game, Side::Runner);
    (game, copy)
}

#[test]
fn charm_offensive_trashes_a_rezzed_copy_of_a_card_in_archives() {
    let at = Destination::NewRemote;
    let deck = runner_deck("charm_offensive", 40);
    let (mut game, copy) = with_a_copy_in_archives("nico_campaign", at, deck);
    assert!(installed(&game, copy).expect("installed").faceup);
    play(&mut game, "charm_offensive");
    while game.view(Side::Runner).run.is_some() {
        let options = &game.decision().expect("the run goes on").options;
        let next = *options.last().expect("something to do");
        let next = if offers(&game, Choice::Continue) {
            Choice::Continue
        } else {
            next
        };
        choose(&mut game, next);
    }
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    assert!(game.view(Side::Runner).run.is_none(), "the run is over");
    assert!(offers(&game, Choice::Pass));
    choose(&mut game, Choice::Target(copy));
    assert!(installed(&game, copy).is_none());
}

#[test]
fn charm_offensive_cannot_trash_kessleroid() {
    let deck = runner_deck("charm_offensive", 40);
    let (mut game, ice) = with_a_copy_in_archives("kessleroid", HQ, deck);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    until(&mut game, DecisionKind::Action);
    play(&mut game, "charm_offensive");
    access_all(&mut game);
    assert_eq!(kind(&game), Some(DecisionKind::Action));
    assert!(installed(&game, ice).is_some());
}

#[test]
fn scrounge_installs_a_program_from_the_heap_and_buries_another() {
    let deck = runner_deck("scrounge", 15).with("cleaver", 30);
    let mut game = against_an_open_corp(deck, &["scrounge", "cleaver", "cleaver", "cleaver"]);
    for _ in 0..4 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::Draw);
    }
    end_turn(&mut game);
    while kind(&game) == Some(DecisionKind::Discard) {
        let card = in_hand(&game, Side::Runner, "cleaver");
        let card = if offers(&game, Choice::Discard(card)) {
            Choice::Discard(card)
        } else {
            game.decision().expect("a card to discard").options[0]
        };
        choose(&mut game, card);
    }
    next_action(&mut game, Side::Runner);
    let before = game.view(Side::Runner).own;
    play(&mut game, "scrounge");
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    assert!(!offers(&game, Choice::Pass));
    let first = game.decision().expect("a program").options[0];
    choose(&mut game, first);
    if kind(&game) == Some(DecisionKind::MakeRoom) {
        choose(&mut game, Choice::Done);
    }
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    let bury = game.decision().expect("another").options[0];
    let events = choose(&mut game, bury);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::PutOnBottom { .. }))
    );
    let view = game.view(Side::Runner);
    assert_eq!(view.rig.len(), 1);
    assert_eq!(view.own.credits, before.credits - 1 - 3);
    assert_eq!(view.own.clicks, before.clicks - 2);
    assert_eq!(view.own.deck_size, before.deck_size + 1);
}

/// A run with Shred on a remote with these cards in its root, stopped once the
/// Corp has rezzed ice that ends it.
fn shredding(root: &[&str]) -> (Game, Vec<Event>) {
    let mut cards = vec!["palisade"];
    cards.extend(root);
    let corp = corp_deck("palisade", 10)
        .with("manegarm_skunkworks", 15)
        .with("nico_campaign", 20);
    let mut game = started_with(corp, runner_deck("shred", 40), &cards);
    let ice = install(&mut game, "palisade", Destination::NewRemote);
    for card in root {
        install(&mut game, card, remote(1));
    }
    next_action(&mut game, Side::Runner);
    play(&mut game, "shred");
    choose(&mut game, Choice::Run(ServerId::Remote(1)));
    while !offers(&game, Choice::Rez(ice)) {
        choose(&mut game, Choice::Pass);
    }
    let events = choose(&mut game, Choice::Rez(ice));
    (game, events)
}

#[test]
fn shred_keeps_the_run_going_unless_the_corp_trashes_from_hq() {
    let (mut game, mut events) = shredding(&["nico_campaign"]);
    events.extend(until(&mut game, DecisionKind::Pay));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::AbilityUsed { .. }))
    );
    assert_eq!(game.decision().expect("a choice").side, Side::Corp);
    let mut paying = game.clone();
    let cards = hand(&paying, Side::Corp);
    let events = choose(&mut paying, Choice::Pay(Cost::TrashAtRandom(1)));
    let ended = |e: &Event| {
        matches!(
            e,
            Event::RunEnded {
                successful: false,
                ..
            }
        )
    };
    assert!(events.iter().any(ended));
    assert_eq!(hand(&paying, Side::Corp), cards - 1);
    assert_eq!(
        paying.view(Side::Runner).opponent.discard.len(),
        1,
        "revealed"
    );

    choose(&mut game, Choice::Pass);
    let events = until(&mut game, DecisionKind::TrashAccessed);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::RunSucceeded { .. }))
    );
}

#[test]
fn shred_does_nothing_for_an_empty_root() {
    let (mut game, mut events) = shredding(&[]);
    events.extend(until(&mut game, DecisionKind::Action));
    let ended = |e: &Event| {
        matches!(
            e,
            Event::RunEnded {
                successful: false,
                ..
            }
        )
    };
    assert!(events.iter().any(ended));
}

#[test]
fn bling_lends_the_top_card_until_the_turn_is_over() {
    let deck = runner_deck("bling", 10).with("gourmand", 35);
    let needed = ["bling", "gourmand", "gourmand", "gourmand"];
    let mut game = against_an_open_corp(deck, &needed);
    let bling = install(&mut game, "bling", RIG);
    assert_eq!(
        kind(&game),
        Some(DecisionKind::Action),
        "Bling cost 2 credits"
    );
    assert_eq!(game.view(Side::Runner).memory_limit, 5);
    install(&mut game, "gourmand", RIG);
    assert_eq!(kind(&game), Some(DecisionKind::Trigger));
    choose(&mut game, Choice::Trigger(bling));
    let view = game.view(Side::Corp);
    assert_eq!(
        (view.hosted.len(), view.hosted[0].on),
        (1, bling),
        "open to both"
    );
    let hosted = view.hosted[0].card;
    ready_to_act(&mut game);
    if hosted.known.expect("open to both").def.id == "gourmand" {
        let card = hosted.id;
        let grip = hand(&game, Side::Runner);
        choose(&mut game, Choice::Install { card, at: RIG });
        choose(&mut game, Choice::Done);
        assert_eq!(hand(&game, Side::Runner), grip);
        assert_eq!(game.view(Side::Runner).rig.len(), 3);
        choose(&mut game, Choice::Trigger(bling));
        assert_eq!(game.view(Side::Runner).hosted.len(), 1);
    }
    end_turn(&mut game);
    next_action(&mut game, Side::Corp);
    assert!(game.view(Side::Runner).hosted.is_empty());
    assert!(!game.view(Side::Runner).own.discard.is_empty());
}

#[test]
fn gourmand_eats_what_is_accessed_unless_it_is_an_agenda() {
    let deck = || runner_deck("gourmand", 40);
    let mut game = against_an_open_corp(deck(), &[]);
    let gourmand = install(&mut game, "gourmand", RIG);
    let grip = hand(&game, Side::Runner);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::TrashAccessed);
    let events = choose(&mut game, Choice::TrashAccessedWith(gourmand));
    assert!(installed(&game, gourmand).is_none());
    assert_eq!(hand(&game, Side::Runner), grip + 1);
    assert_eq!(game.view(Side::Runner).opponent.discard.len(), 1);
    assert!(events.iter().any(|e| matches!(e, Event::Drew { .. })));

    let corp = corp_deck("offworld_office", 40);
    let mut game = started_with(corp, deck(), &[]);
    next_action(&mut game, Side::Runner);
    let gourmand = install(&mut game, "gourmand", RIG);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Action);
    assert!(installed(&game, gourmand).is_some());
    assert_eq!(game.view(Side::Runner).own.points, 2);
}

#[test]
fn hantu_spends_virus_counters_for_strength() {
    let (mut game, ice) = facing("ansel_1_0", HQ, runner_deck("hantu", 40), &[]);
    let hantu = install(&mut game, "hantu", RIG);
    assert_eq!(counters(&game, hantu, Counter::Virus), 2);
    run(&mut game, ServerId::Hq);
    if !offers(&game, Choice::Rez(ice)) {
        until(&mut game, DecisionKind::Window);
    }
    meet(&mut game, ice);
    let strength = |game: &Game| installed(game, hantu).expect("installed").strength;
    assert_eq!(strength(&game), Some(2));
    let boost = paid(&game, hantu).expect("a counter to spend");
    choose(&mut game, boost);
    assert_eq!(strength(&game), Some(4));
    assert_eq!(counters(&game, hantu, Counter::Virus), 1);
    choose(&mut game, boost);
    assert!(!offers(&game, boost), "none are left");
    let (sentry, _) = (paid(&game, hantu).expect("it can break"), ());
    choose(&mut game, sentry);
    assert_eq!(kind(&game), Some(DecisionKind::Break));
}

#[test]
fn rising_tide_grows_with_every_fracter_in_the_heap() {
    let deck = runner_deck("rising_tide", 40);
    let mut game = against_an_open_corp(deck, &[]);
    let tide = install(&mut game, "rising_tide", RIG);
    let strength = |game: &Game| installed(game, tide).expect("installed").strength;
    assert_eq!(strength(&game), Some(1));
    for _ in 0..3 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::Draw);
    }
    next_action(&mut game, Side::Runner);
    let heap = game.view(Side::Runner).own.discard.len();
    assert_eq!(heap, 2);
    assert_eq!(strength(&game), Some(3));
}

#[test]
fn cacophony_sabotages_with_two_counters() {
    let corp = corp_deck("nico_campaign", 40);
    let deck = runner_deck("cacophony", 5).with("sure_gamble", 35);
    let mut game = started_with(corp, deck, &["cacophony"]);
    next_action(&mut game, Side::Runner);
    let cacophony = install(&mut game, "cacophony", RIG);
    for turn in 1..=2 {
        for _ in 0..2 {
            if game.view(Side::Runner).own.credits < 2 {
                continue;
            }
            run(&mut game, ServerId::Rd);
            until(&mut game, DecisionKind::TrashAccessed);
            choose(&mut game, Choice::TrashAccessed);
        }
        assert_eq!(
            counters(&game, cacophony, Counter::Power),
            turn,
            "one a turn"
        );
        if turn == 1 {
            next_action(&mut game, Side::Corp);
            next_action(&mut game, Side::Runner);
        }
    }
    end_turn(&mut game);
    assert_eq!(kind(&game), Some(DecisionKind::Trigger));
    let before = game.view(Side::Runner).opponent.facedown_discards;
    choose(&mut game, Choice::Trigger(cacophony));
    let decision = game.decision().expect("the Corp picks").clone();
    assert_eq!(
        (decision.side, decision.kind),
        (Side::Corp, DecisionKind::Target)
    );
    choose(&mut game, decision.options[0]);
    let events = choose(&mut game, Choice::Done);
    let after = game.view(Side::Runner).opponent.facedown_discards;
    assert_eq!(after, before + 3);
    let hidden: Vec<Event> = events.iter().map(|e| e.seen_by(Side::Runner)).collect();
    let side = Side::Corp;
    assert!(hidden.contains(&Event::TrashedFromHand {
        side,
        cards: Cards::Hidden(1),
        revealed: false,
    }));
    assert!(hidden.contains(&Event::TrashedFromDeck {
        side,
        cards: Cards::Hidden(2),
    }));
}

#[test]
fn rent_rioters_need_three_clicks() {
    let mut game = against_an_open_corp(runner_deck("rent_rioters", 40), &[]);
    let rioters = install(&mut game, "rent_rioters", RIG);
    ready_to_act(&mut game);
    assert_eq!(game.view(Side::Runner).own.clicks, 3);
    let mut late = game.clone();
    choose(&mut game, Choice::Use(rioters));
    let view = game.view(Side::Runner);
    assert_eq!((view.own.credits, view.own.clicks), (5 - 2 + 9, 0));
    assert!(view.rig.is_empty());

    choose(&mut late, Choice::GainCredit);
    ready_to_act(&mut late);
    assert!(!offers(&late, Choice::Use(rioters)));
}
