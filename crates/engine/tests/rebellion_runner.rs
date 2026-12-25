//! The Runner's cards in Rebellion Without Rehearsal.

mod common;

use common::{
    CORP, HQ, RIG, act, can_act, choose, corp_deck, credits, facing, go_on, hand_size, in_hand,
    install, installed, kind, meet, next_action, offers, on_card, paid, play, run, run_through,
    runner_deck, started, table, table_for, through, until,
};
use icebreach_engine::{
    Card, Cards, Choice, Counter, DecisionKind, Deck, Destination, Event, Game, ObjectId, ServerId,
    Side, WinReason,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;
const CENTRALS: [ServerId; 3] = [ServerId::Hq, ServerId::Rd, ServerId::Archives];

fn clicks(game: &Game) -> u32 {
    game.view(Side::Runner).own.clicks
}

fn tags(game: &Game) -> u32 {
    game.view(Side::Runner).tags
}

fn ids(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().map(|card| card.def.id).collect()
}

fn grip(game: &Game) -> Vec<&'static str> {
    ids(&game.view(Side::Runner).own.hand)
}

fn accessed(events: &[Event]) -> usize {
    let seen = |event: &&Event| matches!(event, Event::Accessed { .. });
    events.iter().filter(seen).count()
}

/// The Runner's first turn, with these cards in both hands.
fn runner_turn(corp: &[&str], runner: &[&str]) -> Game {
    let mut game = table(corp, runner);
    next_action(&mut game, Side::Runner);
    game
}

/// The Runner's turn after the next one.
fn another_turn(game: &mut Game) {
    next_action(game, Side::Corp);
    next_action(game, Side::Runner);
}

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

/// Has the Runner take a tag, with Eye for an Eye in hand.
fn get_tagged(game: &mut Game) {
    play(game, "eye_for_an_eye");
    through(game, &[]);
    assert_eq!(tags(game), 1);
}

#[test]
fn eye_for_an_eye_tags_accesses_more_and_trashes_for_a_card() {
    let mut game = runner_turn(&["hedge_fund"], &["eye_for_an_eye", "eye_for_an_eye"]);
    let id = in_hand(&game, Side::Runner, "eye_for_an_eye");
    choose(&mut game, Choice::Play(id));
    until(&mut game, DecisionKind::TrashAccessed);
    let held = hand_size(&game, Side::Runner);
    let corp_held = hand_size(&game, Side::Corp);
    let decision = game.decision().expect("accessing").clone();
    let with = decision.options.iter();
    let mut with = with.filter(|choice| matches!(choice, Choice::TrashAccessedWith(_)));
    let with = *with.next().expect("the event trashes what it accesses");
    choose(&mut game, with);
    let cost = game.decision().expect("which card").options[0];
    let mut events = choose(&mut game, cost);
    assert_eq!(hand_size(&game, Side::Runner), held - 1);
    assert_eq!(hand_size(&game, Side::Corp), corp_held - 1);
    events.extend(through(&mut game, &[]));
    assert_eq!(accessed(&events), 1, "after the first");
    assert_eq!(tags(&game), 1);
    if let Some(again) = grip(&game).iter().position(|id| *id == "eye_for_an_eye") {
        let id = game.view(Side::Runner).own.hand[again].id;
        assert!(!offers(&game, Choice::Play(id)), "not while tagged");
    }
}

#[test]
fn privileged_access_swaps_the_breach_for_a_tag_and_a_resource() {
    let mut game = runner_turn(&[], &["privileged_access", "friend_of_a_friend"]);
    let friend = install(&mut game, "friend_of_a_friend", RIG);
    act(&mut game, friend);
    choose(&mut game, Choice::Option(0));
    let friend = game.view(Side::Runner).own.discard[0].id;
    let before = credits(&game, Side::Runner);
    let mut events = play(&mut game, "privileged_access");
    let back = Choice::Install {
        card: friend,
        at: RIG,
    };
    events.extend(through(&mut game, &[back]));
    assert_eq!(tags(&game), 1);
    let breached = |event: &Event| matches!(event, Event::Breached { .. });
    assert!(!events.iter().any(breached));
    assert_eq!(game.view(Side::Runner).rig.len(), 1);
    assert_eq!(credits(&game, Side::Runner), before - 1);
}

