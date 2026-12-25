//! The Shaper cards of Elevation.

mod common;

use common::{
    HQ, RIG, act, can_be_undone, choose, corp_deck, credits, facing, go_on, in_hand, install,
    installed, kind, meet, next_action, offers, paid, play, ready_to_act, run, runner_deck,
    started_with, until,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Deck, Destination, Event, Game, ObjectId, ServerId, Setup,
    SetupError, Side,
};

/// The Runner's first turn against a Corp with nothing installed.
fn against_an_open_corp(runner: Deck, needed: &[&str]) -> Game {
    let mut game = started_with(corp_deck("hedge_fund", 40), runner, needed);
    next_action(&mut game, Side::Runner);
    game
}

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

fn grip(game: &Game) -> usize {
    game.view(Side::Runner).own.hand.len()
}

#[test]
fn dewi_turns_over_when_memory_is_full_and_back_when_it_is_not() {
    let front = "dewi_subrotoputri_pedagogical_dhalang";
    let back = "dewi_subrotoputri_shadow_guide";
    let deck = Deck::new(front).with("azimat", 45);
    let mut game = against_an_open_corp(deck, &[]);
    install(&mut game, "azimat", RIG);
    run(&mut game, ServerId::Rd);
    until(&mut game, DecisionKind::Action);
    let identity = game.view(Side::Runner).own.identity;
    assert_eq!(identity.def.id, front, "2 memory is unused");
    install(&mut game, "azimat", RIG);
    run(&mut game, ServerId::Rd);
    until(&mut game, DecisionKind::Trigger);
    assert!(offers(&game, Choice::Pass));
    let before = credits(&game, Side::Runner);
    let events = choose(&mut game, Choice::Trigger(identity.id));
    assert!(events.iter().any(|e| matches!(e, Event::Flipped { .. })));
    assert_eq!(credits(&game, Side::Runner), before + 1);
    assert_eq!(game.view(Side::Corp).opponent.identity.def.id, back);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);

    // Nothing for the other side while memory is full.
    run(&mut game, ServerId::Rd);
    until(&mut game, DecisionKind::Action);
    assert_eq!(game.view(Side::Runner).own.identity.def.id, back);
    let card = in_hand(&game, Side::Runner, "azimat");
    choose(&mut game, Choice::Install { card, at: RIG });
    // Replaces both of the others.
    for _ in 0..2 {
        let old = &game.decision().expect("no room").options;
        let old = *old
            .iter()
            .find(|c| matches!(c, Choice::Trash(_)))
            .expect("one to trash");
        choose(&mut game, old);
    }
    go_on(&mut game, &[Choice::Done]);
    let before = grip(&game);
    run(&mut game, ServerId::Rd);
    until(&mut game, DecisionKind::Trigger);
    choose(&mut game, Choice::Trigger(identity.id));
    assert_eq!(grip(&game), before + 1);
    assert_eq!(game.view(Side::Runner).own.identity.def.id, front);
}

#[test]
fn no_game_starts_on_the_back_of_an_identity() {
    let back = "dewi_subrotoputri_shadow_guide";
    let setup = Setup {
        seed: 1,
        points_to_win: 7,
        corp: corp_deck("hedge_fund", 40),
        runner: Deck::new(back).with("azimat", 45),
    };
    let refused = Game::new(setup).expect_err("it is a back");
    assert_eq!(refused, SetupError::BackOfIdentity(back.to_owned()));
}

#[test]
fn magdalene_may_install_from_the_discarded_cards() {
    let deck = Deck::new("magdalene_keino_chemutai_cryptarchitect")
        .with("azimat", 25)
        .with("ritual", 20);
    let mut game = against_an_open_corp(deck, &["azimat", "ritual"]);
    for _ in 0..4 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::Draw);
    }
    until_discard(&mut game);
    for card in ["azimat", "ritual"] {
        let card = in_hand(&game, Side::Runner, card);
        choose(&mut game, Choice::Discard(card));
    }
    let before = game.view(Side::Runner).own;
    while kind(&game) == Some(DecisionKind::Discard) {
        let card = game.decision().expect("still too many").options[0];
        choose(&mut game, card);
    }
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    assert!(offers(&game, Choice::Pass));
    for choice in &game.decision().expect("something to install").options {
        if let Choice::Install { card, .. } = choice {
            let heap = game.view(Side::Runner).own.discard;
            let card = heap.iter().find(|c| c.id == *card).expect("from the heap");
            assert_eq!(card.def.id, "azimat");
        }
    }
    let first = game.decision().expect("something to install").options[0];
    choose(&mut game, first);
    go_on(&mut game, &[Choice::Done]);
    let view = game.view(Side::Runner);
    assert_eq!((view.rig.len(), view.own.credits), (1, before.credits - 1));
}

