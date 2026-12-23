//! The Weyland and neutral Corp cards of Elevation.

mod common;

use common::{
    HQ, RIG, advance, choose, corp_deck, credits, facing, go_on, in_hand, install, installed, kind,
    meet, next_action, offers, play, ready_to_act, remote, run, runner_deck, score, started_with,
    until,
};
use icebreach_engine::{
    Choice, Cost, Counter, DamageKind, DecisionKind, Deck, Destination, Event, Game, ObjectId,
    ServerId, Side,
};

const BANGUN: &str = "bangun_when_disaster_strikes";
const ZWICKY: &str = "the_zwicky_group_invisible_hands";

/// The Corp's first turn.
fn corp_turn(corp: Deck, needed: &[&str]) -> Game {
    started_with(corp, runner_deck("sure_gamble", 40), needed)
}

/// Ends the Corp's turn and the Runner's, spending clicks on credits.
fn next_turn(game: &mut Game) {
    next_action(game, Side::Runner);
    next_action(game, Side::Corp);
}

fn on_card(game: &Game, card: ObjectId, counter: Counter) -> u32 {
    installed(game, card).expect("installed").counters[counter]
}

fn take_trigger(game: &mut Game) -> Vec<Event> {
    let decision = game.decision().expect("there is a choice");
    assert_eq!(decision.kind, DecisionKind::Trigger);
    let trigger = decision.options[0];
    assert_ne!(trigger, Choice::Pass);
    choose(game, trigger)
}

/// Passes until this card can be rezzed, and rezzes it.
fn rez(game: &mut Game, card: ObjectId) -> Vec<Event> {
    while !offers(game, Choice::Rez(card)) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(game, choice);
    }
    choose(game, Choice::Rez(card))
}

fn damage(events: &[Event]) -> Option<(DamageKind, u32)> {
    events.iter().find_map(|event| match event {
        Event::Damaged { kind, amount, .. } => Some((*kind, *amount)),
        _ => None,
    })
}

/// Bangun's Runner accessing an agenda in a remote server.
fn accessing_for_bangun(faceup: bool) -> (Game, Vec<Event>) {
    let deck = Deck::new(BANGUN).with("off_the_books", 45);
    let mut game = corp_turn(deck, &[]);
    let card = in_hand(&game, Side::Corp, "off_the_books");
    let at = Destination::NewRemote;
    let choice = if faceup {
        Choice::InstallFaceup { card, at }
    } else {
        Choice::Install { card, at }
    };
    choose(&mut game, choice);
    next_action(&mut game, Side::Runner);
    let agenda = &game.view(Side::Runner).servers[3].root[0];
    assert_eq!(agenda.card.known.is_some(), faceup);
    let mut events = run(&mut game, ServerId::Remote(1));
    events.extend(until(&mut game, DecisionKind::Action));
    (game, events)
}

#[test]
fn bangun_hurts_whoever_accesses_a_faceup_agenda() {
    let (game, events) = accessing_for_bangun(true);
    assert_eq!(damage(&events), Some((DamageKind::Meat, 2)));
    let view = game.view(Side::Runner);
    assert_eq!((view.tags, view.own.points), (1, 2), "it is still stolen");

    let (game, events) = accessing_for_bangun(false);
    assert_eq!(damage(&events), None);
    assert_eq!(game.view(Side::Runner).tags, 0);
}

#[test]
fn only_bangun_installs_agendas_faceup() {
    let game = corp_turn(corp_deck("off_the_books", 45), &[]);
    let options = &game.decision().expect("an action").options;
    let faceup = |choice: &Choice| matches!(choice, Choice::InstallFaceup { .. });
    assert!(!options.iter().any(faceup));
}

#[test]
fn bangun_scores_a_faceup_agenda_like_any_other() {
    let mut game = corp_turn(Deck::new(BANGUN).with("greenmail", 45), &[]);
    let card = in_hand(&game, Side::Corp, "greenmail");
    let at = Destination::NewRemote;
    choose(&mut game, Choice::InstallFaceup { card, at });
    let agenda = game.view(Side::Corp).servers[3].root[0].card.id;
    advance(&mut game, agenda, 2);
    let before = credits(&game, Side::Corp);
    score(&mut game, agenda);
    assert_eq!(game.view(Side::Corp).own.points, 1);
    assert_eq!(credits(&game, Side::Corp), before + 2);
}

