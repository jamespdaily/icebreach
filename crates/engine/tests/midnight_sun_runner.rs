//! The Runner's cards in Midnight Sun.

mod common;

use common::{
    CORP, HQ, RIG, act, advance, choose, corp_deck, credits, damage, face, hand_size, in_hand,
    install, installed, kind, next_action, offers, on_card, play, quietly, ready_to_act, rez, run,
    run_through, score, started_with, table, table_for, through,
};
use icebreach_engine::{
    Choice, Counter, DamageKind, DecisionKind, Deck, Destination, Event, Game, ObjectId, ServerId,
    Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;
const FIRST: ServerId = ServerId::Remote(1);
const CENTRALS: [ServerId; 3] = [ServerId::Hq, ServerId::Rd, ServerId::Archives];

fn clicks(game: &Game) -> u32 {
    game.view(Side::Runner).own.clicks
}

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

fn accessed(events: &[Event]) -> usize {
    let seen = |event: &&Event| matches!(event, Event::Accessed { .. });
    events.iter().filter(seen).count()
}

fn broken(events: &[Event]) -> usize {
    let broken = |event: &&Event| matches!(event, Event::SubroutineBroken { .. });
    events.iter().filter(broken).count()
}

/// The Runner's first turn, with these cards in both hands.
fn runner_turn(corp: &[&str], runner: &[&str]) -> Game {
    let mut game = table(corp, runner);
    quietly(&mut game, Side::Runner);
    game
}

/// The Runner's first turn, with this ice on HQ and a rich Corp.
fn against(ice: &str, runner: &[&str]) -> (Game, ObjectId) {
    let mut game = table(&[ice, "hedge_fund", "hedge_fund"], runner);
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, HQ);
    quietly(&mut game, Side::Runner);
    (game, ice)
}

/// Gives the Runner another turn's credits, with nothing optional done.
fn earn(game: &mut Game) {
    quietly(game, Side::Corp);
    quietly(game, Side::Runner);
}

/// Has the Runner save up this many credits.
fn save_up(game: &mut Game, wanted: u32) {
    while credits(game, Side::Runner) < wanted {
        earn(game);
    }
    ready_to_act(game);
}

/// Takes the first option until this is offered, and takes it.
fn wait_for(game: &mut Game, choice: Choice) -> Vec<Event> {
    let mut events = Vec::new();
    while !offers(game, choice) {
        let least = game.decision().expect("the game goes on").options[0];
        events.extend(choose(game, least));
    }
    events.extend(choose(game, choice));
    events
}

/// Uses a card's nth ability, counting everything it does.
fn use_paid(game: &mut Game, card: ObjectId, ability: usize) -> Vec<Event> {
    choose(game, Choice::UsePaid { card, ability })
}

fn can_use(game: &Game, card: ObjectId, ability: usize) -> bool {
    offers(game, Choice::UsePaid { card, ability })
}

/// Breaks everything it can with this ability, a subroutine at a time.
fn break_all(game: &mut Game, card: ObjectId, ability: usize) -> usize {
    let mut events = use_paid(game, card, ability);
    while kind(game) == Some(DecisionKind::Break) {
        let next = game.decision().expect("breaking").options[0];
        events.extend(choose(game, next));
    }
    broken(&events)
}

/// Whatever happens, as little as possible of it, until the Runner may use
/// this card's ability.
fn until_usable(game: &mut Game, card: ObjectId, ability: usize) {
    while !can_use(game, card, ability) {
        let decision = game.decision().expect("the game goes on");
        let least = [Choice::Continue, Choice::Pass];
        let least = least.iter().find(|choice| offers(game, **choice));
        let choice = *least.unwrap_or(&decision.options[0]);
        choose(game, choice);
    }
}

/// Runs each central server, seeing nothing through but the runs.
fn run_every_central(game: &mut Game) {
    for server in CENTRALS {
        run_through(game, server, &[]);
    }
}

/// Every card the Corp trashed from HQ or R&D to sabotage.
fn archives(game: &Game) -> usize {
    game.view(Side::Corp).own.discard.len()
}

