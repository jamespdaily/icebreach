//! The Runner's cards in Parhelion.

mod common;

use common::{
    HQ, RIG, act, can_act, choose, credits, damage, face, hand_size, in_hand, install, installed,
    kind, next_action, offers, on_card, paid, play, quietly, ready_to_act, run, run_through, table,
    through,
};
use icebreach_engine::{
    Card, Choice, Counter, DamageKind, DecisionKind, Deck, DeckProblem, Destination, Event, Game,
    ObjectId, ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;
const FIRST: ServerId = ServerId::Remote(1);
const CENTRALS: [ServerId; 3] = [ServerId::Hq, ServerId::Rd, ServerId::Archives];

fn ids(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().map(|card| card.def.id).collect()
}

fn heap(game: &Game) -> Vec<&'static str> {
    ids(&game.view(Side::Runner).own.discard)
}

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

#[test]
fn abaasy_swaps_a_card_for_another_when_it_breaks_everything() {
    let (mut game, ice) = against("whitespace", &["abaasy", "sure_gamble"]);
    play(&mut game, "sure_gamble");
    let decoder = install(&mut game, "abaasy", RIG);
    face(&mut game, ServerId::Hq, ice);
    use_paid(&mut game, decoder, 2);
    assert_eq!(strength(&game, decoder), Some(3));
    use_paid(&mut game, decoder, 1);
    if kind(&game) == Some(DecisionKind::Break) {
        choose(&mut game, Choice::Break(0));
    }
    assert_eq!(kind(&game), Some(DecisionKind::Window));
    use_paid(&mut game, decoder, 1);
    let cards = hand_size(&game, Side::Runner);
    choose(&mut game, Choice::Trigger(decoder));
    let events = through(&mut game, &[]);
    let trashed = |event: &Event| matches!(event, Event::TrashedFromHand { .. });
    assert!(events.iter().any(trashed));
    assert_eq!(hand_size(&game, Side::Runner), cards);
}

#[test]
fn asmund_holds_two_different_cards_and_hands_them_over() {
    let runner = ["asmund_pudlat", "leech", "time_bomb"];
    let mut game = runner_turn(&[], &runner);
    let asmund = install(&mut game, "asmund_pudlat", RIG);
    let stack = game.view(Side::Runner).own.searching;
    let find = |id: &str| {
        stack
            .iter()
            .filter(|card| card.def.id == id)
            .collect::<Vec<_>>()
    };
    let (leeches, bombs) = (find("leech"), find("time_bomb"));
    choose(&mut game, Choice::Target(leeches[0].id));
    assert!(!offers(&game, Choice::Target(leeches[1].id)));
    choose(&mut game, Choice::Target(bombs[0].id));
    let hosted = game.view(Side::Corp).hosted;
    assert_eq!(hosted.len(), 2);
    assert!(
        hosted
            .iter()
            .all(|h| h.on == asmund && h.card.known.is_some())
    );
    assert!(game.view(Side::Runner).own.searching.is_empty());
    for left in [1, 0] {
        next_action(&mut game, Side::Corp);
        while kind(&game) != Some(DecisionKind::Target) {
            let choice = game.decision().expect("going on").options[0];
            choose(&mut game, choice);
        }
        let first = game.decision().expect("a pick").options[0];
        choose(&mut game, first);
        assert_eq!(game.view(Side::Runner).hosted.len(), left);
    }
    assert!(installed(&game, asmund).is_none());
}

#[test]
fn basilar_synthgland_costs_2_core_damage_for_a_click_each_turn() {
    let mut game = runner_turn(&[], &["basilar_synthgland_2kvj"]);
    ready_to_act(&mut game);
    let card = in_hand(&game, Side::Runner, "basilar_synthgland_2kvj");
    let mut events = choose(&mut game, Choice::Install { card, at: RIG });
    events.extend(through(&mut game, &[]));
    assert_eq!(damage(&events), Some((DamageKind::Core, 2)));
    assert_eq!(game.view(Side::Runner).own.maximum_hand_size, 3);
    earn(&mut game);
    assert_eq!(clicks(&game), 5);
}