#[test]
fn zwicky_draws_for_the_first_operation_or_agenda_that_pays_each_turn() {
    let deck = Deck::new(ZWICKY).with("hedge_fund", 45);
    let mut game = corp_turn(deck, &[]);
    let hand = game.view(Side::Corp).own.hand.len();
    choose(&mut game, Choice::GainCredit);
    assert_ne!(kind(&game), Some(DecisionKind::Trigger), "not a card");
    play(&mut game, "hedge_fund");
    take_trigger(&mut game);
    assert_eq!(game.view(Side::Corp).own.hand.len(), hand);
    play(&mut game, "hedge_fund");
    assert_ne!(kind(&game), Some(DecisionKind::Trigger), "once a turn");
}

/// Agenda counters on the first agenda in the Corp's score area.
fn on_agenda(game: &Game) -> u32 {
    game.view(Side::Corp).on_agendas[0].1[Counter::Agenda]
}

/// Off the Books scored with this many advancements.
fn off_the_books(advanced: usize) -> Game {
    let deck = corp_deck("off_the_books", 20).with("nico_campaign", 25);
    let mut game = corp_turn(deck, &["off_the_books"]);
    let agenda = install(&mut game, "off_the_books", Destination::NewRemote);
    advance(&mut game, agenda, advanced);
    score(&mut game, agenda);
    game
}

#[test]
fn off_the_books_searches_once_for_each_excess_advancement() {
    assert_eq!(on_agenda(&off_the_books(3)), 0);
    let mut game = off_the_books(4);
    assert_eq!(on_agenda(&game), 1);
    while kind(&game) != Some(DecisionKind::Trigger) {
        let choice = game.decision().expect("the turn ends").options[0];
        choose(&mut game, choice);
    }
    take_trigger(&mut game);
    assert_eq!(kind(&game), Some(DecisionKind::Search));
    let found = game.decision().expect("searching").options[0];
    choose(&mut game, found);
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    let before = credits(&game, Side::Corp);
    let install = game.decision().expect("installing").options[0];
    choose(&mut game, install);
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(credits(&game, Side::Corp), before);
    assert_eq!(on_agenda(&game), 0);
}

#[test]
fn anthill_excavation_pays_4_and_a_card_for_two_turns() {
    let deck = corp_deck("anthill_excavation_contract", 40);
    let mut game = corp_turn(deck, &[]);
    let asset = install(
        &mut game,
        "anthill_excavation_contract",
        Destination::NewRemote,
    );
    rez(&mut game, asset);
    assert_eq!(on_card(&game, asset, Counter::Credit), 8);
    next_action(&mut game, Side::Runner);
    let before = (
        credits(&game, Side::Corp),
        game.view(Side::Corp).own.hand.len(),
    );
    next_action(&mut game, Side::Corp);
    assert_eq!(credits(&game, Side::Corp), before.0 + 4);
    assert_eq!(game.view(Side::Corp).own.hand.len(), before.1 + 2);
    next_turn(&mut game);
    assert!(installed(&game, asset).is_none(), "it is empty");
}

#[test]
fn plutus_costs_cards_or_an_agenda_and_replays_transactions() {
    let deck = corp_deck("plutus", 20).with("hedge_fund", 20);
    let mut game = corp_turn(deck, &["plutus", "hedge_fund", "hedge_fund", "hedge_fund"]);
    play(&mut game, "hedge_fund");
    let fund = game.view(Side::Corp).own.discard[0].id;
    let asset = install(&mut game, "plutus", Destination::NewRemote);
    let cost = Cost::RevealAndTrash(3);
    let with_cards = Choice::RezWith { card: asset, cost };
    while !offers(&game, with_cards) {
        assert!(!offers(&game, Choice::Rez(asset)));
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    let with_agenda = Choice::RezWith {
        card: asset,
        cost: Cost::Forfeit,
    };
    assert!(!offers(&game, with_agenda), "there is none");
    choose(&mut game, with_cards);
    let mut seen = Vec::new();
    while kind(&game) == Some(DecisionKind::TrashFromHand) {
        let choice = game.decision().expect("trashing").options[0];
        seen = choose(&mut game, choice);
    }
    assert!(seen.iter().any(|e| matches!(
        e.seen_by(Side::Runner),
        Event::TrashedFromHand {
            revealed: true,
            cards: icebreach_engine::Cards::Known(cards),
            ..
        } if cards.len() == 3
    )));
    assert!(installed(&game, asset).expect("there").faceup);

    while kind(&game) != Some(DecisionKind::Play) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Play(fund));
    assert_eq!(credits(&game, Side::Corp), before + 4);
    assert_eq!(game.view(Side::Corp).own.clicks, 3, "it takes no click");
    let removed = game.view(Side::Corp).own.removed;
    assert_eq!(removed.len(), 1);
}