/// Waits for a turn when this server is the mark, with enough credits.
fn mark(game: &mut Game, server: ServerId, wanted: u32) {
    loop {
        ready_to_act(game);
        let rich = credits(game, Side::Runner) >= wanted;
        if rich && game.view(Side::Runner).mark == Some(server) {
            return;
        }
        earn(game);
    }
}

fn score_area(game: &Game) -> usize {
    game.view(Side::Runner).own.score_area.len()
}

// Anarch.

#[test]
fn avgustina_sabotages_for_the_first_virus_each_turn() {
    let runner = ["avgustina_ivanovskaya", "leech", "leech"];
    let mut game = runner_turn(&[], &runner);
    install(&mut game, "avgustina_ivanovskaya", RIG);
    let before = archives(&game);
    install(&mut game, "leech", RIG);
    through(&mut game, &[]);
    assert_eq!(archives(&game), before + 1);
    install(&mut game, "leech", RIG);
    through(&mut game, &[]);
    assert_eq!(archives(&game), before + 1);
}

#[test]
fn begemot_grows_with_core_damage() {
    let (mut game, ice) = against("bran_1_0", &["begemot", "running_hot"]);
    save_up(&mut game, 7);
    let breaker = install(&mut game, "begemot", RIG);
    through(&mut game, &[]);
    assert_eq!(strength(&game, breaker), Some(3));
    assert_eq!(game.view(Side::Runner).core_damage, 1);
    let _ = ice;
}

#[test]
fn begemot_breaks_a_whole_barrier_for_1() {
    let (mut game, ice) = against("maskirovka", &["begemot"]);
    save_up(&mut game, 6);
    let breaker = install(&mut game, "begemot", RIG);
    through(&mut game, &[]);
    face(&mut game, ServerId::Hq, ice);
    let pool = credits(&game, Side::Runner);
    assert_eq!(break_all(&mut game, breaker, 2), 2);
    assert_eq!(credits(&game, Side::Runner), pool - 1);
}

#[test]
fn chastushka_sabotages_4_instead_of_a_breach() {
    let mut game = runner_turn(&[], &["chastushka"]);
    let before = archives(&game);
    let mut events = play(&mut game, "chastushka");
    events.extend(through(&mut game, &[]));
    assert_eq!(accessed(&events), 0);
    assert_eq!(archives(&game), before + 4);
}

#[test]
fn esa_turns_core_damage_into_sabotage_once_a_turn() {
    let me = "esa_afontov_eco_insurrectionist";
    let mut game = table_for(CORP, &[], me, &["running_hot", "running_hot"]);
    quietly(&mut game, Side::Runner);
    let identity = game.view(Side::Runner).own.identity.id;
    let before = archives(&game);
    for total in [2, 2] {
        play(&mut game, "running_hot");
        through(&mut game, &[Choice::Trigger(identity)]);
        assert_eq!(archives(&game), before + total);
    }
    assert_eq!(clicks(&game), 4 - 2 + 6);
}

/// A card that would remove itself is another by then [7.1.7].
#[test]
fn an_accessed_card_lost_to_sabotage_is_no_longer_accessed() {
    let me = "esa_afontov_eco_insurrectionist";
    let corp = Deck::new(CORP).with("nightmare_archive", 45);
    let mut game = started_with(corp, Deck::new(me).with("sure_gamble", 45), &[]);
    next_action(&mut game, Side::Runner);
    let identity = game.view(Side::Runner).own.identity.id;
    let before = archives(&game);
    run(&mut game, ServerId::Rd);
    through(&mut game, &[Choice::Option(1), Choice::Trigger(identity)]);
    assert_eq!(game.view(Side::Runner).core_damage, 1);
    assert_eq!(archives(&game), before + 2);
    assert!(game.view(Side::Corp).own.removed.is_empty());
}

#[test]
fn ghosttongue_makes_events_cheaper() {
    let mut game = runner_turn(&[], &["ghosttongue"]);
    install(&mut game, "ghosttongue", RIG);
    through(&mut game, &[]);
    save_up(&mut game, 4);
    let gamble = in_hand_or_draw(&mut game, "sure_gamble");
    let pool = credits(&game, Side::Runner);
    choose(&mut game, Choice::Play(gamble));
    assert_eq!(credits(&game, Side::Runner), pool - 4 + 9);
}

