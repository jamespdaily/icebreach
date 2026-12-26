//! The Corp's cards in Uprising.

mod common;

use common::{
    FIRST, NEW, advance, choose, clicks, credits, facing, hand_size, install, installed, kind,
    meet, offers, paid, play, quietly, ready_to_act, rez, run, run_through, runner_deck, score,
    table, through,
};
use icebreach_engine::{
    Choice, Cost, Counter, DamageKind, DecisionKind, Destination, Event, Game, ObjectId, ServerId,
    Side,
};

/// What each side ended up with in every trace.
fn traces(events: &[Event]) -> Vec<(u32, u32)> {
    let traces = events.iter().filter_map(|event| match event {
        Event::Traced { strength, link } => Some((*strength, *link)),
        _ => None,
    });
    traces.collect()
}

fn ended(events: &[Event]) -> bool {
    !events
        .iter()
        .any(|event| matches!(event, Event::RunSucceeded { .. }))
}

/// Runs on a server behind Winchester, where each side always spends this much
/// on a trace.
fn past_winchester(server: ServerId, corp: u32, runner: u32) -> (Game, Vec<Event>) {
    let at = Destination::Server(server);
    let (mut game, ice) = facing("winchester", at, runner_deck("sure_gamble", 45), &[]);
    let mut events = run(&mut game, server);
    while let Some(decision) = game.decision() {
        if matches!(decision.kind, DecisionKind::Action | DecisionKind::EndTurn) {
            break;
        }
        let spent = match decision.side {
            Side::Corp => corp,
            Side::Runner => runner,
        };
        let wanted = [Choice::Rez(ice), Choice::Bid(spent), Choice::Continue];
        let choice = wanted.into_iter().find(|it| decision.options.contains(it));
        let choice = choice.unwrap_or(decision.options[0]);
        events.extend(choose(&mut game, choice));
    }
    (game, events)
}

#[test]
fn a_trace_succeeds_only_if_it_beats_the_link_strength() {
    let (_, events) = past_winchester(ServerId::Hq, 0, 0);
    assert_eq!(traces(&events), [(4, 0), (3, 0), (3, 0)]);
    assert!(ended(&events));

    // Elsewhere it has only the subroutines printed on it.
    let (_, events) = past_winchester(ServerId::Rd, 0, 0);
    assert_eq!(traces(&events), [(4, 0), (3, 0)]);
    assert!(!ended(&events));
}

#[test]
fn both_sides_pay_for_what_they_add_to_a_trace() {
    let (game, events) = past_winchester(ServerId::Rd, 1, 2);
    assert_eq!(traces(&events), [(5, 2), (4, 2)]);
    // Ten less the ice and the traces, and five less the traces.
    assert_eq!(credits(&game, Side::Corp), 4);
    assert_eq!(credits(&game, Side::Runner), 1);
}

#[test]
fn a_tie_goes_to_the_runner() {
    // They have five credits, and the first trace takes three of them.
    let (_, events) = past_winchester(ServerId::Hq, 0, 3);
    assert_eq!(traces(&events), [(4, 3), (3, 0), (3, 0)]);
}

fn trashed(events: &[Event], side: Side) -> bool {
    let trashed =
        |event: &Event| matches!(event, Event::Trashed { side: whose, .. } if *whose == side);
    events.iter().any(trashed)
}

/// What is in play besides what is installed.
fn lingering(game: &Game) -> Vec<&'static str> {
    let view = game.view(Side::Runner);
    view.play_area.iter().map(|it| it.card.def.id).collect()
}

#[test]
fn a_lockdown_stays_until_the_corps_next_turn_and_keeps_others_out() {
    let mut game = table(&["argus_crackdown", "napd_cordon"], &[]);
    let events = play(&mut game, "argus_crackdown");
    assert!(!trashed(&events, Side::Corp));
    assert_eq!(lingering(&game), ["argus_crackdown"]);
    let other = common::in_hand(&game, Side::Corp, "napd_cordon");
    assert!(!offers(&game, Choice::Play(other)));

    quietly(&mut game, Side::Runner);
    assert_eq!(lingering(&game), ["argus_crackdown"]);
    quietly(&mut game, Side::Corp);
    assert!(lingering(&game).is_empty());
    assert!(offers(&game, Choice::Play(other)));
}

#[test]
fn argus_crackdown_hurts_only_where_there_is_ice() {
    let mut game = table(&["argus_crackdown", "colossus"], &[]);
    install(&mut game, "colossus", Destination::Server(ServerId::Rd));
    play(&mut game, "argus_crackdown");
    quietly(&mut game, Side::Runner);

    let events = run_through(&mut game, ServerId::Archives, &[]);
    assert_eq!(common::damage(&events), None);
    let events = run_through(&mut game, ServerId::Rd, &[]);
    assert_eq!(common::damage(&events), Some((DamageKind::Meat, 2)));
}

