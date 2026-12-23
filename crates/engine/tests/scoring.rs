//! Rezzing, advancing, scoring, and abilities that wait for something.

mod common;

use common::{
    choose, corp_deck, go_on, install, installed, kind, next_action, offers, pass_to, play, remote,
    runner_deck, started_with,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Deck, Destination, Event, Game, ObjectId, Outcome, ServerId,
    Side, WinReason,
};

const NEW: Destination = Destination::NewRemote;

fn corp_game(corp: Deck, needed: &[&str]) -> Game {
    started_with(corp, runner_deck("sure_gamble", 30), needed)
}

fn credits(game: &Game, side: Side) -> u32 {
    game.view(side).own.credits
}

/// Advances a card until it has this many counters, over as many turns as it
/// takes, and stops at the window that follows.
fn advance_to(game: &mut Game, card: ObjectId, counters: u32) {
    while installed(game, card).expect("installed").counters[Counter::Advancement] < counters {
        next_action(game, Side::Corp);
        let affordable = credits(game, Side::Corp) > 0;
        choose(
            game,
            if affordable {
                Choice::Advance(card)
            } else {
                Choice::GainCredit
            },
        );
    }
}

/// Installs, advances and scores an agenda.
fn score(game: &mut Game, agenda: &str, requirement: u32) -> Vec<Event> {
    next_action(game, Side::Corp);
    let id = install(game, agenda, NEW);
    advance_to(game, id, requirement);
    choose(game, Choice::Score(id))
}

#[test]
fn an_asset_is_rezzed_for_its_cost_and_shown_to_the_runner() {
    let mut game = corp_game(corp_deck("nico_campaign", 40), &[]);
    let asset = install(&mut game, "nico_campaign", NEW);
    assert_eq!(kind(&game), Some(DecisionKind::Window));
    let events = choose(&mut game, Choice::Rez(asset));
    assert!(events.iter().any(|e| matches!(e, Event::Rezzed { .. })));
    assert_eq!(credits(&game, Side::Corp), 3);
    let shown = game.view(Side::Runner).servers[3].root[0];
    assert!(shown.faceup && shown.card.known.is_some());
    assert_eq!(shown.counters[Counter::Credit], 9);
    assert!(!game.can_undo(Side::Corp));
}

#[test]
fn an_asset_the_corp_cannot_afford_is_not_offered() {
    let deck = corp_deck("nico_campaign", 20).with("hedge_fund", 20);
    let mut game = corp_game(deck, &["nico_campaign", "nico_campaign", "nico_campaign"]);
    let assets = [(); 3].map(|()| install(&mut game, "nico_campaign", NEW));
    choose(&mut game, Choice::Rez(assets[0]));
    choose(&mut game, Choice::Rez(assets[1]));
    assert_eq!(credits(&game, Side::Corp), 1);
    assert!(!offers(&game, Choice::Rez(assets[2])));
}

#[test]
fn assets_can_be_rezzed_on_the_runners_turn_but_ice_cannot() {
    let deck = corp_deck("nico_campaign", 20).with("palisade", 20);
    let mut game = corp_game(deck, &["nico_campaign", "palisade"]);
    let asset = install(&mut game, "nico_campaign", NEW);
    let ice = install(&mut game, "palisade", remote(1));
    while game.view(Side::Corp).active == Side::Corp {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    assert_eq!(kind(&game), Some(DecisionKind::Window));
    assert!(offers(&game, Choice::Rez(asset)));
    assert!(!offers(&game, Choice::Rez(ice)));
}

#[test]
fn advancing_costs_a_click_and_a_credit() {
    let mut game = corp_game(corp_deck("offworld_office", 40), &[]);
    let agenda = install(&mut game, "offworld_office", NEW);
    choose(&mut game, Choice::Advance(agenda));
    let own = game.view(Side::Corp).own;
    assert_eq!((own.clicks, own.credits), (1, 4));
    let seen = game.view(Side::Runner).servers[3].root[0];
    assert_eq!(
        (seen.counters[Counter::Advancement], seen.card.known),
        (1, None)
    );
}

#[test]
fn only_agendas_and_cards_that_say_so_can_be_advanced() {
    let deck = corp_deck("urtica_cipher", 20).with("nico_campaign", 20);
    let mut game = corp_game(deck, &["urtica_cipher", "nico_campaign"]);
    let ambush = install(&mut game, "urtica_cipher", NEW);
    next_action(&mut game, Side::Corp);
    let campaign = install(&mut game, "nico_campaign", NEW);
    next_action(&mut game, Side::Corp);
    assert!(offers(&game, Choice::Advance(ambush)));
    assert!(!offers(&game, Choice::Advance(campaign)));
}

#[test]
fn an_agenda_is_scored_once_it_has_enough_counters() {
    let mut game = corp_game(corp_deck("offworld_office", 60), &[]);
    let agenda = install(&mut game, "offworld_office", NEW);
    advance_to(&mut game, agenda, 3);
    assert!(!offers(&game, Choice::Score(agenda)));
    advance_to(&mut game, agenda, 4);
    let before = credits(&game, Side::Corp);
    let events = choose(&mut game, Choice::Score(agenda));

    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Scored { points: 2, .. }))
    );
    let server = ServerId::Remote(1);
    assert!(events.contains(&Event::ServerRemoved { server }));
    assert_eq!(credits(&game, Side::Corp), before + 7);
    let runner = game.view(Side::Runner);
    assert_eq!((runner.opponent.points, runner.servers.len()), (2, 3));
}