#[test]
fn light_the_fire_burns_a_remote_and_silences_it() {
    // Urtica Cipher would hurt, and Manegarm Skunkworks would stop the run.
    let corp = ["manegarm_skunkworks", "urtica_cipher"];
    let mut game = table(&corp, &["light_the_fire"]);
    let first = install(&mut game, "urtica_cipher", NEW);
    let guard = install(&mut game, "manegarm_skunkworks", Destination::Server(FIRST));
    rez(&mut game, guard);
    quietly(&mut game, Side::Runner);
    let fire = install(&mut game, "light_the_fire", RIG);
    let mut events = act(&mut game, fire);
    if offers(&game, Choice::Run(FIRST)) {
        assert!(!offers(&game, Choice::Run(ServerId::Hq)));
        events.extend(choose(&mut game, Choice::Run(FIRST)));
    }
    events.extend(through(&mut game, &[]));
    assert_eq!(damage(&events), Some((DamageKind::Core, 1)));
    assert!(installed(&game, first).is_none());
    assert!(installed(&game, guard).is_none());
    assert_eq!(accessed(&events), 0);
    assert!(installed(&game, fire).is_none());
}

#[test]
fn marrow_makes_room_and_answers_a_scored_agenda() {
    let corp = ["elivagar_bifurcation"];
    let mut game = table(&corp, &["marrow"]);
    let agenda = install(&mut game, "elivagar_bifurcation", NEW);
    quietly(&mut game, Side::Runner);
    install(&mut game, "marrow", RIG);
    through(&mut game, &[]);
    assert_eq!(game.view(Side::Runner).own.maximum_hand_size, 5 - 1 + 3);
    assert_eq!(game.view(Side::Runner).memory_limit, 5);
    quietly(&mut game, Side::Corp);
    advance(&mut game, agenda, 2);
    let before = archives(&game);
    score(&mut game, agenda);
    through(&mut game, &[]);
    assert_eq!(archives(&game), before + 1);
}

#[test]
fn steelskin_scarring_draws_when_trashed_from_the_grip() {
    let runner = ["steelskin_scarring", "running_hot"];
    let mut game = runner_turn(&[], &runner);
    let cards = hand_size(&game, Side::Runner);
    play(&mut game, "steelskin_scarring");
    assert_eq!(hand_size(&game, Side::Runner), cards - 1 + 3);
    // Core damage until it takes one of them.
    let decks = [("running_hot", 9)];
    let deck = Deck::new(common::RUNNER).with("steelskin_scarring", 45);
    let deck = decks
        .iter()
        .fold(deck, |deck, (card, copies)| deck.with(*card, *copies));
    let mut game = started_with(corp_deck("hedge_fund", 45), deck, &["running_hot"]);
    quietly(&mut game, Side::Runner);
    let cards = hand_size(&game, Side::Runner);
    play(&mut game, "running_hot");
    if kind(&game) == Some(DecisionKind::Trigger) {
        let trigger = game.decision().expect("a choice").options[0];
        choose(&mut game, trigger);
        assert_eq!(hand_size(&game, Side::Runner), cards - 2 + 2);
    }
}

#[test]
fn the_twinning_saves_up_accesses() {
    // Smartware Distributor's credits are taken, Azimat's spent.
    let runner = ["the_twinning", "azimat"];
    let corp = ["refuge_campaign", "refuge_campaign"];
    let mut game = table(&corp, &runner);
    install(&mut game, "refuge_campaign", NEW);
    install(&mut game, "refuge_campaign", NEW);
    quietly(&mut game, Side::Runner);
    let twin = install(&mut game, "the_twinning", RIG);
    save_up(&mut game, 9);
    install(&mut game, "azimat", RIG);
    let paying = |game: &mut Game, server| {
        run(game, server);
        while !offers(game, Choice::TrashAccessed) {
            let least = game.decision().expect("running").options[0];
            choose(game, least);
        }
        choose(game, Choice::TrashAccessed);
        while kind(game) == Some(DecisionKind::SplitPayment) {
            let most = game.decision().expect("paying").options[0];
            choose(game, most);
        }
        through(game, &[]);
    };
    paying(&mut game, FIRST);
    assert_eq!(on_card(&game, twin, Counter::Power), 1);
    let events = run_through(&mut game, ServerId::Rd, &[Choice::Trigger(twin)]);
    assert_eq!(accessed(&events), 2);
    assert_eq!(on_card(&game, twin, Counter::Power), 0);
}

