//! The Corp's cards in The Automata Initiative.

mod common;

use common::{
    CORP, HQ, RIG, RUNNER, act, advance, can_act, choose, credits, damage, face, hand_size,
    in_hand, install, installed, kind, next_action, next_turn, offers, on_card, on_other, paid,
    play, quietly, ready_to_act, rez, run, run_through, score, score_one, table, table_for,
    through,
};
use icebreach_engine::{
    Card, Choice, Cost, Counter, DamageKind, DecisionKind, Destination, Event, Game, ObjectId,
    ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;
const ARCHIVES: Destination = Destination::Server(ServerId::Archives);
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

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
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

fn accessed(events: &[Event]) -> usize {
    let seen = |event: &&Event| matches!(event, Event::Accessed { .. });
    events.iter().filter(seen).count()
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

/// Scores agendas until the Corp has 3 or 6 points, and stops at its action.
fn threaten(game: &mut Game, agendas: usize) {
    for _ in 0..agendas {
        score_one(game, "the_basalt_spire", 5);
        ready_to_act(game);
        next_action(game, Side::Runner);
        next_action(game, Side::Corp);
    }
}

/// A table with those agendas in HQ too, and this many of them scored.
fn threatened(cards: &[&str], runner: &[&str], agendas: usize) -> Game {
    let spires = vec!["the_basalt_spire"; agendas];
    let mut game = table(&[cards, &spires].concat(), runner);
    threaten(&mut game, agendas);
    game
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
fn a_teia_grows_two_remotes_at_once() {
    let me = "a_teia_ip_recovery";
    let mining = "regolith_mining_license";
    let mut game = table_for(me, &["palisade", mining, "send_a_message"], RUNNER, &[]);
    let agenda = in_hand(&game, Side::Corp, "send_a_message");
    let before = credits(&game, Side::Corp);
    install(&mut game, "palisade", NEW);
    // It has to go in another remote server, which can be new.
    let same = Choice::Install {
        card: agenda,
        at: Destination::Server(FIRST),
    };
    let new = Choice::Install {
        card: agenda,
        at: NEW,
    };
    assert!(offers(&game, new) && !offers(&game, same));
    choose(&mut game, new);
    assert_eq!(credits(&game, Side::Corp), before);
    assert_eq!(kind(&game), Some(DecisionKind::Action), "only once");
    let remotes = |game: &Game| {
        let servers = game.view(Side::Corp).servers;
        servers
            .iter()
            .filter(|it| matches!(it.id, ServerId::Remote(_)))
            .count()
    };
    assert_eq!(remotes(&game), 2);
    let card = in_hand(&game, Side::Corp, mining);
    assert!(
        !offers(&game, Choice::Install { card, at: NEW }),
        "two at most"
    );
    let at = Destination::Server(FIRST);
    assert!(offers(&game, Choice::Install { card, at }));
}

#[test]
fn epiphany_learns_from_robberies() {
    let me = "epiphany_analytica_nations_undivided";
    let mut game = table_for(me, &["regolith_mining_license"], RUNNER, &[]);
    let id = game.view(Side::Corp).own.identity.id;
    install(&mut game, "regolith_mining_license", NEW);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::TrashAccessed]);
    assert_eq!(on_other(&game, id, Counter::Power), 1);
    next_action(&mut game, Side::Corp);
    let deck = game.view(Side::Corp).own.deck_size;
    act(&mut game, id);
    assert_eq!(on_other(&game, id, Counter::Power), 0);
    through(&mut game, &[]);
    assert_eq!(game.view(Side::Corp).own.deck_size, deck);
    assert!(!can_act(&game, id));
}

// Agendas.

#[test]
fn fujii_stings_whoever_takes_it() {
    let mut game = table(&["fujii_asset_retrieval"], &[]);
    install(&mut game, "fujii_asset_retrieval", NEW);
    next_action(&mut game, Side::Runner);
    let events = run_through(&mut game, FIRST, &[Choice::Steal]);
    assert_eq!(hits(&events), [(DamageKind::Net, 2)]);

    let mut game = table(&["fujii_asset_retrieval"], &[]);
    let agenda = install(&mut game, "fujii_asset_retrieval", NEW);
    advance(&mut game, agenda, 5);
    let events = score(&mut game, agenda);
    assert_eq!(hits(&events), [(DamageKind::Net, 2)]);
}

#[test]
fn oracle_thinktank_slips_back_into_rd() {
    let mut game = table(&["oracle_thinktank"], &[]);
    install(&mut game, "oracle_thinktank", NEW);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::Steal]);
    assert_eq!(tags(&game), 1);
    let stolen = game.view(Side::Runner).own.score_area;
    let agenda = stolen[0].id;
    next_action(&mut game, Side::Corp);
    let deck = game.view(Side::Corp).own.deck_size;
    act(&mut game, agenda);
    let view = game.view(Side::Corp);
    assert_eq!((view.tags, view.own.deck_size), (0, deck + 1));
    assert!(view.opponent.score_area.is_empty());
}