#[test]
fn an_agenda_can_pay_for_most_of_biawak() {
    let deck = corp_deck("greenmail", 25).with("biawak", 20);
    let mut game = corp_turn(deck, &["greenmail", "biawak"]);
    let ice = install(&mut game, "biawak", HQ);
    let agenda = install(&mut game, "greenmail", Destination::NewRemote);
    advance(&mut game, agenda, 2);
    score(&mut game, agenda);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    assert!((4..14).contains(&before));
    run(&mut game, ServerId::Hq);
    assert!(!offers(&game, Choice::Rez(ice)), "it costs 14");
    let cost = Cost::Forfeit;
    let events = choose(&mut game, Choice::RezWith { card: ice, cost });
    assert!(events.iter().any(|e| matches!(e, Event::Forfeited { .. })));
    assert!(installed(&game, ice).expect("there").faceup);
    // Greenmail pays 4 when it is forfeited.
    assert_eq!(credits(&game, Side::Corp), before - 4 + 4);
    assert_eq!(game.view(Side::Corp).own.points, 0);
}

#[test]
fn biawak_lets_the_corp_trash_something_or_end_the_run() {
    let deck = corp_deck("hedge_fund", 25).with("biawak", 20);
    let mut game = started_with(
        deck,
        runner_deck("side_hustle", 20).with("cleaver", 20),
        &[
            "hedge_fund",
            "hedge_fund",
            "biawak",
            "side_hustle",
            "cleaver",
        ],
    );
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "biawak", HQ);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    let job = install(&mut game, "side_hustle", RIG);
    let breaker = install(&mut game, "cleaver", RIG);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    until(&mut game, DecisionKind::Option);
    assert_eq!(game.decision().expect("the Corp picks").side, Side::Corp);
    for trashed in [breaker, job] {
        assert_eq!(kind(&game), Some(DecisionKind::Option));
        choose(&mut game, Choice::Option(0));
        choose(&mut game, Choice::Target(trashed));
        assert!(installed(&game, trashed).is_none());
    }
    assert!(game.view(Side::Runner).rig.is_empty());
    assert!(
        game.view(Side::Runner).run.is_none(),
        "the last one ends it"
    );
}

#[test]
fn kessleroid_ends_the_run() {
    let (mut game, ice) = facing("kessleroid", HQ, runner_deck("sure_gamble", 40), &[]);
    run(&mut game, ServerId::Hq);
    let events = choose(&mut game, Choice::Rez(ice));
    assert!(events.contains(&Event::RunEnded {
        server: ServerId::Hq,
        successful: false
    }));
}

#[test]
fn syailendra_advances_cards_once_it_is_advanced_enough() {
    for advanced in [2, 3] {
        let deck = corp_deck("syailendra", 40);
        let mut game = corp_turn(deck, &[]);
        let ice = install(&mut game, "syailendra", HQ);
        next_turn(&mut game);
        advance(&mut game, ice, advanced);
        next_action(&mut game, Side::Runner);
        let before = credits(&game, Side::Runner);
        run(&mut game, ServerId::Hq);
        rez(&mut game, ice);
        while kind(&game) != Some(DecisionKind::Target) {
            go_on_once(&mut game);
        }
        let mut placed = 0;
        let mut events = Vec::new();
        while kind(&game) != Some(DecisionKind::Action) {
            if offers(&game, Choice::Target(ice)) {
                events.extend(choose(&mut game, Choice::Target(ice)));
                placed += 1;
            } else {
                events.extend(go_on_once(&mut game));
            }
        }
        assert_eq!(placed, if advanced == 3 { 2 } else { 1 });
        assert_eq!(
            on_card(&game, ice, Counter::Advancement) as usize,
            advanced + placed
        );
        assert_eq!(credits(&game, Side::Runner), before - 2);
        assert_eq!(damage(&events), Some((DamageKind::Net, 1)));
    }
}

fn go_on_once(game: &mut Game) -> Vec<Event> {
    let choices = [Choice::Continue, Choice::Pass, Choice::Done];
    let choice = choices.into_iter().find(|choice| offers(game, *choice));
    choose(game, choice.expect("the run goes on"))
}

