//! The Runner's cards in Downfall.

mod common;

use common::{
    CORP, RIG, choose, credits, hand_size, install, installed, on_card, paid, play, quietly, rez,
    run, run_through, table, table_for, through,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Destination, Event, Game, ObjectId, ServerId, Side,
};

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

/// The Runner's first turn, with these cards in both hands.
fn runner_turn(corp: &[&str], runner: &[&str]) -> Game {
    let mut game = table(corp, runner);
    quietly(&mut game, Side::Runner);
    game
}

/// The Runner's next turn, with nothing optional done on the way.
fn a_turn_later(game: &mut Game) {
    quietly(game, Side::Corp);
    quietly(game, Side::Runner);
}

#[test]
fn az_pays_a_credit_less_for_the_first_such_card_each_turn() {
    let az = "az_mccaffrey_mechanical_prodigy";
    let mut game = table_for(CORP, &[], az, &["sure_gamble", "the_artist", "demolisher"]);
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let before = credits(&game, Side::Runner);
    install(&mut game, "the_artist", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 3);
    install(&mut game, "demolisher", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 3 - 4);
}

#[test]
fn chisel_wears_its_ice_down_and_then_trashes_it() {
    let mut game = table(&["afshar"], &["chisel"]);
    let ice = install(&mut game, "afshar", Destination::Server(ServerId::Archives));
    quietly(&mut game, Side::Runner);
    let chisel = install(&mut game, "chisel", Destination::On(ice));
    run_through(&mut game, ServerId::Archives, &[Choice::Rez(ice)]);
    assert_eq!(on_card(&game, chisel, Counter::Virus), 1);
    assert_eq!(strength(&game, ice), Some(0));
    run_through(&mut game, ServerId::Archives, &[]);
    assert!(installed(&game, ice).is_none());
    assert!(installed(&game, chisel).is_none());
}

#[test]
fn gauss_is_strong_only_on_the_turn_it_is_installed() {
    let mut game = runner_turn(&[], &["gauss"]);
    let gauss = install(&mut game, "gauss", RIG);
    assert_eq!(strength(&game, gauss), Some(4));
    a_turn_later(&mut game);
    assert_eq!(strength(&game, gauss), Some(1));
}

#[test]
fn isolation_trades_a_resource_for_credits() {
    let mut game = runner_turn(&[], &["sure_gamble", "the_artist", "isolation"]);
    play(&mut game, "sure_gamble");
    let artist = install(&mut game, "the_artist", RIG);
    let before = credits(&game, Side::Runner);
    play(&mut game, "isolation");
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Runner), before - 2 + 7);
    assert!(installed(&game, artist).is_none());
}

#[test]
fn spec_work_trades_a_program_for_credits_and_cards() {
    let mut game = runner_turn(&[], &["rezeki", "spec_work"]);
    let rezeki = install(&mut game, "rezeki", RIG);
    let (before, hand) = (credits(&game, Side::Runner), hand_size(&game, Side::Runner));
    play(&mut game, "spec_work");
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Runner), before - 1 + 4);
    assert_eq!(hand_size(&game, Side::Runner), hand - 1 + 2);
    assert!(installed(&game, rezeki).is_none());
}

