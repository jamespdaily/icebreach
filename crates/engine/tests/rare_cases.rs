//! Cards that meet in ways their own tests do not cover.

mod common;

use common::{
    ARCHIVES, FIRST, HQ, NEW, RD, RIG, RUNNER, accessed, act, action_on, choose, corp_deck,
    credits, damage, facing, hand_size, in_hand, install, installed, kind, least, meet,
    next_action, offers, on_card, paid, play, quietly, ready_to_act, rez, run, run_through,
    runner_deck, runner_turn, save_up, score_one, started_with, strength, succeeded, table,
    table_for, tags, through, until_offered,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Deck, Destination, Event, Game, ObjectId, ServerId, Side,
};

/// Makes the first of these choices that is offered, or else does as little as
/// possible, until `side` next takes an action.
fn on_to(game: &mut Game, side: Side, choices: &[Choice]) -> Vec<Event> {
    let mut events = Vec::new();
    loop {
        let decision = game.decision().expect("the game goes on");
        if decision.kind == DecisionKind::Action && decision.side == side {
            return events;
        }
        let mut wanted = choices.iter().chain(&[Choice::Pass]);
        let choice = wanted.find(|choice| decision.options.contains(choice));
        let choice = *choice.unwrap_or(&decision.options[0]);
        events.extend(choose(game, choice));
    }
}

/// Does as little as possible until this card's ability can be used, and uses
/// it.
fn use_when_possible(game: &mut Game, card: ObjectId) -> Vec<Event> {
    loop {
        if let Some(ability) = paid(game, card) {
            return choose(game, ability);
        }
        least(game);
    }
}

fn breached(events: &[Event]) -> Vec<ServerId> {
    let breached = events.iter().filter_map(|event| match event {
        Event::Breached { server } => Some(*server),
        _ => None,
    });
    breached.collect()
}

fn shuffled(events: &[Event], whose: Side) -> bool {
    let shuffled = |event: &Event| matches!(event, Event::Shuffled { side } if *side == whose);
    events.iter().any(shuffled)
}

fn install_faceup(game: &mut Game, card: &str) -> ObjectId {
    ready_to_act(game);
    let card = in_hand(game, Side::Corp, card);
    choose(game, Choice::InstallFaceup { card, at: NEW });
    let servers = game.view(Side::Corp).servers;
    servers.last().expect("a remote").root[0].card.id
}

// Counters.

/// Only the counters a card is loaded with say when it is empty [10.9.3].
#[test]
fn losing_its_last_advancement_does_not_empty_the_borehole() {
    let corp = [
        "superdeep_borehole",
        "hearts_and_minds",
        "logjam",
        "sericulture_expansion",
    ];
    let mut game = table(&corp, &[]);
    let borehole = install(&mut game, "superdeep_borehole", NEW);
    let politics = install(&mut game, "hearts_and_minds", NEW);
    let ice = install(&mut game, "logjam", HQ);
    save_up(&mut game, 14);
    let trigger = score_one(&mut game, "sericulture_expansion", 4);
    on_to(
        &mut game,
        Side::Runner,
        &[Choice::Trigger(trigger), Choice::Target(borehole)],
    );
    assert_eq!(on_card(&game, borehole, Counter::Advancement), 2);
    rez(&mut game, borehole);
    rez(&mut game, politics);
    let moves = [
        Choice::Trigger(politics),
        Choice::Target(borehole),
        Choice::Target(ice),
    ];
    for left in [1, 0] {
        on_to(&mut game, Side::Corp, &moves);
        assert_eq!(on_card(&game, borehole, Counter::Advancement), left);
        quietly(&mut game, Side::Runner);
    }
    assert!(on_card(&game, borehole, Counter::BadPublicity) > 0);
    assert!(game.outcome().is_none());
}

// What cards may do to each other.

#[test]
fn arruaceiras_crew_cannot_trash_kessleroid() {
    let runner = Deck::new(RUNNER).with("arruaceiras_crew", 30);
    let (mut game, ice) = facing("kessleroid", HQ, runner, &["arruaceiras_crew"]);
    let crew = install(&mut game, "arruaceiras_crew", RIG);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    let weaken = paid(&game, crew).expect("it takes a tag");
    choose(&mut game, weaken);
    if let Some(smash) = paid(&game, crew) {
        choose(&mut game, smash);
    }
    assert!(installed(&game, ice).is_some());
}

