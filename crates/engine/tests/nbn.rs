//! The NBN cards of System Gateway, and the neutral Orbital Superiority.

mod common;

use common::{
    HQ, advance, choose, corp_deck, credits, facing, go_on, install, installed, kind, next_action,
    offers, paid, play, ready_to_act, run, runner_deck, score, started_with, until,
};
use icebreach_engine::{
    Choice, Cost, DamageKind, DecisionKind, Deck, Destination, Event, Game, ServerId, Side,
};

const REALITY_PLUS: &str = "nbn_reality_plus";

/// The Corp's second turn, after the Runner made a run or did not.
fn after_a_run(corp: Deck, needed: &[&str], ran: bool) -> Game {
    let mut game = started_with(corp, runner_deck("sure_gamble", 40), needed);
    next_action(&mut game, Side::Runner);
    if ran {
        run(&mut game, ServerId::Archives);
        until(&mut game, DecisionKind::Action);
    }
    next_action(&mut game, Side::Corp);
    game
}

fn playable(game: &Game, id: &str) -> bool {
    let hand = game.view(Side::Corp).own.hand;
    let mut copies = hand.iter().filter(|card| card.def.id == id);
    copies.any(|card| offers(game, Choice::Play(card.id)))
}

#[test]
fn public_trail_needs_a_successful_run_and_tags_unless_paid() {
    let deck = || corp_deck("public_trail", 40);
    let mut game = after_a_run(deck(), &[], false);
    ready_to_act(&mut game);
    assert!(!playable(&game, "public_trail"));
    let mut game = after_a_run(deck(), &[], true);
    ready_to_act(&mut game);
    let rich = credits(&game, Side::Runner) >= 8;
    play(&mut game, "public_trail");
    if rich {
        assert_eq!(kind(&game), Some(DecisionKind::Pay));
        choose(&mut game, Choice::Pay(Cost::Credits(8)));
    }
    assert_eq!(game.view(Side::Corp).tags, u32::from(!rich));
}

#[test]
fn reality_plus_gains_or_draws_for_the_first_tag_each_turn() {
    for (option, gained, drawn) in [(0, 2, 0), (1, 0, 2)] {
        let deck = Deck::new(REALITY_PLUS).with("public_trail", 40);
        let mut game = after_a_run(deck, &[], true);
        choose(&mut game, Choice::GainCredit);
        choose(&mut game, Choice::GainCredit);
        ready_to_act(&mut game);
        let before = game.view(Side::Corp).own;
        play(&mut game, "public_trail");
        go_on(&mut game, &[Choice::Pass]);
        assert_eq!(kind(&game), Some(DecisionKind::Option));
        choose(&mut game, Choice::Option(option));
        let after = game.view(Side::Corp).own;
        assert_eq!(after.credits, before.credits - 4 + gained);
        assert_eq!(after.hand.len(), before.hand.len() - 1 + drawn);
    }
}

#[test]
fn tomorrows_headline_tags_whoever_takes_it() {
    let agenda = "tomorrows_headline";
    // Stolen...
    let mut game = started_with(corp_deck(agenda, 40), runner_deck("sure_gamble", 40), &[]);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Action);
    assert_eq!(game.view(Side::Runner).own.points, 2);
    assert_eq!(game.view(Side::Runner).tags, 1);
    // ...or scored.
    let mut game = started_with(corp_deck(agenda, 40), runner_deck("sure_gamble", 40), &[]);
    let card = install(&mut game, agenda, Destination::NewRemote);
    advance(&mut game, card, 3);
    score(&mut game, card);
    assert_eq!(game.view(Side::Runner).tags, 1);
}

