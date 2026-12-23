//! The Corp's cards in Rebellion Without Rehearsal, apart from its ice.

mod common;

use common::{
    HQ, RIG, RUNNER, advance, choose, corp_deck, credits, face, go_on, hand_size, in_hand, install,
    installed, kind, next_action, next_turn, offers, on_card, on_other, paid, play, quietly,
    ready_to_act, rez, run, run_through, runner_deck, score, score_one, skip_to, started_with,
    table, table_for, take_trigger, through,
};
use icebreach_engine::{
    Card, Choice, Cost, Counter, DamageKind, DecisionKind, Destination, Event, Game, ObjectId,
    ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;

fn clicks(game: &Game, side: Side) -> u32 {
    game.view(side).own.clicks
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

fn deck_size(game: &Game, side: Side) -> usize {
    game.view(side).own.deck_size
}

/// The cards someone revealed, in the order of their reveals.
fn revealed(events: &[Event]) -> Vec<usize> {
    let shown = events.iter().filter_map(|event| match event {
        Event::Revealed { cards, .. } => Some(cards.len()),
        _ => None,
    });
    shown.collect()
}

/// The Corp's turn, with 3 points and mostly these cards.
fn threatened(cards: &[&str]) -> Game {
    let deck = corp_deck("the_basalt_spire", 20);
    let deck = cards.iter().fold(deck, |deck, card| deck.with(*card, 30));
    let runner = runner_deck("sure_gamble", 45);
    let mut game = started_with(deck, runner, &["the_basalt_spire"]);
    score_one(&mut game, "the_basalt_spire", 5);
    while credits(&game, Side::Corp) < 4 {
        next_turn(&mut game);
    }
    game
}

/// Has the Runner trash a card in the remote, and comes back to the Corp.
fn get_robbed(game: &mut Game) {
    install(game, "charlotte_cacador", NEW);
    next_action(game, Side::Runner);
    let servers = game.view(Side::Runner).servers;
    let remote = servers.last().expect("the newest").id;
    run_through(game, remote, &[Choice::TrashAccessed]);
    next_action(game, Side::Corp);
}

/// Waits for this card to offer something, and takes it.
fn trigger(game: &mut Game, card: ObjectId) -> Vec<Event> {
    while !offers(game, Choice::Trigger(card)) {
        let least = game.decision().expect("the game goes on").options[0];
        choose(game, least);
    }
    choose(game, Choice::Trigger(card))
}

#[test]
fn active_policing_follows_a_robbery_and_ends_the_action_phase() {
    let mut game = table(&["active_policing", "charlotte_cacador"], &[]);
    let card = in_hand(&game, Side::Corp, "active_policing");
    assert!(!offers(&game, Choice::Play(card)));
    get_robbed(&mut game);
    play(&mut game, "active_policing");
    through(&mut game, &[]);
    assert_eq!(clicks(&game, Side::Corp), 0);
    next_action(&mut game, Side::Runner);
    assert_eq!(clicks(&game, Side::Runner), 3);
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    assert_eq!(clicks(&game, Side::Runner), 4);
}

#[test]
fn bring_them_home_puts_two_cards_back() {
    let mut game = table(&["bring_them_home", "charlotte_cacador"], &["burner"]);
    get_robbed(&mut game);
    let held = hand_size(&game, Side::Runner);
    let deck = deck_size(&game, Side::Runner);
    let events = play(&mut game, "bring_them_home");
    assert_eq!(revealed(&events), [2]);
    assert_eq!(hand_size(&game, Side::Runner), held - 2);
    assert_eq!(deck_size(&game, Side::Runner), deck + 2);
}

#[test]
fn bring_them_home_takes_a_third_under_threat() {
    let mut game = threatened(&["bring_them_home", "charlotte_cacador", "charlotte_cacador"]);
    get_robbed(&mut game);
    let before = credits(&game, Side::Corp);
    let mut events = play(&mut game, "bring_them_home");
    events.extend(go_on(&mut game, &[Choice::Option(0)]));
    assert_eq!(revealed(&events), [2, 1]);
    assert_eq!(credits(&game, Side::Corp), before - 2);
}

#[test]
fn business_as_usual_advances_two_or_cleans_one() {
    let mut game = table(&["business_as_usual", "logjam", "charlotte_cacador"], &[]);
    let ice = install(&mut game, "logjam", HQ);
    let clone = install(&mut game, "charlotte_cacador", NEW);
    play(&mut game, "business_as_usual");
    // Nothing has virus counters, but the Corp may still say so.
    go_on(&mut game, &[Choice::Option(0)]);
    go_on(&mut game, &[Choice::Target(ice), Choice::Target(clone)]);
    assert_eq!(on_card(&game, ice, Counter::Advancement), 1);
    assert_eq!(on_card(&game, clone, Counter::Advancement), 1);
}

#[test]
fn corporate_hospitality_gains_draws_and_recovers() {
    let mut game = table(&["corporate_hospitality", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let (before, held) = (credits(&game, Side::Corp), hand_size(&game, Side::Corp));
    play(&mut game, "corporate_hospitality");
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Corp), before + 2);
    assert_eq!(hand_size(&game, Side::Corp), held - 1 + 2 + 1);
}

#[test]
fn sudden_commandment_plays_another_operation() {
    let mut game = table(&["sudden_commandment", "business_as_usual"], &[]);
    let before = clicks(&game, Side::Corp);
    play(&mut game, "sudden_commandment");
    let other = in_hand(&game, Side::Corp, "business_as_usual");
    choose(&mut game, Choice::Play(other));
    assert_eq!(clicks(&game, Side::Corp), before - 1);

    let mut game = table(&["sudden_commandment", "hedge_fund"], &[]);
    let before = credits(&game, Side::Corp);
    let fund = in_hand(&game, Side::Corp, "hedge_fund");
    play(&mut game, "sudden_commandment");
    assert!(!offers(&game, Choice::Play(fund)), "it costs 5");
    go_on(&mut game, &[Choice::Pass]);
    choose(&mut game, Choice::GainCredit);
    assert_eq!(credits(&game, Side::Corp), before);
}

#[test]
fn sudden_commandment_can_give_its_click_back_under_threat() {
    let mut game = threatened(&["sudden_commandment"]);
    let before = clicks(&game, Side::Corp);
    play(&mut game, "sudden_commandment");
    go_on(&mut game, &[Choice::Pass]);
    choose(&mut game, Choice::Option(0));
    assert_eq!(clicks(&game, Side::Corp), before);
}

#[test]
fn charlotte_cashes_in_her_advancements() {
    let mut game = table(&["charlotte_cacador", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let clone = install(&mut game, "charlotte_cacador", NEW);
    advance(&mut game, clone, 1);
    rez(&mut game, clone);
    trigger(&mut game, clone);
    assert_eq!(on_card(&game, clone, Counter::Advancement), 0);
    ready_to_act(&mut game);
    assert_eq!(paid(&game, clone), None);
    choose(&mut game, Choice::Advance(clone));
    let before = credits(&game, Side::Corp);
    let sell = paid(&game, clone).expect("a window");
    choose(&mut game, sell);
    assert_eq!(credits(&game, Side::Corp), before + 3);
    assert!(installed(&game, clone).is_none());
}

#[test]
fn cohort_guidance_program_trashes_or_turns_up() {
    for option in [0, 1] {
        let mut game = table(&["cohort_guidance_program", "nico_campaign"], &[]);
        let clone = install(&mut game, "cohort_guidance_program", NEW);
        let nico = install(&mut game, "nico_campaign", NEW);
        next_action(&mut game, Side::Runner);
        rez(&mut game, clone);
        // With nothing face down in Archives there is only one option.
        quietly(&mut game, Side::Corp);
        for _ in 0..3 {
            ready_to_act(&mut game);
            choose(&mut game, Choice::Draw);
        }
        trigger(&mut game, clone);
        choose(&mut game, Choice::Option(option));
        let before = credits(&game, Side::Corp);
        if option == 0 {
            let card = game.decision().expect("which").options[0];
            choose(&mut game, card);
            assert_eq!(credits(&game, Side::Corp), before + 2);
        } else {
            while !offers(&game, Choice::Target(nico)) {
                let card = game.decision().expect("which").options[0];
                choose(&mut game, card);
            }
            choose(&mut game, Choice::Target(nico));
            assert_eq!(on_card(&game, nico, Counter::Advancement), 1);
        }
    }
}

#[test]
fn hearts_and_minds_moves_and_adds_advancements() {
    let corp = ["hearts_and_minds", "logjam", "charlotte_cacador"];
    let mut game = table(&corp, &[]);
    let politics = install(&mut game, "hearts_and_minds", NEW);
    let clone = install(&mut game, "charlotte_cacador", NEW);
    ready_to_act(&mut game);
    choose(&mut game, Choice::Advance(clone));
    next_action(&mut game, Side::Runner);
    rez(&mut game, politics);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    let ice = install(&mut game, "logjam", HQ);
    next_action(&mut game, Side::Runner);
    let moves = [Choice::Target(clone), Choice::Target(ice)];
    while !offers(&game, moves[0]) {
        let least = game.decision().expect("the game goes on").options[0];
        choose(&mut game, least);
    }
    // The first turn's counter is on Charlotte, plus one placed there since.
    let there = on_card(&game, clone, Counter::Advancement);
    let on_ice = on_card(&game, ice, Counter::Advancement);
    choose(&mut game, moves[0]);
    go_on(&mut game, &[Choice::Done]);
    go_on(&mut game, &[moves[1]]);
    assert!(on_card(&game, clone, Counter::Advancement) < there);
    assert!(on_card(&game, ice, Counter::Advancement) > on_ice);
}

#[test]
fn jk_dumont_banks_credits_and_goes_back_to_hq() {
    let mut game = table(&["janaina_jk_dumont_kindelan"], &[]);
    let jk = install(&mut game, "janaina_jk_dumont_kindelan", NEW);
    rez(&mut game, jk);
    next_turn(&mut game);
    ready_to_act(&mut game);
    let banked = on_card(&game, jk, Counter::Credit);
    assert!(banked >= 3);
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Use(jk));
    assert_eq!(credits(&game, Side::Corp), before + banked);
    assert!(hand(&game).contains(&"janaina_jk_dumont_kindelan"));
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    choose(&mut game, Choice::Pass);
}

#[test]
fn the_powers_that_be_reward_a_score() {
    let mut game = table(&["the_powers_that_be", "the_basalt_spire", "karuna"], &[]);
    let powers = install(&mut game, "the_powers_that_be", NEW);
    rez(&mut game, powers);
    let agenda = install(&mut game, "the_basalt_spire", NEW);
    advance(&mut game, agenda, 5);
    score(&mut game, agenda);
    skip_to(&mut game, DecisionKind::Install);
    let decision = game.decision().expect("a free install").clone();
    assert!(decision.options.contains(&Choice::Pass));
}

#[test]
fn warm_reception_installs_and_trades_places() {
    let mut game = table(
        &["warm_reception", "the_basalt_spire", "nico_campaign"],
        &[],
    );
    let lounge = install(&mut game, "warm_reception", NEW);
    let nico = install(&mut game, "nico_campaign", NEW);
    next_action(&mut game, Side::Runner);
    rez(&mut game, lounge);
    rez(&mut game, nico);
    next_action(&mut game, Side::Runner);
    skip_to(&mut game, DecisionKind::Install);
    let agenda = in_hand(&game, Side::Corp, "the_basalt_spire");
    let at = NEW;
    choose(&mut game, Choice::Install { card: agenda, at });
    // No ice protects it, so it can fold to turn Nico over.
    skip_to(&mut game, DecisionKind::Option);
    choose(&mut game, Choice::Option(0));
    go_on(&mut game, &[Choice::Target(nico)]);
    assert!(!faceup(&game, lounge));
    assert!(!faceup(&game, nico));
}

#[test]
fn a_card_from_warm_reception_cannot_be_scored_at_once() {
    let mut game = table(
        &[
            "warm_reception",
            "stoke_the_embers",
            "hedge_fund",
            "hedge_fund",
        ],
        &[],
    );
    play(&mut game, "hedge_fund");
    let lounge = install(&mut game, "warm_reception", NEW);
    rez(&mut game, lounge);
    skip_to(&mut game, DecisionKind::Install);
    let card = in_hand(&game, Side::Corp, "stoke_the_embers");
    let events = choose(&mut game, Choice::Install { card, at: NEW });
    let agenda = events.iter().find_map(|event| match event {
        Event::Installed { card, .. } => Some(card.id),
        _ => None,
    });
    let agenda = agenda.expect("installed");
    for _ in 0..3 {
        ready_to_act(&mut game);
        if offers(&game, Choice::Advance(agenda)) {
            choose(&mut game, Choice::Advance(agenda));
        }
        assert!(!offers(&game, Choice::Score(agenda)));
    }
}

#[test]
fn working_prototype_counts_rezzes() {
    let mut game = table(
        &["working_prototype", "nico_campaign"],
        &["friend_of_a_friend"],
    );
    let machine = install(&mut game, "working_prototype", NEW);
    let nico = install(&mut game, "nico_campaign", NEW);
    rez(&mut game, machine);
    rez(&mut game, nico);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    assert_eq!(on_card(&game, machine, Counter::Power), 2);
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Use(machine));
    assert_eq!(credits(&game, Side::Corp), before + 3);
    assert_eq!(on_card(&game, machine, Counter::Power), 1);
}

#[test]
fn isaac_moves_at_the_end_of_the_turn_and_advances_ice() {
    let mut game = table(
        &["isaac_liberdade", "palisade", "hedge_fund"],
        &["coalescence"],
    );
    play(&mut game, "hedge_fund");
    let isaac = install(&mut game, "isaac_liberdade", HQ);
    let ice = install(&mut game, "palisade", RD);
    rez(&mut game, isaac);
    trigger(&mut game, isaac);
    let events = go_on(&mut game, &[Choice::Server(ServerId::Rd)]);
    assert!(!events.is_empty());
    go_on(&mut game, &[Choice::Trigger(isaac), Choice::Target(ice)]);
    assert_eq!(on_card(&game, ice, Counter::Advancement), 1);
    next_action(&mut game, Side::Runner);
    install(&mut game, "coalescence", RIG);
    face(&mut game, ServerId::Rd, ice);
    assert_eq!(strength(&game, ice), Some(4));
}

#[test]
fn the_holo_man_advances_faster_without_installs() {
    let mut game = table(&["the_holo_man", "palisade", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let man = install(&mut game, "the_holo_man", HQ);
    let ice = install(&mut game, "palisade", HQ);
    rez(&mut game, man);
    quietly(&mut game, Side::Runner);
    quietly(&mut game, Side::Corp);
    choose(&mut game, Choice::Use(man));
    go_on(&mut game, &[Choice::Target(ice)]);
    assert_eq!(on_card(&game, ice, Counter::Advancement), 3);
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Use(man)), "once per turn");
}

#[test]
fn brasilia_strengthens_ice_for_other_ice() {
    let corp = ["brasilia_government_grid", "palisade", "palisade"];
    let mut game = table(&corp, &["coalescence"]);
    let grid = install(&mut game, "brasilia_government_grid", HQ);
    let first = install(&mut game, "palisade", RD);
    let second = install(&mut game, "palisade", HQ);
    rez(&mut game, grid);
    next_action(&mut game, Side::Runner);
    install(&mut game, "coalescence", RIG);
    run_through(&mut game, ServerId::Rd, &[Choice::Rez(first)]);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    while !offers(&game, Choice::Trigger(grid)) {
        let wanted = [Choice::Rez(second), Choice::Continue, Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, choice.expect("nothing else to decide"));
    }
    choose(&mut game, Choice::Trigger(grid));
    go_on(&mut game, &[Choice::Target(first)]);
    assert!(!faceup(&game, first));
    assert_eq!(strength(&game, second), Some(5));
    through(&mut game, &[]);
    assert_eq!(strength(&game, second), Some(2));
}

#[test]
fn eminent_domain_installs_and_rezzes_from_hq() {
    let mut game = table(&["eminent_domain", "nico_campaign"], &[]);
    let before = credits(&game, Side::Corp);
    let card = in_hand(&game, Side::Corp, "eminent_domain");
    choose(&mut game, Choice::Use(card));
    let nico = in_hand(&game, Side::Corp, "nico_campaign");
    let events = choose(
        &mut game,
        Choice::Install {
            card: nico,
            at: NEW,
        },
    );
    let rezzed = |event: &Event| matches!(event, Event::Rezzed { .. });
    assert!(events.iter().any(rezzed));
    assert_eq!(credits(&game, Side::Corp), before - 1, "Nico costs 2");
}

#[test]
fn eminent_domain_fetches_a_card_from_rd_when_scored() {
    let mut game = table(&["eminent_domain", "seraph"], &[]);
    let agenda = install(&mut game, "eminent_domain", NEW);
    advance(&mut game, agenda, 3);
    let before = credits(&game, Side::Corp);
    score(&mut game, agenda);
    take_trigger(&mut game);
    let decision = game.decision().expect("searching R&D").clone();
    let deck: Vec<ObjectId> = game
        .view(Side::Corp)
        .own
        .searching
        .iter()
        .map(|card| card.id)
        .collect();
    let ice = decision.options.iter().copied().find(
        |choice| matches!(choice, Choice::Install { card, at } if *at == HQ && deck.contains(card)),
    );
    let events = choose(&mut game, ice.expect("ice in R&D"));
    let ids = events.iter().filter(|e| matches!(e, Event::Rezzed { .. }));
    assert_eq!(ids.count(), 1);
    assert!(events.iter().any(|e| matches!(e, Event::Shuffled { .. })));
    assert!(credits(&game, Side::Corp) >= before);
}

#[test]
fn kingmaking_draws_and_claims_a_small_agenda() {
    let mut game = table(&["kingmaking", "eminent_domain"], &[]);
    score_one(&mut game, "kingmaking", 4);
    let held = hand_size(&game, Side::Corp);
    choose(&mut game, Choice::Option(0));
    assert_eq!(hand_size(&game, Side::Corp), held + 3);
    let small = in_hand(&game, Side::Corp, "eminent_domain");
    go_on(&mut game, &[Choice::Target(small)]);
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(game.view(Side::Corp).own.points, 3);
}

#[test]
fn lightning_laboratory_lights_up_a_server() {
    let mut game = table(&["lightning_laboratory", "seraph", "hammer"], &[]);
    let outer = install(&mut game, "seraph", HQ);
    let lab = score_one(&mut game, "lightning_laboratory", 4);
    assert_eq!(on_other(&game, lab, Counter::Agenda), 1);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Trigger(lab));
    go_on(&mut game, &[Choice::Target(outer), Choice::Done]);
    assert!(faceup(&game, outer));
    assert_eq!(credits(&game, Side::Corp), before);
    through(&mut game, &[]);
    next_action(&mut game, Side::Corp);
    assert!(!faceup(&game, outer));
}

#[test]
fn see_how_they_run_plays_a_psi_game() {
    for (corp, runner, kind_of) in [(1, 1, DamageKind::Net), (2, 0, DamageKind::Core)] {
        let mut game = table(&["see_how_they_run", "hedge_fund"], &["burner"]);
        play(&mut game, "hedge_fund");
        let agenda = install(&mut game, "see_how_they_run", NEW);
        advance(&mut game, agenda, 4);
        score(&mut game, agenda);
        assert_eq!(game.view(Side::Runner).tags, 1);
        assert_eq!(kind(&game), Some(DecisionKind::Bid));
        assert_eq!(game.decision().expect("asked").side, Side::Corp);
        let (c, r) = (credits(&game, Side::Corp), credits(&game, Side::Runner));
        let first = choose(&mut game, Choice::Bid(corp));
        assert!(first.is_empty(), "the bid is secret");
        let events = choose(&mut game, Choice::Bid(runner));
        assert_eq!(common::damage(&events), Some((kind_of, 1)));
        assert_eq!(credits(&game, Side::Corp), c - corp);
        assert_eq!(credits(&game, Side::Runner), r - runner);
    }
}

#[test]
fn sisyphus_protocol_sends_the_runner_back() {
    let mut game = table(&["sisyphus_protocol", "capacitor", "whitespace"], &[]);
    let ice = install(&mut game, "whitespace", HQ);
    let agenda = score_one(&mut game, "sisyphus_protocol", 5);
    next_action(&mut game, Side::Runner);
    let again = [Choice::Rez(ice), Choice::Trigger(agenda), Choice::Option(0)];
    let events = run_through(&mut game, ServerId::Hq, &again);
    let met = |e: &&Event| matches!(e, Event::IceEncountered { .. });
    assert_eq!(events.iter().filter(met).count(), 2);
}

#[test]
fn stoke_the_embers_pays_when_scored() {
    let mut game = table(&["stoke_the_embers", "charlotte_cacador"], &[]);
    let clone = install(&mut game, "charlotte_cacador", NEW);
    let agenda = install(&mut game, "stoke_the_embers", NEW);
    advance(&mut game, agenda, 4);
    let before = credits(&game, Side::Corp);
    score(&mut game, agenda);
    go_on(&mut game, &[Choice::Target(clone)]);
    assert_eq!(credits(&game, Side::Corp), before + 3);
    assert_eq!(on_card(&game, clone, Counter::Advancement), 1);
}

#[test]
fn stoke_the_embers_pays_when_it_comes_from_archives() {
    let mut game = table(&["stoke_the_embers", "retirement_plan"], &[]);
    // A full hand sends an agenda to Archives.
    while !ids_in_archives(&game).contains(&"stoke_the_embers") {
        let decision = game.decision().expect("the game goes on").clone();
        let agenda = game.view(Side::Corp).own.hand.into_iter();
        let mut agenda = agenda.filter(|card| card.def.id == "stoke_the_embers");
        let discard = agenda.next().map(|card| Choice::Discard(card.id));
        let wanted = [discard, Some(Choice::Draw)].into_iter().flatten();
        let mut wanted = wanted.filter(|choice| decision.options.contains(choice));
        choose(&mut game, wanted.next().unwrap_or(decision.options[0]));
    }
    next_action(&mut game, Side::Corp);
    play(&mut game, "retirement_plan");
    let agenda = game.view(Side::Corp).own.discard;
    let agenda = agenda.iter().find(|card| card.def.id == "stoke_the_embers");
    let card = agenda.expect("there").id;
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Install { card, at: NEW });
    take_trigger(&mut game);
    assert_eq!(credits(&game, Side::Corp), before + 2);
}

