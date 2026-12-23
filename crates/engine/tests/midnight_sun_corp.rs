//! The Corp's cards in Midnight Sun.

mod common;

use common::{
    HQ, RIG, RUNNER, advance, choose, credits, hand_size, in_hand, install, installed, kind,
    offers, on_card, paid, play, quietly, ready_to_act, rez, run, run_through, score, table,
    table_for, through,
};
use icebreach_engine::{
    Card, CardType, Choice, Counter, DamageKind, DecisionKind, Destination, Event, Game, ObjectId,
    ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const ARCHIVES: Destination = Destination::Server(ServerId::Archives);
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

fn resolved(events: &[Event]) -> usize {
    let resolved = |event: &&Event| matches!(event, Event::SubroutineResolved { .. });
    events.iter().filter(resolved).count()
}

/// Every hit, in order.
fn hits(events: &[Event]) -> Vec<(DamageKind, u32)> {
    let hits = events.iter().filter_map(|event| match event {
        Event::Damaged { kind, amount, .. } => Some((*kind, *amount)),
        _ => None,
    });
    hits.collect()
}

/// Does as little as possible until this is offered, and takes it.
fn wait_for(game: &mut Game, choice: Choice) -> Vec<Event> {
    let mut events = Vec::new();
    while !offers(game, choice) {
        let decision = game.decision().expect("the game goes on");
        let pass = decision.options.contains(&Choice::Pass);
        let least = if pass {
            Choice::Pass
        } else {
            decision.options[0]
        };
        events.extend(choose(game, least));
    }
    events.extend(choose(game, choice));
    events
}

/// Has the Corp save up this many credits, and stops at its action.
fn save_up(game: &mut Game, wanted: u32) {
    ready_to_act(game);
    while credits(game, Side::Corp) < wanted {
        quietly(game, Side::Runner);
        quietly(game, Side::Corp);
    }
}

/// This ice on HQ, a rich Corp, and a Runner about to act.
fn against(ice: &str, corp: &[&str], runner: &[&str]) -> (Game, ObjectId) {
    let cards = [&[ice, "hedge_fund"], corp].concat();
    let mut game = table(&cards, runner);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, HQ);
    (game, ice)
}

/// Tags the Runner, who has to have Eye for an Eye in hand.
fn tag_runner(game: &mut Game) {
    quietly(game, Side::Runner);
    play(game, "eye_for_an_eye");
    through(game, &[]);
    quietly(game, Side::Corp);
    assert!(tags(game) >= 1);
}

/// Installs a card in a new remote server, advances it and rezzes it.
fn grown(game: &mut Game, card: &str, times: usize) -> ObjectId {
    let card = install(game, card, NEW);
    advance(game, card, times);
    rez(game, card);
    ready_to_act(game);
    card
}

// Identities.

#[test]
fn ob_finds_something_a_credit_cheaper_than_what_it_trashes() {
    let me = "ob_superheavy_logistics_extract_export_excel";
    // Refuge Campaign costs 4, and Anemone 3.
    let corp = ["extract", "refuge_campaign", "anemone", "hedge_fund"];
    let mut game = table_for(me, &corp, RUNNER, &[]);
    let identity = game.view(Side::Corp).own.identity.id;
    let campaign = install(&mut game, "refuge_campaign", NEW);
    play(&mut game, "hedge_fund");
    rez(&mut game, campaign);
    play(&mut game, "extract");
    let pool = credits(&game, Side::Corp);
    choose(&mut game, YES);
    if offers(&game, Choice::Target(campaign)) {
        choose(&mut game, Choice::Target(campaign));
    }
    choose(&mut game, Choice::Trigger(identity));
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    let found = game.view(Side::Corp).own.searching;
    let options = game.decision().expect("an install").options.clone();
    let cost = |id: ObjectId| found.iter().find(|card| card.id == id).map(|c| c.def.cost);
    let offered: Vec<ObjectId> = options
        .iter()
        .filter_map(|choice| match choice {
            Choice::Install { card, .. } => Some(*card),
            _ => None,
        })
        .collect();
    assert!(!offered.is_empty());
    assert!(
        offered
            .iter()
            .all(|id| cost(*id).is_none_or(|cost| cost == 3))
    );
    let first = *options
        .iter()
        .find(|choice| matches!(choice, Choice::Install { .. }))
        .expect("something to install");
    choose(&mut game, first);
    through(&mut game, &[]);
    let view = game.view(Side::Corp);
    let ice = view.servers.iter().flat_map(|server| &server.ice);
    let found = ice.chain(view.servers.iter().flat_map(|server| &server.root));
    let found: Vec<_> = found.filter(|card| card.faceup).collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].card.known.expect("rezzed").def.cost, 3);
    assert_eq!(credits(&game, Side::Corp), pool + 3);
}

