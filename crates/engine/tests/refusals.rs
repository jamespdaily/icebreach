//! What a player is told when they try something the rules do not allow.

mod common;

use common::{
    advance, choose, corp_deck, face, facing, in_hand, install, offers, pass_to, ready_to_act,
    runner_deck, started_with,
};
use icebreach_engine::{Choice, Destination, IceKind, Refusal, ServerId, Side};

const NEW: Destination = Destination::NewRemote;

#[test]
fn an_action_waits_for_its_players_turn() {
    let corp = corp_deck("hedge_fund", 30);
    let mut game = started_with(corp, runner_deck("sure_gamble", 30), &[]);
    let hedge_fund = in_hand(&game, Side::Corp, "hedge_fund");
    let sure_gamble = in_hand(&game, Side::Runner, "sure_gamble");
    let not_yet = [Refusal::NotYourTurn];
    assert_eq!(game.refusals(Side::Corp, hedge_fund), []);
    assert_eq!(game.refusals(Side::Runner, sure_gamble), not_yet);
    assert_eq!(game.no_run_on(ServerId::Hq), Some(Refusal::NotYourTurn));
    pass_to(&mut game, Side::Runner);
    let hedge_fund = in_hand(&game, Side::Corp, "hedge_fund");
    assert_eq!(game.refusals(Side::Corp, hedge_fund), not_yet);
    assert_eq!(game.refusals(Side::Runner, sure_gamble), []);
    assert_eq!(game.no_run_on(ServerId::Hq), None);
}

#[test]
fn a_card_costs_more_than_there_is() {
    let runner = runner_deck("sure_gamble", 20).with("cleaver", 20);
    let needed = ["sure_gamble", "cleaver"];
    let mut game = started_with(corp_deck("hedge_fund", 30), runner, &needed);
    pass_to(&mut game, Side::Runner);
    install(&mut game, "cleaver", Destination::Rig);
    let sure_gamble = in_hand(&game, Side::Runner, "sure_gamble");
    let refusals = game.refusals(Side::Runner, sure_gamble);
    assert_eq!(refusals, [Refusal::Credits { needs: 5, has: 2 }]);
}

#[test]
fn an_action_costs_its_click_on_top_of_others() {
    let runner = runner_deck("rent_rioters", 40);
    let mut game = started_with(corp_deck("hedge_fund", 30), runner, &["rent_rioters"]);
    pass_to(&mut game, Side::Runner);
    let rioters = install(&mut game, "rent_rioters", Destination::Rig);
    for has in [2, 1] {
        ready_to_act(&mut game);
        choose(&mut game, Choice::GainCredit);
        ready_to_act(&mut game);
        let refusals = game.refusals(Side::Runner, rioters);
        assert_eq!(refusals, [Refusal::Clicks { needs: 3, has }]);
    }
}

#[test]
fn an_agenda_needs_more_advancement_counters() {
    let runner = runner_deck("sure_gamble", 30);
    let needed = ["offworld_office"];
    let mut game = started_with(corp_deck("offworld_office", 30), runner, &needed);
    let agenda = install(&mut game, "offworld_office", NEW);
    let missing = |has| [Refusal::Advancements { needs: 4, has }];
    assert_eq!(game.refusals(Side::Corp, agenda), missing(0));
    choose(&mut game, Choice::Advance(agenda));
    assert_eq!(game.refusals(Side::Corp, agenda), missing(1));
    // The Runner is told nothing that would give it away.
    assert_eq!(game.refusals(Side::Runner, agenda), []);
    advance(&mut game, agenda, 3);
    assert!(offers(&game, Choice::Score(agenda)));
    // It could still be advanced, but not before the next action.
    assert_eq!(game.refusals(Side::Corp, agenda), [Refusal::NotNow]);
}

#[test]
fn a_resource_is_trashed_only_while_the_runner_is_tagged() {
    let runner = runner_deck("smartware_distributor", 30);
    let needed = ["smartware_distributor"];
    let mut game = started_with(corp_deck("hedge_fund", 30), runner, &needed);
    pass_to(&mut game, Side::Runner);
    let resource = install(&mut game, "smartware_distributor", Destination::Rig);
    pass_to(&mut game, Side::Corp);
    let refusals = game.refusals(Side::Corp, resource);
    assert_eq!(refusals, [Refusal::NotTagged]);
}

#[test]
fn an_icebreaker_breaks_the_right_ice_if_it_is_strong_enough() {
    for (breaker, why) in [
        ("unity", Refusal::WrongIce(IceKind::CodeGate)),
        ("cleaver", Refusal::Weak { needs: 4, has: 3 }),
    ] {
        let (mut game, ice) = facing("palisade", NEW, runner_deck(breaker, 40), &[breaker]);
        let breaker = install(&mut game, breaker, Destination::Rig);
        let refusals = game.refusals(Side::Runner, breaker);
        assert!(refusals.iter().all(|it| *it == Refusal::NoEncounter));
        face(&mut game, ServerId::Remote(1), ice);
        assert_eq!(game.refusals(Side::Runner, breaker)[0], why);
    }
}