#[test]
fn utae_breaks_as_much_as_it_pays_for_once_a_run() {
    let mut game = table(&["afshar"], &["utae"]);
    let ice = install(&mut game, "afshar", Destination::Server(ServerId::Rd));
    quietly(&mut game, Side::Runner);
    let utae = install(&mut game, "utae", RIG);
    let before = credits(&game, Side::Runner);
    run(&mut game, ServerId::Rd);
    let mut events = Vec::new();
    while paid(&game, utae).is_none() {
        let rez = common::offers(&game, Choice::Rez(ice));
        let next = if rez {
            Choice::Rez(ice)
        } else {
            Choice::Continue
        };
        events.extend(choose(&mut game, next));
    }
    let abilities = |game: &Game| {
        let decision = game.decision().expect("running");
        let of_utae = |c: &&Choice| matches!(c, Choice::UsePaid { card, .. } if *card == utae);
        decision.options.iter().filter(of_utae).count()
    };
    // Strengthening it is always possible, and breaking for X only once.
    assert_eq!(abilities(&game), 2);
    let breaking = paid(&game, utae).expect("it can break");
    events.extend(choose(&mut game, breaking));
    while common::kind(&game) == Some(DecisionKind::Break) {
        let first = game.decision().expect("breaking").options[0];
        events.extend(choose(&mut game, first));
    }
    assert_eq!(credits(&game, Side::Runner), before - 2);
    assert_eq!(abilities(&game), 1);
    events.extend(through(&mut game, &[]));
    let broken = |event: &&Event| matches!(event, Event::SubroutineBroken { .. });
    assert_eq!(events.iter().filter(broken).count(), 2);
}

#[test]
fn demolisher_makes_trashing_cheaper_and_pays_once_a_turn() {
    let mut game = table(&["nanoetching_matrix"], &["sure_gamble", "demolisher"]);
    let asset = install(&mut game, "nanoetching_matrix", Destination::NewRemote);
    rez(&mut game, asset);
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    install(&mut game, "demolisher", RIG);
    let before = credits(&game, Side::Runner);
    run_through(&mut game, ServerId::Remote(1), &[Choice::TrashAccessed]);
    assert_eq!(credits(&game, Side::Runner), before - 2 + 1);
    assert!(installed(&game, asset).is_none());
}

#[test]
fn lat_may_draw_when_both_hands_are_the_same_size() {
    // Both players end up with five cards, unless the Runner plays one.
    for (played, drawn) in [(0, 1), (1, 0)] {
        let lat = "lat_ethical_freelancer";
        let mut game = table_for(CORP, &[], lat, &["sure_gamble"]);
        quietly(&mut game, Side::Runner);
        for _ in 0..played {
            play(&mut game, "sure_gamble");
        }
        while game.view(Side::Runner).active == Side::Runner {
            let decision = game.decision().expect("the game goes on");
            let next = match decision.kind {
                DecisionKind::Trigger => decision.options[0],
                _ if decision.options.contains(&Choice::Pass) => Choice::Pass,
                _ => decision.options[0],
            };
            choose(&mut game, next);
        }
        assert_eq!(hand_size(&game, Side::Runner), 5 - played + drawn);
    }
}

#[test]
fn blueberry_diesel_sinks_a_card_and_draws_two() {
    let mut game = runner_turn(&[], &["blueberry_diesel"]);
    let view = game.view(Side::Runner).own;
    let (hand, deck) = (view.hand.len(), view.deck_size);
    play(&mut game, "blueberry_diesel");
    let decision = game.decision().expect("there is a card to sink");
    assert_eq!(decision.kind, DecisionKind::Target);
    let sunk = decision.options[0];
    let events = choose(&mut game, sunk);
    let bottom = |event: &Event| {
        matches!(
            event,
            Event::PutOnBottom {
                side: Side::Runner,
                ..
            }
        )
    };
    assert!(events.iter().any(bottom));
    let view = game.view(Side::Runner).own;
    assert_eq!((view.hand.len(), view.deck_size), (hand - 1 + 2, deck - 2));
}

