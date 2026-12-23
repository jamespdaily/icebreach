//! Tags and core damage: how the Runner takes them, and what each side can do
//! about them after.

mod common;

use common::{
    choose, corp_deck, go_on, install, next_action, offers, play, run, runner_deck, started_with,
    until,
};
use icebreach_engine::{
    Choice, DamageKind, DecisionKind, Destination, Event, Game, ObjectId, ServerId, Side, WinReason,
};

const RD: Destination = Destination::Server(ServerId::Rd);

/// The Runner's first turn, with this ice in front of R&D.
fn against(ice: &str, runner: &str) -> (Game, ObjectId) {
    let mut game = started_with(
        corp_deck("hedge_fund", 10).with(ice, 30),
        runner_deck(runner, 30).with("sure_gamble", 5),
        &["hedge_fund", ice, runner],
    );
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, RD);
    next_action(&mut game, Side::Runner);
    (game, ice)
}

/// Runs R&D, has the ice rezzed, and lets it do its worst.
fn run_into(game: &mut Game, ice: ObjectId) -> Vec<Event> {
    let mut events = run(game, ServerId::Rd);
    let worst = [
        Choice::Rez(ice),
        Choice::Continue,
        Choice::Pass,
        Choice::Done,
    ];
    events.extend(go_on(game, &worst));
    events
}

fn tagged() -> Game {
    let (mut game, ping) = against("ping", "smartware_distributor");
    install(&mut game, "smartware_distributor", Destination::Rig);
    run_into(&mut game, ping);
    assert_eq!(game.view(Side::Runner).tags, 1);
    game
}

#[test]
fn ping_tags_the_runner_only_when_rezzed_and_both_players_see_it() {
    let (mut game, ping) = against("ping", "sure_gamble");
    let events = run_into(&mut game, ping);
    assert!(events.contains(&Event::TagsTaken { amount: 1 }));
    run_into(&mut game, ping);
    for side in [Side::Corp, Side::Runner] {
        assert_eq!(game.view(side).tags, 1);
    }
}

/// [10.5.4]
#[test]
fn removing_a_tag_costs_a_click_and_2_credits() {
    let mut game = tagged();
    let before = game.view(Side::Runner).own;
    choose(&mut game, Choice::RemoveTag);
    let view = game.view(Side::Runner);
    assert_eq!(view.tags, 0);
    assert_eq!(view.own.clicks, before.clicks - 1);
    assert_eq!(view.own.credits, before.credits - 2);
    assert!(!offers(&game, Choice::RemoveTag));
    // Nothing was revealed, so it can be taken back.
    assert!(game.undo(Side::Runner));
    assert_eq!(game.view(Side::Runner).tags, 1);
}

/// Cleaver at 3 and
/// Docklands Pass at 2 use up the starting 5.
#[test]
fn a_runner_who_cannot_pay_is_not_offered_it() {
    let mut game = started_with(
        corp_deck("ping", 40),
        runner_deck("cleaver", 15).with("docklands_pass", 15),
        &["ping", "cleaver", "docklands_pass"],
    );
    let ping = install(&mut game, "ping", RD);
    next_action(&mut game, Side::Runner);
    install(&mut game, "cleaver", Destination::Rig);
    install(&mut game, "docklands_pass", Destination::Rig);
    run_into(&mut game, ping);
    let view = game.view(Side::Runner);
    assert_eq!((view.tags, view.own.credits), (1, 0));
    assert!(!offers(&game, Choice::RemoveTag));
}

/// [10.5.3]
#[test]
fn the_corp_can_trash_a_resource_of_a_tagged_runner() {
    let mut game = tagged();
    let resource = game.view(Side::Corp).rig[0].card.id;
    next_action(&mut game, Side::Corp);
    let before = game.view(Side::Corp).own;
    choose(&mut game, Choice::TrashResource(resource));
    let view = game.view(Side::Corp);
    assert!(view.rig.is_empty());
    assert_eq!(view.own.clicks, before.clicks - 1);
    assert_eq!(view.own.credits, before.credits - 2);
    assert_eq!(view.tags, 1);
}

#[test]
fn a_resource_is_safe_once_the_tag_is_gone() {
    let mut game = tagged();
    choose(&mut game, Choice::RemoveTag);
    let resource = game.view(Side::Corp).rig[0].card.id;
    next_action(&mut game, Side::Corp);
    assert!(!offers(&game, Choice::TrashResource(resource)));
}