fn until_discard(game: &mut Game) {
    while kind(game) != Some(DecisionKind::Discard) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(game, choice);
    }
}

#[test]
fn illumination_installs_up_to_3_for_1_less() {
    let deck = runner_deck("illumination", 10)
        .with("devadatta_drone", 15)
        .with("madani", 10);
    let mut game = against_an_open_corp(
        deck,
        &[
            "illumination",
            "devadatta_drone",
            "devadatta_drone",
            "madani",
        ],
    );
    play(&mut game, "illumination");
    until(&mut game, DecisionKind::Install);
    let mut early = game.clone();
    for (card, left) in [
        ("devadatta_drone", 5),
        ("madani", 4),
        ("devadatta_drone", 4),
    ] {
        assert_eq!(kind(&game), Some(DecisionKind::Install));
        let card = in_hand(&game, Side::Runner, card);
        choose(&mut game, Choice::Install { card, at: RIG });
        go_on(&mut game, &[Choice::Done]);
        assert_eq!(credits(&game, Side::Runner), left);
    }
    assert_ne!(kind(&game), Some(DecisionKind::Install), "3 at most");
    assert_eq!(game.view(Side::Runner).rig.len(), 3);

    choose(&mut early, Choice::Pass);
    assert_ne!(
        kind(&early),
        Some(DecisionKind::Install),
        "passing once is enough"
    );
}

#[test]
fn ritual_draws_for_every_click_left() {
    let mut game = against_an_open_corp(runner_deck("ritual", 45), &[]);
    play(&mut game, "ritual");
    assert_eq!(grip(&game), 4 + 3);
    ready_to_act(&mut game);
    choose(&mut game, Choice::GainCredit);
    play(&mut game, "ritual");
    assert_eq!(grip(&game), 6 + 1);
    play(&mut game, "ritual");
    assert_eq!(grip(&game), 6);
}

#[test]
fn gamedragon_keeps_its_icebreaker_strong_for_the_whole_run() {
    let deck = runner_deck("gamedragon_pro", 20).with("rising_tide", 20);
    let (mut game, ice) = facing("palisade", HQ, deck, &["gamedragon_pro", "rising_tide"]);
    let tide = install(&mut game, "rising_tide", RIG);
    let pro = install(&mut game, "gamedragon_pro", RIG);
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    choose(&mut game, Choice::Target(tide));
    assert_eq!(installed(&game, pro).expect("installed").host, Some(tide));
    assert_eq!(strength(&game, tide), Some(2));
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(ice)]);
    assert_eq!(kind(&game), Some(DecisionKind::Window));
    let boost = |choice: &&Choice| matches!(choice, Choice::UsePaid { ability: 2, .. });
    let boost = *game
        .decision()
        .expect("a window")
        .options
        .iter()
        .find(boost)
        .expect("a boost");
    choose(&mut game, boost);
    assert_eq!(strength(&game, tide), Some(3));
    let ability = |choice: &&Choice| matches!(choice, Choice::UsePaid { ability: 1, .. });
    let ability = game
        .decision()
        .expect("a window")
        .options
        .iter()
        .find(ability)
        .copied();
    choose(&mut game, ability.expect("strong enough to break"));
    go_on(&mut game, &[Choice::Pass]);
    assert_eq!(strength(&game, tide), Some(3), "past the ice too");
    until(&mut game, DecisionKind::Action);
    assert_eq!(strength(&game, tide), Some(2));

    // With nowhere else to go, it is not asked again.
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    assert_eq!(installed(&game, pro).expect("installed").host, Some(tide));
}

