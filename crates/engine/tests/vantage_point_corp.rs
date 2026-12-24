//! The Corp's cards in Vantage Point, apart from its ice.

mod common;

use common::{
    HQ, RIG, RUNNER, act, advance, choose, credits, damage, hand_size, in_hand, install, installed,
    kind, next_action, next_turn, offers, on_card, on_other, paid, play, ready_to_act, rez, run,
    run_through, score, score_one, table, table_for, through, until,
};
use icebreach_engine::{
    Card, Choice, Counter, DamageKind, DecisionKind, Destination, Event, Game, ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;
const REMOTE: ServerId = ServerId::Remote(1);

fn clicks(game: &Game, side: Side) -> u32 {
    game.view(side).own.clicks
}

fn bad_publicity(game: &Game) -> u32 {
    game.view(Side::Corp).bad_publicity
}

fn tags(game: &Game) -> u32 {
    game.view(Side::Corp).tags
}

fn ids(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().map(|card| card.def.id).collect()
}

fn hand(game: &Game) -> Vec<&'static str> {
    ids(&game.view(Side::Corp).own.hand)
}

fn accessed(events: &[Event]) -> usize {
    let seen = |event: &&Event| matches!(event, Event::Accessed { .. });
    events.iter().filter(seen).count()
}

fn succeeded(events: &[Event]) -> bool {
    let success = |event: &Event| matches!(event, Event::RunSucceeded { .. });
    events.iter().any(success)
}

#[test]
fn caveat_emptor_changes_the_runners_next_turn() {
    for (option, gain, clicks_next) in [(0, 6, 3), (1, 10, 5)] {
        let mut game = table(&["caveat_emptor"], &[]);
        let before = credits(&game, Side::Corp);
        play(&mut game, "caveat_emptor");
        choose(&mut game, Choice::Option(option));
        assert_eq!(credits(&game, Side::Corp), before - 5 + gain);
        next_action(&mut game, Side::Runner);
        assert_eq!(clicks(&game, Side::Runner), clicks_next);
        next_turn(&mut game);
        next_action(&mut game, Side::Runner);
        assert_eq!(clicks(&game, Side::Runner), 4);
    }
}

#[test]
fn cultivate_trashes_one_keeps_one_and_arranges_three() {
    let mut game = table(&["cultivate"], &[]);
    let (held, deck) = (
        hand_size(&game, Side::Corp),
        game.view(Side::Corp).own.deck_size,
    );
    play(&mut game, "cultivate");
    through(&mut game, &[]);
    let own = game.view(Side::Corp).own;
    assert_eq!(own.hand.len(), held);
    assert_eq!(own.deck_size, deck - 2);
    assert_eq!(own.discard.len(), 2, "and Cultivate itself");
}