#[test]
fn supercorridor_pays_when_both_players_are_as_rich() {
    for spare in [0, 1] {
        let mut game = runner_turn(&[], &["sure_gamble", "supercorridor"]);
        play(&mut game, "sure_gamble");
        let console = install(&mut game, "supercorridor", RIG);
        assert_eq!(game.view(Side::Runner).own.maximum_hand_size, 6);
        let corp = credits(&game, Side::Corp);
        let start = credits(&game, Side::Runner);
        // The last clicks go to matching the Corp, or to missing by one.
        assert_eq!(start, 5);
        let mut events = Vec::new();
        while game.view(Side::Runner).active == Side::Runner {
            let short = credits(&game, Side::Runner) < corp + spare;
            let trigger = Choice::Trigger(console);
            let wanted = [
                trigger,
                if short {
                    Choice::GainCredit
                } else {
                    Choice::Draw
                },
                Choice::Pass,
            ];
            let decision = game.decision().expect("the game goes on");
            let next = wanted.into_iter().find(|it| decision.options.contains(it));
            let next = next.unwrap_or(decision.options[0]);
            events.push(next);
            choose(&mut game, next);
        }
        let paid = events.contains(&Choice::Trigger(console));
        assert_eq!(
            paid,
            credits(&game, Side::Runner) == corp + 2,
            "corp {corp}"
        );
    }
}

/// Answers until this is offered.
fn until_offered(game: &mut Game, wanted: Choice) {
    while !common::offers(game, wanted) {
        let options = &game.decision().expect("the game goes on").options;
        let least = [Choice::Continue, Choice::Pass, Choice::Done];
        let choice = least.iter().find(|choice| options.contains(choice));
        let choice = *choice.unwrap_or(&options[0]);
        choose(game, choice);
    }
}

#[test]
fn fencer_pays_only_after_a_run_succeeds_and_grows_dear() {
    let mut game = table(&["csr_campaign"], &["fencer_fueno"]);
    let campaign = install(&mut game, "csr_campaign", Destination::NewRemote);
    quietly(&mut game, Side::Runner);
    let fencer = install(&mut game, "fencer_fueno", RIG);
    a_turn_later(&mut game);
    assert_eq!(on_card(&game, fencer, Counter::Credit), 1);
    let before = credits(&game, Side::Runner);
    run_through(&mut game, ServerId::Remote(1), &[Choice::TrashAccessed]);
    assert!(installed(&game, campaign).is_none());
    let paid = before - credits(&game, Side::Runner) + 1 - on_card(&game, fencer, Counter::Credit);
    assert_eq!(paid, 2);
    assert_eq!(on_card(&game, fencer, Counter::Credit), 0);
}

#[test]
fn a_companion_with_three_credits_has_to_be_paid_or_trashed() {
    let mut game = runner_turn(&[], &["trickster_taka"]);
    let taka = install(&mut game, "trickster_taka", RIG);
    for _ in 0..3 {
        a_turn_later(&mut game);
    }
    assert_eq!(on_card(&game, taka, Counter::Credit), 3);
    quietly(&mut game, Side::Corp);
    assert_eq!(game.view(Side::Runner).tags, 1);
    assert!(installed(&game, taka).is_some());
}

#[test]
fn taka_pays_for_programs_during_runs() {
    let mut game = table(&["sandstone"], &["trickster_taka", "gauss", "sure_gamble"]);
    let ice = install(
        &mut game,
        "sandstone",
        Destination::Server(ServerId::Archives),
    );
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let taka = install(&mut game, "trickster_taka", RIG);
    let gauss = install(&mut game, "gauss", RIG);
    a_turn_later(&mut game);
    let before = credits(&game, Side::Runner);
    run(&mut game, ServerId::Archives);
    until_offered(&mut game, Choice::Rez(ice));
    choose(&mut game, Choice::Rez(ice));
    while paid(&game, gauss).is_none() {
        let least = game.decision().expect("it goes on").options[0];
        choose(&mut game, least);
    }
    let boost = paid(&game, gauss).expect("offered");
    choose(&mut game, boost);
    through(&mut game, &[]);
    let spent = before - credits(&game, Side::Runner);
    assert_eq!(spent + 1 - on_card(&game, taka, Counter::Credit), 2);
}

#[test]
fn stargate_trashes_one_of_three_revealed_cards_face_up() {
    let mut game = runner_turn(&[], &["stargate"]);
    let stargate = install(&mut game, "stargate", RIG);
    let deck = game.view(Side::Corp).own.deck_size;
    common::act(&mut game, stargate);
    through(&mut game, &[]);
    assert_eq!(game.view(Side::Corp).own.deck_size, deck - 1);
    let discard = game.view(Side::Runner).opponent.discard;
    assert_eq!(discard.len(), 1);
    assert!(!common::can_act(&game, stargate));
}

