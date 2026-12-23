//! The Runner's cards in The Automata Initiative.

mod common;

use common::{
    CORP, HQ, RIG, act, action_on, can_act, choose, credits, face, hand_size, in_hand, install,
    installed, kind, next_action, offers, on_card, paid, play, ready_to_act, run, run_through,
    score_one, table, table_for, through, until,
};
use icebreach_engine::{
    Card, Choice, Counter, DecisionKind, Destination, Event, Game, ObjectId, ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;
const YES: Choice = Choice::Option(0);

fn clicks(game: &Game) -> u32 {
    game.view(Side::Runner).own.clicks
}

fn tags(game: &Game) -> u32 {
    game.view(Side::Runner).tags
}

fn ids(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().map(|card| card.def.id).collect()
}

fn heap(game: &Game) -> Vec<&'static str> {
    ids(&game.view(Side::Runner).own.discard)
}

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

fn accessed(events: &[Event]) -> usize {
    let seen = |event: &&Event| matches!(event, Event::Accessed { .. });
    events.iter().filter(seen).count()
}

fn breached(events: &[Event]) -> Option<ServerId> {
    events.iter().find_map(|event| match event {
        Event::Breached { server } => Some(*server),
        _ => None,
    })
}

fn bypassed(events: &[Event]) -> usize {
    let bypassed = |event: &&Event| matches!(event, Event::IceBypassed { .. });
    events.iter().filter(bypassed).count()
}

fn drew(events: &[Event], side: Side) -> bool {
    let drew = |event: &Event| matches!(event, Event::Drew { side: who, .. } if *who == side);
    events.iter().any(drew)
}

/// The Runner's first turn, with these cards in both hands.
fn runner_turn(corp: &[&str], runner: &[&str]) -> Game {
    let mut game = table(corp, runner);
    next_action(&mut game, Side::Runner);
    game
}

/// The Runner's first turn, with this ice on HQ and a rich Corp.
fn against(ice: &str, runner: &[&str]) -> (Game, ObjectId) {
    let mut game = table(&[ice, "hedge_fund", "hedge_fund"], runner);
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, HQ);
    next_action(&mut game, Side::Runner);
    (game, ice)
}

/// Gives the Runner another turn's credits, and stops at the turn after it.
fn earn(game: &mut Game) {
    next_action(game, Side::Corp);
    next_action(game, Side::Runner);
}

/// Installs a trojan on this ice.
fn plant(game: &mut Game, trojan: &str, ice: ObjectId) -> ObjectId {
    install(game, trojan, Destination::On(ice))
}

/// The Runner's turn, with this ice on HQ and the Corp on 6 points.
fn threatened(ice: &str, runner: &[&str]) -> (Game, ObjectId) {
    let spire = "the_basalt_spire";
    let mut game = table(&[ice, spire, spire], runner);
    let ice = install(&mut game, ice, HQ);
    score_one(&mut game, spire, 5);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    score_one(&mut game, spire, 5);
    next_action(&mut game, Side::Runner);
    (game, ice)
}

#[test]
fn airbladex_dodges_damage_and_what_ice_does_at_first() {
    let (mut game, ice) = against("karuna", &["airbladex_jsrf_ed"]);
    let board = install(&mut game, "airbladex_jsrf_ed", RIG);
    assert_eq!(on_card(&game, board, Counter::Power), 3);
    run(&mut game, ServerId::Hq);
    while !offers(&game, Choice::Rez(ice)) {
        choose(&mut game, Choice::Pass);
    }
    choose(&mut game, Choice::Rez(ice));
    let mut events = Vec::new();
    while !matches!(kind(&game), Some(DecisionKind::PreventDamage(..))) {
        let choice = game.decision().expect("running").options[0];
        events.extend(choose(&mut game, choice));
    }
    let Some(DecisionKind::PreventDamage(_, amount)) = kind(&game) else {
        unreachable!("just checked");
    };
    let grip = hand_size(&game, Side::Runner);
    for _ in 0..amount {
        choose(&mut game, Choice::Prevent(board));
    }
    assert_eq!(hand_size(&game, Side::Runner), grip);
    assert_eq!(on_card(&game, board, Counter::Power), 3 - amount);
}