#[test]
fn vulture_fund_pays_well_and_looks_bad() {
    let mut game = table(&["vulture_fund", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let before = credits(&game, Side::Corp);
    play(&mut game, "vulture_fund");
    assert_eq!(credits(&game, Side::Corp), before + 7);
    assert_eq!(bad_publicity(&game), 1);
}

#[test]
fn editorial_division_finds_a_dirty_trick_after_bad_publicity() {
    let editorial = "editorial_division_ad_nihilum";
    let corp = ["vulture_fund", "hedge_fund", "caveat_emptor"];
    let mut game = table_for(editorial, &corp, RUNNER, &[]);
    play(&mut game, "hedge_fund");
    play(&mut game, "vulture_fund");
    let me = game.view(Side::Corp).own.identity.id;
    if offers(&game, Choice::Trigger(me)) {
        choose(&mut game, Choice::Trigger(me));
    }
    let decision = game.decision().expect("searching").clone();
    let Choice::Target(_) = decision.options[0] else {
        panic!("{decision:?}");
    };
    let events = choose(&mut game, decision.options[0]);
    let shown = |event: &Event| matches!(event, Event::Found { .. });
    assert!(events.iter().any(shown));
    assert!(hand(&game).len() >= 3);
}

#[test]
fn scapegoat_leaves_it_to_the_runner() {
    for option in [0, 1] {
        let mut game = table(
            &["scapegoat", "vulture_fund", "hedge_fund"],
            &["nurse_hanh"],
        );
        play(&mut game, "hedge_fund");
        play(&mut game, "vulture_fund");
        next_action(&mut game, Side::Runner);
        let nurse = install(&mut game, "nurse_hanh", RIG);
        next_action(&mut game, Side::Corp);
        let deck = game.view(Side::Runner).own.deck_size;
        play(&mut game, "scapegoat");
        assert_eq!(game.decision().expect("asked").side, Side::Runner);
        choose(&mut game, Choice::Option(option));
        through(&mut game, &[Choice::Target(nurse)]);
        let gone = installed(&game, nurse).is_none();
        assert_eq!(
            (bad_publicity(&game), gone),
            [(0, false), (1, true)][option]
        );
        assert_eq!(game.view(Side::Runner).own.deck_size, deck + option);
    }
}

#[test]
fn flood_the_market_counts_remotes_with_a_card_behind_ice() {
    let corp = ["flood_the_market", "superconducting_hub", "vertigo", "esca"];
    let mut game = table(&corp, &[]);
    let agenda = install(&mut game, "superconducting_hub", NEW);
    install(&mut game, "vertigo", Destination::Server(REMOTE));
    install(&mut game, "esca", NEW);
    next_turn(&mut game);
    play(&mut game, "flood_the_market");
    through(&mut game, &[Choice::Target(agenda)]);
    assert_eq!(on_card(&game, agenda, Counter::Advancement), 1);
    assert_eq!(clicks(&game, Side::Corp), 1, "a double");
}

#[test]
fn synchrocyclotron_makes_the_first_double_a_turn_single() {
    let corp = ["realloc", "synchrocyclotron", "flywheel", "flywheel"];
    let mut game = table(&corp, &[]);
    let machine = install(&mut game, "synchrocyclotron", NEW);
    let ice = install(&mut game, "flywheel", HQ);
    let other = install(&mut game, "flywheel", RD);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    run_through(&mut game, ServerId::Rd, &[Choice::Rez(other)]);
    next_action(&mut game, Side::Corp);
    if kind(&game) != Some(DecisionKind::Action) {
        rez(&mut game, machine);
    }
    let window = kind(&game);
    assert_eq!(window, Some(DecisionKind::Action));
    let rezzed = installed(&game, machine).expect("there").faceup;
    let before = credits(&game, Side::Corp);
    play(&mut game, "realloc");
    choose(&mut game, Choice::Target(ice));
    through(&mut game, &[Choice::Target(other)]);
    assert_eq!(credits(&game, Side::Corp), before + 4);
    assert!(!installed(&game, ice).expect("there").faceup);
    assert_eq!(clicks(&game, Side::Corp), 1 + u32::from(rezzed));
}

#[test]
fn reanimation_protocol_brings_ice_back_for_10_less() {
    // Tocsin trashes itself from HQ, and costs 8 to rez.
    let mut game = table(&["reanimation_protocol", "tocsin", "lionsmane"], &[]);
    let tocsin = in_hand(&game, Side::Corp, "tocsin");
    act(&mut game, tocsin);
    through(&mut game, &[]);
    assert_eq!(ids(&game.view(Side::Corp).own.discard), ["tocsin"]);
    assert_eq!(credits(&game, Side::Corp), 4);
    play(&mut game, "reanimation_protocol");
    // It is the only ice there, so all that is left is where.
    let decision = game.decision().expect("where").clone();
    choose(&mut game, decision.options[0]);
    through(&mut game, &[]);
    let view = game.view(Side::Corp);
    let ice = view.servers.iter().flat_map(|server| &server.ice);
    assert!(ice.into_iter().any(|ice| ice.faceup));
    assert_eq!(view.own.credits, 2);
    assert_eq!(view.bad_publicity, 1, "Tocsin is no liability");
}

#[test]
fn tocsin_fetches_a_barrier_and_a_sentry() {
    let mut game = table(&["tocsin", "lionsmane", "paywall"], &[]);
    let tocsin = in_hand(&game, Side::Corp, "tocsin");
    let before = hand(&game);
    act(&mut game, tocsin);
    for _ in 0..2 {
        let first = game.decision().expect("searching").options[0];
        assert!(matches!(first, Choice::Target(_)));
        choose(&mut game, first);
    }
    through(&mut game, &[]);
    let after = hand(&game);
    assert_eq!(after.len(), before.len() + 1);
    let count = |hand: &[&str], id| hand.iter().filter(|card| **card == id).count();
    assert_eq!(count(&after, "lionsmane"), count(&before, "lionsmane") + 1);
}

#[test]
fn retirement_plan_installs_from_archives() {
    let mut game = table(&["retirement_plan", "tocsin"], &[]);
    let tocsin = in_hand(&game, Side::Corp, "tocsin");
    act(&mut game, tocsin);
    through(&mut game, &[]);
    play(&mut game, "retirement_plan");
    through(&mut game, &[]);
    let view = game.view(Side::Corp);
    let ice: usize = view.servers.iter().map(|server| server.ice.len()).sum();
    assert_eq!((ice, view.own.clicks), (1, 0));
    assert_eq!(ids(&view.own.discard), ["retirement_plan"]);
}

#[test]
fn unleash_spends_a_tag_to_rez_for_nothing() {
    let mut game = table(&["unleash", "lionsmane"], &["borrowed_goods"]);
    let ice = install(&mut game, "lionsmane", HQ);
    let operation = in_hand(&game, Side::Corp, "unleash");
    assert!(!offers(&game, Choice::Play(operation)), "no tag to remove");
    next_action(&mut game, Side::Runner);
    install(&mut game, "borrowed_goods", RIG);
    next_action(&mut game, Side::Corp);
    let before = credits(&game, Side::Corp);
    play(&mut game, "unleash");
    let mut events = Vec::new();
    if offers(&game, Choice::Target(ice)) {
        events.extend(choose(&mut game, Choice::Target(ice)));
    }
    assert!(installed(&game, ice).expect("there").faceup);
    assert_eq!((tags(&game), credits(&game, Side::Corp)), (0, before));
    let first = game.decision().expect("which subroutine").options[0];
    let events = choose(&mut game, first);
    assert_eq!(damage(&events), Some((DamageKind::Net, 2)));
}

#[test]
fn myoshu_is_worth_2_after_a_patient_score() {
    let mut game = table(
        &["myoshu", "superconducting_hub", "hedge_fund", "hedge_fund"],
        &[],
    );
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let agenda = install(&mut game, "superconducting_hub", NEW);
    advance(&mut game, agenda, 2);
    next_turn(&mut game);
    let card = in_hand(&game, Side::Corp, "myoshu");
    assert!(!offers(&game, Choice::Play(card)));
    advance(&mut game, agenda, 1);
    score(&mut game, agenda);
    through(&mut game, &[]);
    play(&mut game, "myoshu");
    let own = game.view(Side::Corp).own;
    assert_eq!((own.points, own.score_area.len()), (3, 2));
}

#[test]
fn let_them_dream_fetches_an_agenda_and_is_worth_less_to_the_runner() {
    let mut game = table(&["let_them_dream"], &[]);
    score_one(&mut game, "let_them_dream", 4);
    let me = game.view(Side::Corp).own.score_area[0].id;
    if offers(&game, Choice::Trigger(me)) {
        choose(&mut game, Choice::Trigger(me));
    }
    let events = through(&mut game, &[]);
    let _ = events;
    assert_eq!(game.view(Side::Corp).own.points, 2);

    let mut game = table(&["let_them_dream"], &[]);
    install(&mut game, "let_them_dream", NEW);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, REMOTE, &[Choice::Steal]);
    assert_eq!(game.view(Side::Runner).own.points, 1);
}

#[test]
fn lotus_haze_keeps_regions_apart() {
    let mut game = table(&["lotus_haze", "shackleton_grid", "shackleton_grid"], &[]);
    let grid = install(&mut game, "shackleton_grid", HQ);
    install(
        &mut game,
        "shackleton_grid",
        Destination::Server(ServerId::Rd),
    );
    next_action(&mut game, Side::Runner);
    rez(&mut game, grid);
    next_action(&mut game, Side::Corp);
    let agenda = score_one(&mut game, "lotus_haze", 4);
    let choice = loop {
        if let Some(choice) = paid(&game, agenda) {
            break choice;
        }
        let first = game.decision().expect("going on").options[0];
        choose(&mut game, first);
    };
    choose(&mut game, choice);
    if offers(&game, Choice::Target(grid)) {
        choose(&mut game, Choice::Target(grid));
    }
    // R&D has a region of its own [3.6.5e].
    assert!(offers(&game, Choice::Server(ServerId::Archives)));
    assert!(!offers(&game, Choice::Server(ServerId::Rd)));
}

#[test]
fn lotus_haze_moves_a_rezzed_upgrade() {
    let mut game = table(&["lotus_haze", "perfect_recall"], &[]);
    let upgrade = install(&mut game, "perfect_recall", HQ);
    next_action(&mut game, Side::Runner);
    rez(&mut game, upgrade);
    next_action(&mut game, Side::Corp);
    let agenda = score_one(&mut game, "lotus_haze", 4);
    assert_eq!(on_other(&game, agenda, Counter::Agenda), 3);
    let choice = loop {
        if let Some(choice) = paid(&game, agenda) {
            break choice;
        }
        let first = game.decision().expect("going on").options[0];
        choose(&mut game, first);
    };
    choose(&mut game, choice);
    through_choices(
        &mut game,
        &[Choice::Target(upgrade), Choice::Server(ServerId::Rd)],
    );
    let view = game.view(Side::Corp);
    let rd = view.servers.iter().find(|server| server.id == ServerId::Rd);
    assert_eq!(rd.expect("there").root[0].card.id, upgrade);
    assert_eq!(on_other(&game, agenda, Counter::Agenda), 2);
}

/// Makes these choices, each as soon as it is offered.
fn through_choices(game: &mut Game, choices: &[Choice]) {
    for choice in choices {
        if offers(game, *choice) {
            choose(game, *choice);
        }
    }
}

#[test]
fn melies_city_costs_a_click_to_steal_and_gives_one_when_scored() {
    let mut game = table(&["melies_city_luxury_line"], &[]);
    install(&mut game, "melies_city_luxury_line", NEW);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, REMOTE, &[Choice::Steal]);
    assert_eq!(clicks(&game, Side::Runner), 2);
    assert_eq!(game.view(Side::Runner).own.points, 3);

    let mut game = table(&["melies_city_luxury_line"], &[]);
    install(&mut game, "melies_city_luxury_line", NEW);
    next_action(&mut game, Side::Runner);
    for _ in 0..3 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::GainCredit);
    }
    run_through(&mut game, REMOTE, &[Choice::Steal]);
    assert_eq!(game.view(Side::Runner).own.points, 0, "no click left");
}