#[test]
fn agendas_are_not_scored_on_the_runners_turn() {
    let mut game = corp_game(corp_deck("superconducting_hub", 60), &[]);
    let agenda = install(&mut game, "superconducting_hub", NEW);
    advance_to(&mut game, agenda, 3);
    while let Some(decision) = game.decision() {
        if game.view(Side::Corp).active == Side::Runner {
            assert!(!offers(&game, Choice::Score(agenda)));
            if decision.kind == DecisionKind::Action {
                return;
            }
        }
        let choice = decision.options[0];
        choose(&mut game, choice);
    }
}

#[test]
fn the_corp_wins_with_enough_points() {
    let mut game = corp_game(corp_deck("send_a_message", 90), &[]);
    for points in [3, 6] {
        score(&mut game, "send_a_message", 5);
        assert_eq!(game.view(Side::Corp).own.points, points);
        // With no ice to rez, it asks nothing.
        assert_eq!(game.outcome(), None);
    }
    score(&mut game, "send_a_message", 5);
    let expected = Outcome {
        winner: Side::Corp,
        reason: WinReason::AgendaPoints,
    };
    assert_eq!(game.outcome(), Some(expected));
    assert_eq!(game.decision(), None);
}

#[test]
fn superconducting_hub_may_draw_2_and_raises_the_hand_size() {
    let mut game = corp_game(corp_deck("superconducting_hub", 60), &[]);
    score(&mut game, "superconducting_hub", 3);
    assert_eq!(kind(&game), Some(DecisionKind::Trigger));
    let agenda = game.view(Side::Corp).own.score_area[0].id;
    let hand = game.view(Side::Corp).own.hand.len();
    choose(&mut game, Choice::Trigger(agenda));
    assert_eq!(game.view(Side::Corp).own.hand.len(), hand + 2);

    for _ in 0..3 {
        next_action(&mut game, Side::Corp);
        choose(&mut game, Choice::Draw);
    }
    pass_to(&mut game, Side::Runner);
    assert_eq!(game.view(Side::Corp).own.hand.len(), 7);
}

#[test]
fn send_a_message_may_rez_ice_for_free() {
    let deck = corp_deck("send_a_message", 40).with("bran_1_0", 40);
    let mut game = corp_game(deck, &["send_a_message", "bran_1_0"]);
    let ice = install(&mut game, "bran_1_0", Destination::Server(ServerId::Hq));
    score(&mut game, "send_a_message", 5);
    let before = credits(&game, Side::Corp);
    let agenda = game.view(Side::Corp).own.score_area[0].id;
    choose(&mut game, Choice::Trigger(agenda));
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    choose(&mut game, Choice::Target(ice));
    assert!(installed(&game, ice).is_some_and(|ice| ice.faceup));
    assert_eq!(credits(&game, Side::Corp), before);
}