#[test]
fn the_nihilist_trades_two_virus_counters_from_anywhere_for_cards() {
    let mut game = runner_turn(&[], &["the_nihilist", "pelangi"]);
    let nihilist = install(&mut game, "the_nihilist", RIG);
    let pelangi = install(&mut game, "pelangi", RIG);
    through(&mut game, &[]);
    assert_eq!(on_card(&game, nihilist, Counter::Virus), 2);
    assert_eq!(on_card(&game, pelangi, Counter::Virus), 2);
    quietly(&mut game, Side::Corp);
    until_offered(&mut game, Choice::Trigger(nihilist));
    let hand = hand_size(&game, Side::Runner);
    choose(&mut game, Choice::Trigger(nihilist));
    choose(&mut game, Choice::Target(pelangi));
    choose(&mut game, Choice::Target(nihilist));
    assert_eq!(game.decision().expect("the Corp chooses").side, Side::Corp);
    choose(&mut game, Choice::Option(1));
    assert_eq!(on_card(&game, nihilist, Counter::Virus), 1);
    assert_eq!(on_card(&game, pelangi, Counter::Virus), 1);
    assert_eq!(hand_size(&game, Side::Runner), hand + 2);
}

#[test]
fn pelangi_makes_ice_a_kind_that_a_breaker_can_break() {
    let mut game = table(&["trebuchet"], &["pelangi", "gauss"]);
    let ice = install(
        &mut game,
        "trebuchet",
        Destination::Server(ServerId::Archives),
    );
    for _ in 0..2 {
        a_turn_later(&mut game);
    }
    let gauss = install(&mut game, "gauss", RIG);
    let pelangi = install(&mut game, "pelangi", RIG);
    run(&mut game, ServerId::Archives);
    while paid(&game, pelangi).is_none() {
        let options = &game.decision().expect("it goes on").options;
        let choice = if options.contains(&Choice::Rez(ice)) {
            Choice::Rez(ice)
        } else {
            options[0]
        };
        choose(&mut game, choice);
    }
    let breaks = |game: &Game| {
        let options = &game.decision().expect("it goes on").options;
        let gauss = options
            .iter()
            .filter(|choice| matches!(choice, Choice::UsePaid { card, .. } if *card == gauss));
        gauss.count()
    };
    let boost = paid(&game, gauss).expect("offered");
    choose(&mut game, boost);
    until_offered(&mut game, boost);
    let before = breaks(&game);
    let use_it = paid(&game, pelangi).expect("offered");
    choose(&mut game, use_it);
    choose(&mut game, Choice::Option(0));
    until_offered(&mut game, boost);
    assert_eq!(breaks(&game), before + 1);
}

#[test]
fn baklan_sends_weak_ice_back_face_down_and_the_run_goes_on() {
    let mut game = table(&["congratulations"], &["baklan_bochkin"]);
    let ice = install(
        &mut game,
        "congratulations",
        Destination::Server(ServerId::Archives),
    );
    quietly(&mut game, Side::Runner);
    let baklan = install(&mut game, "baklan_bochkin", RIG);
    for counters in 1..=2 {
        run_through(&mut game, ServerId::Archives, &[Choice::Rez(ice)]);
        assert_eq!(on_card(&game, baklan, Counter::Power), counters);
    }
    run(&mut game, ServerId::Archives);
    while paid(&game, baklan).is_none() {
        let least = game.decision().expect("it goes on").options[0];
        choose(&mut game, least);
    }
    let use_it = paid(&game, baklan).expect("offered");
    let mut events = choose(&mut game, use_it);
    events.extend(through(&mut game, &[]));
    assert!(!installed(&game, ice).expect("still there").faceup);
    assert_eq!(game.view(Side::Runner).tags, 1);
    let succeeded = |event: &Event| matches!(event, Event::RunSucceeded { .. });
    assert!(events.iter().any(succeeded));
}