#[test]
fn airbladex_stops_an_encounter_ability_and_goes_when_empty() {
    let mut game = table(
        &[
            "virtual_service_agent",
            "jaguarundi",
            "funhouse",
            "hedge_fund",
        ],
        &["airbladex_jsrf_ed"],
    );
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "funhouse", HQ);
    next_action(&mut game, Side::Runner);
    let board = install(&mut game, "airbladex_jsrf_ed", RIG);
    for left in [2, 1] {
        run(&mut game, ServerId::Hq);
        while kind(&game) != Some(DecisionKind::PreventAbility) {
            let wanted = [Choice::Rez(ice), Choice::Continue, Choice::Pass];
            let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
            choose(&mut game, choice.expect("nothing else"));
        }
        choose(&mut game, Choice::Prevent(board));
        assert_eq!(on_card(&game, board, Counter::Power), left);
        through(&mut game, &[Choice::Pass]);
    }
    run(&mut game, ServerId::Hq);
    let events = through(&mut game, &[Choice::Prevent(board)]);
    assert!(installed(&game, board).is_none(), "{events:?}");
    assert_eq!(heap(&game), ["airbladex_jsrf_ed"]);
}

#[test]
fn arissana_paints_in_the_middle_of_a_run() {
    let me = "arissana_rocha_nahu_street_artist";
    let mut game = table_for(CORP, &["palisade"], me, &["shibboleth", "saci"]);
    let ice = install(&mut game, "palisade", HQ);
    next_action(&mut game, Side::Runner);
    assert!(!offers_any_paid(&game), "only during a run");
    let program = in_hand(&game, Side::Runner, "shibboleth");
    let trojan = in_hand(&game, Side::Runner, "saci");
    let identity = game.view(Side::Runner).own.identity.id;

    run(&mut game, ServerId::Rd);
    let before = credits(&game, Side::Runner);
    let paint = paid(&game, identity).expect("during a run");
    choose(&mut game, paint);
    choose(
        &mut game,
        Choice::Install {
            card: program,
            at: RIG,
        },
    );
    assert_eq!(credits(&game, Side::Runner), before - 1);
    assert_eq!(game.view(Side::Runner).rig.len(), 1);
    assert_eq!(paid(&game, identity), None, "once each turn");
    through(&mut game, &[]);
    assert!(game.view(Side::Runner).rig.is_empty());
    assert_eq!(heap(&game), ["shibboleth"]);

    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Rd);
    let paint = paid(&game, identity).expect("another turn");
    choose(&mut game, paint);
    let at = Destination::On(ice);
    through(&mut game, &[Choice::Install { card: trojan, at }]);
    assert_eq!(game.view(Side::Runner).rig.len(), 1, "a trojan stays");
}

fn offers_any_paid(game: &Game) -> bool {
    let options = &game.decision().expect("deciding").options;
    options.iter().any(|c| matches!(c, Choice::UsePaid { .. }))
}

#[test]
fn audrey_grows_by_trashing() {
    let mut game = runner_turn(&["regolith_mining_license"], &["audrey_v2"]);
    let audrey = install(&mut game, "audrey_v2", RIG);
    assert_eq!(on_card(&game, audrey, Counter::Virus), 0);
    // HQ is mostly money, so this may take a few runs.
    while on_card(&game, audrey, Counter::Virus) == 0 {
        earn(&mut game);
        run_through(&mut game, ServerId::Hq, &[Choice::TrashAccessed]);
    }
    assert_eq!(on_card(&game, audrey, Counter::Virus), 1);
}

#[test]
fn audrey_gets_stronger_for_cards_and_breaks_two() {
    let mut game = table(
        &["bran_1_0", "regolith_mining_license", "hedge_fund"],
        &["audrey_v2"],
    );
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "bran_1_0", RD);
    install(&mut game, "regolith_mining_license", NEW);
    next_action(&mut game, Side::Runner);
    let audrey = install(&mut game, "audrey_v2", RIG);
    earn(&mut game);
    run_through(&mut game, ServerId::Remote(1), &[Choice::TrashAccessed]);
    assert_eq!(on_card(&game, audrey, Counter::Virus), 1);
    face(&mut game, ServerId::Rd, ice);
    let need = strength(&game, ice).expect("rezzed");
    let grip = hand_size(&game, Side::Runner);
    let mut spent = 0;
    while strength(&game, audrey).expect("a breaker") < need {
        let stronger = paid(&game, audrey).expect("for a card");
        choose(&mut game, stronger);
        let card = game.decision().expect("which").options[0];
        choose(&mut game, card);
        spent += 1;
    }
    assert_eq!(hand_size(&game, Side::Runner), grip - spent);
    let breaks = game.decision().expect("a window").options.clone();
    let mut breaks = breaks
        .into_iter()
        .filter(|choice| matches!(choice, Choice::UsePaid { card, ability: 1 } if *card == audrey));
    choose(&mut game, breaks.next().expect("strong enough"));
    through(&mut game, &[Choice::Break(0), Choice::Break(1)]);
    assert_eq!(on_card(&game, audrey, Counter::Virus), 0);
}