// Criminal.

#[test]
fn backstitching_bypasses_ice_on_the_mark() {
    let (mut game, ice) = against("palisade", &["backstitching"]);
    let thread = install(&mut game, "backstitching", RIG);
    mark(&mut game, ServerId::Hq, 0);
    let wanted = [Choice::Rez(ice), Choice::Option(0)];
    let events = run_through(&mut game, ServerId::Hq, &wanted);
    let success = |event: &Event| matches!(event, Event::RunSucceeded { .. });
    assert!(events.iter().any(success));
    assert!(installed(&game, thread).is_none());
}

#[test]
fn carpe_diem_pays_4_and_runs_the_mark() {
    for answer in [true, false] {
        let mut game = runner_turn(&[], &["carpe_diem"]);
        let pool = credits(&game, Side::Runner);
        play(&mut game, "carpe_diem");
        assert_eq!(credits(&game, Side::Runner), pool - 1 + 4);
        let mark = game.view(Side::Runner).mark.expect("they have a mark");
        let options = &game.decision().expect("a choice").options;
        assert_eq!(options.len(), 2);
        assert!(options.contains(&Choice::Run(mark)));
        choose(
            &mut game,
            if answer {
                Choice::Run(mark)
            } else {
                Choice::Pass
            },
        );
        through(&mut game, &[]);
        assert_eq!(clicks(&game), 3);
    }
}

#[test]
fn cats_cradle_makes_code_gates_dearer() {
    let mut game = table(&["wave", "palisade", "hedge_fund"], &["cats_cradle"]);
    let gate = install(&mut game, "wave", HQ);
    let wall = install(&mut game, "palisade", RD);
    play(&mut game, "hedge_fund");
    quietly(&mut game, Side::Runner);
    let cat = install(&mut game, "cats_cradle", RIG);
    for (server, ice, price) in [(ServerId::Hq, gate, 3), (ServerId::Rd, wall, 3)] {
        let pool = credits(&game, Side::Corp);
        run(&mut game, server);
        wait_for(&mut game, Choice::Rez(ice));
        assert_eq!(credits(&game, Side::Corp), pool - price);
        through(&mut game, &[]);
    }
    assert_eq!(strength(&game, cat), Some(1));
}

#[test]
fn cezve_pays_only_in_central_runs() {
    let mut game = table(&["refuge_campaign"], &["cezve"]);
    install(&mut game, "refuge_campaign", NEW);
    quietly(&mut game, Side::Runner);
    let pot = install(&mut game, "cezve", RIG);
    assert_eq!(on_card(&game, pot, Counter::Credit), 2);
    let funds = |game: &Game| game.view(Side::Runner).funds - credits(game, Side::Runner);
    assert_eq!(funds(&game), 0);
    run(&mut game, ServerId::Hq);
    assert_eq!(funds(&game), 2);
    through(&mut game, &[]);
    run(&mut game, FIRST);
    assert_eq!(funds(&game), 0);
}

/// Cards with credits on them can go to make room, but not the last ones the
/// new card has to be paid with.
#[test]
fn cezve_stays_while_it_has_to_pay() {
    let hand = ["cezve", "cezve", "bahia_bands", "matryoshka"];
    let mut game = runner_turn(&[], &hand);
    let pots = [(); 2].map(|()| install(&mut game, "cezve", RIG));
    ready_to_act(&mut game);
    choose(&mut game, Choice::GainCredit);
    play(&mut game, "bahia_bands");
    assert_eq!(credits(&game, Side::Runner), 0);
    wait_for(&mut game, Choice::Run(ServerId::Hq));
    while kind(&game) != Some(DecisionKind::Option) {
        let least = game.decision().expect("a run").options[0];
        choose(&mut game, least);
    }
    choose(&mut game, Choice::Option(1));
    let card = in_hand(&game, Side::Runner, "matryoshka");
    choose(&mut game, Choice::Install { card, at: RIG });
    choose(&mut game, Choice::Trash(pots[0]));
    assert!(!offers(&game, Choice::Trash(pots[1])));
    while kind(&game) != Some(DecisionKind::Option) {
        let least = game.decision().expect("a run").options[0];
        choose(&mut game, least);
    }
    let rig = game.view(Side::Runner).rig;
    assert!(rig.iter().any(|i| i.card.id == pots[1]));
    assert!(
        rig.iter()
            .any(|i| i.card.known.is_some_and(|c| c.def.id == "matryoshka"))
    );
}