#[test]
fn oracle_thinktank_does_nothing_for_the_corp_that_scored_it() {
    let mut game = table(&["oracle_thinktank"], &["eye_for_an_eye"]);
    let agenda = score_one(&mut game, "oracle_thinktank", 3);
    tag_runner(&mut game);
    assert!(!can_act(&game, agenda));
}

#[test]
fn salvo_testing_goes_off_with_every_agenda() {
    let mut game = table(&["salvo_testing"], &[]);
    let agenda = install(&mut game, "salvo_testing", NEW);
    advance(&mut game, agenda, 5);
    score(&mut game, agenda);
    let id = game.view(Side::Corp).own.score_area[0].id;
    let events = through(&mut game, &[Choice::Trigger(id)]);
    assert_eq!(hits(&events), [(DamageKind::Core, 1)]);
}

#[test]
fn slash_and_burn_advances_from_hand() {
    let corp = ["slash_and_burn_agriculture", "send_a_message"];
    let mut game = table(&corp, &[]);
    let agenda = install(&mut game, "send_a_message", NEW);
    let before = credits(&game, Side::Corp);
    let card = in_hand(&game, Side::Corp, "slash_and_burn_agriculture");
    act(&mut game, card);
    through(&mut game, &[Choice::Target(agenda)]);
    assert_eq!(advancements(&game, agenda), 2);
    assert_eq!(credits(&game, Side::Corp), before - 1);
    let archives = game.view(Side::Corp).own.discard;
    assert_eq!(ids(&archives), ["slash_and_burn_agriculture"]);
}

#[test]
fn stegodon_trades_ice_for_weaker_breakers() {
    let corp = ["stegodon_mk_iv", "palisade", "hedge_fund"];
    let mut game = table(&corp, &["shibboleth"]);
    let ice = install(&mut game, "palisade", RD);
    let agenda = score_one(&mut game, "stegodon_mk_iv", 3);
    next_action(&mut game, Side::Runner);
    let breaker = install(&mut game, "shibboleth", RIG);
    let events = run_through(&mut game, ServerId::Rd, &[Choice::Rez(ice)]);
    assert!(!succeeded(&events) && faceup(&game, ice));
    let before = credits(&game, Side::Corp);
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Trigger(agenda));
    if offers(&game, Choice::Target(ice)) {
        choose(&mut game, Choice::Target(ice));
    }
    assert!(!faceup(&game, ice));
    assert_eq!(credits(&game, Side::Corp), before + 1);
    assert_eq!(strength(&game, breaker), Some(1));
    through(&mut game, &[]);
    assert_eq!(strength(&game, breaker), Some(3));
}

// Assets and upgrades.

#[test]
fn adrian_seis_hides_the_server_or_themself() {
    for (runner, expected) in [(0, "adrian_seis"), (1, "send_a_message")] {
        let mut game = table(&["adrian_seis", "send_a_message"], &[]);
        install(&mut game, "send_a_message", NEW);
        let adrian = install(&mut game, "adrian_seis", Destination::Server(FIRST));
        rez(&mut game, adrian);
        quietly(&mut game, Side::Runner);
        run(&mut game, FIRST);
        wait_for(&mut game, Choice::Bid(1));
        let mut events = choose(&mut game, Choice::Bid(runner));
        events.extend(through(&mut game, &[]));
        let seen = events.iter().filter_map(|event| match event {
            Event::Accessed { card, .. } => card.known.map(|card| card.def.id),
            _ => None,
        });
        assert_eq!(seen.collect::<Vec<_>>(), [expected]);
    }
}