#[test]
fn masterwork_installs_hardware_as_a_run_begins_for_a_credit_more() {
    let mut game = runner_turn(&[], &["masterwork_v37", "demolisher", "sure_gamble"]);
    play(&mut game, "sure_gamble");
    let hand = hand_size(&game, Side::Runner);
    let masterwork = install(&mut game, "masterwork_v37", RIG);
    assert_eq!(hand_size(&game, Side::Runner), hand, "it draws for itself");
    let hardware = common::in_hand(&game, Side::Runner, "masterwork_v37");
    let before = credits(&game, Side::Runner);
    run(&mut game, ServerId::Archives);
    until_offered(&mut game, Choice::Trigger(masterwork));
    choose(&mut game, Choice::Trigger(masterwork));
    through(
        &mut game,
        &[Choice::Install {
            card: hardware,
            at: RIG,
        }],
    );
    assert_eq!(credits(&game, Side::Runner), before - 3);
}

#[test]
fn rejig_takes_a_card_back_and_installs_one_for_less() {
    let mut game = runner_turn(&[], &["rejig", "gauss", "rezeki"]);
    let gauss = install(&mut game, "gauss", RIG);
    let before = credits(&game, Side::Runner);
    let hand = hand_size(&game, Side::Runner);
    play(&mut game, "rejig");
    if common::offers(&game, Choice::Target(gauss)) {
        choose(&mut game, Choice::Target(gauss));
    }
    assert!(installed(&game, gauss).is_none());
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Runner), before);
    assert_eq!(hand_size(&game, Side::Runner), hand - 1);
    assert_eq!(game.view(Side::Runner).rig.len(), 1);
}

#[test]
fn climactic_showdown_threatens_a_deeper_look() {
    for trash in [true, false] {
        let mut game = table(&["sandstone"], &["climactic_showdown"]);
        let ice = install(
            &mut game,
            "sandstone",
            Destination::Server(ServerId::Archives),
        );
        quietly(&mut game, Side::Runner);
        install(&mut game, "climactic_showdown", RIG);
        quietly(&mut game, Side::Corp);
        until_offered(&mut game, Choice::Server(ServerId::Archives));
        assert_eq!(game.decision().expect("which server").options.len(), 1);
        choose(&mut game, Choice::Server(ServerId::Archives));
        let answer = if trash {
            Choice::Target(ice)
        } else {
            Choice::Pass
        };
        choose(&mut game, answer);
        quietly(&mut game, Side::Runner);
        assert_eq!(installed(&game, ice).is_none(), trash);
        for looks in [if trash { 1 } else { 3 }, 1] {
            let events = run_through(&mut game, ServerId::Rd, &[]);
            let accessed = |event: &&Event| matches!(event, Event::Accessed { .. });
            assert_eq!(events.iter().filter(accessed).count(), looks);
        }
    }
}

#[test]
fn the_class_act_sinks_a_card_before_the_first_draw_each_turn() {
    let mut game = runner_turn(&[], &["the_class_act"]);
    install(&mut game, "the_class_act", RIG);
    let (hand, deck) = (
        hand_size(&game, Side::Runner),
        game.view(Side::Runner).own.deck_size,
    );
    choose(&mut game, Choice::Draw);
    let options = &game.decision().expect("which to sink").options;
    assert_eq!(options.len(), 2);
    let sunk = options[0];
    choose(&mut game, sunk);
    choose(&mut game, Choice::Draw);
    assert_eq!(hand_size(&game, Side::Runner), hand + 2);
    assert_eq!(game.view(Side::Runner).own.deck_size, deck - 2);
    quietly(&mut game, Side::Corp);
    assert_eq!(game.view(Side::Runner).own.deck_size, deck - 6);
}