#[test]
fn sebastiao_brings_a_friend_when_tagged() {
    let me = "sebastiao_souza_pessoa_activist_organizer";
    let runner = ["eye_for_an_eye", "manuel_lattes_de_moura"];
    let mut game = table_for(CORP, &[], me, &runner);
    next_action(&mut game, Side::Runner);
    let manuel = in_hand(&game, Side::Runner, "manuel_lattes_de_moura");
    let before = credits(&game, Side::Runner);
    play(&mut game, "eye_for_an_eye");
    through(
        &mut game,
        &[Choice::Install {
            card: manuel,
            at: RIG,
        }],
    );
    assert_eq!(credits(&game, Side::Runner), before - 1, "Manuel was free");
    let rig = game.view(Side::Runner).rig;
    assert_eq!(rig.len(), 1);

    // The Corp has to trash a card from HQ to be rid of a connection.
    next_action(&mut game, Side::Corp);
    let manuel = rig[0].card.id;
    let held = hand_size(&game, Side::Corp);
    choose(&mut game, Choice::TrashResource(manuel));
    let card = game.decision().expect("which card").options[0];
    choose(&mut game, card);
    assert!(installed(&game, manuel).is_none());
    assert_eq!(hand_size(&game, Side::Corp), held - 1);
}

#[test]
fn manuel_sees_more_while_the_runner_is_tagged() {
    let runner = ["manuel_lattes_de_moura", "eye_for_an_eye"];
    let mut game = runner_turn(&["hedge_fund", "hedge_fund"], &runner);
    install(&mut game, "manuel_lattes_de_moura", RIG);
    let events = run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!(accessed(&events), 1);
    get_tagged(&mut game);
    let events = run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!(accessed(&events), 2);
}

#[test]
fn amanuensis_turns_removed_tags_into_cards() {
    let mut game = runner_turn(&[], &["amanuensis", "eye_for_an_eye"]);
    let console = install(&mut game, "amanuensis", RIG);
    get_tagged(&mut game);
    another_turn(&mut game);
    assert_eq!(on_card(&game, console, Counter::Power), 1);
    let held = hand_size(&game, Side::Runner);
    choose(&mut game, Choice::RemoveTag);
    choose(&mut game, Choice::Trigger(console));
    assert_eq!(hand_size(&game, Side::Runner), held + 2);
    assert_eq!(on_card(&game, console, Counter::Power), 0);
}

#[test]
fn the_wizards_chest_opens_after_a_run_on_each_central() {
    let mut game = runner_turn(&[], &["the_wizards_chest", "lobisomem"]);
    let chest = install(&mut game, "the_wizards_chest", RIG);
    for server in CENTRALS {
        assert_eq!(paid(&game, chest), None);
        run(&mut game, server);
        while game.view(Side::Runner).run.is_some() {
            let least = game.decision().expect("running").options[0];
            choose(&mut game, least);
        }
    }
    // The last click is gone, but there is still a window.
    let open = paid(&game, chest).expect("it opens");
    choose(&mut game, open);
    let before = credits(&game, Side::Runner);
    let events = choose(&mut game, Choice::Option(1));
    let shown = events.iter().find_map(|event| match event {
        Event::Revealed { cards, .. } => Some(cards.len()),
        _ => None,
    });
    assert!(shown.is_some_and(|cards| cards >= 2));
    let decision = game.decision().expect("one of two").clone();
    assert_eq!(decision.kind, DecisionKind::Install);
    assert_eq!(decision.options.len(), 3, "two programs, or neither");
    choose(&mut game, decision.options[0]);
    assert_eq!(credits(&game, Side::Runner), before);
    let rig = game.view(Side::Runner).rig;
    assert_eq!(rig.len(), 1);
    assert_eq!(rig[0].card.known.expect("face up").def.id, "lobisomem");
}

