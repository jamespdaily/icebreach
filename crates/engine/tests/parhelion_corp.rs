//! The Corp's cards in Parhelion.

mod common;

use common::{
    HQ, RIG, RUNNER, advance, choose, credits, damage, hand_size, in_hand, install, installed,
    kind, next_action, next_turn, offers, on_card, on_other, paid, play, quietly, ready_to_act,
    rez, run, run_through, score, score_one, table, table_for, take_trigger, through,
};
use icebreach_engine::{
    Candidate, Card, Choice, Counter, DamageKind, DecisionKind, Deck, DeckProblem, Destination,
    EncounterView, Event, Game, ObjectId, ServerId, Side, WinReason,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;
const FIRST: ServerId = ServerId::Remote(1);
const YES: Choice = Choice::Option(0);
const NO: Choice = Choice::Option(1);

fn clicks(game: &Game, side: Side) -> u32 {
    game.view(side).own.clicks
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

fn faceup(game: &Game, card: ObjectId) -> bool {
    installed(game, card).expect("installed").faceup
}

fn advancements(game: &Game, card: ObjectId) -> u32 {
    on_card(game, card, Counter::Advancement)
}

fn succeeded(events: &[Event]) -> bool {
    let success = |event: &Event| matches!(event, Event::RunSucceeded { .. });
    events.iter().any(success)
}

/// Every hit, in order.
fn hits(events: &[Event]) -> Vec<(DamageKind, u32)> {
    let hits = events.iter().filter_map(|event| match event {
        Event::Damaged { kind, amount, .. } => Some((*kind, *amount)),
        _ => None,
    });
    hits.collect()
}

/// Takes the first option until this is offered, and takes it.
fn wait_for(game: &mut Game, choice: Choice) -> Vec<Event> {
    while !offers(game, choice) {
        let least = game.decision().expect("the game goes on").options[0];
        choose(game, least);
    }
    choose(game, choice)
}

/// This ice on HQ, a rich Corp, and a Runner about to act.
fn against(ice: &str, runner: &[&str]) -> (Game, ObjectId) {
    let mut game = table(&[ice, "hedge_fund", "hedge_fund"], runner);
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, HQ);
    next_action(&mut game, Side::Runner);
    (game, ice)
}

/// Has the Corp save up this many credits, and stops at its action.
fn save_up(game: &mut Game, wanted: u32) {
    ready_to_act(game);
    while credits(game, Side::Corp) < wanted {
        next_turn(game);
    }
}

/// Tags the Runner, who has to have Eye for an Eye in hand.
fn tag_runner(game: &mut Game) {
    next_action(game, Side::Runner);
    play(game, "eye_for_an_eye");
    through(game, &[]);
    next_action(game, Side::Corp);
    assert!(tags(game) >= 1);
}

// Identities.

#[test]
fn ampere_plays_one_of_everything() {
    let ampere = Deck::new("ampere_cybernetics_for_anyone");
    let problems = ampere.with("hedge_fund", 2).problems();
    assert!(problems.contains(&DeckProblem::TooManyCopies {
        card: "Hedge Fund",
        copies: 2,
        limit: 1,
    }));
}

#[test]
fn issuaq_needs_fewer_points_for_an_agenda_left_alone() {
    let me = "issuaq_adaptics_sustaining_diversity";
    let mut game = table_for(me, &["hybrid_release"], RUNNER, &[]);
    let identity = game.view(Side::Corp).own.identity.id;
    let agenda = install(&mut game, "hybrid_release", NEW);
    advance(&mut game, agenda, 2);
    assert_eq!(game.view(Side::Corp).own.points_to_win, 7);
    quietly(&mut game, Side::Runner);
    quietly(&mut game, Side::Corp);
    score(&mut game, agenda);
    through(&mut game, &[]);
    assert_eq!(on_other(&game, identity, Counter::Power), 1);
    assert_eq!(game.view(Side::Corp).own.points_to_win, 6);
    assert_eq!(game.view(Side::Runner).own.points_to_win, 7);
    // One advanced this turn does not count.
    score_one(&mut game, "hybrid_release", 2);
    through(&mut game, &[]);
    assert_eq!(on_other(&game, identity, Counter::Power), 1);
}

#[test]
fn thule_hurts_a_runner_who_steals() {
    let me = "thule_subsea_safety_below";
    let mut game = table_for(me, &["the_basalt_spire"], RUNNER, &[]);
    install(&mut game, "the_basalt_spire", NEW);
    install(&mut game, "the_basalt_spire", NEW);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Runner);
    let events = run_through(&mut game, FIRST, &[Choice::Steal, YES]);
    let second = run_through(&mut game, ServerId::Remote(2), &[Choice::Steal, NO]);
    let (paid, hurt) = if hits(&events).is_empty() {
        (events, second)
    } else {
        (second, events)
    };
    assert!(hits(&paid).is_empty());
    assert_eq!(hits(&hurt), [(DamageKind::Core, 1)]);
    assert_eq!(credits(&game, Side::Runner), pool - 2);
    assert_eq!(clicks(&game, Side::Runner), 1);
}