#[test]
fn magistrate_revontulet_taxes_every_steal() {
    let corp = ["magistrate_revontulet", "superconducting_hub"];
    let mut game = table(&corp, &[]);
    let judge = install(&mut game, "magistrate_revontulet", NEW);
    install(&mut game, "superconducting_hub", NEW);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    run_through(
        &mut game,
        ServerId::Remote(2),
        &[Choice::Rez(judge), Choice::Steal],
    );
    let rezzed = installed(&game, judge).expect("there").faceup;
    assert!(rezzed);
    assert_eq!(credits(&game, Side::Runner), before - 3);
    assert_eq!(game.view(Side::Runner).own.points, 1);
}

#[test]
fn sacrifice_zone_expansion_is_public_and_pays_for_its_advancement() {
    let mut game = table(&["sacrifice_zone_expansion"], &[]);
    let card = in_hand(&game, Side::Corp, "sacrifice_zone_expansion");
    assert!(!offers(&game, Choice::Install { card, at: NEW }));
    choose(&mut game, Choice::InstallFaceup { card, at: NEW });
    let agenda = game.view(Side::Corp).servers.last().expect("a remote").root[0]
        .card
        .id;
    let seen = game.view(Side::Runner).servers;
    let root = &seen.last().expect("a remote").root[0];
    assert!(root.card.known.is_some(), "installed faceup");
    let before = credits(&game, Side::Corp);
    ready_to_act(&mut game);
    choose(&mut game, Choice::Advance(agenda));
    through(&mut game, &[]);
    choose(&mut game, Choice::Advance(agenda));
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Corp), before - 2 + 3);
    next_action(&mut game, Side::Runner);
    let cards = hand_size(&game, Side::Runner);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Trigger(agenda)]);
    assert_eq!(damage(&events), Some((DamageKind::Meat, 1)));
    assert_eq!(hand_size(&game, Side::Runner), cards - 1);
    assert_eq!(on_card(&game, agenda, Counter::Advancement), 1);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Trigger(agenda)]);
    assert_eq!(damage(&events), None, "once a turn");
}