/// [10.4.2b]
#[test]
fn core_damage_trashes_a_card_and_lowers_the_hand_size_for_good() {
    let (mut game, bumi) = against("bumi_1_0", "sure_gamble");
    let events = run_into(&mut game, bumi);
    let damage = |event: &Event| matches!(event, Event::Damaged { kind: DamageKind::Core, amount: 1, cards } if cards.len() == 1);
    assert_eq!(events.iter().filter(|event| damage(event)).count(), 1);
    let view = game.view(Side::Runner);
    assert_eq!((view.own.hand.len(), view.core_damage), (4, 1));
    assert_eq!(view.own.maximum_hand_size, 4);

    // The three clicks left draw three cards, so three must go.
    for _ in 0..3 {
        choose(&mut game, Choice::Draw);
    }
    choose(&mut game, Choice::EndTurn);
    until(&mut game, DecisionKind::Discard);
    while common::kind(&game) == Some(DecisionKind::Discard) {
        let first = game.decision().expect("a discard").options[0];
        choose(&mut game, first);
    }
    assert_eq!(game.view(Side::Runner).own.hand.len(), 4);
    // Net damage leaves the hand size alone; the Corp's never changes.
    assert_eq!(game.view(Side::Corp).own.maximum_hand_size, 5);
}

/// [1.7.2b, 5.5.4a]: 0 is survivable, below 0 is not.
#[test]
fn a_hand_size_below_zero_flatlines_the_runner_when_they_discard() {
    let (mut game, bumi) = against("bumi_1_0", "sure_gamble");
    let mut taken = 0;
    while game.outcome().is_none() {
        // Draw first, so that no single point of damage is more than the grip.
        if game.view(Side::Runner).own.hand.is_empty() {
            choose(&mut game, Choice::Draw);
        } else {
            run_into(&mut game, bumi);
            taken += 1;
        }
        assert!(taken <= 6, "still alive after {taken} core damage");
        if taken == 6 {
            assert!(game.outcome().is_none(), "damage alone did not do it");
        }
        while offers(&game, Choice::EndTurn) {
            assert_eq!(game.view(Side::Runner).own.maximum_hand_size, 5 - taken);
            choose(&mut game, Choice::EndTurn);
            if game.outcome().is_none() {
                next_action(&mut game, Side::Runner);
            }
        }
    }
    let outcome = game.outcome().expect("the game is over");
    assert_eq!(
        (outcome.winner, outcome.reason, taken),
        (Side::Corp, WinReason::Flatlined, 6)
    );
}

#[test]
fn bumi_trashes_a_program_of_the_corps_choice() {
    let (mut game, bumi) = against("bumi_1_0", "mayfly");
    let mayfly = install(&mut game, "mayfly", Destination::Rig);
    run(&mut game, ServerId::Rd);
    let worst = [Choice::Rez(bumi), Choice::Continue, Choice::Pass];
    go_on(&mut game, &worst);
    let decision = game.decision().expect("the Corp picks a program");
    assert_eq!(
        (decision.side, decision.kind),
        (Side::Corp, DecisionKind::Target)
    );
    assert_eq!(decision.options, [Choice::Target(mayfly)]);
    choose(&mut game, Choice::Target(mayfly));
    assert!(game.view(Side::Runner).rig.is_empty());
}

/// Ping tags only during a run on its own server.
#[test]
fn ping_rezzed_by_an_agenda_on_another_server_gives_no_tag() {
    let mut game = started_with(
        corp_deck("send_a_message", 20).with("ping", 20),
        runner_deck("sure_gamble", 30),
        &["send_a_message", "ping"],
    );
    install(&mut game, "send_a_message", Destination::NewRemote);
    let ping = install(&mut game, "ping", RD);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Remote(1));
    go_on(&mut game, &[Choice::Continue]);
    let use_it = game.decision().expect("the Corp may use it").options[0];
    choose(&mut game, use_it);
    let events = choose(&mut game, Choice::Target(ping));
    let rezzed = |event: &Event| matches!(event, Event::Rezzed { card } if card.id == ping);
    assert!(events.iter().any(rezzed));
    assert_eq!(game.view(Side::Runner).tags, 0);
}