#[test]
fn boi_tata_is_cheaper_after_trashing_your_own() {
    let (mut game, ice) = facing(
        "karuna",
        HQ,
        Deck::new(common::RUNNER)
            .with("boi_tata", 15)
            .with("coalescence", 15)
            .with("friend_of_a_friend", 15),
        &["boi_tata", "friend_of_a_friend"],
    );
    let friend = install(&mut game, "friend_of_a_friend", RIG);
    act(&mut game, friend);
    choose(&mut game, Choice::Option(1));
    let boi = install(&mut game, "boi_tata", RIG);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    let before = credits(&game, Side::Runner);
    let boost = paid(&game, boi).expect("it can get stronger");
    choose(&mut game, boost);
    assert_eq!(credits(&game, Side::Runner), before - 2);
    assert_eq!(strength(&game, boi), Some(4));
}

#[test]
fn heliamphora_eats_a_card_from_archives() {
    let mut game = runner_turn(&[], &["heliamphora"]);
    let plant = install(&mut game, "heliamphora", RIG);
    next_action(&mut game, Side::Corp);
    play(&mut game, "hedge_fund");
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Archives);
    until(&mut game, DecisionKind::Access);
    let decision = game.decision().expect("accessing").clone();
    let host = decision.options.iter().copied();
    let mut host = host.filter(|c| matches!(c, Choice::HostInstead { on, .. } if *on == plant));
    let there = game.view(Side::Corp).own.discard.len();
    let mut events = choose(&mut game, host.next().expect("it can be hosted"));
    events.extend(through(&mut game, &[]));
    assert_eq!(accessed(&events), there - 1);
    let hosted = game.view(Side::Runner).hosted;
    assert_eq!(hosted.len(), 1);
    assert_eq!(hosted[0].on, plant);

    next_action(&mut game, Side::Corp);
    let held = hand_size(&game, Side::Corp);
    choose(&mut game, Choice::Purge);
    assert!(installed(&game, plant).is_none());
    assert_eq!(hand_size(&game, Side::Corp), held - 2);
}

#[test]
fn arruaceiras_crew_weakens_ice_and_smashes_it() {
    let runner = Deck::new(common::RUNNER).with("arruaceiras_crew", 30);
    let needed = ["arruaceiras_crew"];
    let (mut game, ice) = facing("tithe", HQ, runner, &needed);
    let crew = install(&mut game, "arruaceiras_crew", RIG);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    let weaken = paid(&game, crew).expect("it takes a tag");
    choose(&mut game, weaken);
    assert_eq!(tags(&game), 1);
    assert_eq!(strength(&game, ice), Some(0));
    let smash = paid(&game, crew).expect("the ice is weak enough");
    choose(&mut game, smash);
    assert!(installed(&game, ice).is_none());
    assert!(installed(&game, crew).is_none());
    through(&mut game, &[]);
}

#[test]
fn friend_of_a_friend_pays_more_to_the_clean() {
    let mut game = runner_turn(&[], &["friend_of_a_friend", "friend_of_a_friend"]);
    let friend = install(&mut game, "friend_of_a_friend", RIG);
    let before = credits(&game, Side::Runner);
    act(&mut game, friend);
    choose(&mut game, Choice::Option(1));
    assert_eq!(credits(&game, Side::Runner), before + 9);
    assert_eq!(tags(&game), 1);
    let friend = install(&mut game, "friend_of_a_friend", RIG);
    let before = credits(&game, Side::Runner);
    act(&mut game, friend);
    assert_eq!(credits(&game, Side::Runner), before + 5, "the only option");
    assert_eq!(tags(&game), 0);
}