#[test]
fn sync_rerouting_tags_a_runner_who_does_not_pay() {
    let mut game = table(&["sync_rerouting"], &[]);
    play(&mut game, "sync_rerouting");
    quietly(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    run_through(
        &mut game,
        ServerId::Archives,
        &[Choice::Pay(Cost::Credits(4))],
    );
    let paid = before - credits(&game, Side::Runner);
    let tags = game.view(Side::Corp).tags;
    assert_eq!((paid, tags), (4, 0));
}

#[test]
fn napd_cordon_charges_for_every_advancement() {
    let mut game = table(&["napd_cordon", "false_lead"], &[]);
    let agenda = install(&mut game, "false_lead", NEW);
    advance(&mut game, agenda, 1);
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    quietly(&mut game, Side::Corp);
    play(&mut game, "napd_cordon");
    quietly(&mut game, Side::Runner);

    // Four, and two for the counter.
    let before = credits(&game, Side::Runner);
    let events = run_through(&mut game, FIRST, &[Choice::Steal]);
    let stolen = events
        .iter()
        .any(|event| matches!(event, Event::Stolen { .. }));
    let spent = before - credits(&game, Side::Runner);
    assert_eq!((stolen, spent), (true, 6));
}

#[test]
fn hyoubu_precog_manifold_ends_a_run_there_if_the_bids_differ() {
    for (server, runner, success) in [
        (ServerId::Rd, 1, false),
        (ServerId::Rd, 0, true),
        (ServerId::Hq, 1, true),
    ] {
        let mut game = table(&["hyoubu_precog_manifold"], &[]);
        play(&mut game, "hyoubu_precog_manifold");
        assert_eq!(kind(&game), Some(DecisionKind::NameServer));
        assert!(!offers(&game, Choice::Pass));
        choose(&mut game, Choice::Server(ServerId::Rd));
        quietly(&mut game, Side::Runner);
        let mut events = run(&mut game, server);
        while let Some(decision) = game.decision() {
            if decision.kind == DecisionKind::Action {
                break;
            }
            let bid = if decision.side == Side::Corp {
                0
            } else {
                runner
            };
            let wanted = [Choice::Bid(bid), Choice::Continue, Choice::Pass];
            let choice = wanted.into_iter().find(|it| decision.options.contains(it));
            let choice = choice.unwrap_or(decision.options[0]);
            events.extend(choose(&mut game, choice));
        }
        let accessed = |event: &Event| matches!(event, Event::Accessed { .. });
        assert_eq!(events.iter().any(accessed), success, "{server:?} {runner}");
    }
}

/// Runs a server, with each side bidding this much whenever they are asked to
/// and the first of these choices made wherever it is offered.
fn run_bidding(
    game: &mut Game,
    server: ServerId,
    (corp, runner): (u32, u32),
    choices: &[Choice],
) -> Vec<Event> {
    let mut events = run(game, server);
    while let Some(decision) = game.decision() {
        if matches!(decision.kind, DecisionKind::Action | DecisionKind::EndTurn) {
            break;
        }
        let bid = match decision.side {
            Side::Corp => Choice::Bid(corp),
            Side::Runner => Choice::Bid(runner),
        };
        let least = [bid, Choice::Continue, Choice::Pass, Choice::Done];
        let mut wanted = choices.iter().chain(&least);
        let choice = wanted.find(|it| decision.options.contains(it));
        let choice = *choice.unwrap_or(&decision.options[0]);
        events.extend(choose(game, choice));
    }
    events
}

fn encounters(events: &[Event]) -> Vec<&'static str> {
    let encounters = events.iter().filter_map(|event| match event {
        Event::IceEncountered { card } => Some(card.def.id),
        _ => None,
    });
    encounters.collect()
}