#[test]
fn pravdivost_advances_a_card_after_the_first_successful_run() {
    let me = "pravdivost_consulting_political_solutions";
    let mut game = table_for(me, &["ubiquitous_vig", "refuge_campaign"], RUNNER, &[]);
    let identity = game.view(Side::Corp).own.identity.id;
    let vig = install(&mut game, "ubiquitous_vig", NEW);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    quietly(&mut game, Side::Runner);
    let wanted = [Choice::Trigger(identity), Choice::Target(vig)];
    run_through(&mut game, ServerId::Archives, &wanted);
    assert_eq!(advancements(&game, vig), 1);
    assert_eq!(advancements(&game, campaign), 0);
    run_through(&mut game, ServerId::Archives, &wanted);
    assert_eq!(advancements(&game, vig), 1);
}

// Agendas.

#[test]
fn artificial_cryptocrash_costs_the_runner_7_credits() {
    let mut game = table(&["artificial_cryptocrash"], &[]);
    let agenda = install(&mut game, "artificial_cryptocrash", NEW);
    advance(&mut game, agenda, 4);
    let before = credits(&game, Side::Runner);
    score(&mut game, agenda);
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Runner), before.saturating_sub(7));
}

#[test]
fn azef_protocol_cannot_be_scored_alone() {
    let mut game = table(&["azef_protocol", "refuge_campaign"], &[]);
    let agenda = install(&mut game, "azef_protocol", NEW);
    advance(&mut game, agenda, 3);
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Score(agenda)));
    save_up(&mut game, 5);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    let mut events = score(&mut game, agenda);
    events.extend(through(&mut game, &[]));
    assert_eq!(hits(&events), [(DamageKind::Meat, 2)]);
    assert!(installed(&game, campaign).is_none());
    assert_eq!(game.view(Side::Corp).own.points, 2);
}

/// Ob Superheavy's ability resolves between paying for Azef Protocol and scoring
/// it, as the example under [1.16.10] has it.
#[test]
fn an_agenda_replaced_while_it_is_paid_for_is_not_scored() {
    let me = "ob_superheavy_logistics_extract_export_excel";
    let corp = ["azef_protocol", "refuge_campaign", "moon_pool"];
    let mut game = table_for(me, &corp, RUNNER, &[]);
    let identity = game.view(Side::Corp).own.identity.id;
    let agenda = install(&mut game, "azef_protocol", NEW);
    advance(&mut game, agenda, 3);
    save_up(&mut game, 6);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    rez(&mut game, campaign);
    score(&mut game, agenda);
    let over_it = |choice: &Choice| matches!(choice, Choice::Install { at, .. } if *at == Destination::Server(FIRST));
    let mut game = through_to_install(game, identity);
    let options = game.decision().expect("an install").options.clone();
    let choice = options.into_iter().find(over_it).expect("it can go there");
    choose(&mut game, choice);
    through(&mut game, &[]);
    assert!(installed(&game, agenda).is_none());
    assert_eq!(game.view(Side::Corp).own.points, 0);
}

/// Has Ob Superheavy search for what it may install.
fn through_to_install(mut game: Game, identity: ObjectId) -> Game {
    while kind(&game) != Some(DecisionKind::Install) {
        let options = &game.decision().expect("something to pick").options;
        let search = Choice::Trigger(identity);
        let choice = if options.contains(&search) {
            search
        } else {
            options[0]
        };
        choose(&mut game, choice);
    }
    game
}

#[test]
fn blood_in_the_water_needs_as_much_as_the_runner_holds() {
    let mut game = table(&["blood_in_the_water"], &["sure_gamble"]);
    let agenda = install(&mut game, "blood_in_the_water", NEW);
    let requirement = |game: &Game| installed(game, agenda).expect("installed").requirement;
    assert_eq!(requirement(&game), Some(5));
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    assert_eq!(requirement(&game), Some(4));
}