#[test]
fn adrian_seis_moves_at_the_end_of_the_turn() {
    let mut game = table(&["adrian_seis"], &[]);
    let adrian = install(&mut game, "adrian_seis", NEW);
    rez(&mut game, adrian);
    wait_for(&mut game, Choice::Trigger(adrian));
    through(&mut game, &[Choice::Server(ServerId::Hq)]);
    let servers = game.view(Side::Corp).servers;
    assert!(!servers.iter().any(|server| server.id == FIRST));
    assert!(installed(&game, adrian).is_some());
}

#[test]
fn angelique_hits_from_her_office_or_from_hq() {
    let mut game = table(&["angelique_garza_correa"], &[]);
    let angelique = install(&mut game, "angelique_garza_correa", NEW);
    rez(&mut game, angelique);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    let events = run_through(&mut game, FIRST, &[Choice::Trigger(angelique)]);
    assert_eq!(hits(&events), [(DamageKind::Meat, 2)]);
    assert_eq!(credits(&game, Side::Corp), before - 2);

    let mut game = table(&["angelique_garza_correa"], &[]);
    let card = in_hand(&game, Side::Corp, "angelique_garza_correa");
    assert!(!can_act(&game, card), "no threat");
    let angelique = install(&mut game, "angelique_garza_correa", NEW);
    next_action(&mut game, Side::Runner);
    let events = run_through(&mut game, FIRST, &[Choice::Trigger(angelique)]);
    assert_eq!(hits(&events), [], "nobody knows them");

    let mut game = threatened(&["angelique_garza_correa"], &[], 1);
    save_up(&mut game, 1);
    let card = in_hand(&game, Side::Corp, "angelique_garza_correa");
    let events = act(&mut game, card);
    assert_eq!(hits(&events), [(DamageKind::Meat, 1)]);
}

#[test]
fn b_1001_ends_runs_elsewhere_for_a_tag() {
    let mut game = table(&["b_1001"], &["eye_for_an_eye"]);
    let bot = install(&mut game, "b_1001", NEW);
    rez(&mut game, bot);
    tag_runner(&mut game);
    next_action(&mut game, Side::Runner);
    run(&mut game, FIRST);
    while game.view(Side::Corp).run.is_some() {
        assert_eq!(paid(&game, bot), None, "not here");
        let choices = [Choice::Continue, Choice::Pass];
        let choice = choices.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, choice.expect("nothing else"));
    }
    run(&mut game, ServerId::Hq);
    while paid(&game, bot).is_none() {
        choose(&mut game, Choice::Pass);
    }
    let end = paid(&game, bot).expect("just checked");
    choose(&mut game, end);
    let events = through(&mut game, &[]);
    assert!(!succeeded(&events));
    assert_eq!(tags(&game), 0);
}

#[test]
fn balanced_coverage_guesses_the_top_card() {
    let mut game = table(&["balanced_coverage"], &[]);
    let desk = install(&mut game, "balanced_coverage", NEW);
    rez(&mut game, desk);
    next_action(&mut game, Side::Runner);
    let mut gains = Vec::new();
    for _ in 0..4 {
        wait_for(&mut game, Choice::Trigger(desk));
        let before = credits(&game, Side::Corp);
        choose(&mut game, Choice::Option(3));
        let top = game.decision().expect("deciding").options[0];
        let guessed = matches!(top, Choice::Target(_));
        if guessed {
            choose(&mut game, top);
        }
        let gain = credits(&game, Side::Corp) - before;
        assert_eq!(gain, if guessed { 2 } else { 0 });
        gains.push(gain);
        ready_to_act(&mut game);
        next_action(&mut game, Side::Runner);
    }
    assert!(gains.contains(&2), "most of R&D is Hedge Fund");
}