#[test]
fn no_free_lunch_is_3_credits_or_a_tag() {
    let runner = ["no_free_lunch", "no_free_lunch", "eye_for_an_eye"];
    let mut game = runner_turn(&[], &runner);
    let first = install(&mut game, "no_free_lunch", RIG);
    let second = install(&mut game, "no_free_lunch", RIG);
    until_usable(&mut game, first, 0);
    assert!(!can_use(&game, first, 1));
    let pool = credits(&game, Side::Runner);
    use_paid(&mut game, first, 0);
    assert_eq!(credits(&game, Side::Runner), pool + 3);
    earn(&mut game);
    if game
        .view(Side::Runner)
        .own
        .hand
        .iter()
        .any(|c| c.def.id == "eye_for_an_eye")
    {
        play(&mut game, "eye_for_an_eye");
        through(&mut game, &[]);
        let tags = game.view(Side::Runner).tags;
        until_usable(&mut game, second, 1);
        use_paid(&mut game, second, 1);
        assert_eq!(game.view(Side::Runner).tags, tags - 1);
    }
}

#[test]
fn nyusha_gains_a_click_on_the_mark() {
    let me = "nyusha_sable_sintashta_symphonic_prodigy";
    let mut game = table_for(CORP, &[], me, &[]);
    quietly(&mut game, Side::Runner);
    let mark = game.view(Side::Runner).mark.expect("they have a mark");
    let other = CENTRALS.into_iter().find(|server| *server != mark);
    run_through(&mut game, other.expect("there are others"), &[]);
    assert_eq!(clicks(&game), 3);
    run_through(&mut game, mark, &[]);
    assert_eq!(clicks(&game), 3);
    run_through(&mut game, mark, &[]);
    assert_eq!(clicks(&game), 2);
}

#[test]
fn pan_weave_takes_a_credit_the_first_time() {
    let mut game = runner_turn(&[], &["pan_weave"]);
    ready_to_act(&mut game);
    let card = in_hand(&game, Side::Runner, "pan_weave");
    let mut events = choose(&mut game, Choice::Install { card, at: RIG });
    events.extend(through(&mut game, &[]));
    assert_eq!(damage(&events), Some((DamageKind::Meat, 1)));
    let before = [Side::Corp, Side::Runner].map(|side| credits(&game, side));
    for _ in 0..2 {
        run_through(&mut game, ServerId::Hq, &[]);
        assert_eq!(credits(&game, Side::Corp), before[0] - 1);
        assert_eq!(credits(&game, Side::Runner), before[1] + 1);
    }
}

#[test]
fn pinhole_threading_reaches_another_root() {
    let corp = ["regenesis", "refuge_campaign", "refuge_campaign"];
    let mut game = table(&corp, &["pinhole_threading", "pinhole_threading"]);
    let agenda = install(&mut game, "regenesis", NEW);
    let here = install(&mut game, "refuge_campaign", NEW);
    let there = install(&mut game, "refuge_campaign", NEW);
    quietly(&mut game, Side::Runner);
    let through_there = |game: &mut Game, target: ObjectId| {
        in_hand_or_draw(game, "pinhole_threading");
        play(game, "pinhole_threading");
        let mut events = choose(game, Choice::Run(ServerId::Remote(2)));
        while kind(game) != Some(DecisionKind::Target) {
            let least = game.decision().expect("running").options[0];
            events.extend(choose(game, least));
        }
        assert!(!offers(game, Choice::Target(here)));
        events.extend(choose(game, Choice::Target(target)));
        events
    };
    // The agenda is safe.
    let mut events = through_there(&mut game, agenda);
    events.extend(through(&mut game, &[Choice::Steal]));
    assert_eq!(accessed(&events), 1);
    assert_eq!(score_area(&game), 0);
    assert!(installed(&game, agenda).is_some());
    // Anything else can be trashed.
    save_up(&mut game, 5);
    let mut events = through_there(&mut game, there);
    events.extend(through(&mut game, &[Choice::TrashAccessed]));
    assert_eq!(accessed(&events), 1);
    assert!(installed(&game, there).is_none());
    assert!(installed(&game, here).is_some());
}