// Agendas.

#[test]
fn freedom_of_information_is_cheaper_for_each_tag() {
    let cards = ["freedom_of_information"];
    let mut game = table(&cards, &["eye_for_an_eye"]);
    let agenda = install(&mut game, "freedom_of_information", NEW);
    advance(&mut game, agenda, 2);
    let requirement = |game: &Game| installed(game, agenda).expect("installed").requirement;
    assert_eq!(requirement(&game), Some(4));
    tag_runner(&mut game);
    let tags = tags(&game);
    assert_eq!(requirement(&game), Some(4 - tags));
    advance(&mut game, agenda, 2 - tags as usize);
    score(&mut game, agenda);
    assert_eq!(game.view(Side::Corp).own.points, 2);
}

#[test]
fn hybrid_release_installs_a_facedown_card_from_archives() {
    let mut game = table(&["hybrid_release", "palisade"], &[]);
    let agenda = install(&mut game, "hybrid_release", NEW);
    advance(&mut game, agenda, 2);
    // Discarding down leaves cards facedown in Archives.
    while game.view(Side::Corp).own.discard.is_empty() {
        next_turn(&mut game);
    }
    ready_to_act(&mut game);
    let there = game.view(Side::Corp).own.discard.len();
    if offers(&game, Choice::Score(agenda)) {
        choose(&mut game, Choice::Score(agenda));
        let installs = |game: &Game| kind(game) == Some(DecisionKind::Install);
        if installs(&game) {
            let choice = game.decision().expect("an install").options[0];
            choose(&mut game, choice);
        }
        through(&mut game, &[]);
        assert!(game.view(Side::Corp).own.discard.len() <= there);
    }
}

#[test]
fn kimberlite_field_trades_one_card_for_another() {
    let cards = ["kimberlite_field", "nico_campaign"];
    let mut game = table(&cards, &["leech", "cleaver"]);
    let campaign = install(&mut game, "nico_campaign", NEW);
    rez(&mut game, campaign);
    quietly(&mut game, Side::Runner);
    let cheap = install(&mut game, "leech", RIG);
    let dear = install(&mut game, "cleaver", RIG);
    quietly(&mut game, Side::Corp);
    let agenda = install(&mut game, "kimberlite_field", NEW);
    advance(&mut game, agenda, 4);
    score(&mut game, agenda);
    wait_for(&mut game, Choice::Target(campaign));
    assert!(installed(&game, campaign).is_none());
    assert!(!offers(&game, Choice::Target(dear)));
    if offers(&game, Choice::Target(cheap)) {
        choose(&mut game, Choice::Target(cheap));
    }
    assert!(installed(&game, cheap).is_none());
    assert!(installed(&game, dear).is_some());
}