#[test]
fn behold_tags_for_4_even_from_hq() {
    let mut game = table(&["behold", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let ambush = install(&mut game, "behold", NEW);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    run_through(&mut game, FIRST, &[Choice::Trigger(ambush)]);
    assert_eq!(tags(&game), 2);
    assert_eq!(credits(&game, Side::Corp), before - 4);
}

#[test]
fn cybersand_harvester_pays_for_installs() {
    let mut game = table(&["cybersand_harvester", "palisade", "palisade"], &[]);
    let plant = install(&mut game, "cybersand_harvester", NEW);
    rez(&mut game, plant);
    let ice = install(&mut game, "palisade", HQ);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    if !faceup(&game, ice) {
        save_up(&mut game, 5);
        next_action(&mut game, Side::Runner);
        run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    }
    assert_eq!(on_card(&game, plant, Counter::Credit), 2);
    next_action(&mut game, Side::Corp);
    let before = credits(&game, Side::Corp);
    let card = in_hand(&game, Side::Corp, "palisade");
    choose(&mut game, Choice::Install { card, at: HQ });
    if kind(&game) == Some(DecisionKind::SplitPayment) {
        choose(
            &mut game,
            Choice::PayFromCard {
                card: plant,
                credits: 1,
            },
        );
    }
    assert_eq!(credits(&game, Side::Corp), before);
    ready_to_act(&mut game);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Rd);
    while paid(&game, plant).is_none() {
        choose(&mut game, Choice::Pass);
    }
    let sell = paid(&game, plant).expect("just checked");
    let before = credits(&game, Side::Corp);
    choose(&mut game, sell);
    assert_eq!(credits(&game, Side::Corp), before + 1);
    assert!(installed(&game, plant).is_none());
}

#[test]
fn daniela_makes_the_runner_forget_to_trash_or_steal() {
    let build = || {
        let mut game = table(&["daniela_jorge_inacio", "send_a_message"], &[]);
        install(&mut game, "send_a_message", NEW);
        let daniela = install(
            &mut game,
            "daniela_jorge_inacio",
            Destination::Server(FIRST),
        );
        rez(&mut game, daniela);
        next_action(&mut game, Side::Runner);
        game
    };
    let mut game = build();
    let (grip, stack) = (
        hand_size(&game, Side::Runner),
        game.view(Side::Runner).own.deck_size,
    );
    run_through(&mut game, FIRST, &[Choice::Steal]);
    let view = game.view(Side::Runner).own;
    assert_eq!(view.score_area.len(), 1);
    assert_eq!((view.hand.len(), view.deck_size), (grip - 2, stack + 2));

    // Trashing Daniela first costs two cards, and the agenda two more.
    let mut game = build();
    run_through(&mut game, FIRST, &[Choice::TrashAccessed, Choice::Steal]);
    let view = game.view(Side::Runner).own;
    assert_eq!(view.score_area.len(), 1);
    assert_eq!(view.hand.len(), grip - 4);
}

#[test]
fn daniela_cannot_be_trashed_with_an_empty_grip() {
    let mut game = table(&["daniela_jorge_inacio"], &[]);
    let daniela = install(&mut game, "daniela_jorge_inacio", NEW);
    rez(&mut game, daniela);
    next_action(&mut game, Side::Runner);
    for _ in 0..4 {
        let hand = game.view(Side::Runner).own.hand;
        if let Some(card) = hand.iter().find(|c| offers(&game, Choice::Play(c.id))) {
            choose(&mut game, Choice::Play(card.id));
        } else {
            break;
        }
    }
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    let held = hand_size(&game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::TrashAccessed]);
    let trashed = installed(&game, daniela).is_none();
    assert_eq!(trashed, held >= 2, "with {held} cards");
}

#[test]
fn federal_fundraising_arranges_and_draws() {
    let mut game = table(&["federal_fundraising"], &[]);
    let fund = install(&mut game, "federal_fundraising", NEW);
    rez(&mut game, fund);
    next_action(&mut game, Side::Runner);
    let held = hand_size(&game, Side::Corp);
    wait_for(&mut game, YES);
    let first = game.decision().expect("arrange them").options[0];
    let mut arranged = 0;
    while kind(&game) == Some(DecisionKind::Target) {
        let next = game.decision().expect("still").options[0];
        choose(&mut game, next);
        arranged += 1;
    }
    assert!(matches!(first, Choice::Target(_)) && arranged >= 2);
    choose(&mut game, YES);
    ready_to_act(&mut game);
    assert_eq!(hand_size(&game, Side::Corp), held + 2);
}