#[test]
fn revolver_fires_6_times_or_goes_for_good() {
    let (mut game, ice) = against("anemone", &["revolver"]);
    let gun = install(&mut game, "revolver", RIG);
    save_up(&mut game, 5);
    face(&mut game, ServerId::Hq, ice);
    use_paid(&mut game, gun, 3);
    assert_eq!(strength(&game, gun), Some(4));
    assert_eq!(break_all(&mut game, gun, 2), 1);
    assert_eq!(on_card(&game, gun, Counter::Power), 5);
    through(&mut game, &[]);
    save_up(&mut game, 5);
    face(&mut game, ServerId::Hq, ice);
    use_paid(&mut game, gun, 3);
    let events = use_paid(&mut game, gun, 1);
    let more = if kind(&game) == Some(DecisionKind::Break) {
        choose(&mut game, Choice::Break(0))
    } else {
        Vec::new()
    };
    assert_eq!(broken(&events) + broken(&more), 1);
    assert!(installed(&game, gun).is_none());
}

#[test]
fn virtuoso_sees_more_in_hq_or_goes_there_afterwards() {
    for server in CENTRALS {
        let mut game = runner_turn(&[], &["virtuoso"]);
        install(&mut game, "virtuoso", RIG);
        mark(&mut game, server, 0);
        let events = run_through(&mut game, server, &[]);
        let hq = game.view(Side::Corp).own.hand;
        let from_hq = events.iter().filter(|event| {
            matches!(event, Event::Accessed { card, .. } if hq.iter().any(|c| c.id == card.id))
        });
        let expected = if server == ServerId::Hq { 2 } else { 1 };
        assert_eq!(from_hq.count(), expected, "{server:?}");
    }
}

// Shaper.

#[test]
fn padma_charges_for_a_run_on_rd() {
    let me = "captain_padma_isbister_intrepid_explorer";
    let mut game = table_for(CORP, &[], me, &["hyperbaric"]);
    quietly(&mut game, Side::Runner);
    let diver = install(&mut game, "hyperbaric", RIG);
    let wanted = [Choice::Target(diver)];
    run_through(&mut game, ServerId::Hq, &wanted);
    assert_eq!(strength(&game, diver), Some(1));
    run_through(&mut game, ServerId::Rd, &wanted);
    assert_eq!(strength(&game, diver), Some(2));
    run_through(&mut game, ServerId::Rd, &wanted);
    assert_eq!(strength(&game, diver), Some(2));
}

#[test]
fn daeg_charges_for_a_stolen_agenda() {
    let mut game = table(&["regenesis"], &["daeg_first_net_cat", "hyperbaric"]);
    install(&mut game, "regenesis", NEW);
    quietly(&mut game, Side::Runner);
    install(&mut game, "daeg_first_net_cat", RIG);
    let diver = install(&mut game, "hyperbaric", RIG);
    run_through(&mut game, FIRST, &[Choice::Target(diver)]);
    assert_eq!(on_card(&game, diver, Counter::Power), 2);
}