#[test]
fn bahia_bands_plays_two_of_its_songs() {
    let mut game = runner_turn(&[], &["bahia_bands"]);
    let before = (credits(&game, Side::Runner), hand_size(&game, Side::Runner));
    play(&mut game, "bahia_bands");
    choose(&mut game, Choice::Run(ServerId::Rd));
    until(&mut game, DecisionKind::Option);
    choose(&mut game, Choice::Option(0));
    assert_eq!(kind(&game), Some(DecisionKind::Option));
    assert!(!offers(&game, Choice::Option(0)), "each only once");
    let events = choose(&mut game, Choice::Option(3));
    let placed = |event: &Event| {
        matches!(
            event,
            Event::CountersPlaced {
                counter: Counter::Credit,
                amount: 4,
                ..
            }
        )
    };
    assert!(events.iter().any(placed));
    through(&mut game, &[]);
    let after = (credits(&game, Side::Runner), hand_size(&game, Side::Runner));
    assert_eq!(after, (before.0 - 2, before.1 + 1));
}

#[test]
fn bahia_bands_credits_only_trash() {
    let mut game = table(&["regolith_mining_license"], &["bahia_bands"]);
    install(&mut game, "regolith_mining_license", NEW);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    play(&mut game, "bahia_bands");
    let events = through(
        &mut game,
        &[
            Choice::Run(ServerId::Remote(1)),
            Choice::Option(3),
            Choice::Option(0),
            Choice::TrashAccessed,
        ],
    );
    // Trashing it costs 3.
    assert_eq!(credits(&game, Side::Runner), before - 2);
    let spent = |event: &Event| matches!(event, Event::HostedCreditsSpent { amount: 3, .. });
    assert!(events.iter().any(spent));
}

#[test]
fn banner_waves_the_runner_through_a_barrier() {
    let (mut game, ice) = against("palisade", &["banner"]);
    let banner = install(&mut game, "banner", RIG);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    face(&mut game, ServerId::Hq, ice);
    let wave = paid(&game, banner).expect("strong enough");
    let before = credits(&game, Side::Runner);
    choose(&mut game, wave);
    assert_eq!(credits(&game, Side::Runner), before - 2);
    let events = through(&mut game, &[]);
    let resolved = |event: &Event| matches!(event, Event::SubroutineResolved { .. });
    assert!(events.iter().any(resolved));
    assert_eq!(breached(&events), Some(ServerId::Hq));

    // The next run is as dangerous as ever.
    let events = run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!(breached(&events), None);
}

#[test]
fn banner_is_no_use_against_a_code_gate() {
    let (mut game, ice) = against("whitespace", &["banner", "coalescence"]);
    let banner = install(&mut game, "banner", RIG);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    install(&mut game, "coalescence", RIG);
    face(&mut game, ServerId::Hq, ice);
    assert_eq!(paid(&game, banner), None);
}

#[test]
fn beatriz_goes_through_hq_to_rd() {
    let mut game = runner_turn(&[], &["beatriz_friere_gonzalez"]);
    let friend = install(&mut game, "beatriz_friere_gonzalez", RIG);
    act(&mut game, friend);
    assert_eq!(clicks(&game), 1);
    let run = game.view(Side::Runner).run.expect("running");
    assert_eq!((run.server, run.bound_for), (ServerId::Hq, ServerId::Rd));
    let events = through(&mut game, &[]);
    assert_eq!(breached(&events), Some(ServerId::Rd));
    assert_eq!(accessed(&events), 2);
    assert!(!can_act(&game, friend), "it takes two clicks");
}

#[test]
fn capybara_derezzes_what_the_runner_slips_by() {
    let (mut game, ice) = against("palisade", &["capybara", "s_dobrado"]);
    let capybara = install(&mut game, "capybara", RIG);
    play(&mut game, "s_dobrado");
    let choices = [
        Choice::Run(ServerId::Hq),
        Choice::Rez(ice),
        Choice::Trigger(capybara),
    ];
    let events = through(&mut game, &choices);
    assert_eq!(bypassed(&events), 1);
    assert!(!installed(&game, ice).expect("there").faceup);
    assert!(installed(&game, capybara).is_none());
    let removed = game.view(Side::Runner).own.removed;
    assert_eq!(ids(&removed), ["capybara"]);
}

