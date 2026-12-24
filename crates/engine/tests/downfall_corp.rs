//! The Corp's cards in Downfall.

mod common;

use common::{
    HQ, RIG, advance, choose, credits, facing, hand_size, install, installed, on_card, play,
    quietly, rez, run, run_through, runner_deck, score, table, through,
};
use icebreach_engine::{
    Choice, Cost, Counter, DecisionKind, Destination, Event, Game, ObjectId, ServerId, Side,
};

const NEW: Destination = Destination::NewRemote;
const FIRST: ServerId = ServerId::Remote(1);

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

#[test]
fn sandstone_crumbles_each_time_it_is_met() {
    let (mut game, ice) = facing("sandstone", HQ, runner_deck("sure_gamble", 45), &[]);
    for left in [5, 4] {
        run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
        assert_eq!(strength(&game, ice), Some(left));
    }
    assert_eq!(on_card(&game, ice, Counter::Virus), 2);
}

#[test]
fn hagen_is_weaker_for_each_icebreaker_and_spares_them() {
    let mut game = table(&["hagen", "hedge_fund"], &["gauss", "rezeki"]);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "hagen", HQ);
    quietly(&mut game, Side::Runner);
    let gauss = install(&mut game, "gauss", RIG);
    let rezeki = install(&mut game, "rezeki", RIG);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert_eq!(strength(&game, ice), Some(5));
    assert!(installed(&game, gauss).is_some());
    assert!(installed(&game, rezeki).is_none());
}

#[test]
fn calvin_draws_when_the_runner_trashes_it() {
    let mut game = table(&["calvin_b4l3y"], &[]);
    let calvin = install(&mut game, "calvin_b4l3y", NEW);
    rez(&mut game, calvin);
    quietly(&mut game, Side::Runner);
    let before = hand_size(&game, Side::Corp);
    let choices = [Choice::TrashAccessed, Choice::Trigger(calvin)];
    run_through(&mut game, FIRST, &choices);
    assert!(installed(&game, calvin).is_none());
    assert_eq!(hand_size(&game, Side::Corp), before + 2);
}

#[test]
fn fully_operational_repeats_for_each_guarded_remote() {
    let mut game = table(&["fully_operational", "sandstone", "csr_campaign"], &[]);
    install(&mut game, "csr_campaign", NEW);
    install(&mut game, "sandstone", Destination::Server(FIRST));
    let before = credits(&game, Side::Corp);
    play(&mut game, "fully_operational");
    through(&mut game, &[Choice::Option(0)]);
    assert_eq!(credits(&game, Side::Corp), before - 1 + 4);
}

#[test]
fn red_level_clearance_does_two_different_things() {
    let mut game = table(&["red_level_clearance"], &[]);
    let (before, hand) = (credits(&game, Side::Corp), hand_size(&game, Side::Corp));
    play(&mut game, "red_level_clearance");
    choose(&mut game, Choice::Option(0));
    assert!(!common::offers(&game, Choice::Option(0)));
    choose(&mut game, Choice::Option(1));
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Corp), before - 1 + 2);
    assert_eq!(hand_size(&game, Side::Corp), hand - 1 + 2);
}

#[test]
fn sds_drone_deployment_costs_a_program_to_steal() {
    let mut game = table(&["sds_drone_deployment"], &["rezeki"]);
    let agenda = install(&mut game, "sds_drone_deployment", NEW);
    quietly(&mut game, Side::Runner);
    run_through(&mut game, FIRST, &[Choice::Steal]);
    assert!(installed(&game, agenda).is_some());
    let rezeki = install(&mut game, "rezeki", RIG);
    run_through(&mut game, FIRST, &[Choice::Steal]);
    assert!(installed(&game, agenda).is_none());
    assert!(installed(&game, rezeki).is_none());
}