#[test]
fn key_performance_indicators_does_two_different_things() {
    let deck = corp_deck("key_performance_indicators", 25).with("palisade", 25);
    let mut game = corp_turn(deck, &["key_performance_indicators", "palisade"]);
    let hand = game.view(Side::Corp).own.hand.len();
    play(&mut game, "key_performance_indicators");
    choose(&mut game, Choice::Option(3));
    assert_eq!(credits(&game, Side::Corp), 5 - 1 + 2);
    assert!(!offers(&game, Choice::Option(3)), "each only once");
    choose(&mut game, Choice::Option(1));
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    assert!(!offers(&game, Choice::Pass));
    let install = game.decision().expect("installing").options[0];
    choose(&mut game, install);
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(credits(&game, Side::Corp), 6);
    let view = game.view(Side::Corp);
    assert_eq!(view.own.hand.len(), hand - 2);
    assert_eq!(view.servers.iter().map(|s| s.ice.len()).sum::<usize>(), 1);
    ready_to_act(&mut game);
    assert_eq!(kind(&game), Some(DecisionKind::Action));
}

#[test]
fn key_performance_indicators_cycles_a_card() {
    let deck = corp_deck("key_performance_indicators", 45);
    let mut game = corp_turn(deck, &[]);
    let (hand, left) = (
        game.view(Side::Corp).own.hand.len(),
        game.view(Side::Corp).own.deck_size,
    );
    play(&mut game, "key_performance_indicators");
    choose(&mut game, Choice::Option(0));
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    let back = game.decision().expect("one goes back").options[0];
    choose(&mut game, back);
    let own = game.view(Side::Corp).own;
    assert_eq!((own.hand.len(), own.deck_size), (hand - 1, left));
}

#[test]
fn measured_response_needs_a_threat_and_a_run() {
    let deck = corp_deck("measured_response", 25).with("off_the_books", 25);
    let needed = ["measured_response", "off_the_books", "off_the_books"];
    let mut game = corp_turn(deck, &needed);
    for number in 1..=2 {
        let agenda = install(&mut game, "off_the_books", Destination::NewRemote);
        next_action(&mut game, Side::Runner);
        let card = in_hand(&game, Side::Corp, "measured_response");
        run(&mut game, ServerId::Remote(number));
        until(&mut game, DecisionKind::Action);
        assert!(installed(&game, agenda).is_none(), "stolen");
        next_action(&mut game, Side::Corp);
        assert_eq!(offers(&game, Choice::Play(card)), number == 2);
    }
    assert!(credits(&game, Side::Runner) >= 8);
    play(&mut game, "measured_response");
    let mut paying = game.clone();
    assert!(offers(&paying, Choice::Pay(Cost::Credits(8))));
    assert_eq!(
        damage(&choose(&mut paying, Choice::Pay(Cost::Credits(8)))),
        None
    );
    let events = choose(&mut game, Choice::Pass);
    assert_eq!(damage(&events), Some((DamageKind::Meat, 4)));
}

#[test]
fn flyswatter_purges_when_rezzed_during_a_run_on_its_server() {
    let deck = runner_deck("fermenter", 40);
    let (mut game, ice) = facing("flyswatter", HQ, deck, &[]);
    let virus = install(&mut game, "fermenter", RIG);
    assert_eq!(on_card(&game, virus, Counter::Virus), 1);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    assert_eq!(on_card(&game, virus, Counter::Virus), 0);
}

#[test]
fn lamplighter_tags_then_ends_the_run() {
    let (mut game, ice) = facing("lamplighter", HQ, runner_deck("sure_gamble", 40), &[]);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    until(&mut game, DecisionKind::Pay);
    let mut paying = game.clone();
    choose(&mut game, Choice::Pass);
    assert_eq!(game.view(Side::Runner).tags, 1);
    assert!(game.view(Side::Runner).run.is_none());

    choose(&mut paying, Choice::Pay(Cost::Credits(3)));
    assert_eq!(paying.view(Side::Runner).tags, 0);
    assert!(paying.view(Side::Runner).run.is_some());
}

#[test]
fn lamplighter_goes_out_when_an_agenda_leaves_its_server() {
    let deck = corp_deck("lamplighter", 25).with("greenmail", 25);
    let needed = ["lamplighter", "lamplighter", "greenmail"];
    let mut game = corp_turn(deck, &needed);
    let agenda = install(&mut game, "greenmail", Destination::NewRemote);
    let here = install(&mut game, "lamplighter", remote(1));
    let elsewhere = install(&mut game, "lamplighter", HQ);
    next_action(&mut game, Side::Runner);
    for (server, ice) in [(ServerId::Remote(1), here), (ServerId::Hq, elsewhere)] {
        run(&mut game, server);
        choose(&mut game, Choice::Rez(ice));
        until(&mut game, DecisionKind::Pay);
        choose(&mut game, Choice::Pass);
        ready_to_act(&mut game);
    }
    next_action(&mut game, Side::Corp);
    advance(&mut game, agenda, 2);
    score(&mut game, agenda);
    // The agenda pays out too, and the Corp picks which is first.
    choose(&mut game, Choice::Trigger(here));
    assert!(installed(&game, here).is_none());
    assert!(installed(&game, elsewhere).is_some());
}

