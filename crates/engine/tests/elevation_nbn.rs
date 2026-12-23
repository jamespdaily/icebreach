//! The NBN cards of Elevation.

mod common;

use common::{
    HQ, advance, choose, corp_deck, credits, facing, go_on, hand_size, in_hand, install, installed,
    kind, next_action, offers, on_card, on_other, paid, play, ready_to_act, rez, run, runner_deck,
    score_one, skip_to, started_with, take_trigger, until,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Deck, Destination, Event, Game, ServerId, Side,
};

fn corp_turn(corp: Deck, needed: &[&str]) -> Game {
    started_with(corp, runner_deck("sure_gamble", 40), needed)
}

fn identity(game: &Game) -> &'static str {
    game.view(Side::Runner).opponent.identity.def.id
}

/// Doomscroll on HQ has tagged the Runner once.
fn tagged(corp: Deck, needed: &[&str]) -> Game {
    let mut hand = vec!["doomscroll"];
    hand.extend(needed);
    let mut game = corp_turn(corp.with("doomscroll", 15), &hand);
    let ice = install(&mut game, "doomscroll", HQ);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    assert_eq!(game.view(Side::Runner).tags, 1);
    until(&mut game, DecisionKind::Action);
    game
}

#[test]
fn nebula_turns_over_after_an_operation_and_back_after_a_run() {
    let front = "nebula_talent_management_making_stars";
    let deck = Deck::new(front).with("hedge_fund", 45);
    let mut game = corp_turn(deck.clone(), &[]);
    next_action(&mut game, Side::Runner);
    assert_eq!(identity(&game), front, "no operation was played");

    let mut game = corp_turn(deck, &[]);
    play(&mut game, "hedge_fund");
    assert_eq!(game.view(Side::Corp).own.clicks, 2);
    for _ in 0..2 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::GainCredit);
    }
    let before = credits(&game, Side::Corp);
    next_action(&mut game, Side::Runner);
    assert_eq!(credits(&game, Side::Corp), before + 1);
    assert_eq!(identity(&game), "gemilang_arena_burning_bright");

    next_action(&mut game, Side::Corp);
    play(&mut game, "hedge_fund");
    assert_eq!(game.view(Side::Corp).own.clicks, 3, "the first is free");
    play(&mut game, "hedge_fund");
    assert_eq!(game.view(Side::Corp).own.clicks, 2);

    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Archives);
    skip_to(&mut game, DecisionKind::Action);
    assert_ne!(identity(&game), front, "only HQ and R&D");
    let events = run(&mut game, ServerId::Hq);
    let more = go_on(&mut game, &[Choice::Continue]);
    let flipped = |event: &Event| {
        matches!(
            event,
            Event::Flipped {
                side: Side::Corp,
                ..
            }
        )
    };
    assert!(events.iter().chain(&more).any(flipped));
    assert_eq!(identity(&game), front);
}

#[test]
fn synapse_global_installs_for_free_when_a_tag_goes() {
    let deck = Deck::new("synapse_global_faster_than_thought").with("palisade", 30);
    let mut game = tagged(deck, &[]);
    next_action(&mut game, Side::Corp);
    let synapse = game.view(Side::Corp).own.identity.id;
    assert!(offers(&game, Choice::Use(synapse)));
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Use(synapse));
    assert_eq!(game.view(Side::Corp).tags, 0);
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    let card = in_hand(&game, Side::Corp, "palisade");
    let events = choose(&mut game, Choice::Install { card, at: HQ });
    let revealed = |event: &Event| matches!(event, Event::Revealed { .. });
    assert!(events.iter().any(revealed));
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(
        credits(&game, Side::Corp),
        before + 2,
        "and it cost nothing"
    );
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Use(synapse)), "there is no tag left");
}

#[test]
fn embedded_reporting_puts_an_operation_on_top() {
    let deck = corp_deck("embedded_reporting", 20).with("hedge_fund", 25);
    let mut game = corp_turn(deck, &["embedded_reporting"]);
    let agenda = score_one(&mut game, "embedded_reporting", 4);
    assert_eq!(on_other(&game, agenda, Counter::Agenda), 2);
    skip_to(&mut game, DecisionKind::Trigger);
    let deck = game.view(Side::Corp).own.deck_size;
    take_trigger(&mut game);
    assert_eq!(kind(&game), Some(DecisionKind::Search));
    let found = game.decision().expect("searching").options[0];
    let events = choose(&mut game, found);
    assert!(events.iter().any(|e| matches!(e, Event::Revealed { .. })));
    assert_eq!(game.view(Side::Corp).own.deck_size, deck);
    let hand = game.view(Side::Corp).own.hand;
    next_action(&mut game, Side::Corp);
    let new = game.view(Side::Corp).own.hand;
    let drawn = new.iter().find(|card| !hand.contains(card));
    assert_eq!(drawn.expect("the mandatory draw").def.id, "hedge_fund");
    assert_eq!(on_other(&game, agenda, Counter::Agenda), 1);
}

