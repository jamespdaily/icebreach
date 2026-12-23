//! Runs: getting to a server, accessing cards, damage, and the cards that
//! start or reward runs.

mod common;

use common::{
    choose, corp_deck, go_on, install, installed, kind, offers, pass_to, play, run, runner_deck,
    started, started_with, until,
};
use icebreach_engine::Choice::{Access, Continue, JackOut, Pass, PayFromCard, TrashAccessed};
use icebreach_engine::{
    Candidate, Choice, Counter, DecisionKind, Destination, Event, Game, ServerId, Side, WinReason,
};

const HQ: Destination = Destination::Server(ServerId::Hq);
const REMOTE: ServerId = ServerId::Remote(1);

/// The Runner's first turn against a Corp with only this card in its deck.
fn against(corp: &str, runner: &str) -> Game {
    let mut game = started(corp_deck(corp, 40), runner_deck(runner, 40));
    pass_to(&mut game, Side::Runner);
    game
}

/// As [`against`], with the Corp's card installed in a new remote.
fn against_remote(corp: &str, runner: &str) -> Game {
    let mut game = started(corp_deck(corp, 40), runner_deck(runner, 40));
    install(&mut game, corp, Destination::NewRemote);
    pass_to(&mut game, Side::Runner);
    game
}

fn accesses(events: &[Event]) -> usize {
    let accessed = |event: &&Event| matches!(event, Event::Accessed { .. });
    events.iter().filter(accessed).count()
}

fn ended(events: &[Event], successful: bool) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::RunEnded { successful: s, .. } if *s == successful))
}

#[test]
fn a_run_costs_a_click_and_steals_an_agenda_from_hq() {
    let mut game = against("offworld_office", "sure_gamble");
    run(&mut game, ServerId::Hq);
    let events = go_on(&mut game, &[Continue]);
    assert_eq!(accesses(&events), 1);
    assert!(ended(&events, true));
    let runner = game.view(Side::Runner).own;
    assert_eq!((runner.clicks, runner.points), (3, 2));
    assert_eq!(game.view(Side::Corp).own.hand.len(), 4);
}

/// A second copy of a unique card takes the first one's place, and with it
/// goes the server being run [4.6.8e].
#[test]
fn a_run_ends_when_its_server_is_gone() {
    let corp = corp_deck("malapert_data_vault", 40);
    let mut game = started(corp, runner_deck("sure_gamble", 40));
    let first = install(&mut game, "malapert_data_vault", Destination::NewRemote);
    let second = install(&mut game, "malapert_data_vault", Destination::NewRemote);
    pass_to(&mut game, Side::Runner);
    let mut events = run(&mut game, REMOTE);
    for vault in [first, second] {
        events.extend(choose(&mut game, Choice::Rez(vault)));
    }
    assert!(events.contains(&Event::ServerRemoved { server: REMOTE }));
    events.extend(until(&mut game, DecisionKind::Action));
    assert!(ended(&events, false));
    let approached = |event: &Event| matches!(event, Event::ServerApproached { .. });
    assert!(!events.iter().any(approached));
    assert_eq!(accesses(&events), 0);
}

#[test]
fn stealing_enough_wins() {
    let mut game = against("offworld_office", "sure_gamble");
    for _ in 0..4 {
        run(&mut game, ServerId::Hq);
        go_on(&mut game, &[Continue]);
    }
    let outcome = game.outcome().expect("8 points is enough");
    assert_eq!(
        (outcome.winner, outcome.reason),
        (Side::Runner, WinReason::AgendaPoints)
    );
}

#[test]
fn jacking_out_ends_the_run_before_any_access() {
    let mut game = against("offworld_office", "sure_gamble");
    run(&mut game, ServerId::Hq);
    assert_eq!(kind(&game), Some(DecisionKind::JackOut));
    let events = choose(&mut game, JackOut);
    assert_eq!(accesses(&events), 0);
    assert!(ended(&events, false));
    assert_eq!(kind(&game), Some(DecisionKind::Action));
}

