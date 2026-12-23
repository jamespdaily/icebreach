//! The Anarch cards of System Gateway: viruses, a trojan, and Carnivore.

mod common;

use common::{
    choose, corp_deck, go_on, in_hand, install, installed, kind, next_action, offers, play,
    ready_to_act, run, runner_deck, started_with, until,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Deck, Destination, Event, Game, ObjectId, ServerId, Side,
};

const HQ: Destination = Destination::Server(ServerId::Hq);
const RIG: Destination = Destination::Rig;

/// The Runner's first turn, with this Corp card installed somewhere.
fn facing(corp: &str, at: Destination, runner: Deck, needed: &[&str]) -> (Game, ObjectId) {
    let mut hands = vec!["hedge_fund", corp];
    hands.extend(needed);
    let corp_cards = corp_deck("hedge_fund", 10).with(corp, 30);
    let mut game = started_with(corp_cards, runner, &hands);
    play(&mut game, "hedge_fund");
    let card = install(&mut game, corp, at);
    next_action(&mut game, Side::Runner);
    (game, card)
}

fn virus(game: &Game, card: ObjectId) -> u32 {
    installed(game, card).expect("still installed").counters[Counter::Virus]
}

/// Has the ice at the Runner's position rezzed, and stops at the encounter.
fn meet(game: &mut Game, ice: ObjectId) {
    go_on(game, &[Choice::Rez(ice)]);
    until(game, DecisionKind::Window);
    assert!(
        game.view(Side::Runner)
            .run
            .expect("running")
            .encounter
            .is_some()
    );
}

/// The number of a card's paid ability, among everything it does.
fn paid(game: &Game, card: ObjectId) -> Option<Choice> {
    let options = &game.decision()?.options;
    let of_card = |c: &&Choice| matches!(c, Choice::UsePaid { card: it, .. } if *it == card);
    options.iter().find(of_card).copied()
}

#[test]
fn the_corp_picks_what_wildcat_strike_does() {
    for (option, credits, cards) in [(0, 9, 4), (1, 3, 8)] {
        let mut game = started_with(
            corp_deck("hedge_fund", 40),
            runner_deck("wildcat_strike", 30),
            &[],
        );
        next_action(&mut game, Side::Runner);
        play(&mut game, "wildcat_strike");
        let decision = game.decision().expect("the Corp picks");
        assert_eq!(
            (decision.side, decision.kind),
            (Side::Corp, DecisionKind::Option)
        );
        choose(&mut game, Choice::Option(option));
        let own = game.view(Side::Runner).own;
        assert_eq!((own.credits, own.hand.len()), (credits, cards));
    }
}

#[test]
fn a_trojan_goes_only_on_ice_and_breaks_only_that_ice() {
    let mut game = started_with(
        corp_deck("hedge_fund", 10).with("palisade", 30),
        runner_deck("botulus", 30),
        &["hedge_fund", "palisade", "palisade"],
    );
    play(&mut game, "hedge_fund");
    let inner = install(&mut game, "palisade", Destination::NewRemote);
    let outer = install(&mut game, "palisade", HQ);
    next_action(&mut game, Side::Runner);
    let botulus = in_hand(&game, Side::Runner, "botulus");
    let onto = |at| Choice::Install { card: botulus, at };
    assert!(!offers(&game, onto(RIG)));
    assert!(offers(&game, onto(Destination::On(outer))));
    // It may be installed on ice nobody has rezzed.
    let botulus = install(&mut game, "botulus", Destination::On(inner));
    assert_eq!(installed(&game, botulus).expect("here").host, Some(inner));
    assert_eq!(virus(&game, botulus), 1);

    // It is no use against the other ice, so nothing is asked there.
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(outer));
    assert!(game.view(Side::Runner).run.is_none());
    run(&mut game, ServerId::Remote(1));
    meet(&mut game, inner);
    let ability = paid(&game, botulus).expect("strength does not matter");
    let events = choose(&mut game, ability);
    assert!(events.contains(&Event::SubroutineBroken {
        card: inner,
        index: 0
    }));
    assert_eq!(virus(&game, botulus), 0);
}

/// [1.13.13]
#[test]
fn a_trojan_goes_when_its_ice_does() {
    let (mut game, ice) = facing("palisade", HQ, runner_deck("botulus", 30), &["botulus"]);
    let botulus = install(&mut game, "botulus", Destination::On(ice));
    next_action(&mut game, Side::Corp);
    let card = in_hand(&game, Side::Corp, "palisade");
    choose(&mut game, Choice::Install { card, at: HQ });
    choose(&mut game, Choice::Trash(ice));
    assert!(installed(&game, botulus).is_none());
    let heap = game.view(Side::Runner).own.discard;
    assert_eq!(heap.iter().filter(|c| c.def.id == "botulus").count(), 1);
}

