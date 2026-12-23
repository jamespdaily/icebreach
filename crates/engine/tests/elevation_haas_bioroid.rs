//! The Haas-Bioroid cards of Elevation.

mod common;

use common::{
    HQ, advance, choose, corp_deck, credits, facing, go_on, hand_size, in_hand, install, installed,
    kind, next_action, offers, on_card, paid, play, ready_to_act, rez, run, runner_deck, score_one,
    skip_to, started_with, take_trigger, until,
};
use icebreach_engine::{
    Candidate, Choice, Counter, DecisionKind, Deck, Destination, Game, ObjectId, ServerId, Side,
};

fn corp_turn(corp: Deck, needed: &[&str]) -> Game {
    started_with(corp, runner_deck("sure_gamble", 40), needed)
}

fn ended(game: &Game) -> bool {
    game.view(Side::Corp).run.is_none()
}

#[test]
fn leo_trashes_a_bioroid_in_the_way_to_end_the_run_once_a_turn() {
    let deck = Deck::new("leo_construction_labor_solutions")
        .with("bran_1_0", 30)
        .with("hedge_fund", 15);
    let mut game = corp_turn(deck, &["bran_1_0", "bran_1_0", "hedge_fund"]);
    let leo = game.view(Side::Corp).own.identity.id;
    play(&mut game, "hedge_fund");
    let on_hq = install(&mut game, "bran_1_0", HQ);
    let elsewhere = install(&mut game, "bran_1_0", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    assert_eq!(paid(&game, leo), None, "nobody is running");

    run(&mut game, ServerId::Rd);
    assert_eq!(paid(&game, leo), None, "no bioroid is there");
    until(&mut game, DecisionKind::Action);

    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(on_hq)]);
    while paid(&game, leo).is_none() {
        choose(&mut game, Choice::Pass);
    }
    let end = paid(&game, leo).expect("the bioroid is rezzed");
    choose(&mut game, end);
    assert!(ended(&game));
    assert!(installed(&game, on_hq).is_none());
    assert!(installed(&game, elsewhere).is_some());

    run(&mut game, ServerId::Remote(1));
    go_on(&mut game, &[Choice::Rez(elsewhere)]);
    for _ in 0..3 {
        assert_eq!(paid(&game, leo), None, "once a turn");
        go_on(&mut game, &[Choice::Break(0)]);
        if !offers(&game, Choice::Pass) {
            break;
        }
        choose(&mut game, Choice::Pass);
    }
}

#[test]
fn poetri_installs_from_the_top_of_rd_after_scoring() {
    let deck = Deck::new("poetri_luxury_brands_all_the_rage")
        .with("greenmail", 22)
        .with("palisade", 23);
    let mut game = corp_turn(deck, &["greenmail"]);
    let agenda = install(&mut game, "greenmail", Destination::NewRemote);
    advance(&mut game, agenda, 2);
    let deck = game.view(Side::Corp).own.deck_size;
    common::score(&mut game, agenda);
    // Greenmail pays as well.
    go_on(&mut game, &[Choice::Trigger(agenda)]);
    skip_to(&mut game, DecisionKind::Install);
    let looking = game.view(Side::Corp).own.searching;
    assert_eq!(looking.len(), 3);
    assert!(offers(&game, Choice::Pass));
    for option in &game.decision().expect("installing").options {
        if let Choice::Install { card, .. } = option {
            let card = looking.iter().find(|seen| seen.id == *card);
            assert_eq!(card.expect("one of them").def.id, "palisade");
        }
    }
    let first = game.decision().expect("installing").options[0];
    choose(&mut game, first);
    go_on(&mut game, &[Choice::Done]);
    let view = game.view(Side::Corp).own;
    assert_eq!(view.deck_size, deck - 1);
    assert!(view.searching.is_empty());
}

/// The Runner steals one of two agendas from HQ, and Poétrï installs an
/// upgrade in its root.
fn stolen_from_poetri() -> (Game, ObjectId) {
    let deck = Deck::new("poetri_luxury_brands_all_the_rage")
        .with("greenmail", 40)
        .with("malapert_data_vault", 5);
    let mut game = corp_turn(deck, &["malapert_data_vault", "greenmail"]);
    next_action(&mut game, Side::Runner);
    loop {
        run(&mut game, ServerId::Hq);
        go_on(&mut game, &[Choice::Continue]);
        if kind(&game) != Some(DecisionKind::Install) {
            go_on(&mut game, &[Choice::Pass]);
            continue;
        }
        let card = in_hand(&game, Side::Corp, "malapert_data_vault");
        choose(&mut game, Choice::Install { card, at: HQ });
        let upgrade = game.view(Side::Corp).servers[0].root[0].card.id;
        return (game, upgrade);
    }
}