/// The Runner's turn, with Colossus rezzed on R&D and Konjin on HQ.
fn before_konjin() -> (Game, [ObjectId; 2]) {
    let mut game = table(&["konjin", "colossus", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let colossus = install(&mut game, "colossus", Destination::Server(ServerId::Rd));
    let konjin = install(&mut game, "konjin", Destination::Server(ServerId::Hq));
    quietly(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Rd, &[Choice::Rez(colossus)]);
    assert_eq!(game.view(Side::Corp).tags, 1);
    (game, [konjin, colossus])
}

#[test]
fn konjin_has_the_runner_encounter_other_ice_and_then_go_on() {
    let (mut game, [konjin, colossus]) = before_konjin();
    let choices = [Choice::Rez(konjin), Choice::Target(colossus)];
    let events = run_bidding(&mut game, ServerId::Hq, (0, 1), &choices);
    assert_eq!(encounters(&events), ["konjin", "colossus"]);
    // The ice it sent them to did its worst, and the run went on.
    assert_eq!(game.view(Side::Corp).tags, 2);
    let passed = |event: &&Event| matches!(event, Event::IcePassed { .. });
    assert_eq!(events.iter().filter(passed).count(), 1);
    assert!(!ended(&events));
}

#[test]
fn konjin_does_nothing_if_the_bids_match() {
    let (mut game, [konjin, colossus]) = before_konjin();
    let choices = [Choice::Rez(konjin), Choice::Target(colossus)];
    let events = run_bidding(&mut game, ServerId::Hq, (0, 0), &choices);
    assert_eq!(encounters(&events), ["konjin"]);
}

#[test]
fn a_forced_encounter_can_end_the_run() {
    let mut game = table(&["konjin", "akhet"], &[]);
    let akhet = install(&mut game, "akhet", Destination::Server(ServerId::Rd));
    let konjin = install(&mut game, "konjin", Destination::Server(ServerId::Hq));
    quietly(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Rd, &[Choice::Rez(akhet)]);
    let choices = [Choice::Rez(konjin), Choice::Target(akhet)];
    let events = run_bidding(&mut game, ServerId::Hq, (1, 0), &choices);
    assert_eq!(encounters(&events), ["konjin", "akhet"]);
    assert!(ended(&events));
    assert!(game.view(Side::Runner).run.is_none());
}

#[test]
fn ganked_sends_the_runner_back_to_the_ice_and_then_on_with_the_breach() {
    let mut game = table(&["ganked", "colossus"], &[]);
    let ganked = install(&mut game, "ganked", Destination::Server(ServerId::Archives));
    let at = Destination::Server(ServerId::Archives);
    let colossus = install(&mut game, "colossus", at);
    quietly(&mut game, Side::Runner);
    let choices = [Choice::Rez(colossus), Choice::Option(0)];
    let events = run_through(&mut game, ServerId::Archives, &choices);
    assert_eq!(encounters(&events), ["colossus", "colossus"]);
    assert_eq!(game.view(Side::Corp).tags, 2);
    assert!(installed(&game, ganked).is_none());
    assert!(!ended(&events));
}

/// The Runner has long passed all the ice by then.
#[test]
fn bran_installs_next_to_itself_when_ganked_sends_the_runner_back() {
    let at = Destination::Server(ServerId::Archives);
    let mut game = table(&["ganked", "palisade", "bran_1_0", "tithe"], &[]);
    install(&mut game, "ganked", at);
    let palisade = install(&mut game, "palisade", at);
    let bran = install(&mut game, "bran_1_0", at);
    while credits(&game, Side::Corp) < 8 {
        a_turn_later(&mut game);
    }
    quietly(&mut game, Side::Runner);
    common::face(&mut game, ServerId::Archives, bran);
    for _ in 0..3 {
        common::break_all(&mut game, bran, 0);
    }
    let tithe = common::in_hand(&game, Side::Corp, "tithe");
    let choices = [
        Choice::Option(0),
        Choice::Target(bran),
        Choice::Target(tithe),
    ];
    let events = common::through(&mut game, &choices);
    assert_eq!(encounters(&events), ["bran_1_0"]);
    let ice = common::ice_on(&game, ServerId::Archives);
    assert_eq!((ice.len(), ice[0], ice[2]), (3, palisade, bran));
}

#[test]
fn earth_station_charges_for_runs_and_turns_over() {
    let sea = "earth_station_sea_headquarters";
    let mut game = common::table_for(sea, &["false_lead"], common::RUNNER, &[]);
    install(&mut game, "false_lead", NEW);
    let id = game.view(Side::Corp).own.identity.id;
    choose(
        &mut game,
        Choice::Use {
            card: id,
            ability: 2,
        },
    );
    quietly(&mut game, Side::Runner);

    let cost = |game: &Game, server| {
        let view = game.view(Side::Runner);
        let server = view.servers.iter().find(|it| it.id == server);
        server.expect("there is one").run_cost.credits
    };
    assert_eq!((cost(&game, FIRST), cost(&game, ServerId::Hq)), (6, 0));
    // They have only five.
    let before = credits(&game, Side::Runner);
    assert!(before < 6 && !offers(&game, Choice::Run(FIRST)));

    run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!(credits(&game, Side::Runner), before);
    assert_eq!((cost(&game, FIRST), cost(&game, ServerId::Hq)), (0, 1));
    run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!(credits(&game, Side::Runner), before - 1);
}

/// A turn later, with everything optional passed up on the way.
fn a_turn_later(game: &mut Game) {
    quietly(game, Side::Runner);
    quietly(game, Side::Corp);
}

fn points(game: &Game, side: Side) -> u32 {
    game.view(side).own.points
}

/// The cards in Archives that the Runner can see.
fn faceup(game: &Game) -> Vec<&'static str> {
    let view = game.view(Side::Runner);
    view.opponent.discard.iter().map(|it| it.def.id).collect()
}

/// The Runner's turn, with this ice rezzed and met at R&D.
fn meeting(ice: &str, corp: &[&str], runner: &[&str], ready: impl Fn(&mut Game)) -> Game {
    let mut game = table(&[&["hedge_fund", ice], corp].concat(), runner);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, Destination::Server(ServerId::Rd));
    a_turn_later(&mut game);
    if common::credits(&game, Side::Corp) < 10 {
        a_turn_later(&mut game);
    }
    quietly(&mut game, Side::Runner);
    ready(&mut game);
    run(&mut game, ServerId::Rd);
    meet(&mut game, ice);
    game
}