#[test]
fn meeting_of_minds_finds_a_friend_and_is_paid_for_showing_them() {
    let mut game = runner_turn(&[], &["meeting_of_minds", "friend_of_a_friend"]);
    let before = credits(&game, Side::Runner);
    play(&mut game, "meeting_of_minds");
    choose(&mut game, Choice::Option(0));
    let found = game.decision().expect("searching").options[0];
    choose(&mut game, found);
    let shown = grip(&game)
        .iter()
        .filter(|id| **id == "friend_of_a_friend")
        .count();
    assert!(shown >= 2);
    while let Some(decision) = game.decision()
        && decision.kind == DecisionKind::Target
    {
        let next = decision.options[0];
        choose(&mut game, next);
    }
    let gained = u32::try_from(shown).expect("few");
    assert_eq!(credits(&game, Side::Runner), before - 4 + gained);
}

#[test]
fn window_of_opportunity_derezzes_ice_until_the_run_is_over() {
    let runner = Deck::new(common::RUNNER).with("window_of_opportunity", 30);
    let (mut game, ice) = facing("palisade", HQ, runner, &["window_of_opportunity"]);
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(ice)]);
    through(&mut game, &[]);
    assert!(installed(&game, ice).expect("there").faceup);
    let corp = credits(&game, Side::Corp);
    play(&mut game, "window_of_opportunity");
    go_on(&mut game, &[Choice::Run(ServerId::Hq), Choice::Target(ice)]);
    assert!(!installed(&game, ice).expect("there").faceup);
    through(&mut game, &[]);
    assert!(installed(&game, ice).expect("there").faceup, "for nothing");
    assert_eq!(credits(&game, Side::Corp), corp);
}

#[test]
fn alarm_clock_starts_the_day_with_a_run() {
    let runner = Deck::new(common::RUNNER).with("alarm_clock", 30);
    let (mut game, ice) = facing("palisade", HQ, runner, &["alarm_clock"]);
    let clock = install(&mut game, "alarm_clock", RIG);
    next_action(&mut game, Side::Corp);
    while !offers(&game, Choice::Trigger(clock)) {
        let least = game.decision().expect("the game goes on").options[0];
        choose(&mut game, least);
    }
    choose(&mut game, Choice::Trigger(clock));
    go_on(&mut game, &[Choice::Rez(ice)]);
    let mut events = Vec::new();
    while !offers(&game, Choice::Option(0)) {
        events.extend(choose(&mut game, Choice::Pass));
    }
    assert_eq!(game.decision().expect("asked").side, Side::Runner);
    events.extend(choose(&mut game, Choice::Option(0)));
    events.extend(through(&mut game, &[]));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::IceBypassed { .. }))
    );
    assert_eq!(accessed(&events), 1);
    next_action(&mut game, Side::Runner);
    assert_eq!(clicks(&game), 2);
}

#[test]
fn three_assassinations_win_the_game() {
    let mut game = started(corp_deck("hedge_fund", 45), runner_deck("jeitinho", 45));
    next_action(&mut game, Side::Runner);
    for turn in 1..=3 {
        let tool = install(&mut game, "jeitinho", RIG);
        for server in CENTRALS {
            run_through(&mut game, server, &[]);
        }
        while !offers(&game, Choice::Trigger(tool)) {
            let least = game.decision().expect("the turn ends").options[0];
            choose(&mut game, least);
        }
        choose(&mut game, Choice::Trigger(tool));
        if turn < 3 {
            assert!(game.outcome().is_none());
            let scored = game.view(Side::Runner).own;
            assert_eq!(scored.score_area.len(), turn);
            next_action(&mut game, Side::Runner);
        }
    }
    let outcome = game.outcome().expect("the Runner wins");
    assert_eq!(outcome.winner, Side::Runner);
    assert_eq!(outcome.reason, WinReason::Assassinations);
}