#[test]
fn front_company_turns_the_first_run_away() {
    let mut game = table(&["front_company", "palisade"], &[]);
    let front = install(&mut game, "front_company", NEW);
    let mut late = game.clone();
    rez(&mut game, front);
    next_action(&mut game, Side::Runner);
    assert!(!offers(&game, Choice::Run(FIRST)));
    let events = run_through(&mut game, ServerId::Archives, &[]);
    assert_eq!(hits(&events), [(DamageKind::Net, 2)]);
    assert!(offers(&game, Choice::Run(FIRST)), "only the first run");
    let events = run_through(&mut game, ServerId::Archives, &[]);
    assert_eq!(hits(&events), [], "only the first time");

    // It cannot be rezzed on the Runner's turn.
    next_action(&mut late, Side::Runner);
    run(&mut late, FIRST);
    while late.view(Side::Corp).run.is_some() {
        assert!(!offers(&late, Choice::Rez(front)));
        let choices = [Choice::Continue, Choice::Pass];
        let choice = choices.into_iter().find(|choice| offers(&late, *choice));
        let choice = choice.unwrap_or(late.decision().expect("running").options[0]);
        choose(&mut late, choice);
    }
}

#[test]
fn tucana_brings_ice_when_an_agenda_goes() {
    let corp = ["tucana", "send_a_message", "palisade"];
    let mut game = table(&corp, &[]);
    install(&mut game, "send_a_message", NEW);
    let card = in_hand(&game, Side::Corp, "tucana");
    assert!(!offers(&game, Choice::Install { card, at: HQ }));
    let tucana = install(&mut game, "tucana", Destination::Server(FIRST));
    rez(&mut game, tucana);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    run(&mut game, FIRST);
    let choices = [Choice::TrashAccessed, Choice::Steal];
    while !offers(&game, Choice::Trigger(tucana)) {
        let wanted = [choices[0], choices[1], Choice::Continue, Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
        // Tucana was installed last, so that is the last card to choose.
        let options = &game.decision().expect("running").options;
        let last = *options.last().expect("something");
        choose(&mut game, choice.unwrap_or(last));
    }
    assert!(installed(&game, tucana).is_none(), "even once trashed");
    choose(&mut game, Choice::Trigger(tucana));
    let install = game.decision().expect("which ice").options[0];
    assert!(matches!(install, Choice::Install { .. }), "{install:?}");
    choose(&mut game, install);
    let ice = game.view(Side::Corp).servers;
    let ice: Vec<_> = ice.iter().flat_map(|server| &server.ice).collect();
    assert!(ice.len() == 1 && ice[0].faceup);
    assert_eq!(credits(&game, Side::Corp), before, "3 less covers Palisade");
}

#[test]
fn vovo_makes_ice_cheaper_and_moves() {
    let mut game = table(&["vovo_ozetti", "karuna"], &[]);
    let vovo = install(&mut game, "vovo_ozetti", HQ);
    rez(&mut game, vovo);
    let ice = install(&mut game, "karuna", HQ);
    quietly(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    let printed = icebreach_engine::cards::find("karuna")
        .expect("a card")
        .cost;
    assert_eq!(credits(&game, Side::Corp), before - (printed - 2));
}

#[test]
fn wage_workers_reward_the_third_of_the_same() {
    let mut game = table(&["wage_workers"], &[]);
    let workers = install(&mut game, "wage_workers", NEW);
    rez(&mut game, workers);
    next_turn(&mut game);
    assert_eq!(clicks(&game, Side::Corp), 3);
    for left in [2, 1, 1, 0] {
        choose(&mut game, Choice::GainCredit);
        ready_to_act(&mut game);
        if kind(&game) != Some(DecisionKind::Action) {
            assert_eq!(left, 0);
            break;
        }
        assert_eq!(clicks(&game, Side::Corp), left);
    }
    next_action(&mut game, Side::Corp);
    choose(&mut game, Choice::GainCredit);
    choose(&mut game, Choice::Draw);
    ready_to_act(&mut game);
    choose(&mut game, Choice::GainCredit);
    assert_eq!(clicks(&game, Side::Corp), 0, "only two of a kind");
}

// Operations.

#[test]
fn armed_asset_protection_counts_types_in_archives() {
    let corp = [
        "armed_asset_protection",
        "slash_and_burn_agriculture",
        "send_a_message",
    ];
    let mut game = table(&corp, &[]);
    let agenda = install(&mut game, "send_a_message", NEW);
    let card = in_hand(&game, Side::Corp, "slash_and_burn_agriculture");
    act(&mut game, card);
    through(&mut game, &[Choice::Target(agenda)]);
    let before = credits(&game, Side::Corp);
    play(&mut game, "armed_asset_protection");
    // 3, 1 for the only type, and 2 for its being agendas, less the cost of 2.
    assert_eq!(credits(&game, Side::Corp), before - 2 + 3 + 1 + 2);
}

#[test]
fn greasing_the_palm_builds_for_a_tag() {
    let corp = ["greasing_the_palm", "palisade"];
    let mut game = table(&corp, &["eye_for_an_eye"]);
    tag_runner(&mut game);
    let before = credits(&game, Side::Corp);
    play(&mut game, "greasing_the_palm");
    let card = in_hand(&game, Side::Corp, "palisade");
    choose(&mut game, Choice::Install { card, at: NEW });
    choose(&mut game, YES);
    assert_eq!(tags(&game), 0);
    assert_eq!(credits(&game, Side::Corp), before + 2);
    let servers = game.view(Side::Corp).servers;
    let ice = &servers.last().expect("new").ice;
    assert_eq!(ice[0].counters[Counter::Advancement], 1);
}

#[test]
fn mindscaping_plans_or_hurts() {
    let mut game = table(&["mindscaping"], &["eye_for_an_eye"]);
    let mut harmless = game.clone();
    tag_runner(&mut game);
    play(&mut game, "mindscaping");
    let events = choose(&mut game, NO);
    assert_eq!(hits(&events), [(DamageKind::Net, 1)]);

    let before = (
        credits(&harmless, Side::Corp),
        hand_size(&harmless, Side::Corp),
    );
    play(&mut harmless, "mindscaping");
    if offers(&harmless, YES) {
        choose(&mut harmless, YES);
    }
    let card = harmless.decision().expect("put one back").options[0];
    choose(&mut harmless, card);
    let after = (
        credits(&harmless, Side::Corp),
        hand_size(&harmless, Side::Corp),
    );
    assert_eq!(after, (before.0 + 2, before.1));
}

#[test]
fn oppo_research_follows_a_robbery() {
    let corp = ["oppo_research", "regolith_mining_license"];
    let mut game = table(&corp, &[]);
    let card = in_hand(&game, Side::Corp, "oppo_research");
    assert!(!offers(&game, Choice::Play(card)));
    install(&mut game, "regolith_mining_license", NEW);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::TrashAccessed]);
    next_action(&mut game, Side::Corp);
    play(&mut game, "oppo_research");
    assert_eq!(tags(&game), 2);
    assert_eq!(clicks(&game, Side::Corp), 0, "it ends the action phase");
}