fn ids_in_archives(game: &Game) -> Vec<&'static str> {
    ids(&game.view(Side::Corp).own.discard)
}

#[test]
fn the_basalt_spire_digs_through_archives() {
    let mut game = table(&["the_basalt_spire"], &[]);
    let spire = score_one(&mut game, "the_basalt_spire", 5);
    assert_eq!(on_other(&game, spire, Counter::Agenda), 2);
    ready_to_act(&mut game);
    next_turn(&mut game);
    while paid(&game, spire).is_none() {
        let least = game.decision().expect("the game goes on").options[0];
        choose(&mut game, least);
    }
    let (deck, held) = (deck_size(&game, Side::Corp), hand_size(&game, Side::Corp));
    let dig = paid(&game, spire).expect("a window");
    choose(&mut game, dig);
    let card = game.decision().map(|d| d.options[0]);
    if let Some(card @ Choice::Target(_)) = card {
        choose(&mut game, card);
    }
    assert_eq!(deck_size(&game, Side::Corp), deck - 1);
    assert_eq!(hand_size(&game, Side::Corp), held + 1);
    assert_eq!(on_other(&game, spire, Counter::Agenda), 1);
    assert_eq!(paid(&game, spire), None, "once per turn");
}

#[test]
fn nuvem_looks_ahead_after_operations() {
    let nuvem = "nuvem_sa_law_of_the_land";
    let mut game = table_for(nuvem, &["hedge_fund", "descent"], RUNNER, &[]);
    play(&mut game, "hedge_fund");
    let deck = deck_size(&game, Side::Corp);
    let before = credits(&game, Side::Corp);
    let top = game.decision().expect("trash it?").options[0];
    assert!(matches!(top, Choice::Target(_)));
    choose(&mut game, top);
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(deck_size(&game, Side::Corp), deck - 1);
    assert_eq!(credits(&game, Side::Corp), before + 2);
    // Expendable cards count as well, but only the first trashed card pays.
    let card = in_hand(&game, Side::Corp, "descent");
    choose(&mut game, Choice::Use(card));
    let top = game.decision().expect("trash it?").options[0];
    choose(&mut game, top);
    go_on(&mut game, &[Choice::Done]);
    assert_eq!(credits(&game, Side::Corp), before + 2 - 1);
}