#[test]
fn witch_hunt_swaps_all_tags_for_3_at_the_end_of_the_turn() {
    let mut game = table(&["witch_hunt"], &["borrowed_goods"]);
    next_action(&mut game, Side::Runner);
    install(&mut game, "borrowed_goods", RIG);
    next_action(&mut game, Side::Corp);
    score_one(&mut game, "witch_hunt", 4);
    assert_eq!(bad_publicity(&game), 1);
    assert_eq!(tags(&game), 1);
    next_action(&mut game, Side::Runner);
    assert_eq!(tags(&game), 3);
}

#[test]
fn luana_campos_borrows_bad_publicity() {
    let corp = ["luana_campos", "vulture_fund", "hedge_fund"];
    let mut game = table(&corp, &[]);
    let asset = install(&mut game, "luana_campos", NEW);
    play(&mut game, "hedge_fund");
    play(&mut game, "vulture_fund");
    next_action(&mut game, Side::Runner);
    rez(&mut game, asset);
    while !offers(&game, Choice::Trigger(asset)) {
        let first = game.decision().expect("going on").options[0];
        choose(&mut game, first);
    }
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Trigger(asset));
    assert_eq!(credits(&game, Side::Corp), before + 3);
    assert_eq!(bad_publicity(&game), 0);
    assert_eq!(on_card(&game, asset, Counter::BadPublicity), 1);
    next_action(&mut game, Side::Runner);
    let server = game.view(Side::Corp).servers.last().expect("one").id;
    run_through(&mut game, server, &[Choice::TrashAccessed]);
    assert!(installed(&game, asset).is_none());
    assert_eq!(bad_publicity(&game), 1, "taken back");
}