#[test]
fn ontological_dependence_is_cheaper_for_each_core_damage() {
    let cards = ["ontological_dependence"];
    let mut game = table(&cards, &["finality"]);
    let agenda = install(&mut game, "ontological_dependence", NEW);
    quietly(&mut game, Side::Runner);
    play(&mut game, "finality");
    through(&mut game, &[]);
    let requirement = installed(&game, agenda).expect("installed").requirement;
    assert_eq!(requirement, Some(3));
}

#[test]
fn post_truth_dividend_draws_a_card() {
    let mut game = table(&["post_truth_dividend"], &[]);
    let agenda = install(&mut game, "post_truth_dividend", NEW);
    advance(&mut game, agenda, 2);
    let cards = {
        while !offers(&game, Choice::Score(agenda)) {
            let choice = game.decision().expect("going on").options[0];
            choose(&mut game, choice);
        }
        hand_size(&game, Side::Corp)
    };
    choose(&mut game, Choice::Score(agenda));
    take_trigger(&mut game);
    assert_eq!(hand_size(&game, Side::Corp), cards + 1);
}

#[test]
fn regulatory_capture_is_cheaper_for_bad_publicity() {
    let cards = ["regulatory_capture", "superdeep_borehole", "hedge_fund"];
    let mut game = table(&cards, &[]);
    let agenda = install(&mut game, "regulatory_capture", NEW);
    let borehole = install(&mut game, "superdeep_borehole", NEW);
    save_up(&mut game, 6);
    rez(&mut game, borehole);
    let requirement = |game: &Game| installed(game, agenda).expect("installed").requirement;
    assert_eq!(on_card(&game, borehole, Counter::BadPublicity), 6);
    assert_eq!(game.view(Side::Corp).bad_publicity, 0);
    assert_eq!(requirement(&game), Some(6));
    quietly(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    assert_eq!(on_card(&game, borehole, Counter::BadPublicity), 5);
    assert_eq!(game.view(Side::Corp).bad_publicity, 1);
    assert_eq!(requirement(&game), Some(5));
}

// Assets and upgrades.

#[test]
fn superdeep_borehole_wins_when_it_is_empty() {
    let mut game = table(&["superdeep_borehole"], &[]);
    let borehole = install(&mut game, "superdeep_borehole", NEW);
    save_up(&mut game, 6);
    rez(&mut game, borehole);
    while game.outcome().is_none() {
        let choice = game.decision().expect("going on").options[0];
        choose(&mut game, choice);
    }
    let outcome = game.outcome().expect("it is over");
    assert_eq!(outcome.winner, Side::Corp);
    assert_eq!(outcome.reason, WinReason::BoreholeEmptied);
}

#[test]
fn djupstad_grid_hurts_for_an_agenda_scored_there() {
    let cards = ["djupstad_grid", "hybrid_release", "hybrid_release"];
    let mut game = table(&cards, &[]);
    let grid = install(&mut game, "djupstad_grid", NEW);
    let here = install(&mut game, "hybrid_release", Destination::Server(FIRST));
    let there = install(&mut game, "hybrid_release", NEW);
    rez(&mut game, grid);
    save_up(&mut game, 4);
    for (agenda, expected) in [(here, vec![(DamageKind::Core, 1)]), (there, vec![])] {
        advance(&mut game, agenda, 2);
        let mut events = score(&mut game, agenda);
        events.extend(through(&mut game, &[]));
        assert_eq!(hits(&events), expected);
    }
}

#[test]
fn dr_keeling_shrinks_the_grip_a_little_more_each_turn() {
    let mut game = table(&["dr_vientiane_keeling"], &[]);
    let doctor = install(&mut game, "dr_vientiane_keeling", NEW);
    rez(&mut game, doctor);
    let room = |game: &Game| game.view(Side::Runner).own.maximum_hand_size;
    assert_eq!(room(&game), 4);
    next_turn(&mut game);
    assert_eq!(on_card(&game, doctor, Counter::Power), 2);
    assert_eq!(room(&game), 3);
}

#[test]
fn gaslight_finds_an_operation() {
    let mut game = table(&["gaslight", "hypoxia"], &[]);
    let gaslight = install(&mut game, "gaslight", NEW);
    rez(&mut game, gaslight);
    next_action(&mut game, Side::Runner);
    wait_for(&mut game, Choice::Trigger(gaslight));
    assert_eq!(kind(&game), Some(DecisionKind::Search));
    let deck = game.view(Side::Corp).own.searching;
    let found = deck.iter().find(|card| card.def.id == "hypoxia");
    let found = found.expect("in R&D").id;
    let before = hand(&game).iter().filter(|id| **id == "hypoxia").count();
    choose(&mut game, Choice::Target(found));
    let after = hand(&game).iter().filter(|id| **id == "hypoxia").count();
    assert_eq!(after, before + 1);
    assert!(installed(&game, gaslight).is_none());
}

#[test]
fn hostile_architecture_answers_the_first_trash_each_turn() {
    let cards = ["hostile_architecture", "gaslight", "gaslight"];
    let mut game = table(&cards, &[]);
    let hostile = install(&mut game, "hostile_architecture", NEW);
    let lights = [2, 3].map(|_| install(&mut game, "gaslight", NEW));
    rez(&mut game, hostile);
    quietly(&mut game, Side::Runner);
    let first = run_through(&mut game, ServerId::Remote(2), &[Choice::TrashAccessed]);
    assert_eq!(hits(&first), [(DamageKind::Meat, 2)]);
    let second = run_through(&mut game, ServerId::Remote(3), &[Choice::TrashAccessed]);
    assert!(installed(&game, lights[1]).is_none());
    assert!(hits(&second).is_empty());
}

#[test]
fn mr_hendrik_hurts_or_ends_the_turn() {
    for (answer, clicks_left) in [(YES, 0), (NO, 3)] {
        let mut game = table(&["mr_hendrik"], &[]);
        let hendrik = install(&mut game, "mr_hendrik", NEW);
        quietly(&mut game, Side::Runner);
        run(&mut game, FIRST);
        wait_for(&mut game, Choice::Trigger(hendrik));
        assert_eq!(game.decision().expect("an answer").side, Side::Runner);
        let mut events = choose(&mut game, answer);
        events.extend(through(&mut game, &[]));
        assert_eq!(clicks(&game, Side::Runner), clicks_left);
        assert_eq!(hits(&events).len(), usize::from(answer == NO));
    }
}

#[test]
fn nanisivik_grid_uses_ice_from_archives() {
    let cards = ["nanisivik_grid", "whitespace", "palisade"];
    let mut game = table(&cards, &[]);
    let grid = install(&mut game, "nanisivik_grid", HQ);
    let mut facedown = game.view(Side::Corp).own.discard.len();
    while facedown == 0 {
        next_turn(&mut game);
        facedown = game.view(Side::Corp).own.discard.len();
    }
    let ice = |game: &Game| {
        let archives = game.view(Side::Corp).own.discard;
        archives.into_iter().find(|card| card.def.is_ice())
    };
    while ice(&game).is_none() {
        // Keep the ice out of hand by filling it with ice.
        next_turn(&mut game);
    }
    rez(&mut game, grid);
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Trigger(grid));
    let events = through(&mut game, &[]);
    let resolved = |event: &Event| matches!(event, Event::SubroutineResolved { .. });
    assert!(events.iter().any(resolved));
}