#[test]
fn cupellation_takes_a_card_and_burns_it_for_more() {
    let mut game = runner_turn(&["nico_campaign"], &["cupellation"]);
    let cup = install(&mut game, "cupellation", RIG);
    while game.view(Side::Runner).hosted.is_empty() {
        if clicks(&game) == 0 {
            another_turn(&mut game);
        }
        run_through(&mut game, ServerId::Rd, &[Choice::TrashAccessedWith(cup)]);
    }
    let hosted = game.view(Side::Corp).hosted;
    assert_eq!((hosted.len(), hosted[0].on), (1, cup));
    if clicks(&game) == 0 {
        another_turn(&mut game);
    }
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Trigger(cup)]);
    assert_eq!(accessed(&events), 3);
    assert!(installed(&game, cup).is_none());
}

#[test]
fn malandragem_slips_past_small_ice_once_a_turn() {
    let runner = Deck::new(common::RUNNER)
        .with("malandragem", 20)
        .with("sure_gamble", 20);
    let (mut game, ice) = facing("tithe", HQ, runner, &["malandragem"]);
    let trick = install(&mut game, "malandragem", RIG);
    assert_eq!(on_card(&game, trick, Counter::Power), 2);
    let choices = [Choice::Rez(ice), Choice::Trigger(trick)];
    let events = run_through(&mut game, ServerId::Hq, &choices);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::IceBypassed { .. }))
    );
    let events = run_through(&mut game, ServerId::Hq, &choices);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::IceBypassed { .. }))
    );
    another_turn(&mut game);
    run_through(&mut game, ServerId::Hq, &choices);
    assert!(installed(&game, trick).is_none());
    let own = game.view(Side::Runner).own;
    assert_eq!(ids(&own.removed), ["malandragem"], "not trashed");
}

#[test]
fn physarum_entangler_pays_per_subroutine() {
    let runner = Deck::new(common::RUNNER).with("physarum_entangler", 30);
    let (mut game, ice) = facing("tithe", HQ, runner, &["physarum_entangler"]);
    let slime = install(&mut game, "physarum_entangler", Destination::On(ice));
    let before = credits(&game, Side::Runner);
    let choices = [Choice::Rez(ice), Choice::Trigger(slime)];
    let events = run_through(&mut game, ServerId::Hq, &choices);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::IceBypassed { .. }))
    );
    assert_eq!(credits(&game, Side::Runner), before - 2);
    next_action(&mut game, Side::Corp);
    choose(&mut game, Choice::Purge);
    assert!(installed(&game, slime).is_none());
}

#[test]
fn amelia_earhart_counts_big_heists() {
    let runner = ["amelia_earhart", "eye_for_an_eye", "manuel_lattes_de_moura"];
    let mut game = runner_turn(&["hedge_fund", "hedge_fund", "hedge_fund"], &runner);
    let amelia = install(&mut game, "amelia_earhart", RIG);
    install(&mut game, "manuel_lattes_de_moura", RIG);
    run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!(on_card(&game, amelia, Counter::Power), 0);
    let events = play(&mut game, "eye_for_an_eye");
    let more = through(&mut game, &[]);
    assert_eq!(accessed(&events) + accessed(&more), 3);
    assert_eq!(on_card(&game, amelia, Counter::Power), 1);
}

#[test]
fn juli_repays_the_first_click_spent_on_a_resource() {
    let mut game = runner_turn(&[], &["juli_moreira_lee", "friend_of_a_friend"]);
    let juli = install(&mut game, "juli_moreira_lee", RIG);
    let friend = install(&mut game, "friend_of_a_friend", RIG);
    assert_eq!(clicks(&game), 2);
    act(&mut game, friend);
    go_on(&mut game, &[Choice::Option(1)]);
    assert_eq!(clicks(&game), 2);
    assert_eq!(on_card(&game, juli, Counter::Power), 3);
}

#[test]
fn burner_puts_two_cards_from_hq_back() {
    let mut game = runner_turn(&["hedge_fund", "hedge_fund"], &["burner"]);
    let held = hand_size(&game, Side::Corp);
    let deck = game.view(Side::Corp).own.deck_size;
    let mut events = play(&mut game, "burner");
    events.extend(through(&mut game, &[]));
    assert_eq!(accessed(&events), 0);
    let shown = events.iter().find_map(|event| match event {
        Event::Revealed { cards, .. } => Some(cards.len()),
        _ => None,
    });
    assert_eq!(shown, Some(3));
    assert_eq!(hand_size(&game, Side::Corp), held - 2);
    assert_eq!(game.view(Side::Corp).own.deck_size, deck + 2);
}