#[test]
fn pivot_finds_a_card_and_plays_one_under_threat() {
    let mut game = table(&["pivot"], &[]);
    play(&mut game, "pivot");
    assert_eq!(clicks(&game, Side::Corp), 1);
    assert_eq!(kind(&game), Some(DecisionKind::Search));
    let found = game.decision().expect("searching").options[0];
    let held = hand_size(&game, Side::Corp);
    choose(&mut game, found);
    assert_eq!(hand_size(&game, Side::Corp), held + 1);
    assert_eq!(kind(&game), Some(DecisionKind::Action), "no threat");

    let mut game = threatened(&["pivot", "pivot", "palisade", "palisade"], &[], 1);
    save_up(&mut game, 1);
    play(&mut game, "pivot");
    let found = game.decision().expect("searching").options[0];
    choose(&mut game, found);
    assert_eq!(kind(&game), Some(DecisionKind::Option));
    choose(&mut game, NO);
    let ice = in_hand(&game, Side::Corp, "palisade");
    choose(&mut game, Choice::Install { card: ice, at: HQ });
    assert_eq!(
        game.view(Side::Corp)
            .servers
            .iter()
            .map(|it| it.ice.len())
            .sum::<usize>(),
        1
    );
}

#[test]
fn your_digital_life_pays_for_a_full_hq() {
    let mut game = table(&["your_digital_life"], &[]);
    let before = credits(&game, Side::Corp);
    play(&mut game, "your_digital_life");
    let held = u32::try_from(hand_size(&game, Side::Corp)).expect("few");
    assert_eq!(credits(&game, Side::Corp), before - 2 + held);
}

// Ice.

#[test]
fn ablative_barrier_brings_a_friend_under_threat() {
    let mut game = threatened(&["ablative_barrier", "palisade"], &[], 1);
    let ice = install(&mut game, "ablative_barrier", HQ);
    save_up(&mut game, 4);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    wait_for(&mut game, Choice::Rez(ice));
    let card = in_hand(&game, Side::Corp, "palisade");
    assert!(!offers(&game, Choice::Install { card, at: HQ }));
    choose(&mut game, Choice::Install { card, at: RD });
    let events = through(&mut game, &[]);
    assert!(!succeeded(&events));
}