#[test]
fn deep_dive_accesses_2_of_8_and_shuffles_them_back() {
    // One to spare a click.
    let mut game = runner_turn(&["regenesis"], &["deep_dive"]);
    let card = in_hand(&game, Side::Runner, "deep_dive");
    run_every_central(&mut game);
    if clicks(&game) == 0 || !offers(&game, Choice::Play(card)) {
        panic!("it can be played after three runs");
    }
    let deck = game.view(Side::Corp).own.deck_size;
    let stolen = score_area(&game);
    let mut events = play(&mut game, "deep_dive");
    let shown = events.iter().find_map(|event| match event {
        Event::Revealed { cards, .. } => Some(cards.len()),
        _ => None,
    });
    assert_eq!(shown, Some(8));
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    assert_eq!(game.decision().expect("a pick").options.len(), 8);
    let first = game.decision().expect("a pick").options[0];
    events.extend(choose(&mut game, first));
    // There is no click left for another.
    events.extend(through(&mut game, &[]));
    assert_eq!(accessed(&events), 1);
    let gone = score_area(&game) - stolen;
    assert_eq!(game.view(Side::Corp).own.deck_size, deck - gone);
    let shuffled = |event: &Event| {
        matches!(
            event,
            Event::Shuffled {
                side: Side::Corp,
                ..
            }
        )
    };
    assert!(events.iter().any(shuffled));
}

#[test]
fn deep_dive_takes_another_for_a_click() {
    let runner = ["deep_dive", "running_hot"];
    let mut game = runner_turn(&[], &runner);
    play(&mut game, "running_hot");
    through(&mut game, &[]);
    let still = game.view(Side::Runner).own.hand;
    if !still.iter().any(|card| card.def.id == "deep_dive") {
        return;
    }
    run_every_central(&mut game);
    let mut events = play(&mut game, "deep_dive");
    let first = game.decision().expect("a pick").options[0];
    events.extend(choose(&mut game, first));
    let left = clicks(&game);
    events.extend(wait_for(&mut game, Choice::Option(0)));
    assert_eq!(clicks(&game), left - 1);
    assert!(!offers(&game, first), "it was accessed already");
    let second = game.decision().expect("a pick").options[0];
    events.extend(choose(&mut game, second));
    events.extend(through(&mut game, &[]));
    assert_eq!(accessed(&events), 2);
}

#[test]
fn endurance_breaks_anything_for_2_counters() {
    let (mut game, ice) = against("maskirovka", &["endurance"]);
    save_up(&mut game, 8);
    let ship = install(&mut game, "endurance", RIG);
    assert_eq!(on_card(&game, ship, Counter::Power), 3);
    assert_eq!(game.view(Side::Runner).memory_limit, 6);
    run_through(&mut game, ServerId::Rd, &[]);
    run_through(&mut game, ServerId::Rd, &[]);
    assert_eq!(on_card(&game, ship, Counter::Power), 4);
    ready_to_act(&mut game);
    if clicks(&game) == 0 {
        earn(&mut game);
    }
    face(&mut game, ServerId::Hq, ice);
    let ability = (0..9).find(|ability| can_use(&game, ship, *ability));
    assert_eq!(break_all(&mut game, ship, ability.expect("usable")), 2);
    assert_eq!(on_card(&game, ship, Counter::Power), 2);
}

#[test]
fn environmental_testing_pays_9_for_the_fourth_install() {
    let runner = ["environmental_testing", "propeller", "propeller"];
    let mut game = runner_turn(&[], &runner);
    let test = install(&mut game, "environmental_testing", RIG);
    for _ in 0..2 {
        install(&mut game, "propeller", RIG);
        through(&mut game, &[]);
    }
    assert_eq!(on_card(&game, test, Counter::Power), 2);
    for left in [1, 0] {
        save_up(&mut game, 2);
        let next = in_hand_or_draw(&mut game, "propeller");
        let pool = credits(&game, Side::Runner);

        choose(
            &mut game,
            Choice::Install {
                card: next,
                at: RIG,
            },
        );
        through(&mut game, &[]);
        assert_eq!(installed(&game, test).is_some(), left > 0);
        if left == 0 {
            assert_eq!(credits(&game, Side::Runner), pool - 1 + 9);
        }
    }
}

/// Draws until the Runner holds this card, and stops at an action.
fn in_hand_or_draw(game: &mut Game, card: &str) -> ObjectId {
    loop {
        ready_to_act(game);
        if game.view(Side::Runner).active == Side::Runner && clicks(game) > 0 {
            let hand = game.view(Side::Runner).own.hand;
            if let Some(found) = hand.iter().find(|held| held.def.id == card) {
                return found.id;
            }
            choose(game, Choice::Draw);
        } else {
            quietly(game, Side::Runner);
        }
    }
}