#[test]
fn next_big_thing_works_even_when_stolen() {
    let mut game = corp_turn(corp_deck("next_big_thing", 45), &[]);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Action);
    let agenda = game.view(Side::Runner).own.score_area[0].id;
    assert_eq!(on_other(&game, agenda, Counter::Agenda), 1);
    assert!(!offers(&game, Choice::Use(agenda)), "it is the Corp's");
    next_action(&mut game, Side::Corp);
    let hand = hand_size(&game, Side::Corp);
    choose(&mut game, Choice::Use(agenda));
    assert_eq!(hand_size(&game, Side::Corp), hand + 4);
    for _ in 0..2 {
        let card = game.decision().expect("shuffling").options[0];
        choose(&mut game, card);
    }
    choose(&mut game, Choice::Done);
    assert_eq!(hand_size(&game, Side::Corp), hand + 2);
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Use(agenda)), "the counter is spent");
}

#[test]
fn idiosyncresis_moves_money_for_each_advancement() {
    let mut game = corp_turn(corp_deck("idiosyncresis", 45), &[]);
    let asset = install(&mut game, "idiosyncresis", Destination::NewRemote);
    rez(&mut game, asset);
    advance(&mut game, asset, 2);
    next_action(&mut game, Side::Runner);
    skip_to(&mut game, DecisionKind::Trigger);
    let before = [Side::Corp, Side::Runner].map(|side| credits(&game, side));
    take_trigger(&mut game);
    assert!(installed(&game, asset).is_none());
    assert_eq!(credits(&game, Side::Corp), before[0] + 6);
    assert_eq!(credits(&game, Side::Runner), before[1] - 4);
}

#[test]
fn public_access_plaza_tags_whoever_trashes_it_later_on() {
    for (points, tags) in [(0, 0), (3, 1)] {
        let deck = corp_deck("public_access_plaza", 25).with("next_big_thing", 20);
        let needed = ["public_access_plaza", "next_big_thing"];
        let mut game = corp_turn(deck, &needed);
        let asset = install(&mut game, "public_access_plaza", Destination::NewRemote);
        rez(&mut game, asset);
        if points > 0 {
            install(&mut game, "next_big_thing", Destination::NewRemote);
        }
        next_action(&mut game, Side::Runner);
        if points > 0 {
            run(&mut game, ServerId::Remote(2));
            until(&mut game, DecisionKind::Action);
        }
        assert_eq!(game.view(Side::Runner).own.points, points);
        run(&mut game, ServerId::Remote(1));
        until(&mut game, DecisionKind::TrashAccessed);
        choose(&mut game, Choice::TrashAccessed);
        assert_eq!(game.view(Side::Runner).tags, tags);
    }
}

#[test]
fn bigger_picture_tags_or_cashes_in() {
    let mut game = corp_turn(corp_deck("bigger_picture", 45), &[]);
    ready_to_act(&mut game);
    let card = in_hand(&game, Side::Corp, "bigger_picture");
    assert!(!offers(&game, Choice::Play(card)), "nobody is tagged");

    let mut game = tagged(corp_deck("bigger_picture", 30), &["bigger_picture"]);
    next_action(&mut game, Side::Corp);
    play(&mut game, "bigger_picture");
    choose(&mut game, Choice::Option(0));
    assert_eq!(game.view(Side::Corp).tags, 2);
    while hand_has(&game, "bigger_picture").is_none() {
        ready_to_act(&mut game);
        choose(&mut game, Choice::Draw);
    }
    let before = [Side::Corp, Side::Runner].map(|side| credits(&game, side));
    play(&mut game, "bigger_picture");
    choose(&mut game, Choice::Option(1));
    let amounts = vec![Choice::RemoveTags(1), Choice::RemoveTags(2)];
    assert_eq!(game.decision().expect("how many").options, amounts);
    choose(&mut game, Choice::RemoveTags(2));
    let lost = before[1].min(10);
    assert_eq!(credits(&game, Side::Runner), before[1] - lost);
    assert_eq!(credits(&game, Side::Corp), before[0] + lost);
    assert_eq!(game.view(Side::Corp).tags, 0);
}

fn hand_has(game: &Game, card: &str) -> Option<Choice> {
    let hand = game.view(Side::Corp).own.hand;
    let card = hand.iter().find(|held| held.def.id == card)?;
    Some(Choice::Play(card.id))
}