#[test]
fn tyr_takes_clicks_that_the_corp_gets_back() {
    let mut game = meeting("tyr", &[], &[], |_| {});
    let tyr = game.view(Side::Runner).run.expect("running").ice;
    let tyr = tyr.expect("at some ice");
    let lost = paid(&game, tyr).expect("the Runner can use it");
    for subroutine in [0, 2] {
        choose(&mut game, lost);
        choose(&mut game, Choice::Break(subroutine));
    }
    let before = credits(&game, Side::Corp);
    let events = through(&mut game, &[]);
    assert_eq!(common::damage(&events), None);
    assert_eq!(credits(&game, Side::Corp), before + 3);
    assert_eq!(game.view(Side::Runner).own.clicks, 1);
    quietly(&mut game, Side::Corp);
    assert_eq!(clicks(&game, Side::Corp), 5);
}

#[test]
fn vaporframe_fabricator_installs_for_nothing_and_again_when_trashed() {
    let mut game = table(&["vaporframe_fabricator", "tyr", "false_lead"], &[]);
    let asset = install(&mut game, "vaporframe_fabricator", NEW);
    rez(&mut game, asset);
    quietly(&mut game, Side::Corp);
    common::act(&mut game, asset);
    let tyr = common::in_hand(&game, Side::Corp, "tyr");
    let at = Destination::Server(FIRST);
    choose(&mut game, Choice::Install { card: tyr, at });
    ready_to_act(&mut game);
    assert!(!common::can_act(&game, asset));

    quietly(&mut game, Side::Runner);
    run(&mut game, FIRST);
    while !offers(&game, Choice::TrashAccessed) {
        let choice = [Choice::Continue, Choice::Pass];
        let choice = choice.into_iter().find(|it| offers(&game, *it));
        choose(&mut game, choice.expect("nothing to decide"));
    }
    choose(&mut game, Choice::TrashAccessed);
    let card = common::in_hand(&game, Side::Corp, "false_lead");
    assert!(offers(&game, Choice::Install { card, at: NEW }));
    assert!(!offers(&game, Choice::Install { card, at }));
}

#[test]
fn megaprix_qualifier_is_worth_more_the_second_time() {
    let mut game = table(&["megaprix_qualifier", "megaprix_qualifier"], &[]);
    let [first, second] = [3, 3].map(|times| {
        common::score_one(&mut game, "megaprix_qualifier", times);
        points(&game, Side::Corp)
    });
    assert_eq!((first, second), (1, 3));
}

#[test]
fn project_vacheron_is_worth_nothing_to_the_runner_for_four_turns() {
    let mut game = table(&["project_vacheron"], &[]);
    install(&mut game, "project_vacheron", NEW);
    quietly(&mut game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::Steal]);
    for left in [4, 3, 2, 1] {
        let agenda = game.view(Side::Runner).own.score_area[0].id;
        assert_eq!(common::on_other(&game, agenda, Counter::Agenda), left);
        assert_eq!(points(&game, Side::Runner), 0);
        quietly(&mut game, Side::Corp);
        quietly(&mut game, Side::Runner);
    }
    assert_eq!(points(&game, Side::Runner), 3);
}

#[test]
fn tranquility_home_grid_pays_for_the_first_card_beside_it() {
    let mut game = table(&["tranquility_home_grid", "bass_ch1r180g4"], &[]);
    let grid = install(&mut game, "tranquility_home_grid", NEW);
    rez(&mut game, grid);
    // The grid itself was the first this turn.
    a_turn_later(&mut game);
    let before = credits(&game, Side::Corp);
    install(&mut game, "bass_ch1r180g4", Destination::Server(FIRST));
    assert_eq!(kind(&game), Some(DecisionKind::Option));
    choose(&mut game, Choice::Option(0));
    assert_eq!(credits(&game, Side::Corp), before + 2);
}