#[test]
fn chisel_cannot_trash_kessleroid() {
    let mut game = table(&["kessleroid"], &["chisel"]);
    let ice = install(&mut game, "kessleroid", HQ);
    quietly(&mut game, Side::Runner);
    let chisel = install(&mut game, "chisel", Destination::On(ice));
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert_eq!(on_card(&game, chisel, Counter::Virus), 1);
    assert_eq!(strength(&game, ice), Some(0));
    run_through(&mut game, ServerId::Hq, &[]);
    assert!(installed(&game, ice).is_some());
}

#[test]
fn an_agenda_is_never_rezzed() {
    let corp = [
        "elivagar_bifurcation",
        "refuge_campaign",
        "sacrifice_zone_expansion",
    ];
    let mut game = table(&corp, &[]);
    let public = install_faceup(&mut game, "sacrifice_zone_expansion");
    let campaign = install(&mut game, "refuge_campaign", NEW);
    rez(&mut game, campaign);
    let agenda = score_one(&mut game, "elivagar_bifurcation", 2);
    if offers(&game, Choice::Trigger(agenda)) {
        choose(&mut game, Choice::Trigger(agenda));
    }
    assert!(offers(&game, Choice::Target(campaign)));
    assert!(!offers(&game, Choice::Target(public)));
}

#[test]
fn charm_offensive_leaves_a_faceup_agenda() {
    let public = "sacrifice_zone_expansion";
    let mut game = table(&[public, public], &["charm_offensive"]);
    let agenda = install_faceup(&mut game, public);
    while game.view(Side::Corp).own.discard.is_empty() {
        let copy = in_hand(&game, Side::Corp, public);
        let wanted = [Choice::Discard(copy), Choice::Draw, Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
        let first = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice.unwrap_or(first));
    }
    quietly(&mut game, Side::Runner);
    play(&mut game, "charm_offensive");
    through(&mut game, &[Choice::Target(agenda), Choice::Steal]);
    assert!(installed(&game, agenda).is_some());
}

/// Host ice loses the ability that lets it be advanced.
#[test]
fn ice_under_hush_cannot_be_advanced() {
    let corp = [
        "flood_the_market",
        "colossus",
        "superconducting_hub",
        "vertigo",
    ];
    let mut game = table(&corp, &["hush"]);
    let ice = install(&mut game, "colossus", HQ);
    let agenda = install(&mut game, "superconducting_hub", NEW);
    install(&mut game, "vertigo", Destination::Server(FIRST));
    quietly(&mut game, Side::Runner);
    assert!(kind(&game) == Some(DecisionKind::Action));
    install(&mut game, "hush", Destination::On(ice));
    quietly(&mut game, Side::Corp);
    save_up(&mut game, 5);
    assert!(!offers(&game, Choice::Advance(ice)));
    play(&mut game, "flood_the_market");
    // With one card to choose from there may be nothing to ask.
    if kind(&game) == Some(DecisionKind::Target) {
        assert!(!offers(&game, Choice::Target(ice)));
        choose(&mut game, Choice::Target(agenda));
    }
    assert_eq!(on_card(&game, agenda, Counter::Advancement), 1);
}

#[test]
fn ivik_is_cheaper_for_ice_that_became_a_code_gate() {
    let mut game = table(&["ivik", "lycian_multi_munition"], &[]);
    let ivik = install(&mut game, "ivik", RD);
    let other = install(&mut game, "lycian_multi_munition", HQ);
    save_up(&mut game, 5);
    quietly(&mut game, Side::Runner);
    let cost = |game: &Game| {
        let view = game.view(Side::Corp);
        let mut ice = view.servers.iter().flat_map(|server| &server.ice);
        ice.find(|ice| ice.card.id == ivik).expect("there").rez_cost
    };
    let before = cost(&game).expect("it is not rezzed");
    // As a code gate.
    run_through(
        &mut game,
        ServerId::Hq,
        &[Choice::Rez(other), Choice::Option(1)],
    );
    assert_eq!(cost(&game), Some(before - 1));
}

// Runs that do not go as planned.

