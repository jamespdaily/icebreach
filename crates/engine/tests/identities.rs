//! What the players' identities do.

mod common;

use common::{
    choose, corp_deck, install, next_action, ready_to_act, run, runner_deck, started_with, until,
};
use icebreach_engine::{Choice, DecisionKind, Deck, Destination, Game, ServerId, Side};

const WEYLAND: &str = "weyland_consortium_built_to_last";
const LOUP: &str = "rene_loup_arcemont_party_animal";

#[test]
fn built_to_last_pays_only_for_a_card_with_no_advancement_counters() {
    let agenda = "offworld_office";
    let mut game = started_with(
        Deck::new(WEYLAND).with(agenda, 20).with("hedge_fund", 20),
        runner_deck("sure_gamble", 30),
        &[agenda],
    );
    let agenda = install(&mut game, agenda, Destination::NewRemote);
    ready_to_act(&mut game);
    let credits = |game: &Game| game.view(Side::Corp).own.credits;
    let before = credits(&game);
    choose(&mut game, Choice::Advance(agenda));
    ready_to_act(&mut game);
    assert_eq!(credits(&game), before + 1, "paid 1, gained 2");
    choose(&mut game, Choice::Advance(agenda));
    assert_eq!(credits(&game), before, "the second time only costs 1");
}

#[test]
fn loup_gains_a_credit_and_a_card_for_the_first_trash_each_turn() {
    let asset = "regolith_mining_license";
    let mut game = started_with(
        corp_deck(asset, 40),
        Deck::new(LOUP).with("verbal_plasticity", 40),
        &[asset],
    );
    next_action(&mut game, Side::Runner);
    let mut run_and_trash = || {
        run(&mut game, ServerId::Hq);
        until(&mut game, DecisionKind::TrashAccessed);
        choose(&mut game, Choice::TrashAccessed);
        ready_to_act(&mut game);
        let own = game.view(Side::Runner).own;
        (own.credits, own.hand.len())
    };
    assert_eq!(run_and_trash(), (3, 6), "5 credits, less 3, plus 1");
    assert_eq!(run_and_trash(), (0, 6), "nothing the second time");
}