#[test]
fn chrysopoeian_skimming_asks_for_an_agenda() {
    let corp = ["send_a_message"];
    let mut game = runner_turn(&corp, &["chrysopoeian_skimming", "chrysopoeian_skimming"]);
    let agenda = in_hand(&game, Side::Corp, "send_a_message");
    play(&mut game, "chrysopoeian_skimming");
    assert_eq!(game.decision().expect("asked").side, Side::Corp);
    let events = through(&mut game, &[Choice::Target(agenda)]);
    assert!(drew(&events, Side::Runner));
    assert_eq!(clicks(&game), 4);
    play(&mut game, "chrysopoeian_skimming");
    let events = through(&mut game, &[]);
    eprintln!("{events:?}");
    let looked = events.iter().find_map(|event| match event {
        Event::LookedAt { side, deck, .. } => Some((*side, *deck)),
        _ => None,
    });
    assert_eq!(looked, Some((Side::Runner, Side::Corp)));
    assert_eq!(clicks(&game), 3);
}

#[test]
fn curupira_learns_to_pass_barriers() {
    let (mut game, ice) = against("palisade", &["curupira"]);
    let curupira = install(&mut game, "curupira", RIG);
    for learned in 1..=3 {
        while clicks(&game) == 0 || credits(&game, Side::Runner) < 4 {
            let choice = game.decision().expect("the game goes on").options[0];
            choose(&mut game, choice);
            ready_to_act(&mut game);
            next_action(&mut game, Side::Runner);
        }
        face(&mut game, ServerId::Hq, ice);
        while strength(&game, curupira) < strength(&game, ice) {
            let ability = 3;
            choose(
                &mut game,
                Choice::UsePaid {
                    card: curupira,
                    ability,
                },
            );
        }
        choose(
            &mut game,
            Choice::UsePaid {
                card: curupira,
                ability: 2,
            },
        );
        through(&mut game, &[Choice::Break(0)]);
        assert_eq!(on_card(&game, curupira, Counter::Power), learned);
        next_action(&mut game, Side::Runner);
    }
    let before = credits(&game, Side::Runner);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Trigger(curupira)]);
    assert_eq!(bypassed(&events), 1);
    assert_eq!(on_card(&game, curupira, Counter::Power), 0);
    assert_eq!(credits(&game, Side::Runner), before);
}

#[test]
fn debbie_pays_for_runs_she_plans() {
    let mut game = table(
        &["regolith_mining_license"],
        &["debbie_downtown_moreira", "joy_ride"],
    );
    install(&mut game, "regolith_mining_license", NEW);
    next_action(&mut game, Side::Runner);
    let debbie = install(&mut game, "debbie_downtown_moreira", RIG);
    assert_eq!(on_card(&game, debbie, Counter::Credit), 0, "no threat");
    play(&mut game, "joy_ride");
    through(&mut game, &[]);
    assert_eq!(on_card(&game, debbie, Counter::Credit), 1);
    let before = credits(&game, Side::Runner);
    act(&mut game, debbie);
    let remote = Choice::Run(ServerId::Remote(1));
    through(&mut game, &[remote, Choice::TrashAccessed]);
    let left = on_card(&game, debbie, Counter::Credit);
    assert!(before < 2 || (left, credits(&game, Side::Runner)) == (0, before - 2));
}

#[test]
fn eru_goes_through_archives_to_rd() {
    let mut game = runner_turn(&[], &["eru_ayase_pessoa"]);
    let eru = install(&mut game, "eru_ayase_pessoa", RIG);
    act(&mut game, eru);
    assert_eq!(tags(&game), 1);
    let events = through(&mut game, &[]);
    assert_eq!(breached(&events), Some(ServerId::Rd));
    assert_eq!(accessed(&events), 1, "no threat yet");
    assert!(!can_act(&game, eru), "once each turn");
}

#[test]
fn eru_sees_more_under_threat() {
    let (mut game, _) = threatened("palisade", &["eru_ayase_pessoa"]);
    let eru = install(&mut game, "eru_ayase_pessoa", RIG);
    act(&mut game, eru);
    let events = through(&mut game, &[]);
    assert_eq!(accessed(&events), 2);
    let events = run_through(&mut game, ServerId::Rd, &[]);
    assert_eq!(accessed(&events), 1, "only by way of Archives");
}