#[test]
fn in_the_groove_rewards_every_install_that_costs_something() {
    let mut game = runner_turn(&[], &["in_the_groove", "rezeki", "pelangi", "fencer_fueno"]);
    play(&mut game, "in_the_groove");
    let before = credits(&game, Side::Runner);
    install(&mut game, "rezeki", RIG);
    through(&mut game, &[Choice::Option(1)]);
    install(&mut game, "fencer_fueno", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 2 + 1);
    let hand = hand_size(&game, Side::Runner);
    install(&mut game, "pelangi", RIG);
    through(&mut game, &[Choice::Option(0)]);
    assert_eq!(hand_size(&game, Side::Runner), hand);
}

#[test]
fn khusyuk_accesses_one_of_as_many_cards_as_the_rig_has_of_a_cost() {
    let mut game = runner_turn(&["hedge_fund"], &["khusyuk", "rezeki", "rezeki"]);
    let rezeki = install(&mut game, "rezeki", RIG);
    install(&mut game, "rezeki", RIG);
    a_turn_later(&mut game);
    let deck = game.view(Side::Corp).own.deck_size;
    play(&mut game, "khusyuk");
    until_offered(&mut game, Choice::Target(rezeki));
    choose(&mut game, Choice::Target(rezeki));
    let shown = &game.decision().expect("which to access").options;
    assert_eq!(shown.len(), 2);
    let one = shown[0];
    let events = choose(&mut game, one);
    let accessed = |event: &&Event| matches!(event, Event::Accessed { .. });
    assert_eq!(events.iter().filter(accessed).count(), 1);
    through(&mut game, &[]);
    assert_eq!(game.view(Side::Corp).own.deck_size, deck);
}

#[test]
fn whistleblower_steals_the_named_agenda_for_nothing() {
    for (named, stolen) in [("sds_drone_deployment", 1), ("divested_trust", 0)] {
        let mut game = table(&["sds_drone_deployment"], &["whistleblower"]);
        install(&mut game, "sds_drone_deployment", Destination::NewRemote);
        quietly(&mut game, Side::Runner);
        let friend = install(&mut game, "whistleblower", RIG);
        run(&mut game, ServerId::Remote(1));
        until_offered(&mut game, Choice::Trigger(friend));
        choose(&mut game, Choice::Trigger(friend));
        let name = icebreach_engine::cards::find(named).expect("a card").name();
        choose(&mut game, Choice::Name(name));
        // There is no program to pay with.
        through(&mut game, &[]);
        assert_eq!(game.view(Side::Runner).own.score_area.len(), stolen);
    }
}

#[test]
fn a_backup_plan_runs_again_past_the_ice_that_stopped_the_first_run() {
    let mut game = table(&["afshar"], &["always_have_a_backup_plan"]);
    let ice = install(&mut game, "afshar", Destination::Server(ServerId::Archives));
    quietly(&mut game, Side::Runner);
    play(&mut game, "always_have_a_backup_plan");
    let archives = Choice::Run(ServerId::Archives);
    choose(&mut game, archives);
    let events = through(&mut game, &[Choice::Rez(ice), archives]);
    let count = |wanted: fn(&Event) -> bool| events.iter().filter(|event| wanted(event)).count();
    assert_eq!(
        count(|event| matches!(event, Event::IceEncountered { .. })),
        2
    );
    assert_eq!(count(|event| matches!(event, Event::IceBypassed { .. })), 1);
    assert_eq!(
        count(|event| matches!(event, Event::RunSucceeded { .. })),
        1
    );
}