#[test]
fn a_trojan_needs_ice_to_be_installed_at_all() {
    let mut game = started_with(corp_deck("hedge_fund", 40), runner_deck("botulus", 30), &[]);
    next_action(&mut game, Side::Runner);
    let options = &game.decision().expect("an action").options;
    let installs = |choice: &Choice| matches!(choice, Choice::Install { .. });
    assert!(!options.iter().any(installs));
}

#[test]
fn buzzsaw_breaks_two_code_gate_subroutines_for_a_credit() {
    let runner = runner_deck("buzzsaw", 30).with("sure_gamble", 10);
    let (mut game, ice) = facing("whitespace", HQ, runner, &["sure_gamble", "buzzsaw"]);
    play(&mut game, "sure_gamble");
    let buzzsaw = install(&mut game, "buzzsaw", RIG);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    let before = game.view(Side::Runner).own.credits;
    let ability = paid(&game, buzzsaw).expect("3 strength is plenty");
    choose(&mut game, ability);
    choose(&mut game, Choice::Break(0));
    choose(&mut game, Choice::Break(1));
    let view = game.view(Side::Runner);
    assert_eq!(view.own.credits, before - 1);
}

#[test]
fn fermenter_grows_each_turn_and_cashes_out() {
    let mut game = started_with(
        corp_deck("hedge_fund", 40),
        runner_deck("fermenter", 30),
        &[],
    );
    next_action(&mut game, Side::Runner);
    let fermenter = install(&mut game, "fermenter", RIG);
    assert_eq!(virus(&game, fermenter), 1);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    assert_eq!(virus(&game, fermenter), 2);
    let before = game.view(Side::Runner).own;
    choose(&mut game, Choice::Use(fermenter));
    let after = game.view(Side::Runner).own;
    assert_eq!(after.credits, before.credits + 4);
    assert_eq!(after.clicks, before.clicks - 1);
    assert!(installed(&game, fermenter).is_none());
}

#[test]
fn leech_feeds_on_central_servers_and_weakens_ice_for_one_encounter() {
    let runner = runner_deck("leech", 30);
    let (mut game, ice) = facing("palisade", Destination::NewRemote, runner, &["leech"]);
    let leech = install(&mut game, "leech", RIG);
    run(&mut game, ServerId::Archives);
    go_on(&mut game, &[Choice::Continue]);
    run(&mut game, ServerId::Archives);
    go_on(&mut game, &[Choice::Continue]);
    assert_eq!(virus(&game, leech), 2);
    run(&mut game, ServerId::Remote(1));
    meet(&mut game, ice);
    let strength = |game: &Game| installed(game, ice).expect("here").strength;
    assert_eq!(strength(&game), Some(4), "2, and 2 more on a remote");
    let ability = paid(&game, leech).expect("it has counters");
    choose(&mut game, ability);
    assert_eq!(strength(&game), Some(3));
    choose(&mut game, Choice::Pass);
    assert!(game.view(Side::Runner).run.is_none());
    assert_eq!(strength(&game), Some(4));
}

#[test]
fn leech_gets_nothing_from_a_remote() {
    let runner = runner_deck("leech", 30);
    let (mut game, _) = facing("nico_campaign", Destination::NewRemote, runner, &["leech"]);
    let leech = install(&mut game, "leech", RIG);
    run(&mut game, ServerId::Remote(1));
    go_on(&mut game, &[Choice::Continue, Choice::Pass]);
    assert_eq!(virus(&game, leech), 0);
}

#[test]
fn cookbook_may_add_a_counter_to_each_new_virus() {
    let mut game = started_with(
        corp_deck("hedge_fund", 40),
        runner_deck("cookbook", 15).with("leech", 15),
        &["cookbook", "leech", "leech"],
    );
    next_action(&mut game, Side::Runner);
    let cookbook = install(&mut game, "cookbook", RIG);
    let first = install(&mut game, "leech", RIG);
    choose(&mut game, Choice::Trigger(cookbook));
    let second = install(&mut game, "leech", RIG);
    choose(&mut game, Choice::Pass);
    assert_eq!((virus(&game, first), virus(&game, second)), (1, 0));
}