#[test]
fn concerto_pays_for_its_run_with_the_card_it_shows() {
    let mut game = runner_turn(&[], &["concerto"]);
    let cards = hand_size(&game, Side::Runner);
    let events = play(&mut game, "concerto");
    let shown = events.iter().find_map(|event| match event {
        Event::Revealed { cards, .. } => Some(cards[0]),
        _ => None,
    });
    let cost = shown.expect("it shows a card").def.cost;
    assert_eq!(hand_size(&game, Side::Runner), cards);
    let hosted = game.view(Side::Runner).play_area[0].counters[Counter::Credit];
    assert_eq!(hosted, cost);
    choose(&mut game, Choice::Run(ServerId::Rd));
    let pool = credits(&game, Side::Runner);
    assert_eq!(game.view(Side::Runner).funds, pool + cost);
}

#[test]
fn dr_nuka_draws_3_cards_twice() {
    let mut game = runner_turn(&[], &["dr_nuka_vrolyck"]);
    let doctor = install(&mut game, "dr_nuka_vrolyck", RIG);
    let cards = hand_size(&game, Side::Runner);
    act(&mut game, doctor);
    assert_eq!(hand_size(&game, Side::Runner), cards + 3);
    assert_eq!(on_card(&game, doctor, Counter::Power), 1);
    act(&mut game, doctor);
    assert_eq!(hand_size(&game, Side::Runner), cards + 6);
    assert!(installed(&game, doctor).is_none());
}

#[test]
fn finality_costs_core_damage_and_sees_4_cards() {
    let mut game = runner_turn(&[], &["finality"]);
    let mut events = play(&mut game, "finality");
    assert_eq!(damage(&events), Some((DamageKind::Core, 1)));
    events.extend(through(&mut game, &[]));
    assert_eq!(accessed(&events), 4);
}

#[test]
fn flux_capacitor_charges_a_card_once_each_encounter() {
    let runner = ["flux_capacitor", "dr_nuka_vrolyck", "tunnel_vision"];
    let (mut game, ice) = against("palisade", &runner);
    install(&mut game, "flux_capacitor", Destination::On(ice));
    let doctor = install(&mut game, "dr_nuka_vrolyck", RIG);
    let breaker = install(&mut game, "tunnel_vision", RIG);
    loop {
        save_up(&mut game, 6);
        if game.view(Side::Runner).mark == Some(ServerId::Hq) {
            break;
        }
        earn(&mut game);
    }
    face(&mut game, ServerId::Hq, ice);
    use_paid(&mut game, breaker, 2);
    break_all(&mut game, breaker, 1);
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    choose(&mut game, Choice::Target(doctor));
    assert_eq!(on_card(&game, doctor, Counter::Power), 3);
}

#[test]
fn hippocampic_mechanocytes_make_room_for_2_more_cards() {
    let mut game = runner_turn(&[], &["hippocampic_mechanocytes"]);
    let hardware = install(&mut game, "hippocampic_mechanocytes", RIG);
    through(&mut game, &[]);
    assert_eq!(on_card(&game, hardware, Counter::Power), 2);
    assert_eq!(game.view(Side::Runner).own.maximum_hand_size, 7);
    assert_eq!(heap(&game).len(), 1);
}

#[test]
fn hush_silences_ice_but_not_its_printed_subroutines() {
    // Funhouse ends the run when it is encountered, unless they take a tag.
    let (mut game, ice) = against("funhouse", &["hush"]);
    let hush = install(&mut game, "hush", Destination::On(ice));
    assert!(installed(&game, ice).expect("installed").blank);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    let met = |event: &Event| matches!(event, Event::IceEncountered { .. });
    assert!(events.iter().any(met));
    let used = |event: &Event| matches!(event, Event::AbilityUsed { card, .. } if card.id == ice);
    assert!(!events.iter().any(used));
    let resolved = |event: &Event| matches!(event, Event::SubroutineResolved { .. });
    assert!(events.iter().any(resolved));
    // There is nowhere else to go yet.
    ready_to_act(&mut game);
    assert!(!can_act(&game, hush));
}