#[test]
fn spree_moves_a_trojan_onto_the_ice_ahead() {
    let runner = Deck::new(common::RUNNER)
        .with("spree", 15)
        .with("physarum_entangler", 15);
    let needed = ["spree", "physarum_entangler", "tithe"];
    let (mut game, first) = facing("tithe", RD, runner, &needed);
    next_action(&mut game, Side::Corp);
    let second = install(&mut game, "tithe", HQ);
    next_action(&mut game, Side::Runner);
    let slime = install(&mut game, "physarum_entangler", Destination::On(second));
    let spree = in_hand(&game, Side::Runner, "spree");
    choose(&mut game, Choice::Play(spree));
    go_on(&mut game, &[Choice::Run(ServerId::Rd)]);
    let played = game.view(Side::Runner).play_area[0].card.id;
    while paid(&game, played).is_none() {
        choose(&mut game, Choice::Pass);
    }
    let hop = paid(&game, played).expect("offered");
    choose(&mut game, hop);
    go_on(&mut game, &[Choice::Target(slime), Choice::Target(first)]);
    assert_eq!(installed(&game, slime).expect("there").host, Some(first));
    through(&mut game, &[]);
}

#[test]
fn trick_shot_funds_two_runs() {
    let mut game = runner_turn(&["nico_campaign"], &["trick_shot"]);
    next_action(&mut game, Side::Corp);
    install(&mut game, "nico_campaign", NEW);
    next_action(&mut game, Side::Runner);
    let mut events = play(&mut game, "trick_shot");
    while !matches!(
        game.decision().map(|d| d.kind),
        Some(DecisionKind::Server | DecisionKind::Action)
    ) {
        let decision = game.decision().expect("running").clone();
        let least = [Choice::Continue, Choice::Pass];
        let choice = least.into_iter().find(|c| decision.options.contains(c));
        events.extend(choose(&mut game, choice.unwrap_or(decision.options[0])));
    }
    assert_eq!(accessed(&events), 2);
    let on_event = game.view(Side::Runner).play_area[0].counters[Counter::Credit];
    assert_eq!(on_event, 6);
    let before = credits(&game, Side::Runner);
    let mut more = go_on(&mut game, &[Choice::Run(ServerId::Remote(1))]);
    more.extend(through(&mut game, &[Choice::TrashAccessed]));
    assert_eq!(accessed(&more), 1);
    assert_eq!(credits(&game, Side::Runner), before, "the event paid");
}

#[test]
fn cataloguer_arranges_or_breaches_rd() {
    let mut game = runner_turn(&[], &["cataloguer"]);
    let list = install(&mut game, "cataloguer", RIG);
    assert!(!can_act(&game, list));
    let events = run_through(&mut game, ServerId::Rd, &[Choice::Trigger(list)]);
    assert_eq!(accessed(&events), 0);
    let looked = events.iter().find_map(|event| match event {
        Event::LookedAt { cards, .. } => Some(cards.clone()),
        _ => None,
    });
    assert!(matches!(looked, Some(Cards::Known(cards)) if cards.len() == 4));
    assert_eq!(on_card(&game, list, Counter::Power), 1);
    let mut events = act(&mut game, list);
    events.extend(through(&mut game, &[]));
    assert_eq!(accessed(&events), 1);
    assert!(game.view(Side::Runner).run.is_none());
    assert!(installed(&game, list).is_none(), "it is empty");
}