#[test]
fn ip_enforcement_takes_an_agenda_back_for_its_worth_in_tags() {
    // Superconducting Hub is worth 1.
    let deck = corp_deck("ip_enforcement", 15).with("superconducting_hub", 30);
    let needed = ["ip_enforcement", "superconducting_hub"];
    let mut game = corp_turn(deck, &needed);
    install(&mut game, "superconducting_hub", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Remote(1));
    until(&mut game, DecisionKind::Action);
    assert_eq!(game.view(Side::Runner).own.points, 1);
    next_action(&mut game, Side::Corp);
    let card = in_hand(&game, Side::Corp, "ip_enforcement");
    assert!(!offers(&game, Choice::Play(card)), "it takes a tag");

    let deck = corp_deck("ip_enforcement", 15).with("superconducting_hub", 15);
    let needed = ["ip_enforcement", "superconducting_hub"];
    let mut game = tagged(deck, &needed);
    next_action(&mut game, Side::Corp);
    install(&mut game, "superconducting_hub", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    let remote = game.view(Side::Runner).servers.last().expect("one").id;
    run(&mut game, remote);
    until(&mut game, DecisionKind::Action);
    assert_eq!(game.view(Side::Runner).own.points, 1);
    next_action(&mut game, Side::Corp);
    play(&mut game, "ip_enforcement");
    assert_eq!(game.view(Side::Corp).tags, 0);
    let install = game.decision().expect("installing").options[0];
    choose(&mut game, install);
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(game.view(Side::Runner).own.points, 0);
    let servers = game.view(Side::Corp).servers;
    let back = servers.last().expect("a remote").root[0];
    assert_eq!(
        back.card.known.expect("theirs").def.id,
        "superconducting_hub"
    );
    let advanced = on_card(&game, back.card.id, Counter::Advancement);
    assert_eq!(advanced, 0, "the Runner is not tagged any more");
}

#[test]
fn touch_ups_advances_and_looks_through_the_grip() {
    let deck = corp_deck("touch_ups", 20).with("superconducting_hub", 25);
    let mut game = corp_turn(deck, &["touch_ups", "superconducting_hub"]);
    ready_to_act(&mut game);
    let agenda = install(&mut game, "superconducting_hub", Destination::NewRemote);
    play(&mut game, "touch_ups");
    assert_eq!(game.view(Side::Corp).own.clicks, 0);
    choose(&mut game, Choice::Target(agenda));
    assert_eq!(on_card(&game, agenda, Counter::Advancement), 2);
    assert_eq!(kind(&game), Some(DecisionKind::Option));
    assert!(game.view(Side::Corp).revealed.is_empty());
    let grip = hand_size(&game, Side::Runner);
    choose(&mut game, Choice::Option(0));
    assert_eq!(game.view(Side::Corp).revealed.len(), grip);
    for _ in 0..2 {
        let card = game.decision().expect("choosing").options[0];
        choose(&mut game, card);
    }
    assert_eq!(hand_size(&game, Side::Runner), grip - 2);
    assert!(game.view(Side::Corp).revealed.is_empty());
}

#[test]
fn n_pot_lets_the_runner_pay_and_gets_worse() {
    let runner = runner_deck("sure_gamble", 45);
    let (mut game, ice) = facing("n_pot", HQ, runner, &["sure_gamble"]);
    play(&mut game, "sure_gamble");
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    let before = credits(&game, Side::Runner);
    let ability = paid(&game, ice).expect("only the Runner is asked");
    assert_eq!(game.decision().expect("a window").side, Side::Runner);
    choose(&mut game, ability);
    choose(&mut game, Choice::Break(0));
    assert_eq!(credits(&game, Side::Runner), before - 3);
    choose(&mut game, Choice::Pass);
    let run = game.view(Side::Runner).run;
    assert!(run.is_some(), "the others do nothing with no points scored");
}

#[test]
fn doomscroll_hurts_more_with_two_tags() {
    let runner = runner_deck("sure_gamble", 45);
    let (mut game, ice) = facing("doomscroll", HQ, runner, &[]);
    let mut cards = hand_size(&game, Side::Runner);
    for lost in [1, 3] {
        run(&mut game, ServerId::Hq);
        go_on(&mut game, &[Choice::Rez(ice)]);
        let left = hand_size(&game, Side::Runner);
        assert_eq!(left, cards - lost);
        cards = left;
        until(&mut game, DecisionKind::Action);
    }
}

#[test]
fn ip_enforcement_asks_how_many_tags_when_the_agendas_differ() {
    let corp = ["ip_enforcement", "superconducting_hub", "offworld_office"];
    let mut game = common::table(&corp, &["borrowed_goods", "borrowed_goods", "rotary"]);
    install(&mut game, "superconducting_hub", Destination::NewRemote);
    install(&mut game, "offworld_office", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    let console = install(&mut game, "rotary", common::RIG);
    // One tag from Borrowed Goods and one from Rotary.
    install(&mut game, "borrowed_goods", common::RIG);
    common::run_through(&mut game, ServerId::Hq, &[Choice::Trigger(console)]);
    common::next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    for number in [1, 2] {
        common::run_through(&mut game, ServerId::Remote(number), &[Choice::Steal]);
    }
    let points = game.view(Side::Runner).own.points;
    assert_eq!(game.view(Side::Runner).tags, 2);
    next_action(&mut game, Side::Corp);
    play(&mut game, "ip_enforcement");
    assert_eq!(kind(&game), Some(DecisionKind::Tags));
    let most = *game.decision().expect("asked").options.last().expect("one");
    choose(&mut game, most);
    common::through(&mut game, &[]);
    assert_eq!(game.view(Side::Runner).tags, 0);
    assert_eq!(game.view(Side::Runner).own.points, points - 2);
}
