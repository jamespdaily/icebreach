//! The Weyland cards of System Gateway.

mod common;

use common::{
    choose, corp_deck, go_on, in_hand, install, installed, kind, next_action, offers, play,
    ready_to_act, remote, run, runner_deck, started_with, until,
};
use icebreach_engine::{
    Choice, DamageKind, DecisionKind, Destination, Event, Game, ObjectId, ServerId, Side, WinReason,
};

const HQ: Destination = Destination::Server(ServerId::Hq);
const RIG: Destination = Destination::Rig;

/// Advances a card this many times, over as many turns as it takes.
fn advance(game: &mut Game, card: ObjectId, times: usize) {
    let mut left = times;
    while left > 0 {
        ready_to_act(game);
        if kind(game) != Some(DecisionKind::Action) || game.view(Side::Corp).active == Side::Runner
        {
            next_action(game, Side::Runner);
            next_action(game, Side::Corp);
        }
        if offers(game, Choice::Advance(card)) {
            choose(game, Choice::Advance(card));
            left -= 1;
        } else {
            choose(game, Choice::GainCredit);
        }
    }
}

/// Scores as soon as the Corp may.
fn score(game: &mut Game, agenda: ObjectId) -> Vec<Event> {
    while !offers(game, Choice::Score(agenda)) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(game, choice);
    }
    choose(game, Choice::Score(agenda))
}

#[test]
fn above_the_law_may_trash_a_resource() {
    let mut game = started_with(
        corp_deck("above_the_law", 20).with("hedge_fund", 20),
        runner_deck("verbal_plasticity", 30),
        &["above_the_law"],
    );
    let agenda = install(&mut game, "above_the_law", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    let resource = install(&mut game, "verbal_plasticity", RIG);
    next_action(&mut game, Side::Corp);
    advance(&mut game, agenda, 3);
    score(&mut game, agenda);
    let decision = game.decision().expect("it may");
    assert_eq!(decision.kind, DecisionKind::Trigger);
    let trigger = decision.options[0];
    choose(&mut game, trigger);
    choose(&mut game, Choice::Target(resource));
    assert!(installed(&game, resource).is_none());
    assert_eq!(game.view(Side::Corp).own.points, 2);
}

/// A rezzed Clearinghouse at the start of the Corp's turn.
fn clearinghouse(advanced: usize) -> (Game, ObjectId) {
    let mut game = started_with(
        corp_deck("clearinghouse", 20).with("hedge_fund", 20),
        runner_deck("sure_gamble", 30),
        &["clearinghouse"],
    );
    let card = install(&mut game, "clearinghouse", Destination::NewRemote);
    advance(&mut game, card, advanced);
    while kind(&game) != Some(DecisionKind::Trigger) {
        let decision = game.decision().expect("the game goes on");
        let rez = Choice::Rez(card);
        let choice = if decision.options.contains(&rez) {
            rez
        } else {
            decision.options[0]
        };
        choose(&mut game, choice);
    }
    (game, card)
}

#[test]
fn clearinghouse_turns_its_advancements_into_meat_damage() {
    let (mut game, card) = clearinghouse(2);
    let grip = game.view(Side::Runner).own.hand.len();
    let events = choose(&mut game, Choice::Trigger(card));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Damaged {
            kind: DamageKind::Meat,
            amount: 2,
            ..
        }
    )));
    assert_eq!(game.view(Side::Runner).own.hand.len(), grip - 2);
    assert!(installed(&game, card).is_none());
}

#[test]
fn clearinghouse_can_wait_and_can_kill() {
    let (mut game, card) = clearinghouse(6);
    choose(&mut game, Choice::Pass);
    assert!(installed(&game, card).is_some());
    while kind(&game) != Some(DecisionKind::Trigger) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    choose(&mut game, Choice::Trigger(card));
    let outcome = game.outcome().expect("6 damage, 5 cards");
    assert_eq!(outcome.reason, WinReason::Flatlined);
}

/// The Runner meets a rezzed Ballista with this in their rig.
fn ballista() -> (Game, ObjectId) {
    let mut game = started_with(
        corp_deck("ballista", 20).with("hedge_fund", 20),
        runner_deck("leech", 30),
        &["ballista", "hedge_fund"],
    );
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "ballista", HQ);
    next_action(&mut game, Side::Runner);
    let program = install(&mut game, "leech", RIG);
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(ice)]);
    until(&mut game, DecisionKind::Option);
    (game, program)
}

#[test]
fn ballista_trashes_a_program_or_ends_the_run() {
    let (mut game, program) = ballista();
    choose(&mut game, Choice::Option(0));
    choose(&mut game, Choice::Target(program));
    assert!(installed(&game, program).is_none());
    assert!(game.view(Side::Runner).run.is_some(), "the run goes on");

    let (mut game, program) = ballista();
    choose(&mut game, Choice::Option(1));
    assert!(installed(&game, program).is_some());
    assert!(game.view(Side::Runner).run.is_none());
}