#[test]
fn coalescence_pays_on_your_own_turn() {
    let mut game = runner_turn(&[], &["coalescence"]);
    let crystal = install(&mut game, "coalescence", RIG);
    let before = credits(&game, Side::Runner);
    let pay = paid(&game, crystal).expect("a window");
    choose(&mut game, pay);
    assert_eq!(credits(&game, Side::Runner), before + 2);
    while game.view(Side::Runner).active == Side::Runner {
        let least = game.decision().expect("the turn goes on").options[0];
        choose(&mut game, least);
    }
    for _ in 0..10 {
        assert_eq!(paid(&game, crystal), None);
        let least = game.decision().expect("the turn goes on").options[0];
        choose(&mut game, least);
        if game.view(Side::Runner).active == Side::Runner {
            break;
        }
    }
}

#[test]
fn lobisomem_opens_gates_to_break_walls() {
    let runner = Deck::new(common::RUNNER)
        .with("lobisomem", 10)
        .with("sure_gamble", 40);
    let (mut game, ice) = facing("whitespace", HQ, runner, &["lobisomem", "sure_gamble"]);
    play(&mut game, "sure_gamble");
    let wolf = install(&mut game, "lobisomem", RIG);
    assert_eq!(on_card(&game, wolf, Counter::Power), 1);
    choose(&mut game, Choice::GainCredit);
    another_turn(&mut game);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    while let Some(ability) = paid(&game, wolf) {
        choose(&mut game, ability);
        while let Some(Choice::Break(_)) = game.decision().map(|d| d.options[0]) {
            let first = game.decision().expect("breaking").options[0];
            choose(&mut game, first);
        }
        let run = game.view(Side::Runner).run.expect("running");
        if run.encounter.is_none_or(|e| e.broken.iter().all(|b| *b)) {
            break;
        }
    }
    assert_eq!(on_card(&game, wolf, Counter::Power), 2);
    through(&mut game, &[]);
}

#[test]
fn muse_brings_a_program_with_her() {
    let mut game = runner_turn(&[], &["muse", "coalescence"]);
    let before = credits(&game, Side::Runner);
    let held = hand_size(&game, Side::Runner);
    let muse = install(&mut game, "muse", RIG);
    let decision = game.decision().expect("one more").clone();
    let on_muse = |choice: &&Choice| matches!(choice, Choice::Install { at, .. } if *at == Destination::On(muse));
    assert!(decision.options.iter().filter(on_muse).count() > 1);
    // The last ones are in the grip, the first in the stack.
    let choice = *decision.options.iter().find(on_muse).expect("offered");
    let events = choose(&mut game, choice);
    assert!(events.iter().any(|e| matches!(e, Event::Shuffled { .. })));
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(hand_size(&game, Side::Runner), held - 1);
    let rig = game.view(Side::Runner).rig;
    let guest = rig.iter().find(|card| card.host == Some(muse));
    assert!(guest.is_some());
    assert_eq!(credits(&game, Side::Runner), before - 4);
}

/// Trashing Muse takes the icebreaker on her too, and Principia costs less for
/// each icebreaker.
#[test]
fn what_is_on_a_trashed_program_no_longer_makes_others_cheaper() {
    let needed = ["muse", "marjanah", "marjanah", "echelon", "principia"];
    let mut game = runner_turn(&[], &needed);
    let muse = install(&mut game, "muse", RIG);
    let is_guest = |choice: &&Choice| {
        matches!(choice, Choice::Install { card, at } if *at == Destination::On(muse)
            && in_hand(&game, Side::Runner, "marjanah") == *card)
    };
    let guest = game.decision().expect("one more").options.iter();
    let guest = *guest.clone().find(is_guest).expect("offered");
    choose(&mut game, guest);
    go_on(&mut game, &[Choice::Done]);
    install(&mut game, "marjanah", RIG);
    go_on(&mut game, &[Choice::Done]);
    install(&mut game, "echelon", RIG);
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(credits(&game, Side::Runner), 0);
    choose(&mut game, Choice::GainCredit);
    another_turn(&mut game);
    // Any other program would do, but every one costs an icebreaker.
    let card = in_hand(&game, Side::Runner, "principia");
    let principia = Choice::Install { card, at: RIG };
    assert!(!offers(&game, principia), "for 1 credit");
    choose(&mut game, Choice::GainCredit);
    choose(&mut game, principia);
    choose(&mut game, Choice::Trash(muse));
    assert_eq!(credits(&game, Side::Runner), 0);
}