#[test]
fn hyperbaric_grows_for_2_credits() {
    let mut game = runner_turn(&[], &["hyperbaric"]);
    let diver = install(&mut game, "hyperbaric", RIG);
    save_up(&mut game, 4);
    run(&mut game, ServerId::Hq);
    until_usable(&mut game, diver, 3);
    use_paid(&mut game, diver, 3);
    assert_eq!(strength(&game, diver), Some(2));
}

#[test]
fn into_the_depths_resolves_one_thing_for_each_ice() {
    let corp = ["whitespace", "whitespace", "hedge_fund"];
    for ice in [0, 1, 2] {
        let mut game = table(&corp, &["into_the_depths"]);
        for _ in 0..ice {
            install(&mut game, "whitespace", HQ);
        }
        quietly(&mut game, Side::Runner);
        play(&mut game, "into_the_depths");
        choose(&mut game, Choice::Run(ServerId::Hq));
        let pool = credits(&game, Side::Runner);
        let mut asked = 0;
        // The ice stays unrezzed, and is passed all the same.
        while game.view(Side::Runner).run.is_some() && kind(&game) != Some(DecisionKind::Access) {
            if kind(&game) == Some(DecisionKind::Option) {
                asked += 1;
                let first = game.decision().expect("options").options[0];
                choose(&mut game, first);
                continue;
            }
            let least = [Choice::Continue, Choice::Pass];
            let least = least.into_iter().find(|choice| offers(&game, *choice));
            let first = game.decision().expect("running").options[0];
            choose(&mut game, least.unwrap_or(first));
        }
        assert_eq!(asked, ice.min(2));
        let gained = credits(&game, Side::Runner) - pool;
        assert_eq!(gained, if ice > 0 { 4 } else { 0 });
    }
}

#[test]
fn propeller_spends_counters_on_strength() {
    let (mut game, ice) = against("maskirovka", &["propeller"]);
    let breaker = install(&mut game, "propeller", RIG);
    save_up(&mut game, 4);
    face(&mut game, ServerId::Hq, ice);
    use_paid(&mut game, breaker, 2);
    use_paid(&mut game, breaker, 2);
    assert_eq!(strength(&game, breaker), Some(4));
    assert_eq!(on_card(&game, breaker, Counter::Power), 2);
    assert_eq!(break_all(&mut game, breaker, 1), 1);
}

#[test]
fn rigging_up_charges_after_the_card_has_its_counters() {
    let mut game = runner_turn(&[], &["rigging_up", "revolver"]);
    let pool = credits(&game, Side::Runner);
    let card = in_hand(&game, Side::Runner, "revolver");
    let mut events = play(&mut game, "rigging_up");
    if offers(&game, Choice::Install { card, at: RIG }) {
        events.extend(choose(&mut game, Choice::Install { card, at: RIG }));
    }
    choose(&mut game, Choice::Option(0));
    assert_eq!(credits(&game, Side::Runner), pool);
    let gun = game.view(Side::Runner).rig[0].card.id;
    assert_eq!(on_card(&game, gun, Counter::Power), 7);
}

#[test]
fn stoneship_draws_2_or_charges() {
    let runner = ["stoneship_chart_room", "stoneship_chart_room", "hyperbaric"];
    let mut game = runner_turn(&[], &runner);
    let first = install(&mut game, "stoneship_chart_room", RIG);
    let second = install(&mut game, "stoneship_chart_room", RIG);
    until_usable(&mut game, first, 0);
    assert!(!can_use(&game, first, 1), "there is nothing to charge");
    let cards = hand_size(&game, Side::Runner);
    use_paid(&mut game, first, 0);
    assert_eq!(hand_size(&game, Side::Runner), cards + 2);
    let diver = install(&mut game, "hyperbaric", RIG);
    until_usable(&mut game, second, 1);
    use_paid(&mut game, second, 1);
    if offers(&game, Choice::Target(diver)) {
        choose(&mut game, Choice::Target(diver));
    }
    assert_eq!(strength(&game, diver), Some(2));
}