#[test]
fn elivagar_bifurcation_derezzes_a_card() {
    let mut game = table(&["elivagar_bifurcation", "refuge_campaign"], &[]);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    rez(&mut game, campaign);
    let agenda = install(&mut game, "elivagar_bifurcation", NEW);
    advance(&mut game, agenda, 2);
    score(&mut game, agenda);
    let trigger = game.decision().expect("a choice").options[0];
    choose(&mut game, trigger);
    through(&mut game, &[Choice::Target(campaign)]);
    assert!(!faceup(&game, campaign));
}

#[test]
fn midnight_3_arcology_skips_the_discard_step() {
    let mut game = table(&["midnight_3_arcology"], &[]);
    let agenda = install(&mut game, "midnight_3_arcology", NEW);
    advance(&mut game, agenda, 4);
    let before = hand_size(&game, Side::Corp);
    score(&mut game, agenda);
    through(&mut game, &[]);
    assert_eq!(hand_size(&game, Side::Corp), before + 3);
    let discarded = game.view(Side::Corp).own.discard.len();
    while hand_size(&game, Side::Corp) <= 5 && clicks(&game, Side::Corp) > 0 {
        choose(&mut game, Choice::Draw);
        ready_to_act(&mut game);
    }
    let held = hand_size(&game, Side::Corp);
    quietly(&mut game, Side::Runner);
    assert!(held > 5);
    assert_eq!(hand_size(&game, Side::Corp), held);
    assert_eq!(game.view(Side::Corp).own.discard.len(), discarded);
    // The next one happens as always.
    quietly(&mut game, Side::Corp);
    quietly(&mut game, Side::Runner);
    assert_eq!(hand_size(&game, Side::Corp), 5);
}

#[test]
fn regenesis_takes_an_agenda_from_archives_if_nothing_went_there() {
    for (on, expected) in [(Side::Runner, 2), (Side::Corp, 1)] {
        let mut game = table(&["regenesis", "regenesis", "moon_pool"], &[]);
        let pool = install(&mut game, "moon_pool", NEW);
        let agenda = install(&mut game, "regenesis", NEW);
        advance(&mut game, agenda, 1);
        rez(&mut game, pool);
        ready_to_act(&mut game);
        if on == Side::Corp {
            quietly(&mut game, Side::Runner);
            quietly(&mut game, Side::Corp);
            advance(&mut game, agenda, 2);
        }
        // Moon Pool puts another there on this player's turn.
        while paid(&game, pool).is_none() || game.view(Side::Corp).active != on {
            let least = game.decision().expect("going on").options[0];
            choose(&mut game, least);
        }
        let other = in_hand(&game, Side::Corp, "regenesis");
        let empty = paid(&game, pool).expect("it can be used");
        choose(&mut game, empty);
        choose(&mut game, Choice::Target(other));
        while kind(&game) == Some(DecisionKind::Target) {
            let stop = [Choice::Pass, Choice::Done];
            let stop = stop.into_iter().find(|choice| offers(&game, *choice));
            choose(&mut game, stop.expect("no more are needed"));
        }
        if on == Side::Runner {
            quietly(&mut game, Side::Corp);
            advance(&mut game, agenda, 2);
        }
        score(&mut game, agenda);
        while kind(&game) == Some(DecisionKind::Target) {
            let first = game.decision().expect("a pick").options[0];
            choose(&mut game, first);
        }
        assert_eq!(game.view(Side::Corp).own.points, expected);
    }
}

// Assets and upgrades.

#[test]
fn bladderwort_hurts_while_the_corp_is_poor() {
    let mut game = table(&["bladderwort", "maskirovka"], &[]);
    let plant = install(&mut game, "bladderwort", NEW);
    rez(&mut game, plant);
    // Rich: 5 or more after the credit.
    quietly(&mut game, Side::Runner);
    let turn = |game: &mut Game| {
        let mut events = Vec::new();
        while game.decision().expect("going on").side == Side::Runner
            || kind(game) != Some(DecisionKind::Action)
        {
            let least = game.decision().expect("going on").options[0];
            events.extend(choose(game, least));
        }
        events
    };
    let before = credits(&game, Side::Corp);
    let events = turn(&mut game);
    assert_eq!(credits(&game, Side::Corp), before + 1);
    let poor = before < 4;
    assert_eq!(hits(&events).len(), usize::from(poor));
}