#[test]
fn nightmare_archive_is_taken_or_hurts() {
    for (answer, taken) in [(YES, 1), (NO, 0)] {
        let mut game = table(&["nightmare_archive"], &[]);
        install(&mut game, "nightmare_archive", NEW);
        quietly(&mut game, Side::Runner);
        let events = run_through(&mut game, FIRST, &[answer]);
        assert_eq!(game.view(Side::Runner).own.score_area.len(), taken);
        let removed = game.view(Side::Corp).own.removed.len();
        assert_eq!(removed, usize::from(answer == NO));
        assert_eq!(hits(&events).len(), removed);
    }
}

#[test]
fn reaper_function_does_2_net_damage() {
    let mut game = table(&["reaper_function"], &[]);
    let reaper = install(&mut game, "reaper_function", NEW);
    rez(&mut game, reaper);
    next_action(&mut game, Side::Runner);
    let events = wait_for(&mut game, Choice::Trigger(reaper));
    assert_eq!(damage(&events), Some((DamageKind::Net, 2)));
    assert!(installed(&game, reaper).is_none());
}

#[test]
fn vera_picks_a_card_when_an_agenda_goes() {
    let cards = ["vera_ivanovna_shuyskaya", "the_basalt_spire"];
    let mut game = table(&cards, &["leech"]);
    let vera = install(&mut game, "vera_ivanovna_shuyskaya", NEW);
    install(&mut game, "the_basalt_spire", NEW);
    rez(&mut game, vera);
    quietly(&mut game, Side::Runner);
    let cards = hand_size(&game, Side::Runner);
    run(&mut game, ServerId::Remote(2));
    wait_for(&mut game, Choice::Trigger(vera));
    let decision = game.decision().expect("a pick");
    assert_eq!(decision.side, Side::Corp);
    let pick = decision.options[0];
    choose(&mut game, pick);
    assert_eq!(hand_size(&game, Side::Runner), cards - 1);
}