#[test]
fn engram_flush_takes_cards_of_the_type_it_named() {
    for (named, taken) in [(0, 2), (2, 0)] {
        let mut game = table(&["engram_flush"], &[]);
        let ice = install(&mut game, "engram_flush", Destination::Server(ServerId::Rd));
        quietly(&mut game, Side::Runner);
        let grip = hand_size(&game, Side::Runner);
        run(&mut game, ServerId::Rd);
        while let Some(decision) = game.decision() {
            if decision.kind == DecisionKind::Action {
                break;
            }
            let target = |it: &&Choice| matches!(it, Choice::Target(_));
            let target = decision.options.iter().find(target).copied();
            let wanted = [Choice::Rez(ice), Choice::Option(named)];
            let wanted = wanted.into_iter().chain(target);
            let mut wanted = wanted.chain([Choice::Continue, Choice::Pass]);
            let choice = wanted.find(|it| decision.options.contains(it));
            let choice = choice.unwrap_or(decision.options[0]);
            choose(&mut game, choice);
        }
        assert_eq!(hand_size(&game, Side::Runner), grip - taken);
    }
}

#[test]
fn flower_sermon_digs_once_a_turn() {
    let mut game = table(&["flower_sermon"], &[]);
    let agenda = common::score_one(&mut game, "flower_sermon", 4);
    through(&mut game, &[]);
    assert_eq!(common::on_other(&game, agenda, Counter::Agenda), 5);
    if kind(&game) == Some(DecisionKind::Action) {
        choose(&mut game, Choice::GainCredit);
    }
    let before = hand_size(&game, Side::Corp);
    let ability = paid(&game, agenda).expect("it has counters");
    let mut events = choose(&mut game, ability);
    while matches!(kind(&game), Some(DecisionKind::Target)) {
        let first = game.decision().expect("choosing").options[0];
        events.extend(choose(&mut game, first));
    }
    let revealed = |event: &Event| matches!(event, Event::Revealed { .. });
    assert!(events.iter().any(revealed));
    assert_eq!(hand_size(&game, Side::Corp), before + 1);
    assert_eq!(paid(&game, agenda), None);
}

#[test]
fn kakurenbo_hides_archives_and_brings_a_card_back_advanced() {
    let mut game = table(&["kakurenbo", "flower_sermon", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    a_turn_later(&mut game);
    assert_eq!(faceup(&game)[0], "hedge_fund");
    let agenda = common::in_hand(&game, Side::Corp, "flower_sermon");
    play(&mut game, "kakurenbo");
    choose(&mut game, Choice::Target(agenda));
    choose(&mut game, Choice::Done);
    assert!(faceup(&game).is_empty());
    let options = &game.decision().expect("where to").options;
    let install = options.iter().find(|it| {
        matches!(it, Choice::Install { at, .. } | Choice::InstallFaceup { at, .. } if *at == NEW)
    });
    let events = {
        let install = *install.expect("something to install");
        choose(&mut game, install)
    };
    let agenda = events.iter().find_map(|event| match event {
        Event::Installed { card, .. } => Some(card.id),
        _ => None,
    });
    let agenda = agenda.expect("it was installed");
    assert_eq!(common::on_card(&game, agenda, Counter::Advancement), 2);
    let removed = game.view(Side::Corp).own.removed;
    assert_eq!(removed[0].def.id, "kakurenbo");
    assert_eq!(clicks(&game, Side::Corp), 0);
}

#[test]
fn prana_condenser_holds_back_one_damage_each_time_and_lets_it_go_later() {
    let mut game = table(&["prana_condenser", "reaper_function"], &[]);
    let prana = install(&mut game, "prana_condenser", NEW);
    let reaper = install(&mut game, "reaper_function", NEW);
    rez(&mut game, prana);
    rez(&mut game, reaper);
    // The reaper is trashed for 2 net damage as the turn begins.
    let mut events = Vec::new();
    while events.iter().all(|it| !matches!(it, Event::Damaged { .. })) {
        let decision = game.decision().expect("the game goes on");
        let use_it = decision.options.iter().find(|it| match it {
            Choice::Trigger(card) | Choice::Prevent(card) => [prana, reaper].contains(card),
            _ => false,
        });
        let pass = [Choice::Pass, decision.options[0]];
        let pass = pass.into_iter().find(|it| decision.options.contains(it));
        let choice = use_it.copied().or(pass).expect("there is a choice");
        events.extend(choose(&mut game, choice));
    }
    assert_eq!(common::damage(&events), Some((DamageKind::Net, 1)));
    assert_eq!(common::on_card(&game, prana, Counter::Power), 1);

    let events = common::act(&mut game, prana);
    let events = [events, through(&mut game, &[])].concat();
    assert_eq!(common::damage(&events), Some((DamageKind::Net, 1)));
    assert!(installed(&game, prana).is_none());
}

#[test]
fn digital_rights_management_finds_an_agenda_but_scores_none_this_turn() {
    let mut game = table(&["digital_rights_management", "false_lead"], &[]);
    let agenda = install(&mut game, "false_lead", NEW);
    a_turn_later(&mut game);
    advance(&mut game, agenda, 2);
    a_turn_later(&mut game);
    play(&mut game, "digital_rights_management");
    assert_eq!(kind(&game), Some(DecisionKind::Search));
    let found = game.decision().expect("searching").options[0];
    choose(&mut game, found);
    choose(&mut game, Choice::Pass);
    advance(&mut game, agenda, 1);
    assert!(!offers(&game, Choice::Score(agenda)));
}

#[test]
fn digital_rights_management_needs_hq_left_alone() {
    let mut game = table(&["digital_rights_management", "hedge_fund"], &[]);
    let card = common::in_hand(&game, Side::Corp, "digital_rights_management");
    quietly(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[]);
    quietly(&mut game, Side::Corp);
    assert!(!offers(&game, Choice::Play(card)));
    play(&mut game, "hedge_fund");
    a_turn_later(&mut game);
    assert!(offers(&game, Choice::Play(card)));
}

#[test]
fn f2p_can_be_paid_off_only_without_tags() {
    let mut game = table(&["f2p", "hedge_fund"], &["sure_gamble"]);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "f2p", Destination::Server(ServerId::Rd));
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Rd);
    meet(&mut game, ice);
    let pay = paid(&game, ice).expect("the Runner is not tagged");
    choose(&mut game, pay);
    choose(&mut game, Choice::Break(0));
    through(&mut game, &[]);
    assert_eq!(game.view(Side::Corp).tags, 1);
    run(&mut game, ServerId::Rd);
    // With nothing to use there, the encounter goes by without a window.
    while kind(&game) != Some(DecisionKind::Action) {
        assert_eq!(paid(&game, ice), None);
        through(&mut game, &[]);
    }
    assert_eq!(game.view(Side::Corp).tags, 2);
}