/// [10.1.2]
#[test]
fn the_corp_purges_every_virus_counter_for_a_whole_turn() {
    let mut game = started_with(
        corp_deck("hedge_fund", 40),
        runner_deck("fermenter", 30),
        &[],
    );
    next_action(&mut game, Side::Runner);
    let cards = [0; 2].map(|_| install(&mut game, "fermenter", RIG));
    next_action(&mut game, Side::Corp);
    let events = choose(&mut game, Choice::Purge);
    assert!(events.contains(&Event::Purged { amount: 2 }));
    assert_eq!(cards.map(|card| virus(&game, card)), [0, 0]);
    assert_eq!(game.view(Side::Corp).own.clicks, 0);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    choose(&mut game, Choice::GainCredit);
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Purge), "only 2 clicks are left");
}

/// An agenda in Server 1, being accessed by a Runner with Carnivore.
fn accessing_with_carnivore() -> (Game, ObjectId) {
    let (mut game, _) = facing(
        "offworld_office",
        Destination::NewRemote,
        runner_deck("carnivore", 30),
        &["carnivore"],
    );
    let carnivore = install(&mut game, "carnivore", RIG);
    run(&mut game, ServerId::Remote(1));
    until(&mut game, DecisionKind::TrashAccessed);
    (game, carnivore)
}

#[test]
fn carnivore_trades_two_cards_for_any_accessed_card() {
    let (mut game, carnivore) = accessing_with_carnivore();
    assert!(
        !offers(&game, Choice::TrashAccessed),
        "it has no trash cost"
    );
    choose(&mut game, Choice::TrashAccessedWith(carnivore));
    for _ in 0..2 {
        assert_eq!(kind(&game), Some(DecisionKind::TrashFromHand));
        let choice = game.decision().expect("a card to trash").options[0];
        choose(&mut game, choice);
    }
    let view = game.view(Side::Runner);
    assert_eq!((view.own.hand.len(), view.own.discard.len()), (2, 2));
    assert!(view.own.score_area.is_empty(), "trashed, not stolen");
    let archives = view.opponent.discard;
    assert!(archives.iter().any(|c| c.def.id == "offworld_office"));

    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Continue]);
    assert_ne!(
        kind(&game),
        Some(DecisionKind::TrashAccessed),
        "once each turn"
    );
}

#[test]
fn declining_carnivore_steals_the_agenda() {
    let (mut game, _) = accessing_with_carnivore();
    choose(&mut game, Choice::Pass);
    assert_eq!(game.view(Side::Runner).own.score_area.len(), 1);
}

/// [3.9.3c]
#[test]
fn losing_a_console_makes_the_runner_trash_what_no_longer_fits() {
    let mut game = started_with(
        corp_deck("ping", 20).with("retribution", 20),
        runner_deck("carnivore", 6)
            .with("leech", 30)
            .with("sure_gamble", 6),
        &["ping", "retribution", "carnivore", "sure_gamble"],
    );
    let ping = install(&mut game, "ping", HQ);
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let carnivore = install(&mut game, "carnivore", RIG);
    let mut leeches = 0;
    while leeches < 5 {
        ready_to_act(&mut game);
        let hand = game.view(Side::Runner).own.hand;
        let clicks = game.view(Side::Runner).own.clicks;
        if game.view(Side::Corp).active == Side::Corp || clicks == 0 {
            next_action(&mut game, Side::Runner);
        } else if hand.iter().any(|card| card.def.id == "leech") {
            install(&mut game, "leech", RIG);
            leeches += 1;
        } else {
            choose(&mut game, Choice::Draw);
        }
    }
    if game.view(Side::Runner).own.clicks == 0 {
        next_action(&mut game, Side::Corp);
        next_action(&mut game, Side::Runner);
    }
    run(&mut game, ServerId::Hq);
    go_on(
        &mut game,
        &[Choice::Rez(ping), Choice::Continue, Choice::Pass],
    );
    assert_eq!(game.view(Side::Runner).tags, 1);
    next_action(&mut game, Side::Corp);
    play(&mut game, "retribution");
    choose(&mut game, Choice::Target(carnivore));
    let decision = game.decision().expect("too little memory");
    assert_eq!(
        (decision.side, decision.kind, decision.options.len()),
        (Side::Runner, DecisionKind::MakeRoom, 5)
    );
    let choice = decision.options[2];
    choose(&mut game, choice);
    let view = game.view(Side::Runner);
    assert_eq!((view.memory_used, view.memory_limit), (4, 4));
}