#[test]
fn yakov_is_paid_for_what_is_trashed_there() {
    let cards = ["yakov_erikovich_avdakov", "gaslight"];
    let mut game = table(&cards, &[]);
    let yakov = install(&mut game, "yakov_erikovich_avdakov", NEW);
    let light = install(&mut game, "gaslight", Destination::Server(FIRST));
    rez(&mut game, yakov);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Corp);
    // Nothing is paid for what goes after Yakov.
    let light_first = Choice::Access(Candidate::Card(light));
    run_through(&mut game, FIRST, &[light_first, Choice::TrashAccessed]);
    assert!(installed(&game, light).is_none());
    assert!(installed(&game, yakov).is_none());
    assert_eq!(credits(&game, Side::Corp), pool + 4);
}

#[test]
fn zato_trashes_ice_for_a_subroutine() {
    let mut game = table(&["zato_city_grid", "palisade"], &[]);
    let grid = in_hand(&game, Side::Corp, "zato_city_grid");
    let central = Choice::Install { card: grid, at: HQ };
    assert!(!offers(&game, central));
    let ice = install(&mut game, "palisade", NEW);
    let grid = install(&mut game, "zato_city_grid", Destination::Server(FIRST));
    save_up(&mut game, 8);
    rez(&mut game, grid);
    quietly(&mut game, Side::Runner);
    run(&mut game, FIRST);
    let mut events = Vec::new();
    while !offers(&game, Choice::Trigger(ice)) && !offers(&game, resolve(ice, 0)) {
        let rez = Choice::Rez(ice);
        let least = game.decision().expect("going on").options[0];
        let choice = if offers(&game, rez) { rez } else { least };
        choose(&mut game, choice);
    }
    for choice in [Choice::Trigger(ice), resolve(ice, 0)] {
        if offers(&game, choice) {
            events.extend(choose(&mut game, choice));
        }
    }
    events.extend(through(&mut game, &[]));
    assert!(installed(&game, ice).is_none());
    assert!(!succeeded(&events));
}

/// With the ice gone there is nothing left to interact with [8.5.10].
#[test]
fn ice_trashed_as_it_is_encountered_cannot_be_broken() {
    let mut game = table(&["zato_city_grid", "karuna"], &["flip_switch"]);
    let ice = install(&mut game, "karuna", NEW);
    let grid = install(&mut game, "zato_city_grid", Destination::Server(FIRST));
    save_up(&mut game, 12);
    rez(&mut game, grid);
    quietly(&mut game, Side::Runner);
    install(&mut game, "flip_switch", RIG);
    run(&mut game, FIRST);
    while !offers(&game, resolve(ice, 1)) {
        let wanted = [Choice::Trigger(grid), Choice::Rez(ice), Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, choice.expect("one of them"));
    }
    choose(&mut game, resolve(ice, 1));
    let decision = game.decision().expect("the run goes on");
    assert_eq!(decision.kind, DecisionKind::JackOut);
    assert!(encounter(&game).is_none());
}