#[test]
fn attini_freezes_credits_under_threat() {
    let mut game = table(&["attini", "hedge_fund", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "attini", HQ);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    let pay = Choice::Pay(Cost::Credits(2));
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice), pay]);
    assert!(before >= 4 && credits(&game, Side::Runner) < 2);
    assert_eq!(hits(&events).len(), 3 - 2);

    let mut game = threatened(&["attini"], &[], 1);
    let ice = install(&mut game, "attini", HQ);
    save_up(&mut game, 6);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    assert!(before >= 6);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice), pay]);
    assert_eq!(hits(&events).len(), 3);
    assert_eq!(credits(&game, Side::Runner), before);
}

#[test]
fn jaguarundi_tags_and_bites() {
    let (mut game, ice) = against("jaguarundi", &[]);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert_eq!(tags(&game), 1, "no threat yet");
    assert_eq!(hits(&events), [(DamageKind::Core, 1)]);

    let spire = "the_basalt_spire";
    let mut game = table(&["jaguarundi", spire, spire], &[]);
    let ice = install(&mut game, "jaguarundi", HQ);
    threaten(&mut game, 2);
    save_up(&mut game, 4);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert_eq!(tags(&game), 2);
}

#[test]
fn m_i_c_takes_clicks_or_blows_up() {
    let (mut game, ice) = against("m_i_c", &["coalescence"]);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert!(!succeeded(&events));
    assert_eq!(clicks(&game, Side::Runner), 1);
    run(&mut game, ServerId::Hq);
    while paid(&game, ice).is_none() || kind(&game) != Some(DecisionKind::Window) {
        choose(&mut game, Choice::Pass);
    }
    let blow_up = paid(&game, ice).expect("just checked");
    choose(&mut game, blow_up);
    let events = through(&mut game, &[]);
    assert!(!succeeded(&events), "the Runner has no click left");
    assert!(installed(&game, ice).is_none());
}

/// The Runner has moved to its position, but does not approach it yet [6.2.7e].
#[test]
fn ice_that_blows_up_just_before_it_is_approached_is_not_there_any_more() {
    let mut game = table(&["m_i_c", "palisade"], &[]);
    let ice = install(&mut game, "m_i_c", HQ);
    install(&mut game, "palisade", HQ);
    save_up(&mut game, 6);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert!(faceup(&game, ice));
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);

    run(&mut game, ServerId::Hq);
    while !offers(&game, Choice::Continue) {
        choose(&mut game, Choice::Pass);
    }
    choose(&mut game, Choice::Continue);
    let blow_up = paid(&game, ice).expect("the Corp may do something first");
    choose(&mut game, blow_up);
    let click = game.decision().expect("the Runner is asked").options[0];
    let mut events = choose(&mut game, click);
    events.extend(through(&mut game, &[]));
    assert!(succeeded(&events), "nothing is left to stop them");
    let at_ice =
        |event: &Event| matches!(event, Event::IceApproached { .. } | Event::IcePassed { .. });
    assert!(!events.iter().any(at_ice));
    assert_eq!(clicks(&game, Side::Runner), 2);
}

#[test]
fn phoneutria_minds_a_full_grip() {
    let (mut game, ice) = against("phoneutria", &["laser_pointer"]);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert_eq!(hits(&events), [(DamageKind::Net, 1); 2]);
    assert_eq!((hand_size(&game, Side::Runner), tags(&game)), (3, 0));

    let (mut game, ice) = against("phoneutria", &["laser_pointer"]);
    let pointer = install(&mut game, "laser_pointer", RIG);
    let slip = [Choice::Rez(ice), Choice::Trigger(pointer)];
    run_through(&mut game, ServerId::Hq, &slip);
    assert_eq!((hand_size(&game, Side::Runner), tags(&game)), (4, 1));
}