#[test]
fn petty_cash_is_only_for_the_first_action_and_comes_back_once() {
    let mut game = corp_turn(corp_deck("petty_cash", 45), &[]);
    let card = in_hand(&game, Side::Corp, "petty_cash");
    let mut later = game.clone();
    choose(&mut later, Choice::GainCredit);
    ready_to_act(&mut later);
    assert!(!offers(&later, Choice::Play(card)));

    choose(&mut game, Choice::Play(card));
    assert_eq!(credits(&game, Side::Corp), 5 - 3 + 5);
    ready_to_act(&mut game);
    assert_eq!(game.view(Side::Corp).own.clicks, 2, "from HQ it costs one");
    let trashed = game.view(Side::Corp).own.discard[0].id;
    assert!(!offers(&game, Choice::Play(trashed)));

    next_turn(&mut game);
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Play(trashed));
    let own = game.view(Side::Corp).own;
    assert_eq!((own.credits, own.clicks), (before + 2, 3));
    assert_eq!(own.removed.len(), 1);
}

/// A rezzed Mahkota Langit Grid in the first remote server.
fn mahkota() -> (Game, ObjectId) {
    let deck = corp_deck("mahkota_langit_grid", 20)
        .with("nico_campaign", 20)
        .with("hedge_fund", 10);
    let needed = ["mahkota_langit_grid", "nico_campaign", "hedge_fund"];
    let mut game = corp_turn(deck, &needed);
    play(&mut game, "hedge_fund");
    let grid = install(&mut game, "mahkota_langit_grid", Destination::NewRemote);
    rez(&mut game, grid);
    (game, grid)
}

#[test]
fn mahkota_pays_for_rezzing_in_its_server_and_refills() {
    let (mut game, grid) = mahkota();
    assert_eq!(on_card(&game, grid, Counter::Credit), 2);
    let asset = install(&mut game, "nico_campaign", remote(1));
    let before = credits(&game, Side::Corp);
    rez(&mut game, asset);
    let both = Choice::PayFromCard {
        card: grid,
        credits: 2,
    };
    choose(&mut game, both);
    assert_eq!(credits(&game, Side::Corp), before);
    assert_eq!(on_card(&game, grid, Counter::Credit), 0);
    next_action(&mut game, Side::Runner);
    assert_eq!(on_card(&game, grid, Counter::Credit), 0);
    next_action(&mut game, Side::Corp);
    assert_eq!(on_card(&game, grid, Counter::Credit), 2);
}

#[test]
fn mahkota_makes_assets_dearer_to_trash_even_once_it_is_gone() {
    let (mut game, grid) = mahkota();
    install(&mut game, "nico_campaign", remote(1));
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let before = credits(&game, Side::Runner);
    run(&mut game, ServerId::Remote(1));
    until(&mut game, DecisionKind::Access);
    let options = game.decision().expect("two cards").options.clone();
    let names_grid = |c: &&Choice| format!("{c:?}").contains(&format!("{grid:?}"));
    let first = options.iter().find(names_grid).expect("it can be first");
    choose(&mut game, *first);
    choose(&mut game, Choice::TrashAccessed);
    assert_eq!(credits(&game, Side::Runner), before - 2, "it is no asset");
    assert!(installed(&game, grid).is_none());
    until(&mut game, DecisionKind::TrashAccessed);
    choose(&mut game, Choice::TrashAccessed);
    assert_eq!(credits(&game, Side::Runner), before - 2 - 4);
}

#[test]
fn a_server_has_one_region() {
    let (mut game, grid) = mahkota();
    ready_to_act(&mut game);
    next_turn(&mut game);
    let another = game
        .view(Side::Corp)
        .own
        .hand
        .iter()
        .find(|card| card.def.id == "mahkota_langit_grid")
        .map(|card| card.id);
    let Some(card) = another else {
        panic!("the deck is mostly grids");
    };
    choose(
        &mut game,
        Choice::Install {
            card,
            at: remote(1),
        },
    );
    assert_eq!(kind(&game), Some(DecisionKind::MakeRoom));
    assert!(!offers(&game, Choice::Done));
    choose(&mut game, Choice::Trash(grid));
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(game.view(Side::Corp).servers[3].root.len(), 1);
}