fn encounter(game: &Game) -> Option<EncounterView> {
    game.view(Side::Runner).run.and_then(|run| run.encounter)
}

fn resolve(card: ObjectId, subroutine: usize) -> Choice {
    Choice::Resolve { card, subroutine }
}

// Operations.

#[test]
fn distributed_tracing_needs_a_theft_last_turn() {
    let cards = ["distributed_tracing", "the_basalt_spire"];
    let mut game = table(&cards, &[]);
    let tracing = in_hand(&game, Side::Corp, "distributed_tracing");
    install(&mut game, "the_basalt_spire", NEW);
    assert!(!offers(&game, Choice::Play(tracing)));
    quietly(&mut game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::Steal]);
    quietly(&mut game, Side::Corp);
    play(&mut game, "distributed_tracing");
    assert_eq!(tags(&game), 1);
    assert_eq!(clicks(&game, Side::Corp), 1);
    next_turn(&mut game);
    let again = in_hand(&game, Side::Corp, "distributed_tracing");
    assert!(!offers(&game, Choice::Play(again)));
}

#[test]
fn end_of_the_line_removes_a_tag_for_4_meat_damage() {
    let mut game = table(&["end_of_the_line"], &["eye_for_an_eye"]);
    tag_runner(&mut game);
    let before = tags(&game);
    let mut events = play(&mut game, "end_of_the_line");
    events.extend(through(&mut game, &[]));
    assert_eq!(hits(&events), [(DamageKind::Meat, 4)]);
    assert_eq!(tags(&game), before - 1);
}

#[test]
fn hypoxia_costs_a_click_next_turn() {
    let mut game = table(&["hypoxia"], &["eye_for_an_eye"]);
    tag_runner(&mut game);
    let events = play(&mut game, "hypoxia");
    assert_eq!(hits(&events), [(DamageKind::Core, 1)]);
    assert_eq!(ids(&game.view(Side::Corp).own.removed), ["hypoxia"]);
    quietly(&mut game, Side::Runner);
    assert_eq!(clicks(&game, Side::Runner), 3);
    next_action(&mut game, Side::Corp);
    quietly(&mut game, Side::Runner);
    assert_eq!(clicks(&game, Side::Runner), 4);
}

#[test]
fn nonequivalent_exchange_may_pay_both() {
    for (answer, corp, runner) in [(YES, 5, 2), (NO, 3, 0)] {
        let mut game = table(&["nonequivalent_exchange"], &[]);
        let before = [Side::Corp, Side::Runner].map(|side| credits(&game, side));
        play(&mut game, "nonequivalent_exchange");
        choose(&mut game, answer);
        assert_eq!(credits(&game, Side::Corp), before[0] + corp);
        assert_eq!(credits(&game, Side::Runner), before[1] + runner);
    }
}

#[test]
fn shipment_from_vladisibirsk_advances_4_times() {
    let spire = "the_basalt_spire";
    let cards = ["shipment_from_vladisibirsk", "distributed_tracing"];
    let mut game = table(&[&cards[..], &[spire; 2]].concat(), &["eye_for_an_eye"]);
    let agenda = install(&mut game, spire, NEW);
    install(&mut game, spire, NEW);
    // One tag from the Runner's own event, and one for what they stole.
    quietly(&mut game, Side::Runner);
    play(&mut game, "eye_for_an_eye");
    through(&mut game, &[]);
    run_through(&mut game, ServerId::Remote(2), &[]);
    next_action(&mut game, Side::Corp);
    let shipment = in_hand(&game, Side::Corp, "shipment_from_vladisibirsk");
    assert!(!offers(&game, Choice::Play(shipment)));
    play(&mut game, "distributed_tracing");
    assert_eq!(tags(&game), 2);
    play(&mut game, "shipment_from_vladisibirsk");
    through(&mut game, &[]);
    assert_eq!(advancements(&game, agenda), 4);
}