#[test]
fn the_corp_does_not_see_what_is_accessed_from_rd() {
    let mut game = against("hedge_fund", "sure_gamble");
    let size = game.view(Side::Corp).own.deck_size;
    run(&mut game, ServerId::Rd);
    let events = go_on(&mut game, &[Continue]);
    let accessed = events.iter().find_map(|event| {
        let seen = |side| match event.seen_by(side) {
            Event::Accessed { card, .. } => Some(card.known.is_some()),
            _ => None,
        };
        Some((seen(Side::Runner)?, seen(Side::Corp)?))
    });
    assert_eq!(accessed, Some((true, false)));
    assert_eq!(game.view(Side::Corp).own.deck_size, size);
}

#[test]
fn breaching_archives_turns_it_up_and_accesses_everything() {
    let mut game = started(
        corp_deck("offworld_office", 40),
        runner_deck("sure_gamble", 40),
    );
    // The Corp ends each turn over its hand size, so it discards an agenda.
    for _ in 0..2 {
        pass_to(&mut game, Side::Runner);
        pass_to(&mut game, Side::Corp);
    }
    pass_to(&mut game, Side::Runner);
    let archives = game.view(Side::Runner).opponent;
    let facedown = archives.facedown_discards;
    assert!(facedown > 1 && archives.discard.is_empty());

    run(&mut game, ServerId::Archives);
    choose(&mut game, Continue);
    assert_eq!(kind(&game), Some(DecisionKind::Access));
    while kind(&game) == Some(DecisionKind::Access) {
        let first = game.decision().expect("cards remain").options[0];
        choose(&mut game, first);
    }
    let stolen = game.view(Side::Runner).own.score_area.len();
    assert_eq!(stolen, facedown);
    assert_eq!(game.view(Side::Corp).own.discard.len(), 0);
}

#[test]
fn trashing_nico_campaign_does_not_draw_and_empties_the_remote() {
    let mut game = against_remote("nico_campaign", "sure_gamble");
    let hand = game.view(Side::Corp).own.hand.len();
    run(&mut game, REMOTE);
    go_on(&mut game, &[Pass, Continue]);
    // Passing also declined to pay the trash cost.
    assert_eq!(game.view(Side::Runner).own.credits, 5);

    run(&mut game, REMOTE);
    let events = go_on(&mut game, &[TrashAccessed, Pass, Continue]);
    assert!(ended(&events, true));
    assert!(events.contains(&Event::ServerRemoved { server: REMOTE }));
    let view = game.view(Side::Runner);
    assert_eq!(view.own.credits, 3);
    assert_eq!(view.opponent.discard.len(), 1);
    assert_eq!(view.opponent.hand_size, hand);
}

#[test]
fn the_runner_sees_a_facedown_card_only_during_the_breach() {
    let mut game = against_remote("nico_campaign", "sure_gamble");
    let known = |game: &Game| {
        let servers = game.view(Side::Runner).servers;
        let remote = servers
            .iter()
            .find(|s| s.id == REMOTE)
            .expect("it is there");
        remote.root[0].card.known.is_some()
    };
    assert!(!known(&game));
    run(&mut game, REMOTE);
    until(&mut game, DecisionKind::TrashAccessed);
    assert!(known(&game));
    choose(&mut game, Pass);
    assert!(!known(&game));
}

/// Runs an Urtica Cipher with this many counters, holding 2 cards.
fn urtica(counters: usize) -> Game {
    let mut game = started(
        corp_deck("urtica_cipher", 40),
        runner_deck("sure_gamble", 40),
    );
    let card = install(&mut game, "urtica_cipher", Destination::NewRemote);
    for _ in 0..counters {
        common::ready_to_act(&mut game);
        choose(&mut game, Choice::Advance(card));
    }
    pass_to(&mut game, Side::Runner);
    for _ in 0..3 {
        play(&mut game, "sure_gamble");
    }
    assert_eq!(game.view(Side::Runner).own.hand.len(), 2);
    run(&mut game, REMOTE);
    go_on(&mut game, &[Pass, Continue]);
    game
}

#[test]
fn damage_equal_to_the_grip_is_survived_and_more_is_not() {
    let game = urtica(0);
    assert!(game.outcome().is_none());
    assert_eq!(game.view(Side::Corp).opponent.discard.len(), 5);

    let outcome = urtica(1).outcome().expect("3 damage to 2 cards");
    assert_eq!(
        (outcome.winner, outcome.reason),
        (Side::Corp, WinReason::Flatlined)
    );
}