#[test]
fn seamless_launch_needs_a_card_from_an_earlier_turn() {
    let deck = corp_deck("seamless_launch", 20).with("palisade", 20);
    let needed = ["seamless_launch", "seamless_launch", "palisade", "palisade"];
    let mut game = corp_game(deck, &needed);
    let hq = Destination::Server(ServerId::Hq);
    let old = install(&mut game, "palisade", hq);
    // With nothing to choose, the card does nothing.
    play(&mut game, "seamless_launch");
    assert_eq!(kind(&game), Some(DecisionKind::Action));

    pass_to(&mut game, Side::Runner);
    pass_to(&mut game, Side::Corp);
    let new = install(&mut game, "palisade", hq);
    play(&mut game, "seamless_launch");
    // Whitespace, Palisade and the rest cannot be advanced, but counters can
    // still be placed on them.
    assert!(offers(&game, Choice::Target(old)));
    assert!(!offers(&game, Choice::Target(new)));
    choose(&mut game, Choice::Target(old));
    assert_eq!(
        installed(&game, old).map(|c| c.counters[Counter::Advancement]),
        Some(2)
    );
}

/// The windows either side of the turn change: after the Runner discards
/// [5.7.2b], and before the Corp's turn formally begins [5.6.1b]. An asset
/// rezzed in either is active when the turn begins.
#[test]
fn an_asset_can_be_rezzed_just_before_the_corps_turn_begins() {
    for passes in [0, 1] {
        let mut game = corp_game(corp_deck("nico_campaign", 40), &[]);
        let asset = install(&mut game, "nico_campaign", NEW);
        pass_to(&mut game, Side::Runner);
        while !offers(&game, Choice::EndTurn) {
            let choice = game.decision().expect("the game goes on").options[0];
            choose(&mut game, choice);
        }
        choose(&mut game, Choice::EndTurn);
        while kind(&game) == Some(DecisionKind::Discard) {
            let choice = game.decision().expect("it asks for a card").options[0];
            choose(&mut game, choice);
        }
        for _ in 0..passes {
            choose(&mut game, Choice::Pass);
        }
        let whose = [Side::Runner, Side::Corp][passes];
        assert_eq!(game.view(Side::Corp).active, whose);
        let events = choose(&mut game, Choice::Rez(asset));
        let events: Vec<Event> = events
            .into_iter()
            .chain(go_on(&mut game, &[Choice::Pass]))
            .collect();
        let taken = |e: &Event| matches!(e, Event::CreditsTaken { amount: 3, .. });
        assert!(events.iter().any(taken), "it pays that same turn");
    }
}

#[test]
fn nico_campaign_pays_3_a_turn_then_draws_before_the_mandatory_draw() {
    let mut game = corp_game(corp_deck("nico_campaign", 40), &[]);
    let asset = install(&mut game, "nico_campaign", NEW);
    choose(&mut game, Choice::Rez(asset));
    let mut events = Vec::new();
    for left in [6, 3, 0] {
        pass_to(&mut game, Side::Runner);
        let before = credits(&game, Side::Corp);
        while game.view(Side::Corp).active == Side::Runner {
            let choice = game.decision().expect("the game goes on").options[0];
            events = choose(&mut game, choice);
        }
        while kind(&game) != Some(DecisionKind::Action) {
            events = choose(&mut game, Choice::Pass);
        }
        assert_eq!(credits(&game, Side::Corp), before + 3);
        assert_eq!(
            installed(&game, asset).map_or(0, |c| c.counters[Counter::Credit]),
            left
        );
    }
    let taken = |e: &Event| matches!(e, Event::CreditsTaken { .. });
    let trashed = |e: &Event| matches!(e, Event::Trashed { .. });
    let drew = |e: &Event| matches!(e, Event::Drew { .. });
    let order: Vec<usize> = [taken, trashed, drew]
        .iter()
        .map(|wanted| events.iter().position(wanted).expect("it happened"))
        .collect();
    assert!(order.is_sorted());
    assert_eq!(events.iter().filter(|e| drew(e)).count(), 2);
    assert!(installed(&game, asset).is_none());
}