#[test]
fn the_runner_may_leave_a_card_that_joins_the_root_mid_breach() {
    let (mut game, upgrade) = stolen_from_poetri();
    assert_eq!(kind(&game), Some(DecisionKind::Access));
    let access = Choice::Access(Candidate::Card(upgrade));
    assert!(offers(&game, access));
    choose(&mut game, Choice::Pass);
    assert!(ended(&game));
    assert!(installed(&game, upgrade).is_some());

    let (mut game, upgrade) = stolen_from_poetri();
    choose(&mut game, Choice::Access(Candidate::Card(upgrade)));
    assert!(!ended(&game), "they are accessing it");
}

/// The Runner trashes an asset in front of a scored Aggressive Trendsetting.
fn trashing_against_trendsetting() -> Game {
    let deck = corp_deck("aggressive_trendsetting", 15).with("nico_campaign", 30);
    let mut game = corp_turn(deck, &["aggressive_trendsetting", "nico_campaign"]);
    score_one(&mut game, "aggressive_trendsetting", 3);
    skip_to(&mut game, DecisionKind::Action);
    let _ = ready_to_act(&mut game);
    if !game
        .view(Side::Corp)
        .own
        .hand
        .iter()
        .any(|c| c.def.id == "nico_campaign")
    {
        choose(&mut game, Choice::Draw);
    }
    if game.view(Side::Corp).active == Side::Runner {
        next_action(&mut game, Side::Corp);
    }
    install(&mut game, "nico_campaign", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    let remote = game.view(Side::Runner).servers.last().expect("one").id;
    run(&mut game, remote);
    until(&mut game, DecisionKind::TrashAccessed);
    choose(&mut game, Choice::TrashAccessed);
    game
}

#[test]
fn aggressive_trendsetting_costs_a_click_or_gives_the_corp_one() {
    let mut game = trashing_against_trendsetting();
    assert_eq!(kind(&game), Some(DecisionKind::Pay));
    let clicks = game.view(Side::Runner).own.clicks;
    let click = game.decision().expect("a price").options[0];
    choose(&mut game, click);
    assert_eq!(game.view(Side::Runner).own.clicks, clicks - 1);
    next_action(&mut game, Side::Corp);
    assert_eq!(game.view(Side::Corp).own.clicks, 3);

    let mut game = trashing_against_trendsetting();
    choose(&mut game, Choice::Pass);
    next_action(&mut game, Side::Corp);
    assert_eq!(game.view(Side::Corp).own.clicks, 4);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    assert_eq!(game.view(Side::Corp).own.clicks, 3, "only the next turn");
}

#[test]
fn project_ingatan_brings_a_card_back_for_each_spare_advancement() {
    let deck = corp_deck("project_ingatan", 20).with("hedge_fund", 25);
    let mut game = corp_turn(deck, &["project_ingatan"]);
    let agenda = score_one(&mut game, "project_ingatan", 4);
    assert_eq!(common::on_other(&game, agenda, Counter::Agenda), 1);
    // Only once there is something in Archives to install.
    let has_agenda = |game: &Game| {
        let archives = game.view(Side::Corp).own.discard;
        archives.iter().any(|card| card.def.id == "project_ingatan")
    };
    while kind(&game) != Some(DecisionKind::Trigger) {
        let options = &game.decision().expect("the game goes on").options;
        let hand = game.view(Side::Corp).own.hand;
        let agenda = hand.iter().find(|card| card.def.id == "project_ingatan");
        let discard = agenda.map(|card| Choice::Discard(card.id));
        let draw = options.contains(&Choice::Draw).then_some(Choice::Draw);
        let wanted = discard.filter(|choice| options.contains(choice));
        let choice = wanted.or(draw).unwrap_or(options[0]);
        choose(&mut game, choice);
    }
    assert!(has_agenda(&game));
    take_trigger(&mut game);
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    let first = game.decision().expect("installing").options[0];
    choose(&mut game, first);
    assert_eq!(common::on_other(&game, agenda, Counter::Agenda), 0);
}

#[test]
fn humanoid_resources_spends_a_whole_turn_on_a_new_hand() {
    let deck = corp_deck("humanoid_resources", 20).with("hedge_fund", 25);
    let mut game = corp_turn(deck, &["humanoid_resources", "hedge_fund"]);
    let asset = install(&mut game, "humanoid_resources", Destination::NewRemote);
    rez(&mut game, asset);
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Use(asset)), "it needs 3 clicks");
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    let (before, hand) = (credits(&game, Side::Corp), hand_size(&game, Side::Corp));
    choose(&mut game, Choice::Use(asset));
    assert!(installed(&game, asset).is_none());
    assert_eq!(credits(&game, Side::Corp), before + 4);
    assert_eq!(hand_size(&game, Side::Corp), hand + 3);
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    choose(&mut game, Choice::Pass);
    assert_eq!(kind(&game), Some(DecisionKind::Play));
    let operation = in_hand(&game, Side::Corp, "hedge_fund");
    choose(&mut game, Choice::Play(operation));
    assert_eq!(credits(&game, Side::Corp), before + 8);
    assert_eq!(game.view(Side::Corp).own.clicks, 0);
}