#[test]
fn starlit_knight_ends_the_run_once_for_each_tag() {
    let spire = "the_basalt_spire";
    let mut game = table(&["starlit_knight", spire, spire], &[]);
    let ice = install(&mut game, "starlit_knight", RD);
    threaten(&mut game, 2);
    save_up(&mut game, 5);
    next_action(&mut game, Side::Runner);
    let events = run_through(&mut game, ServerId::Rd, &[Choice::Rez(ice)]);
    assert!(succeeded(&events), "no tags at first");
    assert_eq!(tags(&game), 2);
    let events = run_through(&mut game, ServerId::Rd, &[]);
    assert!(!succeeded(&events));
    let gained = |event: &&Event| matches!(event, Event::SubroutineGained { last: true, .. });
    assert_eq!(events.iter().filter(gained).count(), 2);
    assert_eq!(tags(&game), 4);
}

#[test]
fn tatu_bola_rolls_away_for_other_ice() {
    let corp = ["tatu_bola", "karuna", "hedge_fund"];
    let mut game = table(&corp, &["capybara", "laser_pointer", "s_dobrado"]);
    play(&mut game, "hedge_fund");
    let ball = install(&mut game, "tatu_bola", HQ);
    next_action(&mut game, Side::Runner);
    let other = in_hand(&game, Side::Corp, "karuna");
    play(&mut game, "s_dobrado");
    choose(&mut game, Choice::Run(ServerId::Hq));
    let choices = [
        Choice::Rez(ball),
        Choice::Trigger(ball),
        Choice::Target(other),
    ];
    let before = credits(&game, Side::Corp);
    through(&mut game, &choices);
    assert_eq!(credits(&game, Side::Corp), before - 2 + 4);
    assert!(hand(&game).contains(&"tatu_bola"));
    let servers = game.view(Side::Corp).servers;
    let on_hq = &servers
        .iter()
        .find(|it| it.id == ServerId::Hq)
        .expect("HQ")
        .ice;
    assert_eq!(on_hq.len(), 1);
    assert_eq!(on_hq[0].card.known.expect("ours").def.id, "karuna");
    assert!(!on_hq[0].faceup);
}

#[test]
fn tree_line_grows_or_helps_another_grow() {
    let mut game = table(&["tree_line", "tree_line", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "tree_line", HQ);
    let other = in_hand(&game, Side::Corp, "tree_line");
    act(&mut game, other);
    through(&mut game, &[Choice::Target(ice)]);
    assert_eq!(advancements(&game, ice), 3);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert_eq!(strength(&game, ice), Some(4 + 3));
    assert_eq!(credits(&game, Side::Corp), before - 4 + 1);
    assert!(!succeeded(&events));
}

#[test]
fn valentao_ends_runs_by_poorer_runners() {
    let (mut game, ice) = against("valentao", &[]);
    let before = (credits(&game, Side::Corp), credits(&game, Side::Runner));
    let cost = Cost::TakeBadPublicity(1);
    let rez = Choice::RezWith { card: ice, cost };
    let events = run_through(&mut game, ServerId::Hq, &[rez]);
    assert_eq!(game.view(Side::Corp).bad_publicity, 1);
    assert_eq!(credits(&game, Side::Corp), before.0 - 5 + 2);
    assert_eq!(credits(&game, Side::Runner), before.1 - 2);
    let richer = credits(&game, Side::Corp) > credits(&game, Side::Runner);
    assert_eq!(succeeded(&events), !richer);
}

#[test]
fn virtual_service_agent_wants_to_be_decoded() {
    let (mut game, ice) = against("virtual_service_agent", &["shibboleth"]);
    let rez = Choice::Rez(ice);
    run_through(&mut game, ServerId::Hq, &[rez]);
    assert_eq!(tags(&game), 1);
    let breaker = install(&mut game, "shibboleth", RIG);
    face(&mut game, ServerId::Hq, ice);
    let open = paid(&game, breaker).expect("strong enough");
    choose(&mut game, open);
    through(&mut game, &[Choice::Break(0)]);
    assert_eq!(tags(&game), 1, "decoded this time");
}

#[test]
fn accessing_nothing_is_not_an_access() {
    // Adrian Seis in HQ does not shield R&D.
    let mut game = table_for(CORP, &["adrian_seis"], RUNNER, &[]);
    let adrian = install(&mut game, "adrian_seis", ARCHIVES);
    rez(&mut game, adrian);
    next_action(&mut game, Side::Runner);
    let events = run_through(&mut game, ServerId::Rd, &[]);
    assert_eq!(accessed(&events), 1);
    assert_eq!(damage(&events), None);
}