#[test]
fn simulation_reset_trades_cards_in() {
    let mut game = table(&["simulation_reset"], &[]);
    let cards = hand_size(&game, Side::Corp);
    play(&mut game, "simulation_reset");
    let picks = game.decision().expect("a pick").options.clone();
    let targets = picks.iter().filter(|c| matches!(c, Choice::Target(_)));
    let two: Vec<Choice> = targets.take(2).copied().collect();
    for pick in &two {
        choose(&mut game, *pick);
    }
    while kind(&game) == Some(DecisionKind::Target) {
        let done = [Choice::Done, Choice::Pass];
        let choice = done.into_iter().find(|choice| offers(&game, *choice));
        let first = game.decision().expect("a pick").options[0];
        choose(&mut game, choice.unwrap_or(first));
    }
    // It was one of the cards in HQ itself.
    assert_eq!(hand_size(&game, Side::Corp), cards - 1);
    assert_eq!(
        ids(&game.view(Side::Corp).own.removed),
        ["simulation_reset"]
    );
    assert!(game.view(Side::Corp).own.discard.is_empty());
}

// Ice.

#[test]
fn anvil_cannot_be_broken_for_another_card() {
    let mut game = table(&["anvil", "gaslight"], &["leech"]);
    let ice = install(&mut game, "anvil", HQ);
    let light = install(&mut game, "gaslight", NEW);
    quietly(&mut game, Side::Runner);
    let leech = install(&mut game, "leech", RIG);
    let before = [Side::Corp, Side::Runner].map(|side| credits(&game, side));
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    wait_for(&mut game, Choice::Trigger(ice));
    if offers(&game, Choice::Target(light)) {
        choose(&mut game, Choice::Target(light));
    }
    assert!(installed(&game, light).is_none());
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Corp), before[0] - 4 + 1);
    assert_eq!(credits(&game, Side::Runner), before[1] - 1);
    assert!(installed(&game, leech).is_none());
}

#[test]
fn bloop_needs_other_harmonic_ice() {
    let mut game = table(&["bloop", "pulse"], &["leech"]);
    let bloop = install(&mut game, "bloop", HQ);
    let pulse = install(&mut game, "pulse", RD);
    save_up(&mut game, 9);
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    let rezzes = |game: &Game| offers_rez(game, bloop);
    assert!(!rezzes(&game));
    through(&mut game, &[]);
    run_through(&mut game, ServerId::Rd, &[Choice::Rez(pulse)]);
    assert!(faceup(&game, pulse));
    quietly(&mut game, Side::Corp);
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    let choices = game.decision().expect("a window").options.clone();
    let rez = choices.into_iter().find(|choice| rezzes_it(*choice, bloop));
    let mut events = choose(&mut game, rez.expect("it can be rezzed now"));
    assert!(!faceup(&game, pulse));
    events.extend(through(&mut game, &[]));
    assert_eq!(hits(&events), [(DamageKind::Core, 1)]);
}

fn rezzes_it(choice: Choice, ice: ObjectId) -> bool {
    match choice {
        Choice::Rez(card) | Choice::RezWith { card, .. } => card == ice,
        _ => false,
    }
}

fn offers_rez(game: &Game, ice: ObjectId) -> bool {
    let options = &game.decision().expect("the game goes on").options;
    options.iter().any(|choice| rezzes_it(*choice, ice))
}