/// A run that reaches the server is not unsuccessful, even if a card keeps it
/// from being successful [6.8.4a].
#[test]
fn hannah_goes_unnoticed_when_success_is_denied() {
    let corp = ["transport_monopoly", "regolith_mining_license"];
    let mut game = table(&corp, &["hannah_wheels_pilintra"]);
    let agenda = score_one(&mut game, "transport_monopoly", 4);
    install(&mut game, "regolith_mining_license", NEW);
    quietly(&mut game, Side::Runner);
    let hannah = install(&mut game, "hannah_wheels_pilintra", RIG);
    ready_to_act(&mut game);
    act(&mut game, hannah);
    use_when_possible(&mut game, agenda);
    let events = through(&mut game, &[]);
    assert_eq!(breached(&events).len(), 1);
    assert_eq!(tags(&game), 0);
}

#[test]
fn a_run_denied_success_needs_no_backup_plan() {
    let mut game = table(&["transport_monopoly"], &["always_have_a_backup_plan"]);
    let agenda = score_one(&mut game, "transport_monopoly", 4);
    quietly(&mut game, Side::Runner);
    play(&mut game, "always_have_a_backup_plan");
    choose(&mut game, Choice::Run(ServerId::Hq));
    use_when_possible(&mut game, agenda);
    let events = through(&mut game, &[Choice::Run(ServerId::Hq)]);
    assert_eq!(breached(&events), [ServerId::Hq]);
}

/// "When that run is successful" holds on whatever server that is.
#[test]
fn light_the_fire_burns_archives_if_the_runner_is_moved_there() {
    let corp = ["proprionegation", "manegarm_skunkworks", "palisade"];
    let mut game = table(&corp, &["light_the_fire"]);
    let upgrade = install(&mut game, "manegarm_skunkworks", ARCHIVES);
    install(&mut game, "palisade", NEW);
    let agenda = score_one(&mut game, "proprionegation", 4);
    quietly(&mut game, Side::Runner);
    let fire = install(&mut game, "light_the_fire", RIG);
    act(&mut game, fire);
    if offers(&game, Choice::Run(FIRST)) {
        choose(&mut game, Choice::Run(FIRST));
    }
    use_when_possible(&mut game, agenda);
    let events = through(&mut game, &[]);
    assert_eq!(breached(&events), [ServerId::Archives]);
    assert!(installed(&game, upgrade).is_none());
}

/// "If successful" is about the run on HQ [6.7.4a].
#[test]
fn beatriz_does_not_get_into_rd_unless_the_run_on_hq_succeeds() {
    let mut game = table(&["flagship"], &["beatriz_friere_gonzalez"]);
    let upgrade = install(&mut game, "flagship", HQ);
    quietly(&mut game, Side::Runner);
    let friend = install(&mut game, "beatriz_friere_gonzalez", RIG);
    ready_to_act(&mut game);
    act(&mut game, friend);
    let events = through(&mut game, &[Choice::Rez(upgrade)]);
    assert_eq!(breached(&events), [ServerId::Hq]);

    let mut game = table(
        &["proprionegation", "palisade"],
        &["beatriz_friere_gonzalez"],
    );
    let agenda = score_one(&mut game, "proprionegation", 4);
    install(&mut game, "palisade", HQ);
    quietly(&mut game, Side::Runner);
    let friend = install(&mut game, "beatriz_friere_gonzalez", RIG);
    ready_to_act(&mut game);
    act(&mut game, friend);
    use_when_possible(&mut game, agenda);
    let bound = game.view(Side::Runner).run.expect("running").bound_for;
    assert_eq!(bound, ServerId::Archives);
    let events = through(&mut game, &[]);
    assert_eq!(breached(&events), [ServerId::Archives]);
}

/// Mu Safecracker adds a card "when you breach HQ", which this does not.
#[test]
fn mu_safecracker_sees_nothing_more_in_rd_for_a_run_on_hq() {
    let runner = ["mu_safecracker", "mantle", "beatriz_friere_gonzalez"];
    let mut game = runner_turn(&[], &runner);
    let cracker = install(&mut game, "mu_safecracker", RIG);
    install(&mut game, "mantle", RIG);
    quietly(&mut game, Side::Corp);
    quietly(&mut game, Side::Runner);
    let friend = install(&mut game, "beatriz_friere_gonzalez", RIG);
    ready_to_act(&mut game);
    act(&mut game, friend);
    let events = through(&mut game, &[Choice::Trigger(cracker)]);
    assert_eq!(breached(&events), [ServerId::Rd]);
    assert_eq!(accessed(&events), 2, "one, and one for Beatriz");
}