#[test]
fn urtica_cipher_does_nothing_from_hq_or_rd() {
    for server in [ServerId::Hq, ServerId::Rd] {
        let mut game = against("urtica_cipher", "sure_gamble");
        run(&mut game, server);
        let events = go_on(&mut game, &[Continue, Pass]);
        assert_eq!(accesses(&events), 1);
        assert_eq!(game.view(Side::Runner).own.hand.len(), 5);
    }
}

#[test]
fn a_stolen_send_a_message_lets_the_corp_rez_ice() {
    let corp = corp_deck("send_a_message", 20).with("bran_1_0", 20);
    let mut game = started_with(
        corp,
        runner_deck("sure_gamble", 40),
        &["bran_1_0", "send_a_message"],
    );
    let ice = install(&mut game, "bran_1_0", HQ);
    install(&mut game, "send_a_message", Destination::NewRemote);
    pass_to(&mut game, Side::Runner);
    run(&mut game, REMOTE);
    go_on(&mut game, &[Continue]);
    let decision = game.decision().expect("the Corp may use it");
    assert_eq!(
        (decision.side, decision.kind),
        (Side::Corp, DecisionKind::Trigger)
    );
    let first = decision.options[0];
    choose(&mut game, first);
    let credits = game.view(Side::Corp).own.credits;
    choose(&mut game, Choice::Target(ice));
    assert!(installed(&game, ice).expect("still there").faceup);
    assert_eq!(game.view(Side::Corp).own.credits, credits);
    assert_eq!(game.view(Side::Runner).own.points, 3);
}

#[test]
fn jailbreak_and_docklands_pass_access_three_cards_from_hq() {
    let runner = runner_deck("jailbreak", 20).with("docklands_pass", 20);
    let mut game = started_with(
        corp_deck("hedge_fund", 40),
        runner,
        &["jailbreak", "jailbreak", "docklands_pass"],
    );
    pass_to(&mut game, Side::Runner);
    install(&mut game, "docklands_pass", Destination::Rig);
    let hand = game.view(Side::Runner).own.hand.len();
    for expected in [3, 2] {
        play(&mut game, "jailbreak");
        assert_eq!(kind(&game), Some(DecisionKind::Server));
        assert!(!offers(&game, Choice::Run(ServerId::Archives)));
        choose(&mut game, Choice::Run(ServerId::Hq));
        let events = go_on(&mut game, &[Continue]);
        // Docklands Pass helps only the first time each turn.
        assert_eq!(accesses(&events), expected);
    }
    // Each Jailbreak drew a card.
    assert_eq!(game.view(Side::Runner).own.hand.len(), hand);
}

#[test]
fn random_accesses_from_hq_never_repeat_a_card() {
    let mut game = against("hedge_fund", "jailbreak");
    play(&mut game, "jailbreak");
    choose(&mut game, Choice::Run(ServerId::Hq));
    let events = go_on(&mut game, &[Continue]);
    let cards: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Accessed { card, .. } => Some(card.id),
            _ => None,
        })
        .collect();
    assert_eq!(cards.len(), 2);
    assert_ne!(cards[0], cards[1]);
}

#[test]
fn root_cards_and_hand_cards_can_be_accessed_in_any_order() {
    let mut game = started(
        corp_deck("manegarm_skunkworks", 40),
        runner_deck("sure_gamble", 40),
    );
    let upgrade = install(&mut game, "manegarm_skunkworks", HQ);
    pass_to(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Access);
    assert!(offers(&game, Access(Candidate::FromHand)));
    choose(&mut game, Access(Candidate::Card(upgrade)));
    let events = go_on(&mut game, &[Pass]);
    // Only the card in hand was left, so it was accessed without asking.
    assert_eq!(accesses(&events), 1);
}