#[test]
fn trebuchet_keeps_the_runner_from_stealing_if_its_trace_succeeds() {
    for (link, stolen) in [(0, 0), (6, 2)] {
        let cards = ["trebuchet", "hedge_fund", "remastered_edition"];
        let mut game = table(&cards, &["sure_gamble"]);
        play(&mut game, "hedge_fund");
        install(&mut game, "remastered_edition", NEW);
        let ice = install(&mut game, "trebuchet", Destination::Server(FIRST));
        quietly(&mut game, Side::Runner);
        play(&mut game, "sure_gamble");
        run(&mut game, FIRST);
        while let Some(decision) = game.decision() {
            let bid = match decision.side {
                Side::Corp => 0,
                Side::Runner => link,
            };
            let wanted = [Choice::Rez(ice), Choice::Bid(bid), Choice::Continue];
            let choice = wanted.into_iter().find(|it| decision.options.contains(it));
            let choice = choice.unwrap_or(decision.options[0]);
            if matches!(decision.kind, DecisionKind::Action | DecisionKind::EndTurn) {
                break;
            }
            choose(&mut game, choice);
        }
        let view = game.view(Side::Runner);
        assert_eq!(view.bad_publicity, 1);
        assert_eq!(view.own.points, stolen);
    }
}

fn run_cost(game: &Game, server: ServerId) -> (u32, u32) {
    let view = game.view(Side::Runner);
    let server = view.servers.iter().find(|it| it.id == server);
    let cost = server.expect("there is one").run_cost;
    (cost.credits, cost.clicks)
}

#[test]
fn cold_site_server_charges_clicks_and_credits_until_the_corps_turn() {
    let mut game = table(&["cold_site_server"], &[]);
    let site = install(&mut game, "cold_site_server", NEW);
    rez(&mut game, site);
    common::act(&mut game, site);
    quietly(&mut game, Side::Runner);
    assert_eq!(run_cost(&game, FIRST), (1, 1));
    let before = credits(&game, Side::Runner);
    run_through(&mut game, FIRST, &[]);
    assert_eq!(credits(&game, Side::Runner), before - 1);
    assert_eq!(game.view(Side::Runner).own.clicks, 4 - 2);
    // With one click left there is none to spend on the extra cost.
    choose(&mut game, Choice::GainCredit);
    common::ready_to_act(&mut game);
    assert!(!common::offers(&game, Choice::Run(FIRST)));
    assert!(common::offers(&game, Choice::Run(ServerId::Hq)));
    quietly(&mut game, Side::Corp);
    assert_eq!(run_cost(&game, FIRST), (0, 0));
}

#[test]
fn reduced_service_wears_off_with_runs_on_central_servers() {
    let mut game = table(&["reduced_service"], &[]);
    let service = install(&mut game, "reduced_service", NEW);
    while !common::offers(&game, Choice::Rez(service)) {
        let next = game.decision().expect("the game goes on").options[0];
        choose(&mut game, next);
    }
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Rez(service));
    // Three credits, for three counters.
    choose(&mut game, Choice::Option(1));
    assert_eq!(credits(&game, Side::Corp), before - 3);
    assert_eq!(run_cost(&game, FIRST), (6, 0));
    quietly(&mut game, Side::Runner);
    assert!(!common::offers(&game, Choice::Run(FIRST)));
    run_through(&mut game, ServerId::Archives, &[]);
    assert_eq!(run_cost(&game, FIRST), (4, 0));
}