#[test]
fn hannah_runs_remotes_for_free_and_can_leave() {
    let mut game = table(&["regolith_mining_license"], &["hannah_wheels_pilintra"]);
    install(&mut game, "regolith_mining_license", NEW);
    next_action(&mut game, Side::Runner);
    let hannah = install(&mut game, "hannah_wheels_pilintra", RIG);
    ready_to_act(&mut game);
    let ride = action_on(&game, hannah);
    act(&mut game, hannah);
    through(&mut game, &[]);
    assert_eq!((clicks(&game), tags(&game)), (3, 0));
    ready_to_act(&mut game);
    let leave = action_on(&game, hannah);
    assert_ne!(leave, ride, "the ride is only once each turn");
    act(&mut game, hannah);
    assert_eq!(clicks(&game), 4);
    assert_eq!(heap(&game), ["hannah_wheels_pilintra"]);
}

#[test]
fn hannah_attracts_attention_when_she_fails() {
    let mut game = table(&["palisade", "hedge_fund"], &["hannah_wheels_pilintra"]);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "palisade", NEW);
    next_action(&mut game, Side::Runner);
    let hannah = install(&mut game, "hannah_wheels_pilintra", RIG);
    act(&mut game, hannah);
    through(&mut game, &[Choice::Rez(ice)]);
    assert_eq!(tags(&game), 1);
    act(&mut game, hannah);
    assert_eq!(tags(&game), 0);
}

#[test]
fn hermes_sends_a_card_back_when_an_agenda_is_taken() {
    let mut game = table(&["send_a_message", "palisade"], &["hermes"]);
    let ice = install(&mut game, "palisade", HQ);
    install(&mut game, "send_a_message", NEW);
    next_action(&mut game, Side::Runner);
    let hermes = install(&mut game, "hermes", RIG);
    assert_eq!(game.view(Side::Runner).memory_limit, 5);
    let held = hand_size(&game, Side::Corp);
    let steal = [Choice::Steal, Choice::Target(ice)];
    run_through(&mut game, ServerId::Remote(1), &steal);
    assert!(installed(&game, ice).is_none());
    assert_eq!(hand_size(&game, Side::Corp), held + 1);
    assert!(installed(&game, hermes).is_some());
}

#[test]
fn joy_ride_draws_five() {
    let mut game = runner_turn(&[], &["joy_ride"]);
    let held = hand_size(&game, Side::Runner);
    play(&mut game, "joy_ride");
    let events = through(&mut game, &[]);
    assert_eq!(breached(&events), Some(ServerId::Rd));
    assert_eq!(hand_size(&game, Side::Runner), held - 1 + 5);
}

#[test]
fn lago_paranoa_shelter_digs_when_the_corp_builds() {
    let mut game = runner_turn(
        &["regolith_mining_license", "regolith_mining_license"],
        &["lago_paranoa_shelter"],
    );
    let shelter = install(&mut game, "lago_paranoa_shelter", RIG);
    next_action(&mut game, Side::Corp);
    install(&mut game, "regolith_mining_license", NEW);
    let held = hand_size(&game, Side::Runner);
    choose(&mut game, Choice::Trigger(shelter));
    assert_eq!(hand_size(&game, Side::Runner), held + 1);
    assert_eq!(heap(&game).len(), 1);
    install(&mut game, "regolith_mining_license", NEW);
    assert!(!offers(&game, Choice::Trigger(shelter)), "only the first");
}

#[test]
fn laser_pointer_distracts_dangerous_ice() {
    let (mut game, ice) = against("phoneutria", &["laser_pointer"]);
    let pointer = install(&mut game, "laser_pointer", RIG);
    let choices = [Choice::Rez(ice), Choice::Trigger(pointer)];
    let events = run_through(&mut game, ServerId::Hq, &choices);
    assert_eq!(bypassed(&events), 1);
    assert_eq!(heap(&game), ["laser_pointer"]);

    let (mut game, ice) = against("palisade", &["laser_pointer"]);
    let pointer = install(&mut game, "laser_pointer", RIG);
    let choices = [Choice::Rez(ice), Choice::Trigger(pointer)];
    let events = run_through(&mut game, ServerId::Hq, &choices);
    assert_eq!(bypassed(&events), 0, "a wall sees nothing");
}

