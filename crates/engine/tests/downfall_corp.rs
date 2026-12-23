//! The Corp's cards in Downfall.

mod common;

use common::{
    HQ, RIG, advance, choose, credits, facing, hand_size, install, installed, on_card, play,
    quietly, rez, run, run_through, runner_deck, score, table, through,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Destination, Game, ObjectId, ServerId, Side,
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