#[test]
fn otto_campaign_pays_for_three_turns_and_ends_with_two_clicks() {
    let mut game = corp_turn(corp_deck("otto_campaign", 45), &[]);
    let asset = install(&mut game, "otto_campaign", Destination::NewRemote);
    rez(&mut game, asset);
    assert_eq!(on_card(&game, asset, Counter::Credit), 6);
    for left in [4, 2] {
        next_action(&mut game, Side::Runner);
        next_action(&mut game, Side::Corp);
        assert_eq!(on_card(&game, asset, Counter::Credit), left);
        assert_eq!(game.view(Side::Corp).own.clicks, 3);
    }
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    assert!(installed(&game, asset).is_none());
    assert_eq!(game.view(Side::Corp).own.clicks, 5);
}

#[test]
fn nanomanagement_is_a_click_ahead() {
    let mut game = corp_turn(corp_deck("nanomanagement", 45), &[]);
    play(&mut game, "nanomanagement");
    assert_eq!(game.view(Side::Corp).own.clicks, 4);
}

#[test]
fn top_down_solutions_draws_2_and_installs_up_to_2() {
    let deck = corp_deck("top_down_solutions", 20).with("palisade", 25);
    let mut game = corp_turn(deck, &["top_down_solutions", "palisade", "palisade"]);
    play(&mut game, "top_down_solutions");
    for _ in 0..2 {
        assert_eq!(kind(&game), Some(DecisionKind::Install));
        let card = in_hand(&game, Side::Corp, "palisade");
        let at = Destination::NewRemote;
        choose(&mut game, Choice::Install { card, at });
    }
    let view = game.view(Side::Corp);
    assert_eq!((view.servers.len(), view.own.clicks), (5, 2));
}

#[test]
fn scatter_field_is_strong_alone_and_installs() {
    let runner = runner_deck("sure_gamble", 40);
    let (mut game, ice) = facing("scatter_field", HQ, runner, &["scatter_field"]);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    let strength = |game: &Game| installed(game, ice).expect("installed").strength;
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    assert_eq!(strength(&game), Some(4));
    let card = in_hand(&game, Side::Corp, "scatter_field");
    choose(&mut game, Choice::Install { card, at: HQ });
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(strength(&game), Some(0));
    assert!(ended(&game));
}

#[test]
fn mercia_installs_ice_for_less_and_goes_with_it() {
    let deck = corp_deck("mercia_b4ll4rd", 20).with("palisade", 25);
    let mut game = corp_turn(deck, &["mercia_b4ll4rd", "palisade", "palisade"]);
    let upgrade = install(&mut game, "mercia_b4ll4rd", Destination::NewRemote);
    install(&mut game, "palisade", HQ);
    rez(&mut game, upgrade);
    skip_to(&mut game, DecisionKind::Install);
    let before = credits(&game, Side::Corp);
    let card = in_hand(&game, Side::Corp, "palisade");
    choose(&mut game, Choice::Install { card, at: HQ });
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(credits(&game, Side::Corp), before, "1 credit less than 1");
    let servers = game.view(Side::Corp).servers;
    assert_eq!(servers.len(), 3, "its old server is gone");
    assert_eq!(servers[0].ice.len(), 2);
    let moved = &servers[0].root[0];
    assert_eq!(moved.card.id, upgrade);
    assert!(moved.faceup);
}