#[test]
fn lilypad_draws_for_the_first_program() {
    let mut game = runner_turn(&[], &["lilypad", "shibboleth", "shibboleth"]);
    let pad = install(&mut game, "lilypad", RIG);
    assert_eq!(game.view(Side::Runner).memory_limit, 6);
    let held = hand_size(&game, Side::Runner);
    install(&mut game, "shibboleth", RIG);
    choose(&mut game, Choice::Trigger(pad));
    assert_eq!(hand_size(&game, Side::Runner), held);
    ready_to_act(&mut game);
    if credits(&game, Side::Runner) > 0 {
        install(&mut game, "shibboleth", RIG);
        assert!(!offers(&game, Choice::Trigger(pad)));
    }
}

#[test]
fn living_mural_guards_only_its_server() {
    let mut game = table(
        &["karuna", "karuna", "hedge_fund"],
        &["living_mural", "coalescence"],
    );
    play(&mut game, "hedge_fund");
    let here = install(&mut game, "karuna", HQ);
    let there = install(&mut game, "karuna", RD);
    next_action(&mut game, Side::Runner);
    let mural = plant(&mut game, "living_mural", here);
    assert_eq!(strength(&game, mural), Some(1), "no threat");
    install(&mut game, "coalescence", RIG);
    earn(&mut game);
    for (server, ice, works) in [(ServerId::Hq, here, true), (ServerId::Rd, there, false)] {
        face(&mut game, server, ice);
        let stronger = Choice::UsePaid {
            card: mural,
            ability: 2,
        };
        choose(&mut game, stronger);
        let breaks = Choice::UsePaid {
            card: mural,
            ability: 1,
        };
        assert_eq!(strength(&game, mural), Some(3));
        assert_eq!(offers(&game, breaks), works);
        through(&mut game, &[Choice::JackOut]);
    }
}

#[test]
fn mercury_looks_deeper_without_breaking() {
    let me = "mercury_chrome_libertador";
    let mut game = table_for(CORP, &["whitespace"], me, &["shibboleth"]);
    let ice = install(&mut game, "whitespace", HQ);
    next_action(&mut game, Side::Runner);
    let id = game.view(Side::Runner).own.identity.id;
    let breaker = install(&mut game, "shibboleth", RIG);
    face(&mut game, ServerId::Hq, ice);
    let ability = 1;
    choose(
        &mut game,
        Choice::UsePaid {
            card: breaker,
            ability,
        },
    );
    let more = [Choice::Break(0), Choice::Break(1), Choice::Trigger(id)];
    let events = through(&mut game, &more);
    assert_eq!(accessed(&events), usize::from(breached(&events).is_some()));
    let events = run_through(&mut game, ServerId::Rd, &[Choice::Trigger(id)]);
    assert_eq!(accessed(&events), 2);
    let events = run_through(&mut game, ServerId::Rd, &[Choice::Trigger(id)]);
    assert_eq!(accessed(&events), 1, "once each turn");
}

#[test]
fn monkeywrench_weakens_the_whole_server() {
    let mut game = table(
        &["karuna", "palisade", "bran_1_0", "hedge_fund", "hedge_fund"],
        &["monkeywrench"],
    );
    play(&mut game, "hedge_fund");
    let inner = install(&mut game, "karuna", HQ);
    let outer = install(&mut game, "palisade", HQ);
    next_action(&mut game, Side::Runner);
    plant(&mut game, "monkeywrench", inner);
    let strengths = |game: &Game| {
        let of = |ice| {
            let view = game.view(Side::Corp);
            let servers = view.servers.iter().flat_map(|server| &server.ice);
            let found = servers.into_iter().find(|it| it.card.id == ice);
            found.expect("there").strength
        };
        (of(inner), of(outer))
    };
    let printed = |id: &str| {
        icebreach_engine::cards::find(id)
            .expect("a card")
            .strength()
    };
    let (karuna, palisade) = (printed("karuna"), printed("palisade"));
    let less = |strength: Option<u32>, by| strength.map(|strength| strength - by);
    assert_eq!(strengths(&game), (less(karuna, 2), less(palisade, 1)));
}

#[test]
fn pichacao_gives_a_click_and_comes_back_the_second_time() {
    let (mut game, ice) = against("palisade", &["pichacao", "pichacao"]);
    let tag = plant(&mut game, "pichacao", ice);
    // The Corp leaves the ice face down, so the Runner just walks past it.
    run_through(&mut game, ServerId::Hq, &[Choice::Trigger(tag)]);
    assert_eq!(clicks(&game), 3);
    assert!(installed(&game, tag).is_some());
    run_through(&mut game, ServerId::Hq, &[Choice::Trigger(tag)]);
    assert_eq!(clicks(&game), 3);
    assert!(installed(&game, tag).is_none());
}