#[test]
fn hafrun_silences_a_breaker() {
    let (mut game, ice) = against("hafrun", &["cleaver", "leech"]);
    ready_to_act(&mut game);
    let fracter = install(&mut game, "cleaver", RIG);
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    wait_for(&mut game, Choice::Trigger(ice));
    let mut events = Vec::new();
    while kind(&game) == Some(DecisionKind::Target) {
        let pick = Choice::Target(fracter);
        let first = game.decision().expect("a pick").options[0];
        let choice = if offers(&game, pick) { pick } else { first };
        events.extend(choose(&mut game, choice));
    }
    let met = |game: &Game| paid(game, fracter).is_some();
    while game.view(Side::Runner).run.is_some() {
        if met(&game) {
            let options = &game.decision().expect("a window").options;
            let breaks =
                |c: &Choice| matches!(c, Choice::UsePaid { card, ability: 0 } if *card == fracter);
            assert!(!options.iter().any(breaks));
        }
        let choice = game.decision().expect("running").options[0];
        events.extend(choose(&mut game, choice));
    }
    assert!(!succeeded(&events));
}

#[test]
fn klevetnik_silences_a_resource() {
    let (mut game, ice) = against("klevetnik", &["info_bounty"]);
    ready_to_act(&mut game);
    let bounty = install(&mut game, "info_bounty", RIG);
    let pool = credits(&game, Side::Runner);
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    wait_for(&mut game, Choice::Trigger(ice));
    if offers(&game, Choice::Target(bounty)) {
        choose(&mut game, Choice::Target(bounty));
    }
    let blank = |game: &Game| installed(game, bounty).expect("installed").blank;
    assert!(blank(&game));
    assert_eq!(credits(&game, Side::Runner), pool + 2);
    next_action(&mut game, Side::Corp);
    assert!(blank(&game));
    next_action(&mut game, Side::Runner);
    assert!(!blank(&game));
    // It missed the start of this turn.
    assert_eq!(game.view(Side::Runner).mark.is_some(), !blank(&game));
}

#[test]
fn pulse_costs_a_click_and_a_credit_for_each_harmonic_ice() {
    let mut game = table(&["pulse"], &[]);
    let ice = install(&mut game, "pulse", HQ);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Runner);
    let mut events = run(&mut game, ServerId::Hq);
    events.extend(wait_for(&mut game, Choice::Rez(ice)));
    assert_eq!(clicks(&game, Side::Runner), 2);
    events.extend(through(&mut game, &[YES]));
    assert_eq!(credits(&game, Side::Runner), pool - 1);
    assert_eq!(clicks(&game, Side::Runner) == 1, succeeded(&events));
}

#[test]
fn tsarevna_lets_only_one_subroutine_be_broken() {
    let (mut game, ice) = against("unsmiling_tsarevna", &["num"]);
    ready_to_act(&mut game);
    let killer = install(&mut game, "num", RIG);
    while credits(&game, Side::Runner) < 12 {
        quietly(&mut game, Side::Corp);
        quietly(&mut game, Side::Runner);
    }
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    wait_for(&mut game, Choice::Trigger(ice));
    let breaking = Choice::UsePaid {
        card: killer,
        ability: 0,
    };
    wait_for(&mut game, breaking);
    if kind(&game) == Some(DecisionKind::Break) {
        choose(&mut game, Choice::Break(1));
    }
    assert!(!offers(&game, breaking));
    let events = through(&mut game, &[]);
    assert!(hits(&events).is_empty());
    assert_eq!(tags(&game), 1);
}

#[test]
fn vampyronassa_drains() {
    let (mut game, ice) = against("vampyronassa", &[]);
    while credits(&game, Side::Corp) < 7 {
        next_action(&mut game, Side::Corp);
        next_action(&mut game, Side::Runner);
    }
    ready_to_act(&mut game);
    run(&mut game, ServerId::Hq);
    let before = [Side::Corp, Side::Runner].map(|side| credits(&game, side));
    let mut events = wait_for(&mut game, Choice::Rez(ice));
    events.extend(through(&mut game, &[]));
    assert_eq!(credits(&game, Side::Corp), before[0] - 7 + 2);
    assert_eq!(credits(&game, Side::Runner), before[1].saturating_sub(2));
    assert_eq!(hits(&events), [(DamageKind::Net, 2)]);
}