#[test]
fn chekist_scion_gives_a_tag_and_one_for_each_counter() {
    let mut game = table(&["chekist_scion"], &[]);
    let scion = install(&mut game, "chekist_scion", NEW);
    advance(&mut game, scion, 2);
    quietly(&mut game, Side::Runner);
    run_through(&mut game, FIRST, &[]);
    assert_eq!(tags(&game), 3);
}

#[test]
fn drago_ivanov_tags_for_2_counters_on_the_corps_turn() {
    let mut game = table(&["drago_ivanov"], &[]);
    let drago = install(&mut game, "drago_ivanov", NEW);
    advance(&mut game, drago, 2);
    rez(&mut game, drago);
    let mut turns = [false; 2];
    // Both players' turns pass, and it can be used only during the Corp's.
    while turns != [true; 2] {
        let active = game.view(Side::Corp).active;
        if paid(&game, drago).is_some() {
            assert_eq!(active, Side::Corp);
        }
        turns[usize::from(active == Side::Runner)] = true;
        let least = game.decision().expect("going on").options[0];
        choose(&mut game, least);
    }
    while paid(&game, drago).is_none() {
        let least = game.decision().expect("going on").options[0];
        choose(&mut game, least);
    }
    let shot = paid(&game, drago).expect("it can be used");
    choose(&mut game, shot);
    assert_eq!(tags(&game), 1);
    assert_eq!(advancements(&game, drago), 0);
}

#[test]
fn mavirus_purges_and_stings_only_if_rezzed() {
    for rezzed in [true, false] {
        let mut game = table(&["mavirus"], &["leech", "fermenter"]);
        let ambush = install(&mut game, "mavirus", NEW);
        if rezzed {
            rez(&mut game, ambush);
        }
        quietly(&mut game, Side::Runner);
        let farm = install(&mut game, "fermenter", RIG);
        assert_eq!(on_card(&game, farm, Counter::Virus), 1);
        let events = run_through(&mut game, FIRST, &[YES]);
        assert_eq!(on_card(&game, farm, Counter::Virus), 0);
        assert_eq!(hits(&events).len(), usize::from(rezzed));
    }
}

#[test]
fn mavirus_is_heard_when_accessed_in_archives() {
    let mut game = table(&["mavirus"], &["fermenter"]);
    let ambush = install(&mut game, "mavirus", NEW);
    rez(&mut game, ambush);
    let purge = paid(&game, ambush).expect("it can be used");
    choose(&mut game, purge);
    quietly(&mut game, Side::Runner);
    let farm = install(&mut game, "fermenter", RIG);
    let events = run_through(&mut game, ServerId::Archives, &[YES]);
    assert_eq!(on_card(&game, farm, Counter::Virus), 0);
    // It is not rezzed there.
    assert!(hits(&events).is_empty());
}

#[test]
fn moon_pool_places_a_counter_for_each_agenda_it_shows() {
    let corp = ["moon_pool", "regenesis", "regenesis", "refuge_campaign"];
    let mut game = table(&corp, &[]);
    let pool = install(&mut game, "moon_pool", NEW);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    rez(&mut game, pool);
    let hand = game.view(Side::Corp).own.hand;
    let agendas = hand.iter().filter(|card| card.def.id == "regenesis");
    let agendas: Vec<Choice> = agendas.map(|card| Choice::Target(card.id)).collect();
    let deck = game.view(Side::Corp).own.deck_size;
    let empty = paid(&game, pool).expect("it can be used");
    choose(&mut game, empty);
    choose(&mut game, agendas[0]);
    choose(&mut game, agendas[1]);
    // They have new ids in Archives.
    let there = game.view(Side::Corp).own.discard;
    let shown = there.iter().filter(|card| card.def.id == "regenesis");
    for card in shown {
        choose(&mut game, Choice::Target(card.id));
    }
    for _ in 0..2 {
        choose(&mut game, Choice::Target(campaign));
    }
    assert_eq!(advancements(&game, campaign), 2);
    assert_eq!(game.view(Side::Corp).own.deck_size, deck + 2);
    assert_eq!(ids(&game.view(Side::Corp).own.removed), ["moon_pool"]);
    assert_eq!(kind(&game), Some(DecisionKind::Action));
}