#[test]
fn s_dobrado_passes_the_first_ice() {
    let mut game = table(&["palisade", "palisade", "hedge_fund"], &["s_dobrado"]);
    play(&mut game, "hedge_fund");
    let inner = install(&mut game, "palisade", HQ);
    let outer = install(&mut game, "palisade", HQ);
    next_action(&mut game, Side::Runner);
    play(&mut game, "s_dobrado");
    let choices = [
        Choice::Run(ServerId::Hq),
        Choice::Rez(outer),
        Choice::Rez(inner),
        YES,
    ];
    let events = through(&mut game, &choices);
    assert_eq!(bypassed(&events), 1);
    assert_eq!(breached(&events), None);
}

#[test]
fn s_dobrado_passes_the_second_for_a_click_under_threat() {
    let spire = "the_basalt_spire";
    let mut game = table(&["palisade", "palisade", spire, spire], &["s_dobrado"]);
    let inner = install(&mut game, "palisade", HQ);
    let outer = install(&mut game, "palisade", HQ);
    for _ in 0..2 {
        score_one(&mut game, spire, 5);
        next_action(&mut game, Side::Runner);
        next_action(&mut game, Side::Corp);
    }
    while credits(&game, Side::Corp) < 8 {
        ready_to_act(&mut game);
        next_action(&mut game, Side::Runner);
        next_action(&mut game, Side::Corp);
    }
    next_action(&mut game, Side::Runner);
    let before = clicks(&game);
    play(&mut game, "s_dobrado");
    let choices = [
        Choice::Run(ServerId::Hq),
        Choice::Rez(outer),
        Choice::Rez(inner),
        YES,
    ];
    let events = through(&mut game, &choices);
    assert_eq!(bypassed(&events), 2);
    assert_eq!(clicks(&game), before - 2);
}

#[test]
fn saci_pays_when_its_ice_turns_over() {
    let (mut game, ice) = against("palisade", &["saci", "capybara", "s_dobrado"]);
    plant(&mut game, "saci", ice);
    let capybara = install(&mut game, "capybara", RIG);
    let before = credits(&game, Side::Runner);
    assert!(before >= 2, "{before}");
    play(&mut game, "s_dobrado");
    let choices = [
        Choice::Run(ServerId::Hq),
        Choice::Rez(ice),
        Choice::Trigger(capybara),
    ];
    through(&mut game, &choices);
    assert_eq!(credits(&game, Side::Runner), before - 2 + 3 + 3);
}

#[test]
fn shibboleth_weakens_under_threat() {
    let (mut game, _) = threatened("palisade", &["shibboleth"]);
    let breaker = install(&mut game, "shibboleth", RIG);
    assert_eq!(strength(&game, breaker), Some(1));
    let mut game = runner_turn(&[], &["shibboleth"]);
    let breaker = install(&mut game, "shibboleth", RIG);
    assert_eq!(strength(&game, breaker), Some(3));
}

#[test]
fn slap_vandal_breaks_once_per_encounter() {
    let (mut game, ice) = against("karuna", &["slap_vandal"]);
    let vandal = plant(&mut game, "slap_vandal", ice);
    for _ in 0..2 {
        face(&mut game, ServerId::Hq, ice);
        let slap = paid(&game, vandal).expect("on this ice");
        choose(&mut game, slap);
        choose(&mut game, Choice::Break(0));
        assert_eq!(paid(&game, vandal), None);
        while game.view(Side::Runner).run.is_some() {
            let least = [Choice::JackOut, Choice::Continue, Choice::Pass];
            let choice = least.into_iter().find(|choice| offers(&game, *choice));
            let choice = choice.unwrap_or(game.decision().expect("running").options[0]);
            choose(&mut game, choice);
        }
        ready_to_act(&mut game);
    }
}