#[test]
fn nihilo_agent_trades_in_tags_and_bad_publicity() {
    let mut game = table(&["nihilo_agent"], &[]);
    let asset = install(&mut game, "nihilo_agent", NEW);
    next_turn(&mut game);
    let rezzed = |game: &Game| installed(game, asset).is_some_and(|card| card.faceup);
    if !rezzed(&game) {
        ready_to_act(&mut game);
        rez(&mut game, asset);
    }
    assert_eq!(on_card(&game, asset, Counter::Power), 3);
    next_action(&mut game, Side::Runner);
    let left = on_card(&game, asset, Counter::Power);
    assert_eq!((tags(&game), bad_publicity(&game)), (3 - left, 3 - left));
    for _ in 0..4 {
        next_turn(&mut game);
    }
    assert!(installed(&game, asset).is_none(), "used up");
}

#[test]
fn esca_bites_the_tagged() {
    for tagged in [false, true] {
        let mut game = table(&["esca"], &["borrowed_goods"]);
        install(&mut game, "esca", NEW);
        next_action(&mut game, Side::Runner);
        if tagged {
            install(&mut game, "borrowed_goods", RIG);
        }
        let before = credits(&game, Side::Runner);
        let events = run_through(&mut game, REMOTE, &[]);
        assert_eq!(credits(&game, Side::Runner), before - 1);
        assert_eq!(damage(&events), tagged.then_some((DamageKind::Net, 1)));
    }
}