#[test]
fn refuge_campaign_pays_2_and_svyatogor_eats_it_for_3() {
    let mut game = table(&["refuge_campaign", "svyatogor_excavator"], &[]);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    let digger = install(&mut game, "svyatogor_excavator", NEW);
    rez(&mut game, campaign);
    rez(&mut game, digger);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Corp);
    wait_for(&mut game, Choice::Trigger(campaign));
    assert_eq!(credits(&game, Side::Corp), pool + 2);
    wait_for(&mut game, Choice::Trigger(digger));
    through(&mut game, &[Choice::Target(campaign)]);
    assert_eq!(credits(&game, Side::Corp), pool + 5);
    assert!(installed(&game, campaign).is_none());
    assert!(installed(&game, digger).is_some());
}

#[test]
fn ubiquitous_vig_pays_for_each_counter() {
    let mut game = table(&["ubiquitous_vig"], &[]);
    let vig = grown(&mut game, "ubiquitous_vig", 2);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Corp);
    quietly(&mut game, Side::Corp);
    assert_eq!(advancements(&game, vig), 2);
    assert_eq!(credits(&game, Side::Corp), pool + 2);
}

#[test]
fn vladisibirsk_moves_2_counters_to_its_neighbour_once_a_turn() {
    let corp = ["vladisibirsk_city_grid", "ubiquitous_vig"];
    let mut game = table(&corp, &[]);
    let grid = grown(&mut game, "vladisibirsk_city_grid", 4);
    assert!(paid(&game, grid).is_none(), "there is nothing else there");
    let vig = install(&mut game, "ubiquitous_vig", Destination::Server(FIRST));
    let mv = paid(&game, grid).expect("it can be used");
    choose(&mut game, mv);
    if offers(&game, Choice::Target(vig)) {
        choose(&mut game, Choice::Target(vig));
    }
    assert_eq!(
        (advancements(&game, grid), advancements(&game, vig)),
        (2, 2)
    );
    assert!(paid(&game, grid).is_none(), "once per turn");
}

// Operations.

#[test]
fn backroom_machinations_is_worth_a_point_and_costs_a_tag() {
    let mut game = table(&["backroom_machinations"], &["eye_for_an_eye"]);
    let card = in_hand(&game, Side::Corp, "backroom_machinations");
    assert!(!offers(&game, Choice::Play(card)));
    tag_runner(&mut game);
    let before = tags(&game);
    play(&mut game, "backroom_machinations");
    assert_eq!(tags(&game), before - 1);
    assert_eq!(game.view(Side::Corp).own.points, 1);
    let scored = game.view(Side::Corp).own.score_area;
    assert_eq!(ids(&scored), ["backroom_machinations"]);
}

#[test]
fn big_deal_scores_at_once_and_ends_the_phase() {
    let mut game = table(&["big_deal", "artificial_cryptocrash"], &[]);
    save_up(&mut game, 17);
    let agenda = install(&mut game, "artificial_cryptocrash", NEW);
    play(&mut game, "big_deal");
    if offers(&game, Choice::Target(agenda)) {
        choose(&mut game, Choice::Target(agenda));
    }
    assert_eq!(kind(&game), Some(DecisionKind::Score));
    choose(&mut game, Choice::Score(agenda));
    through(&mut game, &[]);
    assert_eq!(game.view(Side::Corp).own.points, 2);
    assert_eq!(ids(&game.view(Side::Corp).own.removed), ["big_deal"]);
    assert_eq!(game.view(Side::Corp).active, Side::Runner);
}

#[test]
fn big_deal_leaves_the_agenda_if_the_corp_would_rather_wait() {
    let mut game = table(&["big_deal", "artificial_cryptocrash"], &[]);
    save_up(&mut game, 17);
    let agenda = install(&mut game, "artificial_cryptocrash", NEW);
    play(&mut game, "big_deal");
    if offers(&game, Choice::Target(agenda)) {
        choose(&mut game, Choice::Target(agenda));
    }
    choose(&mut game, Choice::Pass);
    assert_eq!(advancements(&game, agenda), 4);
}

#[test]
fn extract_gives_6_and_3_more_for_a_card() {
    for (answer, gained) in [(YES, 9), (NO, 6)] {
        let mut game = table(&["extract", "refuge_campaign"], &[]);
        let campaign = install(&mut game, "refuge_campaign", NEW);
        let pool = credits(&game, Side::Corp);
        play(&mut game, "extract");
        choose(&mut game, answer);
        through(&mut game, &[]);
        assert_eq!(credits(&game, Side::Corp), pool - 3 + gained);
        assert_eq!(installed(&game, campaign).is_none(), answer == YES);
    }
}