/// The credits on Aircheck can be spent as soon as they are there.
#[test]
fn aircheck_pays_what_a_run_costs() {
    let sea = "earth_station_sea_headquarters";
    let mut game = table_for(sea, &["hedge_fund"], RUNNER, &["aircheck"]);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Runner);
    play(&mut game, "aircheck");
    assert!(offers(&game, Choice::Run(ServerId::Hq)));
    choose(&mut game, Choice::Run(ServerId::Hq));
    let view = game.view(Side::Runner);
    assert_eq!(view.run.as_ref().expect("running").server, ServerId::Hq);
    assert_eq!(view.play_area[0].counters[Counter::Credit], 3);
    assert_eq!(view.own.credits, pool - 1, "only for playing it");
}

// Accessing.

#[test]
fn each_heliamphora_can_eat_a_card() {
    let runner = ["heliamphora", "heliamphora"];
    let mut game = table(&["hedge_fund", "hedge_fund"], &runner);
    for _ in 0..3 {
        ready_to_act(&mut game);
        play(&mut game, "hedge_fund");
    }
    quietly(&mut game, Side::Runner);
    let plants = [(); 2].map(|()| install(&mut game, "heliamphora", RIG));
    let mut events = run(&mut game, ServerId::Archives);
    for plant in plants {
        while kind(&game) != Some(DecisionKind::Access) {
            least(&mut game);
        }
        let options = game.decision().expect("accessing").options.clone();
        let onto = |c: &Choice| matches!(c, Choice::HostInstead { on, .. } if *on == plant);
        let host = options.into_iter().find(onto).expect("it can be hosted");
        events.extend(choose(&mut game, host));
    }
    events.extend(through(&mut game, &[]));
    assert_eq!(game.view(Side::Runner).hosted.len(), 2);
    assert_eq!(accessed(&events), 1);
}

/// Once the agenda is stolen it is not being accessed any more.
#[test]
fn whistleblower_steals_before_bangun_can_hurt() {
    let bangun = "bangun_when_disaster_strikes";
    let mut game = table_for(bangun, &["off_the_books"], RUNNER, &["whistleblower"]);
    install_faceup(&mut game, "off_the_books");
    quietly(&mut game, Side::Runner);
    let friend = install(&mut game, "whistleblower", RIG);
    let mut events = run(&mut game, FIRST);
    until_offered(&mut game, Choice::Trigger(friend));
    choose(&mut game, Choice::Trigger(friend));
    let name = icebreach_engine::cards::find("off_the_books");
    let name = Choice::Name(name.expect("a card").name());
    events.extend(choose(&mut game, name));
    events.extend(through(&mut game, &[]));
    assert_eq!(game.view(Side::Runner).own.score_area.len(), 1);
    assert_eq!(damage(&events), None);
    assert_eq!(tags(&game), 0);
}

#[test]
fn zato_trashes_ice_for_a_subroutine_it_gained() {
    let mut game = table(&["zato_city_grid", "echo"], &[]);
    let ice = install(&mut game, "echo", NEW);
    let grid = install(&mut game, "zato_city_grid", Destination::Server(FIRST));
    save_up(&mut game, 8);
    rez(&mut game, grid);
    quietly(&mut game, Side::Runner);
    run(&mut game, FIRST);
    let resolve = Choice::Resolve {
        card: ice,
        subroutine: 0,
    };
    let choices = [resolve, Choice::Trigger(grid), Choice::Rez(ice)];
    let events = through(&mut game, &choices);
    assert!(installed(&game, ice).is_none());
    assert!(!succeeded(&events));
}

// Agendas and decks.

#[test]
fn ip_enforcement_goes_by_the_printed_points() {
    let mut game = table(&["ip_enforcement", "project_vacheron"], &[]);
    install(&mut game, "project_vacheron", NEW);
    save_up(&mut game, 5);
    quietly(&mut game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::Steal]);
    assert_eq!(game.view(Side::Runner).own.score_area.len(), 1);
    quietly(&mut game, Side::Corp);
    // It is worth nothing to the Runner yet, but it says 3.
    let card = in_hand(&game, Side::Corp, "ip_enforcement");
    assert!(!offers(&game, Choice::Play(card)));
}