#[test]
fn thunderbolt_adds_teeth_to_destroyers() {
    let bolt = "thunderbolt_armaments_peace_through_power";
    let mut game = table_for(bolt, &["sorocaban_blade"], RUNNER, &["burner"]);
    let ice = install(&mut game, "sorocaban_blade", HQ);
    next_action(&mut game, Side::Runner);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    let over = |e: &Event| {
        matches!(
            e,
            Event::RunEnded {
                successful: false,
                ..
            }
        )
    };
    assert!(events.iter().any(over), "with no cards to trash");
    assert_eq!(strength(&game, ice), Some(2), "only for the run");
    run(&mut game, ServerId::Hq);
    let subroutines = installed(&game, ice).expect("there");
    assert_eq!(subroutines.strength, Some(2), "it was rezzed before");
    through(&mut game, &[]);
}

#[test]
fn piranhas_ask_for_bad_publicity_without_tags() {
    let mut game = table(&["piranhas", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "piranhas", HQ);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    let cost = Cost::TakeBadPublicity(1);
    assert!(offers(&game, Choice::RezWith { card: ice, cost }));
    choose(&mut game, Choice::RezWith { card: ice, cost });
    assert_eq!(game.view(Side::Corp).bad_publicity, 1);
    through(&mut game, &[]);
}