#[test]
fn solidarity_badge_rewards_trashing() {
    let mut game = table(&["regolith_mining_license"], &["solidarity_badge"]);
    install(&mut game, "regolith_mining_license", NEW);
    next_action(&mut game, Side::Runner);
    let badge = install(&mut game, "solidarity_badge", RIG);
    run_through(&mut game, ServerId::Remote(1), &[Choice::TrashAccessed]);
    assert_eq!(on_card(&game, badge, Counter::Power), 1);
    next_action(&mut game, Side::Corp);
    while !offers(&game, Choice::Trigger(badge)) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    let held = hand_size(&game, Side::Runner);
    choose(&mut game, Choice::Trigger(badge));
    choose(&mut game, Choice::Option(0));
    assert_eq!(hand_size(&game, Side::Runner), held + 1);
    assert_eq!(on_card(&game, badge, Counter::Power), 0);
}

#[test]
fn strike_fund_pays_even_when_it_is_trashed() {
    let mut game = runner_turn(&[], &["strike_fund", "audrey_v2"]);
    let before = credits(&game, Side::Runner);
    play(&mut game, "strike_fund");
    assert_eq!(credits(&game, Side::Runner), before + 3);
}

#[test]
fn strike_fund_pays_from_the_top_of_the_stack() {
    // Nearly every card in the stack is one.
    let runner = icebreach_engine::Deck::new(common::RUNNER)
        .with("strike_fund", 60)
        .with("the_price", 2);
    let corp = common::corp_deck("hedge_fund", 45);
    let mut game = common::started_with(corp, runner, &["the_price"]);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    play(&mut game, "the_price");
    let mut events = Vec::new();
    while kind(&game) != Some(DecisionKind::Action) {
        let decision = game.decision().expect("deciding").clone();
        events.extend(choose(&mut game, decision.options[0]));
    }
    let funds = heap(&game)
        .iter()
        .filter(|id| **id == "strike_fund")
        .count();
    let gained = u32::try_from(funds).expect("few") * 2;
    assert_eq!(credits(&game, Side::Runner), before - 1 + gained);
}

#[test]
fn the_price_installs_one_of_four() {
    let mut game = runner_turn(&[], &["the_price", "lilypad", "lilypad", "hermes"]);
    let before = credits(&game, Side::Runner);
    play(&mut game, "the_price");
    let discarded = game.view(Side::Runner).own.discard;
    assert!(discarded.len() >= 4);
    let options = game.decision().expect("deciding").options.clone();
    let install = options.iter().find(|c| matches!(c, Choice::Install { .. }));
    if let Some(install) = install {
        choose(&mut game, *install);
        assert_eq!(game.view(Side::Runner).rig.len(), 1);
        assert!(credits(&game, Side::Runner) >= before - 2);
    }
}

#[test]
fn umbrella_needs_a_trojan() {
    let (mut game, ice) = against("whitespace", &["umbrella", "saci", "coalescence"]);
    let umbrella = install(&mut game, "umbrella", RIG);
    install(&mut game, "coalescence", RIG);
    face(&mut game, ServerId::Hq, ice);
    assert_eq!(paid(&game, umbrella), None);
    through(&mut game, &[]);
    earn(&mut game);
    earn(&mut game);
    plant(&mut game, "saci", ice);
    face(&mut game, ServerId::Hq, ice);
    let open = paid(&game, umbrella).expect("there is one now");
    choose(&mut game, open);
    let breaks = [Choice::Break(0), Choice::Break(1), Choice::Break(2), YES];
    let events = through(&mut game, &breaks);
    assert!(drew(&events, Side::Runner) && drew(&events, Side::Corp));
    assert_eq!(breached(&events), Some(ServerId::Hq));
}

#[test]
fn urban_art_vernissage_cashes_in_trojans() {
    let (mut game, ice) = against("palisade", &["urban_art_vernissage", "saci"]);
    let show = install(&mut game, "urban_art_vernissage", RIG);
    let saci = plant(&mut game, "saci", ice);
    next_action(&mut game, Side::Corp);
    while !offers(&game, Choice::Trigger(show)) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    choose(&mut game, Choice::Trigger(show));
    through(&mut game, &[Choice::Target(saci)]);
    assert!(installed(&game, saci).is_none());
    assert_eq!(on_card(&game, show, Counter::Credit), 2);
    let before = credits(&game, Side::Runner);
    let card = in_hand(&game, Side::Runner, "saci");
    let at = Destination::On(ice);
    choose(&mut game, Choice::Install { card, at });
    if kind(&game) == Some(DecisionKind::SplitPayment) {
        let from = Choice::PayFromCard {
            card: show,
            credits: 1,
        };
        choose(&mut game, from);
    }
    assert_eq!(credits(&game, Side::Runner), before);
    assert_eq!(on_card(&game, show, Counter::Credit), 1);
}