#[test]
fn spin_doctor_draws_then_leaves_the_game_to_save_cards_from_archives() {
    let mut game = started_with(
        corp_deck("spin_doctor", 20).with("hedge_fund", 20),
        runner_deck("sure_gamble", 40),
        &["spin_doctor", "hedge_fund"],
    );
    play(&mut game, "hedge_fund");
    let spin = install(&mut game, "spin_doctor", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    let hand = game.view(Side::Corp).own.hand.len();
    run(&mut game, ServerId::Archives);
    choose(&mut game, Choice::Rez(spin));
    assert_eq!(game.view(Side::Corp).own.hand.len(), hand + 2);
    let ability = paid(&game, spin).expect("in the same window");
    let before = game.view(Side::Corp).own;
    choose(&mut game, ability);
    choose(&mut game, Choice::Target(before.discard[0].id));
    go_on(&mut game, &[Choice::Done]);
    let after = game.view(Side::Corp).own;
    assert!(installed(&game, spin).is_none());
    assert_eq!(after.removed.len(), 1);
    assert_eq!(after.discard.len(), before.discard.len() - 1);
    assert_eq!(after.deck_size, before.deck_size + 1);
}

#[test]
fn funhouse_takes_a_tag_or_ends_the_run() {
    for takes in [false, true] {
        let (mut game, ice) = facing("funhouse", HQ, runner_deck("sure_gamble", 40), &[]);
        run(&mut game, ServerId::Hq);
        go_on(&mut game, &[Choice::Rez(ice)]);
        until(&mut game, DecisionKind::Pay);
        if !takes {
            choose(&mut game, Choice::Pass);
            assert!(game.view(Side::Runner).run.is_none());
            assert_eq!(game.view(Side::Runner).tags, 0);
            continue;
        }
        choose(&mut game, Choice::Pay(Cost::TakeTags(1)));
        assert_eq!(game.view(Side::Runner).tags, 1);
        until(&mut game, DecisionKind::Pay);
        // The subroutine: 4 credits or another tag.
        let before = credits(&game, Side::Runner);
        choose(&mut game, Choice::Pay(Cost::Credits(4)));
        assert_eq!(credits(&game, Side::Runner), before - 4);
        assert_eq!(game.view(Side::Runner).tags, 1);
        assert!(game.view(Side::Runner).run.is_some());
    }
}

#[test]
fn predictive_planogram_does_both_only_to_a_tagged_runner() {
    let deck = corp_deck("predictive_planogram", 30).with("public_trail", 10);
    let mut game = after_a_run(deck, &["predictive_planogram", "public_trail"], true);
    ready_to_act(&mut game);
    play(&mut game, "predictive_planogram");
    assert!(!offers(&game, Choice::Option(2)));
    choose(&mut game, Choice::Option(0));
    play(&mut game, "public_trail");
    go_on(&mut game, &[Choice::Pass]);
    assert_eq!(game.view(Side::Corp).tags, 1);
    let deck_size = |game: &Game| game.view(Side::Corp).own.deck_size;
    let more = game.view(Side::Corp).own.hand;
    let more = more
        .iter()
        .any(|card| card.def.id == "predictive_planogram");
    assert!(more, "a deck of mostly these");
    let before = (credits(&game, Side::Corp), deck_size(&game));
    play(&mut game, "predictive_planogram");
    choose(&mut game, Choice::Option(2));
    let after = (credits(&game, Side::Corp), deck_size(&game));
    assert_eq!(after, (before.0 + 3, before.1 - 3));
}

/// [9.12.5]
#[test]
fn amaze_amusements_tags_a_thief_even_after_it_was_trashed() {
    for trashes in [false, true] {
        let mut game = started_with(
            corp_deck("amaze_amusements", 20).with("offworld_office", 20),
            runner_deck("sure_gamble", 40),
            &["amaze_amusements", "offworld_office"],
        );
        let amaze = install(&mut game, "amaze_amusements", Destination::NewRemote);
        let server = Destination::Server(ServerId::Remote(1));
        let agenda = install(&mut game, "offworld_office", server);
        next_action(&mut game, Side::Runner);
        run(&mut game, ServerId::Remote(1));
        choose(&mut game, Choice::Rez(amaze));
        until(&mut game, DecisionKind::Access);
        let access = |game: &Game, id| {
            let options = &game.decision().expect("accessing").options;
            let wanted = |c: &&Choice| format!("{c:?}").contains(&format!("{id:?}"));
            *options.iter().find(wanted).expect("it is in the server")
        };
        let first = access(&game, amaze);
        choose(&mut game, first);
        let choice = if trashes {
            Choice::TrashAccessed
        } else {
            Choice::Pass
        };
        choose(&mut game, choice);
        if kind(&game) == Some(DecisionKind::Access) {
            let next = access(&game, agenda);
            choose(&mut game, next);
        }
        until(&mut game, DecisionKind::Action);
        assert_eq!(game.view(Side::Runner).own.points, 2);
        assert_eq!(installed(&game, amaze).is_none(), trashes);
        assert_eq!(game.view(Side::Runner).tags, 2);
    }
}

#[test]
fn orbital_superiority_tags_first_and_hurts_a_tagged_runner() {
    let agenda = "orbital_superiority";
    for tagged in [false, true] {
        let mut game = started_with(
            corp_deck(agenda, 20).with("public_trail", 20),
            runner_deck("sure_gamble", 40),
            &[agenda, "public_trail"],
        );
        let card = install(&mut game, agenda, Destination::NewRemote);
        next_action(&mut game, Side::Runner);
        run(&mut game, ServerId::Archives);
        until(&mut game, DecisionKind::Action);
        next_action(&mut game, Side::Corp);
        if tagged {
            play(&mut game, "public_trail");
            go_on(&mut game, &[Choice::Pass]);
        }
        advance(&mut game, card, 4);
        let events = score(&mut game, card);
        let hurt = |e: &Event| {
            matches!(
                e,
                Event::Damaged {
                    kind: DamageKind::Meat,
                    amount: 4,
                    ..
                }
            )
        };
        assert_eq!(events.iter().any(hurt), tagged);
        let tags = game.view(Side::Corp).tags;
        assert_eq!(tags, 1);
    }
}