#[test]
fn hush_moves_to_other_ice_with_a_click() {
    let mut game = table(&["palisade", "whitespace"], &["hush"]);
    let first = install(&mut game, "palisade", HQ);
    let second = install(&mut game, "whitespace", RD);
    quietly(&mut game, Side::Runner);
    let hush = install(&mut game, "hush", Destination::On(first));
    act(&mut game, hush);
    if kind(&game) == Some(DecisionKind::Target) {
        assert!(!offers(&game, Choice::Target(first)));
        choose(&mut game, Choice::Target(second));
    }
    assert_eq!(
        installed(&game, hush).expect("installed").host,
        Some(second)
    );
    assert!(!installed(&game, first).expect("installed").blank);
    assert!(installed(&game, second).expect("installed").blank);
}

#[test]
fn info_bounty_pays_for_a_run_on_the_mark() {
    let mut game = runner_turn(&[], &["info_bounty"]);
    install(&mut game, "info_bounty", RIG);
    assert_eq!(game.view(Side::Runner).mark, None);
    earn(&mut game);
    let mark = game.view(Side::Runner).mark.expect("they have a mark");
    assert!(CENTRALS.contains(&mark));
    assert_eq!(game.view(Side::Corp).mark, Some(mark));
    let other = CENTRALS.into_iter().find(|server| *server != mark);
    ready_to_act(&mut game);
    let before = credits(&game, Side::Runner);
    run_through(&mut game, other.expect("there are others"), &[]);
    assert_eq!(credits(&game, Side::Runner), before);
    run_through(&mut game, mark, &[]);
    assert_eq!(credits(&game, Side::Runner), before + 2);
    run_through(&mut game, mark, &[]);
    assert_eq!(credits(&game, Side::Runner), before + 2);
    quietly(&mut game, Side::Corp);
    assert_eq!(game.view(Side::Corp).mark, None);
}

#[test]
fn k2cp_turbine_leaves_ai_out() {
    let runner = ["k2cp_turbine", "abaasy", "tunnel_vision"];
    let mut game = runner_turn(&[], &runner);
    let decoder = install(&mut game, "abaasy", RIG);
    earn(&mut game);
    save_up(&mut game, 8);
    let ai = install(&mut game, "tunnel_vision", RIG);
    install(&mut game, "k2cp_turbine", RIG);
    assert_eq!(strength(&game, decoder), Some(3));
    assert_eq!(strength(&game, ai), Some(2));
}

#[test]
fn katorga_breakout_brings_a_card_back() {
    let mut game = runner_turn(&[], &["katorga_breakout", "sure_gamble"]);
    play(&mut game, "sure_gamble");
    play(&mut game, "katorga_breakout");
    choose(&mut game, Choice::Run(ServerId::Archives));
    while kind(&game) != Some(DecisionKind::Target) {
        let choice = game.decision().expect("running").options[0];
        choose(&mut game, choice);
    }
    let cards = hand_size(&game, Side::Runner);
    let back = game.decision().expect("a pick").options[0];
    choose(&mut game, back);
    assert_eq!(hand_size(&game, Side::Runner), cards + 1);
}

#[test]
fn matryoshka_turns_its_copies_down_and_up_again() {
    let doll = "matryoshka";
    let (mut game, ice) = against("palisade", &[doll, doll]);
    let outer = install(&mut game, doll, RIG);
    act(&mut game, outer);
    if kind(&game) == Some(DecisionKind::Target) {
        let copy = game.decision().expect("a pick").options[0];
        choose(&mut game, copy);
    }
    let dolls = |game: &Game| -> Vec<bool> {
        let hosted = game.view(Side::Corp).hosted;
        hosted.iter().map(|hosted| hosted.turned_down).collect()
    };
    assert_eq!(dolls(&game), [false]);
    save_up(&mut game, 8);
    face(&mut game, ServerId::Hq, ice);
    while strength(&game, outer) < strength(&game, ice) {
        use_paid(&mut game, outer, 3);
    }
    let pool = credits(&game, Side::Runner);
    assert_eq!(break_all(&mut game, outer, 2), 1);
    assert_eq!(credits(&game, Side::Runner), pool - 1);
    assert_eq!(dolls(&game), [true]);
    through(&mut game, &[]);
    assert_eq!(dolls(&game), [true]);
    earn(&mut game);
    assert_eq!(dolls(&game), [false]);
}