#[test]
fn madani_holds_programs_and_installs_one_each_turn() {
    let deck = runner_deck("madani", 15).with("azimat", 30);
    let needed = ["madani", "azimat", "azimat", "azimat"];
    let mut game = against_an_open_corp(deck, &needed);
    let madani = install(&mut game, "madani", RIG);
    assert_eq!(
        game.view(Side::Runner).memory_limit,
        4,
        "it has none of its own"
    );
    ready_to_act(&mut game);
    act(&mut game, madani);
    assert!(!offers(&game, Choice::Pass) && !offers(&game, Choice::Done));
    for _ in 0..2 {
        let card = game.decision().expect("a program").options[0];
        choose(&mut game, card);
    }
    let events = choose(&mut game, Choice::Done);
    assert!(can_be_undone(&events), "nothing hidden came of it");
    assert_eq!(game.view(Side::Corp).hosted.len(), 2);
    assert_eq!(kind(&game), Some(DecisionKind::Window));
    let ability = paid(&game, madani).expect("one to install");
    choose(&mut game, ability);
    let first = game.decision().expect("one of two").options[0];
    choose(&mut game, first);
    go_on(&mut game, &[Choice::Done]);
    let view = game.view(Side::Runner);
    assert_eq!((view.rig.len(), view.hosted.len()), (2, 1));
    assert_eq!((view.own.credits, view.own.clicks), (5 - 2 - 1, 2));
    assert_eq!(kind(&game), Some(DecisionKind::Action), "once per turn");
    // The Corp's turn is another one.
    next_action(&mut game, Side::Corp);
    let mut offered = false;
    while game.view(Side::Corp).active == Side::Corp {
        offered |= paid(&game, madani).is_some();
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    assert!(offered);
}

#[test]
fn azimat_pays_trash_costs_and_nothing_else() {
    let deck = runner_deck("azimat", 40);
    let (mut game, _) = facing("nico_campaign", Destination::NewRemote, deck, &[]);
    let azimat = install(&mut game, "azimat", RIG);
    let hosted =
        |game: &Game| installed(game, azimat).expect("installed").counters[Counter::Credit];
    assert_eq!(hosted(&game), 2);
    install(&mut game, "azimat", RIG);
    assert_eq!((credits(&game, Side::Runner), hosted(&game)), (3, 2));
    run(&mut game, ServerId::Remote(1));
    until(&mut game, DecisionKind::TrashAccessed);
    choose(&mut game, Choice::TrashAccessed);
    while kind(&game) == Some(DecisionKind::SplitPayment) {
        let most = game.decision().expect("a cost to split").options[0];
        choose(&mut game, most);
    }
    assert_eq!((credits(&game, Side::Runner), hosted(&game)), (3, 0));
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    assert_eq!(hosted(&game), 2, "refilled");
}

#[test]
fn chromatophores_lets_any_icebreaker_at_the_ice() {
    let deck = runner_deck("chromatophores", 20).with("rising_tide", 20);
    // A code gate, with strength 0.
    let (mut game, ice) = facing("flyswatter", HQ, deck, &["chromatophores", "rising_tide"]);
    let tide = install(&mut game, "rising_tide", RIG);
    let mut plain = game.clone();
    install(&mut game, "chromatophores", Destination::On(ice));
    let can_break = |game: &mut Game| {
        run(game, ServerId::Hq);
        choose(game, Choice::Rez(ice));
        paid(game, tide).is_some_and(|choice| matches!(choice, Choice::UsePaid { ability: 1, .. }))
    };
    assert!(can_break(&mut game));
    assert!(!can_break(&mut plain));
}

#[test]
fn devadatta_drone_accesses_more_of_rd_twice() {
    let mut game = against_an_open_corp(runner_deck("devadatta_drone", 45), &[]);
    let drone = install(&mut game, "devadatta_drone", RIG);
    for left in [1, 0] {
        run(&mut game, ServerId::Rd);
        until(&mut game, DecisionKind::Trigger);
        let events = choose(&mut game, Choice::Trigger(drone));
        let accessed = |e: &&Event| matches!(e, Event::Accessed { .. });
        assert_eq!(events.iter().filter(accessed).count(), 2);
        let counters = installed(&game, drone).expect("installed").counters;
        assert_eq!(counters[Counter::Power], left);
        go_on(&mut game, &[Choice::Pass]);
    }
    run(&mut game, ServerId::Rd);
    until(&mut game, DecisionKind::EndTurn);
}

#[test]
fn principia_costs_less_for_every_icebreaker() {
    let deck = runner_deck("principia", 40);
    let mut game = against_an_open_corp(deck, &[]);
    install(&mut game, "principia", RIG);
    assert_eq!(credits(&game, Side::Runner), 1);
    ready_to_act(&mut game);
    let card = in_hand(&game, Side::Runner, "principia");
    assert!(!offers(&game, Choice::Install { card, at: RIG }));
    for _ in 0..2 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::GainCredit);
    }
    install(&mut game, "principia", RIG);
    assert_eq!(credits(&game, Side::Runner), 0);
}