#[test]
fn flip_switch_jacks_out_removes_a_tag_or_flattens_a_trace() {
    let corp = ["trebuchet", "hedge_fund", "remastered_edition"];
    let mut game = table(&corp, &["flip_switch", "flip_switch", "sure_gamble"]);
    play(&mut game, "hedge_fund");
    let ice = install(
        &mut game,
        "trebuchet",
        Destination::Server(ServerId::Archives),
    );
    quietly(&mut game, Side::Runner);
    let spare = install(&mut game, "flip_switch", RIG);
    let switch = install(&mut game, "flip_switch", RIG);
    assert!(paid(&game, switch).is_none(), "no run, no tags");

    // Its first subroutine takes one, and the other makes the trace fail.
    let choices = [
        Choice::Rez(ice),
        Choice::Target(spare),
        Choice::Prevent(switch),
        Choice::Bid(0),
    ];
    let events = run_through(&mut game, ServerId::Archives, &choices);
    let traced = events.iter().find_map(|event| match event {
        Event::Traced { strength, .. } => Some(*strength),
        _ => None,
    });
    assert_eq!(traced, Some(0));
    assert!(installed(&game, switch).is_none());

    let mut game = runner_turn(&[], &["flip_switch"]);
    let switch = install(&mut game, "flip_switch", RIG);
    run(&mut game, ServerId::Archives);
    while paid(&game, switch).is_none() {
        let first = game.decision().expect("it goes on").options[0];
        choose(&mut game, first);
    }
    let use_it = paid(&game, switch).expect("offered");
    let events = choose(&mut game, use_it);
    assert!(events.iter().any(|event| matches!(event, Event::JackedOut)));
}

#[test]
fn lucky_charm_keeps_a_run_going_after_one_on_hq() {
    for lucky in [true, false] {
        let mut game = table(&["sandstone"], &["lucky_charm"]);
        let ice = install(
            &mut game,
            "sandstone",
            Destination::Server(ServerId::Archives),
        );
        quietly(&mut game, Side::Runner);
        let charm = install(&mut game, "lucky_charm", RIG);
        if lucky {
            run_through(&mut game, ServerId::Hq, &[]);
        }
        let choices = [Choice::Rez(ice), Choice::Prevent(charm)];
        let events = run_through(&mut game, ServerId::Archives, &choices);
        let succeeded = |event: &Event| matches!(event, Event::RunSucceeded { .. });
        assert_eq!(events.iter().any(succeeded), lucky);
        assert_eq!(installed(&game, charm).is_none(), lucky);
        assert_eq!(
            game.view(Side::Runner).own.removed.len(),
            usize::from(lucky)
        );
    }
}

#[test]
fn direct_access_silences_identities_and_goes_back_into_the_stack() {
    let zahya = "zahya_sadeghi_versatile_smuggler";
    let gains = |card: &str| {
        let mut game = table_for(CORP, &[], zahya, &["direct_access"]);
        quietly(&mut game, Side::Runner);
        let before = credits(&game, Side::Runner);
        let hq = Choice::Run(ServerId::Hq);
        if card.is_empty() {
            choose(&mut game, hq);
        } else {
            play(&mut game, card);
            choose(&mut game, hq);
        }
        let identity = game.view(Side::Runner).own.identity.id;
        let deck = game.view(Side::Runner).own.deck_size;
        through(&mut game, &[Choice::Trigger(identity), Choice::Option(0)]);
        let shuffled = game.view(Side::Runner).own.deck_size - deck;
        (credits(&game, Side::Runner) + 1 >= before + 2, shuffled)
    };
    assert_eq!(gains(""), (true, 0));
    assert_eq!(gains("direct_access"), (false, 1));
}

#[test]
fn bukhgalter_pays_for_the_first_ice_it_breaks_each_turn() {
    let mut game = table(&["tithe"], &["bukhgalter"]);
    let ice = install(&mut game, "tithe", Destination::Server(ServerId::Hq));
    quietly(&mut game, Side::Runner);
    let killer = install(&mut game, "bukhgalter", RIG);
    let break_one = Choice::UsePaid {
        card: killer,
        ability: 0,
    };
    let choices = [Choice::Rez(ice), break_one, Choice::Break(0)];
    // Each of the two subroutines costs a credit.
    for left in [2, 0] {
        run_through(&mut game, ServerId::Hq, &choices);
        assert_eq!(credits(&game, Side::Runner), left);
    }
}