#[test]
fn nanuq_leaves_the_game_with_an_agenda() {
    let mut game = table(&["the_basalt_spire"], &["nanuq"]);
    install(&mut game, "the_basalt_spire", NEW);
    quietly(&mut game, Side::Runner);
    let bear = install(&mut game, "nanuq", RIG);
    run_through(&mut game, FIRST, &[Choice::Steal]);
    assert!(installed(&game, bear).is_none());
    assert_eq!(ids(&game.view(Side::Runner).own.removed), ["nanuq"]);
    assert!(!heap(&game).contains(&"nanuq"));
}

#[test]
fn nanuq_leaves_the_game_when_trashed() {
    let (mut game, _) = against("bloop", &["nanuq"]);
    let bear = install(&mut game, "nanuq", RIG);
    save_up(&mut game, 5);
    // Installing over it is the simplest way to trash it.
    let another = in_hand_or_draw(&mut game, "nanuq");
    choose(
        &mut game,
        Choice::Install {
            card: another,
            at: RIG,
        },
    );
    wait_for(&mut game, Choice::Trash(bear));
    assert_eq!(ids(&game.view(Side::Runner).own.removed), ["nanuq"]);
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
fn nga_sabotages_3_times() {
    let mut game = runner_turn(&[], &["nga"]);
    let nga = install(&mut game, "nga", RIG);
    for left in [2, 1, 0] {
        let before = game.view(Side::Corp).own.discard.len();
        run_through(&mut game, ServerId::Archives, &[Choice::Trigger(nga)]);
        assert_eq!(game.view(Side::Corp).own.discard.len(), before + 1);
        let there = installed(&game, nga).map(|nga| nga.counters[Counter::Power]);
        assert_eq!(there, (left > 0).then_some(left));
        earn(&mut game);
    }
}

#[test]
fn nova_plays_one_of_everything() {
    let nova = Deck::new("nova_initiumia_catalyst_impetus");
    let problems = nova.with("sure_gamble", 2).problems();
    assert!(problems.contains(&DeckProblem::TooManyCopies {
        card: "Sure Gamble",
        copies: 2,
        limit: 1,
    }));
}

#[test]
fn num_breaks_sentries_one_at_a_time() {
    let (mut game, ice) = against("karuna", &["num"]);
    let killer = install(&mut game, "num", RIG);
    save_up(&mut game, 6);
    face(&mut game, ServerId::Hq, ice);
    assert_eq!(break_all(&mut game, killer, 0), 1);
}

#[test]
fn orca_breaks_any_number_and_charges() {
    let (mut game, ice) = against("karuna", &["orca", "dr_nuka_vrolyck"]);
    let doctor = install(&mut game, "dr_nuka_vrolyck", RIG);
    save_up(&mut game, 14);
    let killer = install(&mut game, "orca", RIG);
    save_up(&mut game, 6);
    face(&mut game, ServerId::Hq, ice);
    if !can_use(&game, killer, 1) {
        use_paid(&mut game, killer, 2);
    }
    assert_eq!(break_all(&mut game, killer, 1), 2);
    choose(&mut game, Choice::Target(doctor));
    assert_eq!(on_card(&game, doctor, Counter::Power), 3);
}

#[test]
fn poison_vial_needs_something_broken_first() {
    let (mut game, ice) = against("karuna", &["num", "poison_vial"]);
    let killer = install(&mut game, "num", RIG);
    save_up(&mut game, 4);
    let vial = install(&mut game, "poison_vial", RIG);
    save_up(&mut game, 6);
    face(&mut game, ServerId::Hq, ice);
    assert!(paid(&game, vial).is_none());
    break_all(&mut game, killer, 0);
    let use_it = paid(&game, vial).expect("now it can be used");
    let events = choose(&mut game, use_it);
    assert_eq!(broken(&events), 1);
    assert_eq!(on_card(&game, vial, Counter::Power), 2);
}

#[test]
fn raindrops_make_the_best_of_subroutines() {
    let (mut game, ice) = against("palisade", &["raindrops_cut_stone"]);
    let cards = hand_size(&game, Side::Runner);
    let pool = credits(&game, Side::Runner);
    play(&mut game, "raindrops_cut_stone");
    choose(&mut game, Choice::Run(ServerId::Hq));
    through(&mut game, &[Choice::Rez(ice)]);
    // The one that ended the run counts.
    assert_eq!(hand_size(&game, Side::Runner), cards);
    assert_eq!(credits(&game, Side::Runner), pool - 1 + 3);
}

#[test]
fn reprise_takes_a_card_back_to_hq() {
    let mut game = table(&["the_basalt_spire", "palisade"], &["reprise"]);
    install(&mut game, "the_basalt_spire", NEW);
    let ice = install(&mut game, "palisade", RD);
    quietly(&mut game, Side::Runner);
    let reprise = in_hand(&game, Side::Runner, "reprise");
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Play(reprise)));
    run_through(&mut game, FIRST, &[Choice::Steal]);
    play(&mut game, "reprise");
    choose(&mut game, Choice::Target(ice));
    let hq = ids(&game.view(Side::Corp).own.hand);
    assert!(hq.contains(&"palisade"));
    choose(&mut game, Choice::Run(ServerId::Rd));
    assert!(game.view(Side::Runner).run.is_some());
}