#[test]
fn principia_cannot_be_installed_if_making_room_would_cost_too_much() {
    let deck = runner_deck("principia", 20).with("rising_tide", 20);
    let needed = ["principia", "rising_tide", "rising_tide", "rising_tide"];
    let mut game = against_an_open_corp(deck, &needed);
    for _ in 0..3 {
        install(&mut game, "rising_tide", RIG);
    }
    let card = in_hand(&game, Side::Runner, "principia");
    assert!(offers(&game, Choice::Install { card, at: RIG }), "for 1");
    // A fourth fills the memory. One must go, so Principia costs 1 again.
    ready_to_act(&mut game);
    choose(&mut game, Choice::Draw);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    while !game
        .view(Side::Runner)
        .own
        .hand
        .iter()
        .any(|c| c.def.id == "rising_tide")
    {
        ready_to_act(&mut game);
        choose(&mut game, Choice::Draw);
    }
    install(&mut game, "rising_tide", RIG);
    ready_to_act(&mut game);
    let view = game.view(Side::Runner);
    let card = in_hand(&game, Side::Runner, "principia");
    let offered = offers(&game, Choice::Install { card, at: RIG });
    assert_eq!(
        offered,
        view.own.credits >= 1,
        "{} credits",
        view.own.credits
    );
}

#[test]
fn knickknack_turns_an_installed_card_into_credits_and_a_card() {
    let deck = runner_deck("knickknack_obrian", 20).with("devadatta_drone", 20);
    let mut game = against_an_open_corp(deck, &["knickknack_obrian", "devadatta_drone"]);
    let knickknack = install(&mut game, "knickknack_obrian", RIG);
    run(&mut game, ServerId::Archives);
    assert_ne!(
        kind(&game),
        Some(DecisionKind::Trigger),
        "nothing else to trash"
    );
    until(&mut game, DecisionKind::Action);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    let drone = install(&mut game, "devadatta_drone", RIG);
    let before = (credits(&game, Side::Runner), grip(&game));
    run(&mut game, ServerId::Archives);
    assert_eq!(kind(&game), Some(DecisionKind::Trigger));
    choose(&mut game, Choice::Trigger(knickknack));
    assert!(!offers(&game, Choice::Target(knickknack)));
    choose(&mut game, Choice::Target(drone));
    assert_eq!(
        (credits(&game, Side::Runner), grip(&game)),
        (before.0 + 1, before.1 + 1)
    );
    assert!(installed(&game, drone).is_none());
    assert!(game.view(Side::Runner).run.is_some() || kind(&game) == Some(DecisionKind::Action));
}

#[test]
fn a_boost_without_gamedragon_ends_with_the_encounter() {
    let deck = runner_deck("principia", 40);
    let (mut game, ice) = facing("palisade", HQ, deck, &[]);
    let principia = install(&mut game, "principia", RIG);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    let boost = Choice::UsePaid {
        card: principia,
        ability: 2,
    };
    choose(&mut game, boost);
    assert_eq!(strength(&game, principia), Some(4));
    go_on(&mut game, &[Choice::Pass]);
    assert_eq!(strength(&game, principia), Some(2));
}