#[test]
fn gamenet_gains_whenever_the_corp_costs_the_runner_credits_in_a_run() {
    let gamenet = "gamenet_where_dreams_are_real";
    let cards = ["sync_rerouting", "gold_farmer"];
    let mut game = common::table_for(gamenet, &cards, common::RUNNER, &["cleaver"]);
    let at = Destination::Server(ServerId::Rd);
    let ice = install(&mut game, "gold_farmer", at);
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    quietly(&mut game, Side::Corp);
    play(&mut game, "sync_rerouting");
    quietly(&mut game, Side::Runner);
    let cleaver = install(&mut game, "cleaver", common::RIG);
    let before = [Side::Corp, Side::Runner].map(|side| credits(&game, side));

    run_through(
        &mut game,
        ServerId::Archives,
        &[Choice::Pay(Cost::Credits(4))],
    );
    let after = [Side::Corp, Side::Runner].map(|side| credits(&game, side));
    // Before the run begins is not during it, so nothing is gained if it says so.
    assert_eq!(before[1] - after[1], 4);
    let gained = after[0] - before[0];
    assert_eq!(gained, 1);

    let before = after;
    run(&mut game, ServerId::Rd);
    through_with_tag(&mut game, ice);
    let use_it = Choice::UsePaid {
        card: cleaver,
        ability: 0,
    };
    choose(&mut game, use_it);
    for subroutine in [0, 1] {
        choose(&mut game, Choice::Break(subroutine));
    }
    through(&mut game, &[]);
    let after = [Side::Corp, Side::Runner].map(|side| credits(&game, side));
    // One to break them, which is the Runner's own doing, and one lost for each.
    assert_eq!(before[1] - after[1], 3);
    assert_eq!(after[0] + 3 - before[0], 2);
}

/// Goes as far as a window in an encounter with this ice, paying for nothing.
fn through_with_tag(game: &mut Game, ice: ObjectId) {
    while game
        .view(Side::Runner)
        .run
        .is_none_or(|run| run.encounter.is_none())
        || kind(game) != Some(DecisionKind::Window)
    {
        let choices = [Choice::Rez(ice), Choice::Continue, Choice::Pass];
        let choice = choices.into_iter().find(|it| offers(game, *it));
        choose(game, choice.expect("nothing else to decide"));
    }
}