#[test]
fn spark_of_inspiration_installs_the_first_program_for_10_less() {
    let mut game = runner_turn(&[], &["spark_of_inspiration", "nanuq"]);
    play(&mut game, "spark_of_inspiration");
    let install = game.decision().expect("a way to install it").options[0];
    assert!(matches!(install, Choice::Install { .. }));
    choose(&mut game, install);
    through(&mut game, &[]);
    let view = game.view(Side::Runner);
    assert_eq!(view.rig.len(), 1);
    assert_eq!(view.own.credits, 2);
    assert!(view.own.searching.is_empty());
}

#[test]
fn time_bomb_goes_off_on_its_third_turn() {
    let mut game = runner_turn(&[], &["time_bomb"]);
    ready_to_act(&mut game);
    let card = in_hand(&game, Side::Runner, "time_bomb");
    assert!(!offers(&game, Choice::Install { card, at: RIG }));
    run_through(&mut game, ServerId::Archives, &[]);
    let bomb = install(&mut game, "time_bomb", RIG);
    for counters in [2, 3] {
        earn(&mut game);
        assert_eq!(on_card(&game, bomb, Counter::Power), counters);
    }
    let before = game.view(Side::Corp).own.discard.len();
    next_action(&mut game, Side::Corp);
    let discarded = game.view(Side::Corp).own.discard.len();
    quietly(&mut game, Side::Runner);
    assert!(installed(&game, bomb).is_none());
    assert!(discarded >= before);
    assert!(game.view(Side::Corp).own.discard.len() >= discarded + 3);
}

#[test]
fn tremolo_is_cheaper_with_cybernetics() {
    let runner = ["tremolo", "zenit_chip_jz_2mj"];
    let (mut game, ice) = against("palisade", &runner);
    let fracter = install(&mut game, "tremolo", RIG);
    install(&mut game, "zenit_chip_jz_2mj", RIG);
    save_up(&mut game, 6);
    face(&mut game, ServerId::Hq, ice);
    while strength(&game, fracter) < strength(&game, ice) {
        use_paid(&mut game, fracter, 1);
    }
    let pool = credits(&game, Side::Runner);
    assert_eq!(break_all(&mut game, fracter, 0), 1);
    assert_eq!(credits(&game, Side::Runner), pool - 2);
}