#[test]
fn flagship_stops_success_and_limits_access() {
    let mut game = table(&["flagship", "vertigo"], &["rotary"]);
    let upgrade = install(&mut game, "flagship", HQ);
    next_action(&mut game, Side::Runner);
    let console = install(&mut game, "rotary", RIG);
    run(&mut game, ServerId::Hq);
    let events = through(
        &mut game,
        &[
            Choice::Rez(upgrade),
            Choice::Trigger(console),
            Choice::Access(icebreach_engine::Candidate::Card(upgrade)),
        ],
    );
    assert!(installed(&game, upgrade).expect("there").faceup);
    assert!(!succeeded(&events));
    assert_eq!(accessed(&events), 2, "Flagship and one card in HQ");
}

#[test]
fn hype_machine_is_free_after_an_agenda() {
    let mut game = table(&["hype_machine", "superconducting_hub"], &[]);
    let upgrade = install(&mut game, "hype_machine", NEW);
    let agenda = install(
        &mut game,
        "superconducting_hub",
        Destination::Server(REMOTE),
    );
    advance(&mut game, agenda, 3);
    score(&mut game, agenda);
    through(&mut game, &[]);
    let before = credits(&game, Side::Corp);
    while !offers(&game, Choice::Rez(upgrade)) {
        let first = game.decision().expect("going on").options[0];
        choose(&mut game, first);
    }
    let spent = |game: &Game| credits(game, Side::Corp);
    let now = spent(&game);
    choose(&mut game, Choice::Rez(upgrade));
    assert!(now >= before);
    assert_eq!(spent(&game), now);
}

#[test]
fn perfect_recall_protects_every_copy() {
    let mut game = table(&["perfect_recall", "superconducting_hub"], &[]);
    let upgrade = install(&mut game, "perfect_recall", HQ);
    next_action(&mut game, Side::Runner);
    rez(&mut game, upgrade);
    assert_eq!(on_card(&game, upgrade, Counter::Power), 1);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    while paid(&game, upgrade).is_none() {
        let choices = [Choice::Continue, Choice::Pass];
        let choice = choices.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, choice.expect("still running"));
    }
    let choice = paid(&game, upgrade).expect("usable");
    choose(&mut game, choice);
    let shown = in_hand(&game, Side::Corp, "superconducting_hub");
    if offers(&game, Choice::Target(shown)) {
        choose(&mut game, Choice::Target(shown));
    }
    through(&mut game, &[Choice::Steal]);
    assert_eq!(game.view(Side::Runner).own.points, 0);
}

#[test]
fn the_red_room_ends_runs_elsewhere() {
    let mut game = table(&["the_red_room", "superconducting_hub"], &[]);
    let upgrade = in_hand(&game, Side::Corp, "the_red_room");
    let remote = Choice::Install {
        card: upgrade,
        at: NEW,
    };
    assert!(!offers(&game, remote), "central servers only");
    let room = install(&mut game, "the_red_room", HQ);
    install(&mut game, "superconducting_hub", NEW);
    next_action(&mut game, Side::Runner);
    rez(&mut game, room);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, REMOTE, &[Choice::Steal]);
    assert_eq!(on_card(&game, room, Counter::Power), 1);
    run(&mut game, ServerId::Rd);
    while paid(&game, room).is_none() {
        let choices = [Choice::Continue, Choice::Pass];
        let choice = choices.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, choice.expect("still running"));
    }
    let choice = paid(&game, room).expect("usable");
    choose(&mut game, choice);
    let events = through(&mut game, &[]);
    assert!(!succeeded(&events));
    assert_eq!(accessed(&events), 0);
}