#[test]
fn transport_monopoly_keeps_a_run_from_succeeding() {
    let mut game = table(&["transport_monopoly"], &[]);
    let agenda = common::score_one(&mut game, "transport_monopoly", 4);
    assert_eq!(paid(&game, agenda), None);
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    while paid(&game, agenda).is_none() {
        through_once(&mut game);
    }
    let stop = paid(&game, agenda).expect("just seen");
    choose(&mut game, stop);
    let events = through(&mut game, &[]);
    assert!(ended(&events));
    // They still get in.
    let accessed = |event: &Event| matches!(event, Event::Accessed { .. });
    assert!(events.iter().any(accessed));
    let events = run_through(&mut game, ServerId::Hq, &[]);
    assert!(!ended(&events));
}

fn through_once(game: &mut Game) {
    let choices = [Choice::Continue, Choice::Pass];
    let choice = choices.into_iter().find(|it| offers(game, *it));
    choose(game, choice.expect("nothing else to decide"));
}

#[test]
fn wall_to_wall_does_three_things_alone_and_one_in_company() {
    let mut game = table(&["wall_to_wall", "bass_ch1r180g4"], &[]);
    let wall = install(&mut game, "wall_to_wall", NEW);
    rez(&mut game, wall);
    let before = credits(&game, Side::Corp);
    common::skip_to(&mut game, DecisionKind::Option);
    let gained = credits(&game, Side::Corp) - before;
    for option in [1, 0, 3] {
        assert_eq!(kind(&game), Some(DecisionKind::Option));
        choose(&mut game, Choice::Option(option));
    }
    assert_ne!(kind(&game), Some(DecisionKind::Option));
    assert_eq!(credits(&game, Side::Corp), before + gained + 1);
    assert!(installed(&game, wall).is_none());

    let wall = install(&mut game, "wall_to_wall", NEW);
    let other = install(&mut game, "bass_ch1r180g4", NEW);
    rez(&mut game, wall);
    rez(&mut game, other);
    common::skip_to(&mut game, DecisionKind::Option);
    choose(&mut game, Choice::Option(1));
    assert_ne!(kind(&game), Some(DecisionKind::Option));
    assert!(installed(&game, wall).is_some());
}

#[test]
fn wall_to_wall_can_stop_early() {
    let mut game = table(&["wall_to_wall"], &[]);
    let wall = install(&mut game, "wall_to_wall", NEW);
    rez(&mut game, wall);
    common::skip_to(&mut game, DecisionKind::Option);
    choose(&mut game, Choice::Option(4));
    assert_ne!(kind(&game), Some(DecisionKind::Option));
}

#[test]
fn cayambe_grid_charges_for_advanced_ice() {
    let mut game = table(&["cayambe_grid", "false_lead", "colossus"], &[]);
    let grid = install(&mut game, "cayambe_grid", NEW);
    install(&mut game, "colossus", Destination::Server(FIRST));
    rez(&mut game, grid);
    a_turn_later(&mut game);
    quietly(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    let events = run_through(&mut game, FIRST, &[]);
    assert!(ended(&events));
    let price = Choice::Pay(Cost::CreditsPerAdvancedIce(2));
    let events = run_through(&mut game, FIRST, &[price]);
    assert!(!ended(&events));
    // They start with some, and may trash nothing.
    assert_eq!(before - credits(&game, Side::Runner), 2);
}

#[test]
fn cyberdex_sandbox_purges_when_scored_and_pays_for_it() {
    let mut game = table(&["cyberdex_sandbox"], &[]);
    let agenda = install(&mut game, "cyberdex_sandbox", NEW);
    advance(&mut game, agenda, 4);
    score(&mut game, agenda);
    let before = credits(&game, Side::Corp);
    common::take_trigger(&mut game);
    assert_eq!(credits(&game, Side::Corp), before + 4);
}

#[test]
fn scapenet_removes_an_installed_chip_or_virtual_card_from_the_game() {
    let mut game = table(&["scapenet"], &["paladin_poemu", "daily_casts"]);
    quietly(&mut game, Side::Runner);
    let rig = Destination::Rig;
    let poemu = install(&mut game, "paladin_poemu", rig);
    install(&mut game, "daily_casts", rig);
    run_through(&mut game, ServerId::Archives, &[]);
    quietly(&mut game, Side::Corp);
    play(&mut game, "scapenet");
    through(&mut game, &[Choice::Bid(0), Choice::Target(poemu)]);
    let view = game.view(Side::Runner);
    let removed: Vec<&str> = view.own.removed.iter().map(|it| it.def.id).collect();
    assert_eq!(removed, ["paladin_poemu"]);
    assert_eq!(view.rig.len(), 1);
}

fn advancement(game: &Game, card: ObjectId) -> u32 {
    let card = installed(game, card).expect("installed");
    card.counters[Counter::Advancement]
}

#[test]
fn bellona_pays_five_when_scored_and_costs_five_to_steal() {
    let (mut game, bellona) = facing("bellona", NEW, runner_deck("sure_gamble", 45), &[]);
    let before = credits(&game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::Steal]);
    assert_eq!(points(&game, Side::Runner), 3);
    assert_eq!(credits(&game, Side::Runner), before - 5);
    assert!(installed(&game, bellona).is_none());

    let (mut game, bellona) = facing("bellona", NEW, runner_deck("sure_gamble", 45), &[]);
    quietly(&mut game, Side::Corp);
    advance(&mut game, bellona, 5);
    let before = credits(&game, Side::Corp);
    score(&mut game, bellona);
    assert_eq!(credits(&game, Side::Corp), before + 5);
}