#[test]
fn tsakhia_softens_the_first_encounter_at_a_server() {
    let (mut game, ice) = against("palisade", &["tsakhia_bankhar_gantulga"]);
    let tsakhia = install(&mut game, "tsakhia_bankhar_gantulga", RIG);
    quietly(&mut game, Side::Corp);
    wait_for(&mut game, Choice::Server(ServerId::Hq));
    let chosen = game.view(Side::Corp).chosen_servers;
    assert_eq!(chosen, [(tsakhia, ServerId::Hq)]);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert_eq!(damage(&events), Some((DamageKind::Net, 1)));
    let succeeded = |event: &Event| matches!(event, Event::RunSucceeded { .. });
    assert!(events.iter().any(succeeded));
    // Only the first encounter there.
    let events = run_through(&mut game, ServerId::Hq, &[]);
    assert!(!events.iter().any(succeeded));
}

#[test]
fn tunnel_vision_breaks_only_on_the_mark() {
    let mut game = table(&["palisade", "palisade", "palisade"], &["tunnel_vision"]);
    let servers = CENTRALS.map(|server| {
        let ice = install(&mut game, "palisade", Destination::Server(server));
        (server, ice)
    });
    quietly(&mut game, Side::Runner);
    let breaker = install(&mut game, "tunnel_vision", RIG);
    save_up(&mut game, 12);
    earn(&mut game);
    ready_to_act(&mut game);
    let mark = game.view(Side::Runner).mark.expect("they have a mark");
    for (server, ice) in servers {
        face(&mut game, server, ice);
        use_paid(&mut game, breaker, 2);
        assert_eq!(can_use(&game, breaker, 1), server == mark);
        through(&mut game, &[]);
    }
}

#[test]
fn wake_implant_saves_up_for_r_and_d() {
    let mut game = runner_turn(&[], &["wake_implant_v2a_jrj"]);
    let implant = install(&mut game, "wake_implant_v2a_jrj", RIG);
    run_through(&mut game, ServerId::Hq, &[]);
    run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!(on_card(&game, implant, Counter::Power), 2);
    let choices = [Choice::Trigger(implant), Choice::Option(1)];
    let events = run_through(&mut game, ServerId::Rd, &choices);
    assert_eq!(accessed(&events), 3);
    assert_eq!(on_card(&game, implant, Counter::Power), 0);
}

#[test]
fn world_tree_trades_a_card_for_one_of_its_type() {
    let runner = ["world_tree", "leech", "nanuq"];
    let mut game = runner_turn(&[], &runner);
    save_up(&mut game, 10);
    let tree = install(&mut game, "world_tree", RIG);
    let leech = install(&mut game, "leech", RIG);
    run(&mut game, ServerId::Archives);
    wait_for(&mut game, Choice::Trigger(tree));
    // The leech is all there is to trash.
    if offers(&game, Choice::Target(leech)) {
        choose(&mut game, Choice::Target(leech));
    }
    assert!(installed(&game, leech).is_none());
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    let options = game.decision().expect("an install").options.clone();
    let deck = game.view(Side::Runner).own.searching;
    let bear = deck.iter().find(|card| card.def.id == "nanuq");
    let bear = bear.expect("in the stack").id;
    assert!(options.contains(&Choice::Install {
        card: bear,
        at: RIG
    }));
    let pool = credits(&game, Side::Runner);
    choose(
        &mut game,
        Choice::Install {
            card: bear,
            at: RIG,
        },
    );
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Runner), pool - 1);
}

#[test]
fn zenit_chip_draws_for_the_first_run_on_a_central() {
    let mut game = runner_turn(&[], &["zenit_chip_jz_2mj"]);
    install(&mut game, "zenit_chip_jz_2mj", RIG);
    assert_eq!(game.view(Side::Runner).core_damage, 1);
    let cards = hand_size(&game, Side::Runner);
    run_through(&mut game, ServerId::Archives, &[]);
    run_through(&mut game, ServerId::Archives, &[]);
    assert_eq!(hand_size(&game, Side::Runner), cards + 1);
}

#[test]
fn undo_stops_at_a_new_mark() {
    let marked = Event::Marked {
        server: ServerId::Hq,
    };
    assert!(marked.prevents_undo());
}