#[test]
fn the_corp_orders_abilities_that_happen_together() {
    let mut game = corp_game(corp_deck("nico_campaign", 40), &[]);
    let assets = [(); 2].map(|()| install(&mut game, "nico_campaign", NEW));
    for asset in assets {
        choose(&mut game, Choice::Rez(asset));
    }
    while kind(&game) != Some(DecisionKind::Trigger) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    // Neither is optional, so passing is not offered.
    let options = game.decision().expect("a choice").options.clone();
    assert_eq!(options, assets.map(Choice::Trigger));
    choose(&mut game, Choice::Trigger(assets[1]));
    assert_eq!(
        assets.map(|a| installed(&game, a).map(|c| c.counters[Counter::Credit])),
        [Some(6); 2]
    );
}

#[test]
fn regolith_mining_license_pays_15_and_is_trashed() {
    let mut game = corp_game(corp_deck("regolith_mining_license", 60), &[]);
    let asset = install(&mut game, "regolith_mining_license", NEW);
    choose(&mut game, Choice::Rez(asset));
    let mut uses = 0;
    while installed(&game, asset).is_some() {
        next_action(&mut game, Side::Corp);
        let before = credits(&game, Side::Corp);
        choose(&mut game, Choice::Use(asset));
        assert_eq!(credits(&game, Side::Corp), before + 3);
        uses += 1;
    }
    assert_eq!(uses, 5);
    assert_eq!(game.view(Side::Runner).servers.len(), 3);
}

fn runner_game(card: &str) -> Game {
    let mut game = started_with(corp_deck("hedge_fund", 60), runner_deck(card, 40), &[]);
    pass_to(&mut game, Side::Runner);
    game
}

#[test]
fn telework_contract_pays_3_once_a_turn_until_it_is_empty() {
    let mut game = runner_game("telework_contract");
    let job = install(&mut game, "telework_contract", Destination::Rig);
    for turn in 1..=3 {
        let before = credits(&game, Side::Runner);
        choose(&mut game, Choice::Use(job));
        assert_eq!(credits(&game, Side::Runner), before + 3);
        assert!(!offers(&game, Choice::Use(job)));
        assert_eq!(installed(&game, job).is_none(), turn == 3);
        pass_to(&mut game, Side::Corp);
        pass_to(&mut game, Side::Runner);
    }
}

#[test]
fn smartware_distributor_pays_1_each_turn() {
    let mut game = runner_game("smartware_distributor");
    let card = install(&mut game, "smartware_distributor", Destination::Rig);
    choose(&mut game, Choice::Use(card));
    assert_eq!(
        installed(&game, card).map(|c| c.counters[Counter::Credit]),
        Some(3)
    );
    pass_to(&mut game, Side::Corp);
    let before = credits(&game, Side::Runner);
    pass_to(&mut game, Side::Runner);
    assert_eq!(credits(&game, Side::Runner), before + 1);
    assert_eq!(
        installed(&game, card).map(|c| c.counters[Counter::Credit]),
        Some(2)
    );
}

#[test]
fn pennyshaver_places_a_credit_then_takes_them_all() {
    let mut game = runner_game("pennyshaver");
    let console = install(&mut game, "pennyshaver", Destination::Rig);
    let before = credits(&game, Side::Runner);
    choose(&mut game, Choice::Use(console));
    assert_eq!(credits(&game, Side::Runner), before + 1);
    assert_eq!(
        installed(&game, console).map(|c| c.counters[Counter::Credit]),
        Some(0)
    );
}

#[test]
fn verbal_plasticity_doubles_the_first_basic_draw_each_turn() {
    let mut game = started_with(
        corp_deck("hedge_fund", 60),
        runner_deck("verbal_plasticity", 20).with("vrcation", 20),
        &["verbal_plasticity", "vrcation"],
    );
    pass_to(&mut game, Side::Runner);
    install(&mut game, "verbal_plasticity", Destination::Rig);
    pass_to(&mut game, Side::Corp);
    pass_to(&mut game, Side::Runner);
    let mut hand = game.view(Side::Runner).own.hand.len();
    for drawn in [2, 1] {
        choose(&mut game, Choice::Draw);
        hand += drawn;
        assert_eq!(game.view(Side::Runner).own.hand.len(), hand);
    }
    play(&mut game, "vrcation");
    assert_eq!(game.view(Side::Runner).own.hand.len(), hand - 1 + 4);
}