#[test]
fn mitosis_builds_two_remotes_it_cannot_use_this_turn() {
    let corp = ["mitosis", "elivagar_bifurcation", "ubiquitous_vig"];
    let mut game = table(&corp, &[]);
    let agenda = in_hand(&game, Side::Corp, "elivagar_bifurcation");
    let vig = in_hand(&game, Side::Corp, "ubiquitous_vig");
    play(&mut game, "mitosis");
    assert_eq!(clicks(&game, Side::Corp), 1);
    let elsewhere = Choice::Install {
        card: agenda,
        at: HQ,
    };
    assert!(!offers(&game, elsewhere));
    for card in [agenda, vig] {
        choose(&mut game, Choice::Install { card, at: NEW });
    }
    through(&mut game, &[]);
    let view = game.view(Side::Corp);
    let remotes = view.servers.iter().filter(|s| s.id.is_remote());
    let roots: Vec<ObjectId> = remotes.flat_map(|s| &s.root).map(|c| c.card.id).collect();
    assert_eq!(roots.len(), 2);
    let [agenda, vig] = roots[..] else {
        panic!("two servers with a card each");
    };
    assert_eq!(
        (advancements(&game, agenda), advancements(&game, vig)),
        (2, 2)
    );
    assert!(!offers(&game, Choice::Score(agenda)));
    assert!(!offers(&game, Choice::Rez(vig)));
    choose(&mut game, Choice::GainCredit);
    while game.view(Side::Corp).active == Side::Corp {
        assert!(!offers(&game, Choice::Score(agenda)));
        assert!(!offers(&game, Choice::Rez(vig)));
        let least = game.decision().expect("going on").options[0];
        choose(&mut game, least);
    }
    rez(&mut game, vig);
    quietly(&mut game, Side::Corp);
    assert!(offers(&game, Choice::Score(agenda)) || kind(&game) == Some(DecisionKind::Action));
}

#[test]
fn mutually_assured_destruction_tags_for_each_card() {
    let corp = [
        "mutually_assured_destruction",
        "refuge_campaign",
        "bladderwort",
    ];
    let mut game = table(&corp, &[]);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    let plant = install(&mut game, "bladderwort", NEW);
    rez(&mut game, campaign);
    rez(&mut game, plant);
    save_up(&mut game, 4);
    play(&mut game, "mutually_assured_destruction");
    for card in [campaign, plant] {
        choose(&mut game, Choice::Target(card));
    }
    through(&mut game, &[]);
    assert_eq!(tags(&game), 2);
    assert_eq!(clicks(&game, Side::Corp), 0);
}

#[test]
fn trust_operation_trades_a_resource_for_a_free_card() {
    let corp = ["trust_operation", "stavka", "mavirus", "moon_pool"];
    let mut game = table(&corp, &["eye_for_an_eye", "smartware_distributor"]);
    // Something for Archives.
    let pool = install(&mut game, "moon_pool", NEW);
    rez(&mut game, pool);
    let ice = in_hand(&game, Side::Corp, "stavka");
    let empty = paid(&game, pool).expect("it can be used");
    choose(&mut game, empty);
    choose(&mut game, Choice::Target(ice));
    through(&mut game, &[]);
    quietly(&mut game, Side::Runner);
    let resource = install(&mut game, "smartware_distributor", RIG);
    play(&mut game, "eye_for_an_eye");
    through(&mut game, &[]);
    quietly(&mut game, Side::Corp);
    let funds = credits(&game, Side::Corp);
    play(&mut game, "trust_operation");
    if offers(&game, Choice::Target(resource)) {
        choose(&mut game, Choice::Target(resource));
    }
    let there = game.view(Side::Corp).own.discard;
    let ice = there.iter().find(|card| card.def.id == "stavka");
    let ice = ice.expect("in Archives").id;
    wait_for(&mut game, Choice::Install { card: ice, at: RD });
    through(&mut game, &[]);
    assert!(installed(&game, resource).is_none());
    assert_eq!(credits(&game, Side::Corp), funds);
    let view = game.view(Side::Corp);
    let rd = view.servers.iter().find(|server| server.id == ServerId::Rd);
    assert!(rd.expect("there is R&D").ice[0].faceup);
}

// Ice.