#[test]
fn daily_quest_pays_whoever_the_server_was_good_to() {
    let mut game = table(&["daily_quest"], &[]);
    let quest = install(&mut game, "daily_quest", NEW);
    rez(&mut game, quest);
    quietly(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    run_through(&mut game, FIRST, &[]);
    assert_eq!(credits(&game, Side::Runner), before + 2);
    let before = credits(&game, Side::Corp);
    quietly(&mut game, Side::Corp);
    assert_eq!(credits(&game, Side::Corp), before);
    quietly(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    quietly(&mut game, Side::Corp);
    assert_eq!(credits(&game, Side::Corp), before + 3);
}

#[test]
fn daily_quest_is_rezzed_only_in_the_corps_action_phase() {
    let mut game = table(&["daily_quest"], &[]);
    let quest = install(&mut game, "daily_quest", NEW);
    let mut offered = Vec::new();
    while game.view(Side::Corp).turn < 4 {
        let view = game.view(Side::Corp);
        let decision = game.decision().expect("the game goes on").clone();
        if decision.options.contains(&Choice::Rez(quest)) {
            offered.push(view.active);
        }
        let pass = decision.options.contains(&Choice::Pass);
        let next = if pass {
            Choice::Pass
        } else {
            decision.options[0]
        };
        choose(&mut game, next);
    }
    assert!(!offered.is_empty());
    assert!(offered.iter().all(|side| *side == Side::Corp));
}

#[test]
fn vulnerability_audit_cannot_be_scored_the_turn_it_is_installed() {
    let mut game = table(&["vulnerability_audit"], &[]);
    let audit = install(&mut game, "vulnerability_audit", NEW);
    advance(&mut game, audit, 4);
    score(&mut game, audit);
    assert_eq!(game.view(Side::Corp).own.points, 3);
}

#[test]
fn divested_trust_buys_a_stolen_agenda_back() {
    let mut game = table(&["divested_trust", "remastered_edition"], &[]);
    let trust = common::score_one(&mut game, "divested_trust", 3);
    install(&mut game, "remastered_edition", NEW);
    quietly(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    let hand = hand_size(&game, Side::Corp);
    run_through(&mut game, ServerId::Remote(2), &[Choice::Trigger(trust)]);
    let runner = game.view(Side::Runner);
    assert_eq!((runner.own.points, runner.opponent.points), (0, 0));
    assert_eq!(credits(&game, Side::Corp), before + 5);
    assert_eq!(hand_size(&game, Side::Corp), hand + 1);
}

#[test]
fn secure_and_protect_installs_ice_from_the_deck_on_a_central_server() {
    let mut game = table(&["secure_and_protect", "sandstone"], &[]);
    let before = credits(&game, Side::Corp);
    let clicks = game.view(Side::Corp).own.clicks;
    play(&mut game, "secure_and_protect");
    let options = &game.decision().expect("which ice, and where").options;
    let to = |choice: &Choice| match choice {
        Choice::Install { at, .. } => Some(*at),
        _ => None,
    };
    let central = |at| matches!(at, Destination::Server(server) if !server.is_remote());
    assert!(options.iter().filter_map(to).all(central));
    let ice = options
        .iter()
        .copied()
        .find(|choice| to(choice) == Some(HQ));
    choose(&mut game, ice.expect("HQ is a central server"));
    let view = game.view(Side::Corp);
    assert_eq!(view.own.clicks, clicks - 2);
    let ice: usize = view.servers.iter().map(|server| server.ice.len()).sum();
    assert_eq!(ice, 1);
    assert_eq!(credits(&game, Side::Corp), before - 1);
}

#[test]
fn architect_deployment_test_installs_and_rezzes_for_nothing() {
    let mut game = table(&["architect_deployment_test", "csr_campaign"], &[]);
    let agenda = install(&mut game, "architect_deployment_test", NEW);
    advance(&mut game, agenda, 4);
    let before = credits(&game, Side::Corp);
    score(&mut game, agenda);
    let place = loop {
        let options = &game.decision().expect("something to install").options;
        let new = |choice: &&Choice| matches!(choice, Choice::Install { at: NEW, .. });
        if let Some(place) = options.iter().copied().find(|choice| new(&choice)) {
            break place;
        }
        let first = options[0];
        choose(&mut game, first);
    };
    choose(&mut game, place);
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Corp), before);
    let servers = game.view(Side::Corp).servers;
    let root = &servers.last().expect("a remote").root;
    assert!(root[0].faceup || root[0].requirement.is_some());
}

#[test]
fn rime_is_rezzed_like_an_asset_and_strengthens_its_neighbours() {
    let mut game = table(&["rime", "sandstone"], &[]);
    let rime = install(&mut game, "rime", HQ);
    let wall = install(&mut game, "sandstone", HQ);
    quietly(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    while !common::offers(&game, Choice::Rez(rime)) {
        let first = game.decision().expect("it goes on").options[0];
        choose(&mut game, first);
    }
    let at = game.view(Side::Corp).run.expect("a run").ice;
    assert_ne!(at, Some(rime), "the Runner is not there yet");
    choose(&mut game, Choice::Rez(rime));
    through(&mut game, &[Choice::Rez(wall)]);
    assert_eq!(strength(&game, rime), Some(1));
    assert_eq!(strength(&game, wall), Some(6), "a virus counter is on it");
}

#[test]
fn sting_hurts_more_for_each_copy_across_the_table() {
    let mut game = table(&["sting", "sting"], &[]);
    let agenda = install(&mut game, "sting", NEW);
    install(&mut game, "sting", NEW);
    quietly(&mut game, Side::Runner);
    let events = run_through(&mut game, ServerId::Remote(2), &[]);
    let net = icebreach_engine::DamageKind::Net;
    assert_eq!(common::damage(&events), Some((net, 1)));
    advance(&mut game, agenda, 3);
    let mut events = score(&mut game, agenda);
    events.extend(through(&mut game, &[]));
    assert_eq!(common::damage(&events), Some((net, 2)));
}

#[test]
fn storgotic_resonator_gathers_power_from_cards_of_the_runners_faction() {
    // Tāo is a Shaper, and so is Rezeki.
    for (card, power) in [("rezeki", 1), ("isolation", 0)] {
        let corp = ["storgotic_resonator", "sting"];
        let tao = "tao_salonga_telepresence_magician";
        let mut game = common::table_for(common::CORP, &corp, tao, &[card; 5]);
        let resonator = install(&mut game, "storgotic_resonator", NEW);
        rez(&mut game, resonator);
        install(&mut game, "sting", NEW);
        quietly(&mut game, Side::Runner);
        run_through(&mut game, ServerId::Remote(2), &[]);
        assert_eq!(on_card(&game, resonator, Counter::Power), power);
    }
}

#[test]
fn saisentan_hurts_again_when_it_guesses_right() {
    // Every card in the grip is an event.
    for (named, hits) in [(0, 6), (3, 3)] {
        let mut game = table(&["saisentan", "hedge_fund"], &["sure_gamble"]);
        play(&mut game, "hedge_fund");
        let ice = install(&mut game, "saisentan", HQ);
        quietly(&mut game, Side::Runner);
        let events = run_through(
            &mut game,
            ServerId::Hq,
            &[Choice::Rez(ice), Choice::Option(named)],
        );
        let damaged = |event: &&Event| matches!(event, Event::Damaged { .. });
        let dealt = events.iter().filter(damaged).count();
        assert_eq!(dealt, hits);
    }
}

#[test]
fn loot_box_sells_the_runner_a_card() {
    let mut game = table(&["loot_box"], &["sure_gamble"]);
    let ice = install(&mut game, "loot_box", HQ);
    quietly(&mut game, Side::Runner);
    let hand = hand_size(&game, Side::Runner);
    let before = credits(&game, Side::Corp);
    let deck = game.view(Side::Runner).own.deck_size;
    run_through(
        &mut game,
        ServerId::Hq,
        &[Choice::Rez(ice), Choice::Pay(Cost::Credits(2))],
    );
    assert!(installed(&game, ice).is_none());
    assert_eq!(hand_size(&game, Side::Runner), hand + 1);
    assert_eq!(game.view(Side::Runner).own.deck_size, deck - 1);
    // Sure Gamble costs 5, and nothing else was in the deck.
    assert_eq!(credits(&game, Side::Corp), before + 5);
}

#[test]
fn hyoubu_is_paid_for_the_first_card_it_reveals_each_turn() {
    let hyoubu = "hyoubu_institute_absolute_clarity";
    let mut game = common::table_for(hyoubu, &[], common::RUNNER, &["sure_gamble"]);
    let before = credits(&game, Side::Corp);
    let identity = game.view(Side::Corp).own.identity.id;
    for option in [0, 1] {
        common::act(&mut game, identity);
        choose(&mut game, Choice::Option(option));
        through(&mut game, &[]);
    }
    assert_eq!(credits(&game, Side::Corp), before + 1);
}

#[test]
fn letheia_sends_the_runner_back_out_once() {
    let mut game = table(&["letheia_nisei", "sandstone"], &["sure_gamble"]);
    let letheia = install(&mut game, "letheia_nisei", NEW);
    let ice = install(&mut game, "sandstone", Destination::Server(FIRST));
    rez(&mut game, letheia);
    quietly(&mut game, Side::Runner);
    run(&mut game, FIRST);
    let mut met = 0;
    let mut asked = false;
    while let Some(decision) = game.decision() {
        if matches!(decision.kind, DecisionKind::Action | DecisionKind::EndTurn) {
            break;
        }
        let bid = u32::from(decision.side == Side::Corp);
        let wanted = [Choice::Bid(bid), Choice::Option(0), Choice::Continue];
        let options = &decision.options;
        let moved = installed(&game, letheia).is_none();
        asked |= moved && decision.kind == DecisionKind::JackOut;
        let choice = wanted.into_iter().find(|it| options.contains(it));
        let choice = choice.unwrap_or(options[0]);
        let events = choose(&mut game, choice);
        let approached = |event: &&Event| matches!(event, Event::IceApproached { .. });
        met += events.iter().filter(approached).count();
    }
    assert!(asked);
    assert_eq!(met, 1, "it comes to the ice once more");
    assert!(!installed(&game, ice).expect("still there").faceup);
}

#[test]
fn letheia_ends_the_run_if_the_server_goes_with_it() {
    let mut game = table(&["letheia_nisei"], &["sure_gamble"]);
    let letheia = install(&mut game, "letheia_nisei", NEW);
    rez(&mut game, letheia);
    quietly(&mut game, Side::Runner);
    let mut events = run(&mut game, FIRST);
    while let Some(decision) = game.decision() {
        if matches!(decision.kind, DecisionKind::Action | DecisionKind::EndTurn) {
            break;
        }
        let bid = u32::from(decision.side == Side::Corp);
        let wanted = [Choice::Bid(bid), Choice::Option(0), Choice::Continue];
        let choice = wanted.into_iter().find(|it| decision.options.contains(it));
        let choice = choice.unwrap_or(decision.options[0]);
        events.extend(choose(&mut game, choice));
    }
    let unsuccessful = |event: &Event| {
        matches!(
            event,
            Event::RunEnded {
                successful: false,
                ..
            }
        )
    };
    assert!(events.iter().any(unsuccessful));
    assert!(game.view(Side::Corp).run.is_none());
}

#[test]
fn yagi_uda_swaps_a_card_of_the_attacked_server_for_one_in_hand() {
    let cards = ["project_yagi_uda", "remastered_edition", "csr_campaign"];
    let mut game = table(&cards, &[]);
    let agenda = common::score_one(&mut game, "project_yagi_uda", 4);
    through(&mut game, &[]);
    let bait = install(&mut game, "remastered_edition", NEW);
    assert_eq!(common::on_other(&game, agenda, Counter::Agenda), 1);
    quietly(&mut game, Side::Runner);
    let campaign = common::in_hand(&game, Side::Corp, "csr_campaign");
    run(&mut game, ServerId::Remote(2));
    while common::paid(&game, agenda).is_none() {
        let first = game.decision().expect("it goes on").options[0];
        choose(&mut game, first);
    }
    let swap = common::paid(&game, agenda).expect("offered");
    choose(&mut game, swap);
    choose(&mut game, Choice::Target(bait));
    assert!(!common::offers(
        &game,
        Choice::Target(common::in_hand(&game, Side::Corp, "hedge_fund"))
    ));
    choose(&mut game, Choice::Target(campaign));
    assert_eq!(common::kind(&game), Some(DecisionKind::JackOut));
    through(&mut game, &[]);
    assert_eq!(game.view(Side::Runner).own.points, 0);
    let hand = game.view(Side::Corp).own.hand;
    assert!(hand.iter().any(|card| card.def.id == "remastered_edition"));
}

/// The Corp's turn after one in which the Runner ran on Archives.
fn after_a_run(game: &mut Game) {
    quietly(game, Side::Runner);
    run_through(game, ServerId::Archives, &[]);
    quietly(game, Side::Corp);
}

#[test]
fn focus_group_advances_a_card_for_each_credit_paid() {
    let mut game = table(&["focus_group", "sandstone"], &["sure_gamble"; 5]);
    let ice = install(&mut game, "sandstone", HQ);
    after_a_run(&mut game);
    let before = credits(&game, Side::Corp);
    play(&mut game, "focus_group");
    choose(&mut game, Choice::Option(0));
    let options = &game.decision().expect("how much").options;
    assert!(options.len() > 3);
    choose(&mut game, Choice::Bid(2));
    through(&mut game, &[Choice::Target(ice)]);
    assert_eq!(on_card(&game, ice, Counter::Advancement), 2);
    assert_eq!(credits(&game, Side::Corp), before - 3 - 2);
}

#[test]
fn game_over_trashes_what_the_runner_does_not_pay_for() {
    let corp = ["game_over", "remastered_edition"];
    let mut game = table(&corp, &["rezeki", "pelangi", "gauss", "sure_gamble"]);
    install(&mut game, "remastered_edition", NEW);
    quietly(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let rezeki = install(&mut game, "rezeki", RIG);
    let pelangi = install(&mut game, "pelangi", RIG);
    run_through(&mut game, FIRST, &[]);
    quietly(&mut game, Side::Corp);
    let before = credits(&game, Side::Runner);
    play(&mut game, "game_over");
    choose(&mut game, Choice::Option(1));
    choose(&mut game, Choice::Target(rezeki));
    through(&mut game, &[]);
    assert!(installed(&game, rezeki).is_some());
    assert!(installed(&game, pelangi).is_none());
    assert_eq!(credits(&game, Side::Runner), before - 3);
    assert_eq!(game.view(Side::Corp).bad_publicity, 1);
}

#[test]
fn mirrormorph_rewards_three_different_actions_with_a_fourth() {
    let mirrormorph = "mirrormorph_endless_iteration";
    let cards = ["csr_campaign", "hedge_fund"];
    let mut game = common::table_for(mirrormorph, &cards, common::RUNNER, &[]);
    install(&mut game, "csr_campaign", NEW);
    play(&mut game, "hedge_fund");
    common::ready_to_act(&mut game);
    choose(&mut game, Choice::GainCredit);
    choose(&mut game, Choice::Option(1));
    let action = game.decision().expect("another action");
    assert_eq!(action.kind, DecisionKind::Action);
    let taken = [Choice::GainCredit, Choice::Draw].map(|it| action.options.contains(&it));
    assert_eq!(taken, [false, true]);
    choose(&mut game, Choice::Draw);
    common::until(&mut game, DecisionKind::EndTurn);
    assert_eq!(game.view(Side::Corp).own.clicks, 0);
}

#[test]
fn complete_image_goes_on_for_as_long_as_it_names_the_right_card() {
    let corp = ["complete_image", "remastered_edition", "remastered_edition"];
    let mut game = table(&corp, &["sure_gamble"; 5]);
    install(&mut game, "remastered_edition", NEW);
    install(&mut game, "remastered_edition", NEW);
    quietly(&mut game, Side::Runner);
    for server in [FIRST, ServerId::Remote(2)] {
        run_through(&mut game, server, &[]);
    }
    quietly(&mut game, Side::Corp);
    let hand = hand_size(&game, Side::Runner);
    play(&mut game, "complete_image");
    let name = |id| Choice::Name(icebreach_engine::cards::find(id).expect("a card").name());
    for _ in 0..2 {
        choose(&mut game, name("sure_gamble"));
    }
    choose(&mut game, name("rezeki"));
    assert_ne!(common::kind(&game), Some(DecisionKind::Name));
    assert_eq!(hand_size(&game, Side::Runner), hand - 3);
}

/// Everything that happens until this side's next action, with nothing optional
/// done on the way.
fn meanwhile(game: &mut Game, side: Side) -> Vec<Event> {
    let mut events = Vec::new();
    while let Some(decision) = game.decision() {
        if decision.kind == DecisionKind::Action && decision.side == side {
            break;
        }
        let least = [Choice::Continue, Choice::Pass];
        let least = least.into_iter().find(|it| decision.options.contains(it));
        let choice = least.unwrap_or(decision.options[0]);
        events.extend(choose(game, choice));
    }
    events
}

/// The Corp's first turn, with this card in a remote and 1 bad publicity.
fn disgraced(card: &str) -> (Game, ObjectId) {
    let mut game = table(&[card, "hedge_fund", "vulture_fund"], &[]);
    play(&mut game, "hedge_fund");
    play(&mut game, "vulture_fund");
    let card = install(&mut game, card, NEW);
    assert_eq!(game.view(Side::Corp).bad_publicity, 1);
    (game, card)
}

#[test]
fn public_health_portal_pays_and_shows_the_next_card() {
    let mut game = table(&["public_health_portal"], &[]);
    let portal = install(&mut game, "public_health_portal", NEW);
    rez(&mut game, portal);
    quietly(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    let events = meanwhile(&mut game, Side::Corp);
    assert_eq!(credits(&game, Side::Corp), before + 2);
    let shown = events.iter().find_map(|event| match event {
        Event::Revealed { cards, .. } => Some(cards[0].def.id),
        _ => None,
    });
    // The card shown is the one then drawn for the turn.
    let hand = game.view(Side::Corp).own.hand;
    let drawn = hand.last().expect("they drew").def.id;
    assert_eq!(shown, Some(drawn));
}

#[test]
fn increased_drop_rates_washes_a_name_unless_the_runner_is_tagged() {
    for tagged in [true, false] {
        let (mut game, _) = disgraced("increased_drop_rates");
        quietly(&mut game, Side::Runner);
        let pay = Choice::Pay(Cost::TakeTags(1));
        let answer = if tagged { &[pay][..] } else { &[] };
        run_through(&mut game, FIRST, answer);
        let view = game.view(Side::Corp);
        let expected = if tagged { (1, 1) } else { (0, 0) };
        assert_eq!((view.tags, view.bad_publicity), expected);
    }
}

#[test]
fn tiered_subscription_pays_for_the_first_run_each_turn() {
    let mut game = table(&["tiered_subscription"], &[]);
    let card = install(&mut game, "tiered_subscription", NEW);
    rez(&mut game, card);
    for _ in 0..2 {
        quietly(&mut game, Side::Runner);
        let before = credits(&game, Side::Corp);
        for _ in 0..2 {
            run_through(&mut game, ServerId::Archives, &[]);
            assert_eq!(credits(&game, Side::Corp), before + 1);
        }
        quietly(&mut game, Side::Corp);
    }
}

#[test]
fn roughneck_repair_squad_spends_a_turn_on_money_and_a_name() {
    for wash in [true, false] {
        let (mut game, squad) = disgraced("roughneck_repair_squad");
        rez(&mut game, squad);
        quietly(&mut game, Side::Runner);
        quietly(&mut game, Side::Corp);
        let before = credits(&game, Side::Corp);
        common::act(&mut game, squad);
        through(&mut game, &[Choice::Option(usize::from(!wash))]);
        let view = game.view(Side::Corp);
        assert_eq!((view.own.credits, view.own.clicks), (before + 6, 0));
        assert_eq!(view.bad_publicity, u32::from(!wash));
    }
}