#[test]
fn pretty_mary_adds_to_a_deep_dig() {
    let runner = [
        "pretty_mary_da_silva",
        "manuel_lattes_de_moura",
        "eye_for_an_eye",
    ];
    let mut game = runner_turn(&[], &runner);
    let mary = install(&mut game, "pretty_mary_da_silva", RIG);
    let events = run_through(&mut game, ServerId::Rd, &[Choice::Trigger(mary)]);
    assert_eq!(accessed(&events), 1, "a single card is not enough");
    install(&mut game, "manuel_lattes_de_moura", RIG);
    get_tagged(&mut game);
    another_turn(&mut game);
    let events = run_through(&mut game, ServerId::Rd, &[Choice::Trigger(mary)]);
    assert_eq!(accessed(&events), 3, "Manuel goes first, then Mary counts");
}

#[test]
fn ashen_epilogue_starts_over() {
    let mut game = runner_turn(&[], &["ashen_epilogue"]);
    play(&mut game, "ashen_epilogue");
    let own = game.view(Side::Runner).own;
    assert_eq!(own.hand.len(), 5);
    assert!(own.discard.is_empty());
    assert_eq!(own.removed.len(), 6);
}

#[test]
fn valentina_is_paid_when_tags_go() {
    let mut game = runner_turn(&[], &["valentina_ferreira_carvalho", "eye_for_an_eye"]);
    install(&mut game, "valentina_ferreira_carvalho", RIG);
    assert_eq!(kind(&game), Some(DecisionKind::Action), "no threat yet");
    get_tagged(&mut game);
    let before = credits(&game, Side::Runner);
    choose(&mut game, Choice::RemoveTag);
    assert_eq!(credits(&game, Side::Runner), before - 2 + 1);
}

/// Takes the first of these choices that is offered.
fn go_on_once(game: &mut Game, choices: &[Choice]) {
    let choice = choices.iter().find(|choice| offers(game, **choice));
    choose(game, *choice.expect("one of them is offered"));
}

#[test]
fn pressure_spike_surges_once_a_run_under_threat() {
    let spire = "the_basalt_spire";
    for threat in [false, true] {
        let mut game = table(
            &["palisade", spire, spire],
            &["pressure_spike", "sure_gamble"],
        );
        let ice = install(&mut game, "palisade", HQ);
        if threat {
            for _ in 0..2 {
                common::score_one(&mut game, spire, 5);
                next_action(&mut game, Side::Runner);
                next_action(&mut game, Side::Corp);
            }
        }
        next_action(&mut game, Side::Runner);
        play(&mut game, "sure_gamble");
        let spike = install(&mut game, "pressure_spike", RIG);
        let boost = |ability| Choice::UsePaid {
            card: spike,
            ability,
        };
        for _ in 0..2 {
            run(&mut game, ServerId::Hq);
            while !offers(&game, boost(1)) {
                go_on_once(
                    &mut game,
                    &[Choice::Rez(ice), Choice::Continue, Choice::Pass],
                );
            }
            assert_eq!(offers(&game, boost(2)), threat);
            assert!(!offers(&game, boost(0)), "too weak to break it");
            if threat {
                choose(&mut game, boost(2));
                assert_eq!(installed(&game, spike).expect("there").strength, Some(10));
                until(&mut game, DecisionKind::Window);
                assert!(!offers(&game, boost(2)), "once a run");
            } else {
                choose(&mut game, boost(1));
                assert_eq!(installed(&game, spike).expect("there").strength, Some(4));
            }
            until(&mut game, DecisionKind::Window);
            choose(&mut game, boost(0));
            through(&mut game, &[Choice::Break(0)]);
            another_turn(&mut game);
        }
    }
}