#[test]
fn pharos_grows_with_three_advancements_and_tags() {
    let mut game = started_with(
        corp_deck("pharos", 20).with("hedge_fund", 20),
        runner_deck("sure_gamble", 30),
        &["pharos", "hedge_fund"],
    );
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "pharos", HQ);
    // It can be advanced while it is face down [1.18.3].
    advance(&mut game, ice, 2);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    let strength = |game: &Game| installed(game, ice).expect("here").strength;
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    let events = choose(&mut game, Choice::Rez(ice));
    assert_eq!(strength(&game), Some(5));
    assert!(events.contains(&Event::TagsTaken { amount: 1 }));
    assert!(game.view(Side::Runner).run.is_none());
    next_action(&mut game, Side::Corp);
    advance(&mut game, ice, 1);
    assert_eq!(strength(&game), Some(10));
}

#[test]
fn retribution_waits_for_a_tag() {
    let mut game = started_with(
        corp_deck("retribution", 20).with("ping", 20),
        runner_deck("pennyshaver", 30),
        &["retribution", "ping"],
    );
    let ping = install(&mut game, "ping", HQ);
    let card = in_hand(&game, Side::Corp, "retribution");
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Play(card)));
    next_action(&mut game, Side::Runner);
    let console = install(&mut game, "pennyshaver", RIG);
    run(&mut game, ServerId::Hq);
    go_on(
        &mut game,
        &[Choice::Rez(ping), Choice::Continue, Choice::Pass],
    );
    next_action(&mut game, Side::Corp);
    play(&mut game, "retribution");
    choose(&mut game, Choice::Target(console));
    assert!(installed(&game, console).is_none());
}

/// Malapert Data Vault, rezzed, beside an agenda about to be scored.
fn vault() -> (Game, ObjectId) {
    let mut game = started_with(
        corp_deck("malapert_data_vault", 14)
            .with("superconducting_hub", 14)
            .with("hedge_fund", 12),
        runner_deck("sure_gamble", 30),
        &["malapert_data_vault", "superconducting_hub"],
    );
    let vault = install(&mut game, "malapert_data_vault", Destination::NewRemote);
    let agenda = install(&mut game, "superconducting_hub", remote(1));
    while !offers(&game, Choice::Rez(vault)) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    choose(&mut game, Choice::Rez(vault));
    next_action(&mut game, Side::Corp);
    advance(&mut game, agenda, 3);
    score(&mut game, agenda);
    assert!(offers(&game, Choice::Trigger(vault)));
    choose(&mut game, Choice::Trigger(vault));
    assert_eq!(kind(&game), Some(DecisionKind::Search));
    (game, vault)
}

#[test]
fn malapert_data_vault_finds_a_card_and_shows_it() {
    let (mut game, _) = vault();
    let before = game.view(Side::Corp).own;
    assert_eq!(before.searching.len(), before.deck_size);
    let options = &game.decision().expect("a card to find").options;
    let agendas = before
        .searching
        .iter()
        .filter(|card| card.def.id == "superconducting_hub");
    let mut agendas = agendas.map(|card| Choice::Target(card.id));
    assert!(agendas.all(|agenda| !options.contains(&agenda)));
    let wanted = before
        .searching
        .iter()
        .find(|card| card.def.id == "hedge_fund")
        .expect("one is left");
    let events = choose(&mut game, Choice::Target(wanted.id));
    let shuffled = events
        .iter()
        .position(|e| matches!(e, Event::Shuffled { .. }));
    let found = events.iter().position(
        |e| matches!(e.seen_by(Side::Runner), Event::Found { card, .. } if card.def.id == "hedge_fund"),
    );
    assert!(shuffled.is_some() && shuffled < found);
    let after = game.view(Side::Corp).own;
    assert_eq!(after.hand.len(), before.hand.len() + 1);
    assert_eq!(after.deck_size, before.deck_size - 1);
    assert!(after.searching.is_empty());
}

/// [8.7.2e, 8.7.3]
#[test]
fn a_search_may_find_nothing_and_still_shuffles() {
    let (mut game, _) = vault();
    let before = game.view(Side::Corp).own;
    let events = choose(&mut game, Choice::Pass);
    assert!(events.contains(&Event::Shuffled { side: Side::Corp }));
    let after = game.view(Side::Corp).own;
    assert_eq!(after.deck_size, before.deck_size);
    assert!(after.searching.is_empty());
}

#[test]
fn bumi_may_trash_a_trojan_when_it_is_rezzed_in_a_run() {
    let mut game = started_with(
        corp_deck("bumi_1_0", 20).with("hedge_fund", 20),
        runner_deck("botulus", 30),
        &["bumi_1_0"],
    );
    let ice = install(&mut game, "bumi_1_0", HQ);
    next_action(&mut game, Side::Runner);
    let trojan = install(&mut game, "botulus", Destination::On(ice));
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    choose(&mut game, Choice::Trigger(ice));
    choose(&mut game, Choice::Target(trojan));
    assert!(installed(&game, trojan).is_none());
}