#[test]
fn anemone_does_3_net_damage_for_a_card() {
    let (mut game, ice) = against("anemone", &[], &[]);
    quietly(&mut game, Side::Runner);
    let held = hand_size(&game, Side::Corp);
    let wanted = [Choice::Rez(ice), Choice::Trigger(ice)];
    let events = run_through(&mut game, ServerId::Hq, &wanted);
    assert_eq!(hits(&events), [(DamageKind::Net, 2), (DamageKind::Net, 1)]);
    assert_eq!(hand_size(&game, Side::Corp), held - 1);
}

#[test]
fn bathynomus_is_stronger_on_archives() {
    for (at, server, expected) in [(ARCHIVES, ServerId::Archives, 4), (HQ, ServerId::Hq, 1)] {
        let mut game = table(&["bathynomus"], &[]);
        let ice = install(&mut game, "bathynomus", at);
        quietly(&mut game, Side::Runner);
        let events = run_through(&mut game, server, &[Choice::Rez(ice)]);
        assert_eq!(hits(&events), [(DamageKind::Net, 3)]);
        let strength = installed(&game, ice).expect("installed").strength;
        assert_eq!(strength, Some(expected));
    }
}

#[test]
fn echo_gains_a_subroutine_for_each_harmonic_ice_rezzed() {
    let mut game = table(&["echo", "wave", "wave"], &[]);
    let echo = install(&mut game, "echo", HQ);
    let wave = install(&mut game, "wave", RD);
    save_up(&mut game, 5);
    quietly(&mut game, Side::Runner);
    // Rezzing itself counts.
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(echo)]);
    assert_eq!(resolved(&events), 1);
    assert!(!succeeded(&events));
    assert_eq!(on_card(&game, echo, Counter::Power), 1);
    run_through(&mut game, ServerId::Rd, &[Choice::Rez(wave)]);
    assert_eq!(on_card(&game, echo, Counter::Power), 2);
    let view = installed(&game, echo).expect("installed");
    assert_eq!(view.extra_subroutines, (0, 2));
}

#[test]
fn envelopment_wears_off() {
    let (mut game, ice) = against("envelopment", &[], &[]);
    quietly(&mut game, Side::Runner);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert!(!succeeded(&events));
    assert!(installed(&game, ice).is_some());
    for left in [3, 2, 1, 0] {
        quietly(&mut game, Side::Corp);
        assert_eq!(on_card(&game, ice, Counter::Power), left);
        let view = installed(&game, ice).expect("installed");
        assert_eq!(view.extra_subroutines, (left as usize, 0));
        quietly(&mut game, Side::Runner);
    }
    // All that is left trashes it.
    let events = run_through(&mut game, ServerId::Hq, &[]);
    assert!(succeeded(&events));
    assert!(installed(&game, ice).is_none());
}

#[test]
fn hakarl_stops_clicks_from_breaking_bioroids() {
    let (mut game, ice) = against("hakarl_1_0", &["refuge_campaign", "maskirovka"], &[]);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    save_up(&mut game, 9);
    rez(&mut game, campaign);
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    let mut events = choose(&mut game, Choice::Trigger(ice));
    if offers(&game, Choice::Target(campaign)) {
        events.extend(choose(&mut game, Choice::Target(campaign)));
    }
    assert!(!faceup(&game, campaign));
    while game.view(Side::Runner).run.is_some() {
        assert!(paid(&game, ice).is_none());
        let least = game.decision().expect("running").options[0];
        events.extend(choose(&mut game, least));
    }
    assert_eq!(hits(&events), [(DamageKind::Core, 1)]);
    // Another turn, it can be.
    quietly(&mut game, Side::Corp);
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    while paid(&game, ice).is_none() {
        choose(&mut game, Choice::Continue);
    }
}

#[test]
fn ivik_is_cheaper_for_each_code_gate() {
    let mut game = table(&["ivik", "wave", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let ivik = install(&mut game, "ivik", HQ);
    let wave = install(&mut game, "wave", RD);
    save_up(&mut game, 9);
    quietly(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Rd, &[Choice::Rez(wave)]);
    let pool = credits(&game, Side::Corp);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ivik)]);
    assert_eq!(credits(&game, Side::Corp), pool - 6);
    assert_eq!(hits(&events), [(DamageKind::Net, 2)]);
    assert!(!succeeded(&events));
}