#[test]
fn cerebral_overwriter_does_core_damage_for_each_advancement() {
    let mut game = table(&["cerebral_overwriter"], &[]);
    let trap = install(&mut game, "cerebral_overwriter", NEW);
    advance(&mut game, trap, 2);
    quietly(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    let events = run_through(&mut game, FIRST, &[Choice::Trigger(trap)]);
    assert_eq!(common::damage(&events), Some((DamageKind::Core, 2)));
    assert_eq!(credits(&game, Side::Corp), before - 3);
}

#[test]
fn drafter_takes_a_card_back_and_installs_one_for_nothing() {
    let mut game = table(&["drafter", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "drafter", Destination::Server(ServerId::Rd));
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Rd);
    while !offers(&game, Choice::Rez(ice)) {
        let first = game.decision().expect("running").options[0];
        choose(&mut game, first);
    }
    choose(&mut game, Choice::Rez(ice));
    let cards = hand_size(&game, Side::Corp);
    let before = credits(&game, Side::Corp);
    let mut events = Vec::new();
    while !matches!(
        kind(&game),
        None | Some(DecisionKind::Action | DecisionKind::EndTurn)
    ) {
        let options = &game.decision().expect("there is one").options;
        let least = [Choice::Continue, Choice::Pass];
        let choice = match (kind(&game), options[0]) {
            (Some(DecisionKind::Target | DecisionKind::Install), first) => first,
            (_, first) => {
                let least = least.into_iter().find(|it| options.contains(it));
                least.unwrap_or(first)
            }
        };
        events.extend(choose(&mut game, choice));
    }
    let installs = |event: &Event| matches!(event, Event::Installed { .. });
    assert_eq!(events.iter().filter(|event| installs(event)).count(), 1);
    assert_eq!(credits(&game, Side::Corp), before);
    assert_eq!(hand_size(&game, Side::Corp), cards);
}

#[test]
fn la_costa_grid_advances_a_card_beside_it() {
    let mut game = table(&["la_costa_grid", "hedge_fund", "false_lead"], &[]);
    play(&mut game, "hedge_fund");
    let agenda = install(&mut game, "false_lead", NEW);
    let grid = install(&mut game, "la_costa_grid", Destination::Server(FIRST));
    quietly(&mut game, Side::Runner);
    while installed(&game, grid).is_some_and(|it| !it.faceup) {
        rez(&mut game, grid);
    }
    through(&mut game, &[]);
    while kind(&game) != Some(DecisionKind::Target) {
        let options = &game.decision().expect("the game goes on").options;
        let pass = options.contains(&Choice::Pass).then_some(Choice::Pass);
        let choice = pass.unwrap_or(options[0]);
        choose(&mut game, choice);
    }
    choose(&mut game, Choice::Target(agenda));
    assert_eq!(advancement(&game, agenda), 1);
}

#[test]
fn next_activation_command_strengthens_ice_and_stops_other_breaking() {
    let mut game = table(&["next_activation_command", "tithe"], &["boomerang"]);
    let hq = Destination::Server(ServerId::Hq);
    let ice = install(&mut game, "tithe", hq);
    quietly(&mut game, Side::Runner);
    let boomerang = install(&mut game, "boomerang", Destination::Rig);
    through(&mut game, &[Choice::Target(ice)]);
    quietly(&mut game, Side::Corp);
    play(&mut game, "next_activation_command");
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    let mut met = false;
    while game.view(Side::Runner).run.is_some() {
        assert_eq!(paid(&game, boomerang), None);
        let tithe = installed(&game, ice).expect("it is there");
        met |= tithe.faceup && tithe.strength == Some(3);
        let wanted = [Choice::Rez(ice), Choice::Continue, Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
        let first = game.decision().expect("running").options[0];
        choose(&mut game, choice.unwrap_or(first));
    }
    assert!(met);
}
