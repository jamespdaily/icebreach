//! The Haas-Bioroid cards of System Gateway.

mod common;

use common::{
    HQ, advance, choose, corp_deck, facing, go_on, in_hand, install, installed, kind, meet,
    next_action, offers, paid, play, ready_to_act, remote, run, runner_deck, score, started_with,
    until,
};
use icebreach_engine::{
    Choice, DecisionKind, Deck, Destination, Event, Game, ObjectId, ServerId, Side,
};

const PRECISION_DESIGN: &str = "haas_bioroid_precision_design";
const LUMINAL: &str = "luminal_transubstantiation";

/// Puts two copies of an agenda in remote servers, ready to score this turn,
/// and scores one.
fn score_one_of_two(corp: Deck, agenda: &str, advancements: usize) -> (Game, usize) {
    let mut game = started_with(corp, runner_deck("sure_gamble", 40), &[agenda, agenda]);
    let first = install(&mut game, agenda, Destination::NewRemote);
    let second = install(&mut game, agenda, Destination::NewRemote);
    advance(&mut game, second, advancements);
    advance(&mut game, first, advancements - 1);
    // Leave the last advancement for a fresh turn.
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    choose(&mut game, Choice::Advance(first));
    score(&mut game, first);
    while kind(&game) == Some(DecisionKind::Trigger) {
        choose(&mut game, Choice::Pass);
    }
    let offered = usize::from(offers(&game, Choice::Score(second)));
    (game, offered)
}

#[test]
fn precision_design_holds_6_and_takes_a_card_back_on_scoring() {
    let mut game = started_with(
        Deck::new(PRECISION_DESIGN)
            .with("offworld_office", 20)
            .with("hedge_fund", 20),
        runner_deck("sure_gamble", 40),
        &["offworld_office", "hedge_fund"],
    );
    assert_eq!(game.view(Side::Corp).own.maximum_hand_size, 6);
    play(&mut game, "hedge_fund");
    let agenda = install(&mut game, "offworld_office", Destination::NewRemote);
    advance(&mut game, agenda, 4);
    score(&mut game, agenda);
    let mut returned = Vec::new();
    while kind(&game) == Some(DecisionKind::Trigger) || kind(&game) == Some(DecisionKind::Target) {
        let first = game.decision().expect("asked").options[0];
        returned.extend(choose(&mut game, first));
    }
    let back = |e: &Event| matches!(e, Event::Returned { .. });
    assert!(returned.iter().any(back), "{returned:?}");
}

#[test]
fn luminal_gives_3_clicks_and_stops_more_scoring_that_turn() {
    let (game, offered) = score_one_of_two(corp_deck(LUMINAL, 40), LUMINAL, 3);
    assert_eq!(game.view(Side::Corp).own.clicks, 2 + 3);
    assert_eq!(offered, 0);
    // Any other agenda leaves the way open.
    let agenda = "superconducting_hub";
    let (_, offered) = score_one_of_two(corp_deck(agenda, 40), agenda, 3);
    assert_eq!(offered, 1);
}

/// At the encounter with a rezzed Ansel on HQ. The Runner has one resource.
fn meet_ansel() -> (Game, ObjectId) {
    let (mut game, ansel) = facing(
        "ansel_1_0",
        HQ,
        runner_deck("verbal_plasticity", 40),
        &["verbal_plasticity"],
    );
    install(&mut game, "verbal_plasticity", Destination::Rig);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ansel);
    (game, ansel)
}

#[test]
fn ansel_trashes_installs_and_guards_what_is_accessed() {
    let (mut game, ansel) = meet_ansel();
    choose(&mut game, Choice::Pass);
    let resource = game.view(Side::Runner).rig[0].card.id;
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    choose(&mut game, Choice::Target(resource));
    assert!(installed(&game, resource).is_none());
    let decision = game.decision().expect("the Corp may install");
    assert_eq!(
        (decision.side, decision.kind),
        (Side::Corp, DecisionKind::Install)
    );
    // The new ice goes outside Ansel, so this run does not meet it.
    let card = in_hand(&game, Side::Corp, "ansel_1_0");
    if offers(&game, Choice::Install { card, at: HQ }) {
        choose(&mut game, Choice::Install { card, at: HQ });
    } else {
        choose(&mut game, Choice::Pass);
    }
    assert!(installed(&game, ansel).is_some());
    go_on(&mut game, &[Choice::Done]);
    let events = until(&mut game, DecisionKind::Action);
    let seen = |e: &Event| matches!(e, Event::Accessed { .. });
    assert!(events.iter().any(seen), "the run goes on: {events:?}");
}

#[test]
fn nothing_can_be_stolen_or_trashed_after_ansel() {
    for broken in [false, true] {
        let mut game = started_with(
            corp_deck("ansel_1_0", 20)
                .with("offworld_office", 20)
                .with("hedge_fund", 5),
            runner_deck("sure_gamble", 40),
            &["ansel_1_0", "hedge_fund", "offworld_office"],
        );
        play(&mut game, "hedge_fund");
        let ansel = install(&mut game, "ansel_1_0", Destination::NewRemote);
        install(&mut game, "offworld_office", remote(1));
        next_action(&mut game, Side::Runner);
        run(&mut game, ServerId::Remote(1));
        meet(&mut game, ansel);
        if broken {
            // Losing a click breaks one; it is the last that matters here.
            let ability = paid(&game, ansel).expect("a click will do");
            choose(&mut game, ability);
            choose(&mut game, Choice::Break(2));
        }
        let mut events = go_on(&mut game, &[Choice::Continue, Choice::Pass]);
        events.extend(until(&mut game, DecisionKind::Action));
        let stolen = events.iter().any(|e| matches!(e, Event::Stolen { .. }));
        let agenda = events
            .iter()
            .any(|e| matches!(e, Event::Accessed { card, .. } if card.known.is_some_and(|card| card.def.id == "offworld_office")));
        assert!(agenda, "the only card there");
        assert_eq!(stolen, broken);
    }
}

#[test]
fn sprint_draws_3_and_puts_2_back() {
    let mut game = started_with(corp_deck("sprint", 40), runner_deck("sure_gamble", 40), &[]);
    ready_to_act(&mut game);
    let before = game.view(Side::Corp).own;
    play(&mut game, "sprint");
    for _ in 0..2 {
        assert_eq!(kind(&game), Some(DecisionKind::Target));
        let first = game.decision().expect("asked").options[0];
        choose(&mut game, first);
    }
    let after = game.view(Side::Corp).own;
    assert_eq!(after.hand.len(), before.hand.len());
    assert_eq!(after.deck_size, before.deck_size - 1);
}