#[test]
fn maskirovka_pays_the_corp() {
    let (mut game, ice) = against("maskirovka", &[], &[]);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Corp);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert_eq!(credits(&game, Side::Corp), pool - 3 + 2);
    assert!(!succeeded(&events));
}

#[test]
fn mestnichestvo_takes_6_with_a_counter() {
    let (mut game, ice) = against("mestnichestvo", &[], &["sure_gamble"]);
    advance(&mut game, ice, 1);
    save_up(&mut game, 5);
    quietly(&mut game, Side::Runner);
    while credits(&game, Side::Runner) < 9 {
        quietly(&mut game, Side::Corp);
        quietly(&mut game, Side::Runner);
    }
    let pool = credits(&game, Side::Runner);
    let wanted = [Choice::Rez(ice), Choice::Trigger(ice)];
    run_through(&mut game, ServerId::Hq, &wanted);
    assert_eq!(credits(&game, Side::Runner), pool - 6);
    assert_eq!(advancements(&game, ice), 0);
}

#[test]
fn stavka_grows_for_another_card() {
    let (mut game, ice) = against("stavka", &["refuge_campaign"], &["leech", "leech"]);
    let campaign = install(&mut game, "refuge_campaign", NEW);
    quietly(&mut game, Side::Runner);
    let programs = [0, 1].map(|_| install(&mut game, "leech", RIG));
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    choose(&mut game, Choice::Trigger(ice));
    if offers(&game, Choice::Target(campaign)) {
        choose(&mut game, Choice::Target(campaign));
    }
    assert!(installed(&game, campaign).is_none());
    assert_eq!(installed(&game, ice).expect("installed").strength, Some(7));
    through(&mut game, &[]);
    assert!(programs.iter().all(|id| installed(&game, *id).is_none()));
    assert_eq!(installed(&game, ice).expect("installed").strength, Some(2));
}

#[test]
fn trieste_guards_bioroids_from_cards_but_not_from_clicks() {
    let (mut game, ice) = against(
        "bran_1_0",
        &["trieste_model_bioroids"],
        &["carmen", "unity"],
    );
    let trieste = install(&mut game, "trieste_model_bioroids", NEW);
    save_up(&mut game, 9);
    quietly(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert!(faceup(&game, ice));
    assert!(!installed(&game, ice).expect("installed").unbreakable);
    rez(&mut game, trieste);
    if offers(&game, Choice::Target(ice)) {
        choose(&mut game, Choice::Target(ice));
    }
    assert!(installed(&game, ice).expect("installed").unbreakable);
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    while paid(&game, ice).is_none() {
        choose(&mut game, Choice::Continue);
    }
    let click = paid(&game, ice).expect("clicks still work");
    choose(&mut game, click);
}

#[test]
fn vasilisa_advances_a_card_for_a_credit() {
    let (mut game, ice) = against("vasilisa", &["ubiquitous_vig"], &[]);
    let vig = install(&mut game, "ubiquitous_vig", NEW);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Corp);
    let wanted = [Choice::Rez(ice), Choice::Trigger(ice), Choice::Target(vig)];
    run_through(&mut game, ServerId::Hq, &wanted);
    assert_eq!(credits(&game, Side::Corp), pool - 2 - 1);
    assert_eq!(advancements(&game, vig), 1);
    assert_eq!(tags(&game), 1);
}

#[test]
fn wave_finds_ice_and_pays_for_harmony() {
    let (mut game, ice) = against("wave", &["ivik"], &[]);
    quietly(&mut game, Side::Runner);
    let pool = credits(&game, Side::Corp);
    let held = hand_size(&game, Side::Corp);
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    choose(&mut game, Choice::Trigger(ice));
    assert_eq!(kind(&game), Some(DecisionKind::Search));
    let decision = game.decision().expect("a search");
    let found = decision
        .options
        .iter()
        .find(|choice| matches!(choice, Choice::Target(_)));
    let found = *found.expect("there is ice in R&D");
    choose(&mut game, found);
    assert_eq!(hand_size(&game, Side::Corp), held + 1);
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Corp), pool - 2 + 1);
}

#[test]
fn only_blood_in_the_water_is_printed_without_a_number() {
    let free = icebreach_engine::cards::all()
        .iter()
        .filter(|card| matches!(card.card_type, CardType::Agenda { requirement: 0, .. }));
    let free: Vec<&str> = free.map(|card| card.id).collect();
    assert_eq!(free, ["blood_in_the_water"]);
}