#[test]
fn beta_build_keeps_nothing_it_cannot_install() {
    // There is no ice to put Saci on.
    let mut game = runner_turn(&[], &["beta_build", "saci"]);
    let (held, deck) = (
        hand_size(&game, Side::Runner),
        game.view(Side::Runner).own.deck_size,
    );
    play(&mut game, "beta_build");
    while kind(&game) == Some(DecisionKind::Search) {
        let found = game.decision().expect("searching").options[0];
        choose(&mut game, found);
    }
    let events = through(&mut game, &[]);
    assert_eq!(breached(&events).len(), 1, "the run goes on regardless");
    assert_eq!(hand_size(&game, Side::Runner), held - 1);
    assert_eq!(game.view(Side::Runner).own.deck_size, deck);
}

/// Shuffling no cards into a deck still shuffles it.
#[test]
fn a_deck_is_shuffled_even_if_nothing_goes_in() {
    let mut game = table(&["moon_pool"], &["harmony_ar_therapy"]);
    let pool = install(&mut game, "moon_pool", NEW);
    rez(&mut game, pool);
    let mut events = use_when_possible(&mut game, pool);
    events.extend(through(&mut game, &[]));
    assert!(shuffled(&events, Side::Corp));

    quietly(&mut game, Side::Runner);
    let mut events = play(&mut game, "harmony_ar_therapy");
    events.extend(through(&mut game, &[]));
    assert!(shuffled(&events, Side::Runner));
}

/// The first card still was the first once it is gone.
#[test]
fn tranquility_home_grid_pays_once_a_turn() {
    let bass = "bass_ch1r180g4";
    let mut game = table(&["tranquility_home_grid", bass, bass], &[]);
    let grid = install(&mut game, "tranquility_home_grid", NEW);
    rez(&mut game, grid);
    save_up(&mut game, 8);
    quietly(&mut game, Side::Runner);
    quietly(&mut game, Side::Corp);
    let first = install(&mut game, bass, Destination::Server(FIRST));
    choose(&mut game, Choice::Option(0));
    rez(&mut game, first);
    ready_to_act(&mut game);
    assert!(action_on(&game, first).is_some());
    act(&mut game, first);
    ready_to_act(&mut game);
    assert!(installed(&game, first).is_none());
    install(&mut game, bass, Destination::Server(FIRST));
    assert_ne!(kind(&game), Some(DecisionKind::Option));
}

/// The Runner shuffles the stack even if the Corp picks nothing.
#[test]
fn touch_ups_shuffles_the_stack_whatever_is_picked() {
    let mut game = table(&["touch_ups", "superconducting_hub"], &["sure_gamble"]);
    ready_to_act(&mut game);
    let agenda = install(&mut game, "superconducting_hub", NEW);
    play(&mut game, "touch_ups");
    choose(&mut game, Choice::Target(agenda));
    choose(&mut game, Choice::Option(0));
    let events = choose(&mut game, Choice::Pass);
    assert!(shuffled(&events, Side::Runner));
}

/// A card whose ability outlives it does so for the rest of the run [9.12.5].
/// Without one that is when the breach is over.
#[test]
fn a_trashed_upgrade_is_forgotten_after_a_breach_outside_a_run() {
    let mut game = started_with(
        corp_deck("amaze_amusements", 20).with("offworld_office", 20),
        runner_deck("cataloguer", 10).with("sure_gamble", 30),
        &["amaze_amusements", "cataloguer", "sure_gamble"],
    );
    let amaze = install(&mut game, "amaze_amusements", RD);
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let list = install(&mut game, "cataloguer", RIG);
    run_through(
        &mut game,
        ServerId::Rd,
        &[Choice::Trigger(list), Choice::Rez(amaze)],
    );
    act(&mut game, list);
    through(&mut game, &[Choice::TrashAccessed]);
    assert!(installed(&game, amaze).is_none(), "it was trashed");
    let before = tags(&game);
    // The Corp draws until there is an agenda on top of R&D.
    loop {
        next_action(&mut game, Side::Runner);
        let events = run_through(&mut game, ServerId::Rd, &[]);
        if events.iter().any(|e| matches!(e, Event::Stolen { .. })) {
            break;
        }
    }
    assert_eq!(tags(&game), before);
}