#[test]
fn manegarm_skunkworks_can_be_rezzed_after_the_last_chance_to_jack_out() {
    let set_up = || {
        let mut game = started(
            corp_deck("manegarm_skunkworks", 40),
            runner_deck("sure_gamble", 40),
        );
        let upgrade = install(&mut game, "manegarm_skunkworks", HQ);
        pass_to(&mut game, Side::Runner);
        run(&mut game, ServerId::Hq);
        choose(&mut game, Pass);
        choose(&mut game, Continue);
        choose(&mut game, Choice::Rez(upgrade));
        assert_eq!(kind(&game), Some(DecisionKind::Pay));
        assert!(!offers(&game, JackOut));
        game
    };
    let mut game = set_up();
    assert!(ended(&choose(&mut game, Pass), false));

    let mut game = set_up();
    choose(&mut game, Choice::Pay(icebreach_engine::Cost::Clicks(2)));
    assert_eq!(game.view(Side::Runner).own.clicks, 1);
    assert_eq!(kind(&game), Some(DecisionKind::Access));

    let mut game = set_up();
    choose(&mut game, Choice::Pay(icebreach_engine::Cost::Credits(5)));
    assert_eq!(game.view(Side::Runner).own.credits, 0);
    assert_eq!(kind(&game), Some(DecisionKind::Access));
}

#[test]
fn overclock_credits_can_be_split_and_the_rest_are_lost() {
    let mut game = against_remote("nico_campaign", "overclock");
    play(&mut game, "overclock");
    choose(&mut game, Choice::Run(REMOTE));
    until(&mut game, DecisionKind::TrashAccessed);
    choose(&mut game, TrashAccessed);
    let options = game.decision().expect("there is a choice").options.clone();
    let [
        PayFromCard { credits: 2, .. },
        split,
        PayFromCard { credits: 0, .. },
    ] = options[..]
    else {
        panic!("not {options:?}");
    };
    let events = choose(&mut game, split);
    assert!(ended(&events, true));
    // 5, less 1 for Overclock and 1 for half the trash cost.
    assert_eq!(game.view(Side::Runner).own.credits, 3);
    assert_eq!(game.view(Side::Runner).own.discard.len(), 1);
}

#[test]
fn red_team_pays_for_each_central_server_once_a_turn() {
    let mut game = against("hedge_fund", "red_team");
    let card = install(&mut game, "red_team", Destination::Rig);
    for (server, credits) in [(ServerId::Hq, 3), (ServerId::Rd, 6)] {
        choose(&mut game, Choice::Use(card));
        choose(&mut game, Choice::Run(server));
        go_on(&mut game, &[Continue]);
        assert_eq!(game.view(Side::Runner).own.credits, credits);
    }
    // Only one server is left, so there is nothing to choose.
    choose(&mut game, Choice::Use(card));
    let run = game.view(Side::Runner).run.expect("it began");
    assert_eq!(run.server, ServerId::Archives);
}

#[test]
fn a_successful_run_pays_pennyshaver_and_discounts_carmen() {
    let runner = runner_deck("pennyshaver", 20).with("carmen", 20);
    let mut game = started_with(
        corp_deck("hedge_fund", 40),
        runner,
        &["pennyshaver", "carmen"],
    );
    pass_to(&mut game, Side::Runner);
    let console = install(&mut game, "pennyshaver", Destination::Rig);
    choose(&mut game, Choice::GainCredit);
    let carmen = common::in_hand(&game, Side::Runner, "carmen");
    let install_carmen = Choice::Install {
        card: carmen,
        at: Destination::Rig,
    };
    assert!(!offers(&game, install_carmen));
    run(&mut game, ServerId::Archives);
    go_on(&mut game, &[Continue]);
    assert_eq!(
        installed(&game, console).expect("installed").counters[Counter::Credit],
        1
    );
    assert!(offers(&game, install_carmen));
    install(&mut game, "carmen", Destination::Rig);
    assert_eq!(game.view(Side::Runner).own.credits, 0);
}

#[test]
fn a_run_can_be_taken_back_until_something_is_learned() {
    let mut game = against("hedge_fund", "sure_gamble");
    run(&mut game, ServerId::Hq);
    assert!(game.undo(Side::Runner));
    assert_eq!(game.view(Side::Runner).own.clicks, 4);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Continue);
    assert!(!game.can_undo(Side::Runner));
}