#[test]
fn shackleton_grid_punishes_credits_from_cards() {
    let mut game = table(
        &["shackleton_grid", "paywall"],
        &["touchstone", "sure_gamble"],
    );
    let grid = install(&mut game, "shackleton_grid", HQ);
    let ice = install(&mut game, "paywall", HQ);
    next_action(&mut game, Side::Runner);
    let stone = install(&mut game, "touchstone", RIG);
    for _ in 0..3 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::GainCredit);
    }
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    assert_eq!(on_card(&game, stone, Counter::Credit), 1);
    let mut events = run(&mut game, ServerId::Hq);
    let wanted = [Choice::Rez(grid), Choice::Rez(ice), Choice::Trigger(grid)];
    events.extend(through_paying(&mut game, &wanted));
    assert_eq!(damage(&events), Some((DamageKind::Meat, 4)));
}

/// Like [`through`], but pays whenever there is a way to.
fn through_paying(game: &mut Game, wanted: &[Choice]) -> Vec<Event> {
    let mut events = Vec::new();
    while let Some(decision) = game.decision().cloned() {
        if decision.kind == DecisionKind::Action || decision.kind == DecisionKind::EndTurn {
            break;
        }
        let known = |choice: &&Choice| wanted.contains(choice);
        let pays = |choice: &&Choice| {
            matches!(
                choice,
                Choice::Pay(_) | Choice::PayFromCard { credits: 1, .. }
            )
        };
        let options = &decision.options;
        let choice = options.iter().find(known).or(options.iter().find(pays));
        let least = [Choice::Continue, Choice::Pass, Choice::Done];
        let least = least.iter().find(|choice| options.contains(choice));
        events.extend(choose(game, *choice.or(least).unwrap_or(&options[0])));
    }
    events
}

#[test]
fn melies_u_hides_which_campus_it_is_on() {
    let melies = "melies_u_only_the_brightest";
    let mut game = table_for(melies, &[], RUNNER, &[]);
    while kind(&game) != Some(DecisionKind::Option) {
        let first = game.decision().expect("the discard phase ends").options[0];
        choose(&mut game, first);
    }
    let sides = game.decision().expect("three backs").clone();
    assert_eq!((sides.side, sides.options.len()), (Side::Corp, 3));
    choose(&mut game, sides.options[0]);
    assert!(game.view(Side::Corp).own.other_side.is_some());
    assert!(game.view(Side::Runner).own.other_side.is_none());
    next_action(&mut game, Side::Runner);
    let front = game.view(Side::Runner).opponent.identity.def.id;
    assert_eq!(front, melies);
    let events = run_through(&mut game, ServerId::Hq, &[]);
    let looked = |event: &Event| {
        matches!(
            event,
            Event::LookedAt {
                side: Side::Corp,
                ..
            }
        )
    };
    let back = game.view(Side::Runner).opponent.identity.def.id;
    assert_ne!(back, melies);
    assert_eq!(events.iter().any(looked), back.starts_with("tenure_floors"));
    let before = credits(&game, Side::Corp);
    next_action(&mut game, Side::Corp);
    assert_eq!(game.view(Side::Runner).opponent.identity.def.id, melies);
    assert_eq!(
        credits(&game, Side::Corp),
        before,
        "it only pays on its front"
    );
}

#[test]
fn grubber_is_a_liability_on_a_central_server() {
    for (at, server, expected) in [(HQ, ServerId::Hq, 1), (NEW, REMOTE, 0)] {
        let mut game = table(&["grubber"], &[]);
        let ice = install(&mut game, "grubber", at);
        next_action(&mut game, Side::Runner);
        run(&mut game, server);
        through(&mut game, &[Choice::Rez(ice)]);
        assert_eq!(bad_publicity(&game), expected);
        until_quiet(&mut game);
    }
}

fn until_quiet(game: &mut Game) {
    if kind(game) != Some(DecisionKind::Action) {
        until(game, DecisionKind::Action);
    }
}
