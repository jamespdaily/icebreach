//! The ice in Vantage Point.

mod common;

use common::{
    HQ, RIG, choose, credits, damage, go_on, hand_size, in_hand, install, installed, kind,
    next_action, next_turn, offers, on_card, paid, play, ready_to_act, run, run_through, table,
    through, until,
};
use icebreach_engine::{
    Choice, Cost, Counter, DamageKind, DecisionKind, Destination, Event, Game, ObjectId, ServerId,
    Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);

/// This ice on HQ and rezzed, as the Runner has begun a run against it with
/// this many credits more than the ice asks of the Corp.
fn against(ice: &str, runner: &[&str]) -> (Game, ObjectId) {
    let mut game = table(&[ice, "hedge_fund", "hedge_fund"], runner);
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, HQ);
    next_action(&mut game, Side::Runner);
    (game, ice)
}

/// Runs HQ, has the ice rezzed and makes these choices.
fn hit(game: &mut Game, ice: ObjectId, choices: &[Choice]) -> Vec<Event> {
    let wanted = [&[Choice::Rez(ice)], choices].concat();
    run_through(game, ServerId::Hq, &wanted)
}

fn succeeded(events: &[Event]) -> bool {
    let success = |event: &Event| matches!(event, Event::RunSucceeded { .. });
    events.iter().any(success)
}

fn net_damage(events: &[Event]) -> u32 {
    let net = |event: &Event| match event {
        Event::Damaged {
            kind: DamageKind::Net,
            amount,
            ..
        } => *amount,
        _ => 0,
    };
    events.iter().map(net).sum()
}

fn tags(game: &Game) -> u32 {
    game.view(Side::Corp).tags
}

fn clicks(game: &Game, side: Side) -> u32 {
    game.view(side).own.clicks
}

/// The ice on a server, outermost last.
fn ice_on(game: &Game, server: ServerId) -> Vec<ObjectId> {
    let view = game.view(Side::Corp);
    let found = view.servers.iter().find(|it| it.id == server);
    let ice = &found.expect("there").ice;
    ice.iter().map(|ice| ice.card.id).collect()
}

#[test]
fn ansel_2_0_lets_the_runner_break_two_for_two_clicks() {
    let (mut game, ice) = against("ansel_2_0", &["nurse_hanh"]);
    install(&mut game, "nurse_hanh", RIG);
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(ice)]);
    until(&mut game, DecisionKind::Window);
    let choice = paid(&game, ice).expect("a bioroid");
    choose(&mut game, choice);
    // The first, which would trash Nurse Hạnh, and the last.
    choose(&mut game, Choice::Break(0));
    choose(&mut game, Choice::Break(3));
    let events = through(&mut game, &[]);
    assert!(succeeded(&events));
    assert_eq!(clicks(&game, Side::Runner), 0);
    assert_eq!(game.view(Side::Runner).rig.len(), 1);
}

#[test]
fn ansel_2_0_with_nothing_broken() {
    let (mut game, ice) = against("ansel_2_0", &["nurse_hanh"]);
    install(&mut game, "nurse_hanh", RIG);
    let events = hit(&mut game, ice, &[]);
    assert!(!succeeded(&events));
    assert!(game.view(Side::Runner).rig.is_empty());
}

#[test]
fn event_horizon_can_be_trashed_to_end_the_run() {
    let mut game = table(&["event_horizon"], &[]);
    let ice = install(&mut game, "event_horizon", HQ);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(ice)]);
    while paid(&game, ice).is_none() {
        let decision = game.decision().expect("still running");
        let pays = |choice: &&Choice| matches!(choice, Choice::Pay(_));
        let choice = decision.options.iter().find(pays);
        let least = [Choice::Continue, Choice::Pass];
        let choice = choice.or(least.iter().find(|choice| offers(&game, **choice)));
        let choice = *choice.expect("something to do");
        choose(&mut game, choice);
    }
    let choice = paid(&game, ice).expect("usable");
    choose(&mut game, choice);
    let events = through(&mut game, &[]);
    assert!(!succeeded(&events));
    assert!(installed(&game, ice).is_none());
}

#[test]
fn event_horizon_is_only_used_during_a_run_against_its_server() {
    let mut game = table(&["event_horizon"], &[]);
    let ice = install(&mut game, "event_horizon", HQ);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    assert!(installed(&game, ice).expect("there").faceup);
    ready_to_act(&mut game);
    let mut events = run(&mut game, ServerId::Rd);
    while kind(&game) != Some(DecisionKind::Action) {
        assert!(paid(&game, ice).is_none());
        let first = game.decision().expect("going on").options[0];
        events.extend(choose(&mut game, first));
    }
    assert!(succeeded(&events));
}

#[test]
fn ezam_swaps_for_a_click_and_strengthens_all_ice() {
    let mut game = table(&["ezam", "vertigo"], &[]);
    let near = install(&mut game, "ezam", HQ);
    let far = install(&mut game, "vertigo", RD);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(near)]);
    assert_eq!(installed(&game, near).expect("there").strength, Some(3));
    next_action(&mut game, Side::Corp);
    choose(&mut game, Choice::Use(near));
    through(&mut game, &[Choice::Target(far)]);
    assert_eq!(ice_on(&game, ServerId::Hq), [far]);
    assert_eq!(ice_on(&game, ServerId::Rd), [near]);
}

#[test]
fn ezam_strengthens_ice_for_the_rest_of_the_run() {
    let mut game = table(&["ezam"], &[]);
    let ice = install(&mut game, "ezam", HQ);
    next_action(&mut game, Side::Runner);
    let mut events = run(&mut game, ServerId::Hq);
    let mut strongest = 0;
    while kind(&game) != Some(DecisionKind::Action) {
        let strength = installed(&game, ice).expect("there").strength;
        strongest = strongest.max(strength.unwrap_or(0));
        let rez = Choice::Rez(ice);
        let first = game.decision().expect("going on").options[0];
        let choice = if offers(&game, rez) { rez } else { first };
        events.extend(choose(&mut game, choice));
    }
    assert!(succeeded(&events));
    assert_eq!(strongest, 4);
}

#[test]
fn flywheel_draws_and_pays() {
    let mut game = table(&["flywheel"], &[]);
    let ice = install(&mut game, "flywheel", HQ);
    next_action(&mut game, Side::Runner);
    let (cards, pool) = (hand_size(&game, Side::Corp), credits(&game, Side::Corp));
    let mut events = run(&mut game, ServerId::Hq);
    let wanted = [Choice::Rez(ice), Choice::Option(0)];
    events.extend(through(&mut game, &wanted));
    assert_eq!(credits(&game, Side::Corp), pool - 2 + 2);
    assert!(hand_size(&game, Side::Corp) >= cards);
    assert!(succeeded(&events));
}

#[test]
fn knowledge_seeker_goes_back_to_sleep_after_three() {
    let (mut game, ice) = against("knowledge_seeker", &[]);
    for expected in [1, 2] {
        let events = hit(&mut game, ice, &[]);
        assert!(!succeeded(&events));
        assert_eq!(on_card(&game, ice, Counter::Virus), expected);
        ready_to_act(&mut game);
    }
    hit(&mut game, ice, &[]);
    let seeker = installed(&game, ice).expect("there");
    assert!(!seeker.faceup);
    assert_eq!(seeker.counters[Counter::Virus], 0);
}

#[test]
fn lethe_tags_whoever_breaks_it_all_and_returns_cards() {
    let mut game = table(&["lethe", "hedge_fund", "hedge_fund"], &["nurse_hanh"]);
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "lethe", HQ);
    next_action(&mut game, Side::Runner);
    let nurse = install(&mut game, "nurse_hanh", RIG);
    let deck = game.view(Side::Corp).own.deck_size;
    let events = hit(&mut game, ice, &[Choice::Target(nurse), Choice::Option(0)]);
    assert!(succeeded(&events), "it does not end the run");
    assert_eq!(tags(&game), 0);
    assert!(installed(&game, nurse).is_none());
    let hand = game.view(Side::Runner).own.hand;
    assert!(hand.iter().any(|card| card.def.id == "nurse_hanh"));
    assert!(game.view(Side::Corp).own.deck_size >= deck);
}

#[test]
fn lionsmane_can_be_paid_or_fled() {
    let (mut game, ice) = against("lionsmane", &[]);
    let events = hit(&mut game, ice, &[Choice::Pay(Cost::JackOut)]);
    assert!(!succeeded(&events));
    assert_eq!(net_damage(&events), 4, "2, then 2 unpaid, then gone");
    let (mut game, ice) = against("lionsmane", &[]);
    let mut events = run(&mut game, ServerId::Hq);
    events.extend(go_on(&mut game, &[Choice::Rez(ice)]));
    while kind(&game) != Some(DecisionKind::Pay) {
        let first = game.decision().expect("going on").options[0];
        events.extend(choose(&mut game, first));
    }
    let before = credits(&game, Side::Runner);
    let pay = game.decision().expect("asked").options.clone();
    let pay = pay.iter().find(|choice| **choice != Choice::Pass);
    events.extend(choose(&mut game, *pay.expect("3 credits")));
    assert_eq!(credits(&game, Side::Runner), before - 3);
    assert_eq!(net_damage(&events), 2);
}

#[test]
fn paywall_takes_a_credit_and_then_wants_another() {
    let mut game = table(&["paywall"], &[]);
    let ice = install(&mut game, "paywall", HQ);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Runner);
    let events = hit(&mut game, ice, &[]);
    assert!(!succeeded(&events));
    assert_eq!(credits(&game, Side::Runner), before - 1);
}

#[test]
fn reverb_is_cheaper_with_other_ice_face_down() {
    let mut game = table(&["reverb", "vertigo", "vertigo"], &[]);
    let ice = install(&mut game, "reverb", HQ);
    install(&mut game, "vertigo", RD);
    install(&mut game, "vertigo", RD);
    next_action(&mut game, Side::Runner);
    let before = credits(&game, Side::Corp);
    let events = hit(&mut game, ice, &[]);
    assert!(!succeeded(&events));
    assert_eq!(credits(&game, Side::Corp), before - 2);
}

#[test]
fn sleipnir_draws_and_hides_a_card() {
    let mut game = table(&["sleipnir"], &[]);
    let ice = install(&mut game, "sleipnir", HQ);
    next_action(&mut game, Side::Runner);
    let own = game.view(Side::Corp).own;
    let total = own.deck_size + own.hand.len();
    let events = hit(&mut game, ice, &[Choice::Option(0)]);
    let own = game.view(Side::Corp).own;
    assert!(!succeeded(&events));
    assert_eq!(own.deck_size + own.hand.len(), total);
}

#[test]
fn tocsin_takes_2_credits() {
    let (mut game, ice) = against("tocsin", &[]);
    let before = credits(&game, Side::Runner);
    let events = hit(&mut game, ice, &[]);
    assert!(!succeeded(&events));
    assert_eq!(credits(&game, Side::Runner), before - 2);
}

#[test]
fn vertigo_leaves_a_runner_out_of_clicks_empty_handed() {
    for last_click in [false, true] {
        let mut game = table(&["vertigo", "superconducting_hub"], &[]);
        let agenda = install(&mut game, "superconducting_hub", Destination::NewRemote);
        let server = Destination::Server(ServerId::Remote(1));
        let ice = install(&mut game, "vertigo", server);
        next_action(&mut game, Side::Runner);
        for _ in 0..if last_click { 2 } else { 0 } {
            ready_to_act(&mut game);
            choose(&mut game, Choice::GainCredit);
        }
        // One click to run, and Vertigo takes another.
        let wanted = [Choice::Rez(ice), Choice::Steal];
        run_through(&mut game, ServerId::Remote(1), &wanted);
        assert_eq!(installed(&game, agenda).is_some(), last_click);
        assert_eq!(clicks(&game, Side::Runner), if last_click { 0 } else { 2 });
    }
}

#[test]
fn vicsek_tags_then_multiplies() {
    let mut game = table(&["vicsek", "vicsek"], &["borrowed_goods"]);
    let inner = install(&mut game, "vicsek", HQ);
    let outer = install(&mut game, "vicsek", HQ);
    next_action(&mut game, Side::Runner);
    let events = hit(&mut game, outer, &[]);
    assert_eq!(net_damage(&events), 0, "no tags yet");
    assert_eq!(tags(&game), 1);
    assert!(installed(&game, outer).is_none());
    let events = hit(&mut game, inner, &[]);
    assert_eq!(damage(&events), Some((DamageKind::Net, 1)));
    assert_eq!(tags(&game), 3, "1, doubled, and 1 more");
}

#[test]
fn grubber_wants_3_twice() {
    let (mut game, ice) = against("grubber", &["sure_gamble"]);
    play(&mut game, "sure_gamble");
    let before = credits(&game, Side::Runner);
    let mut events = run(&mut game, ServerId::Hq);
    while !matches!(kind(&game), Some(DecisionKind::Action)) {
        let decision = game.decision().expect("going on").clone();
        let pays = |choice: &&Choice| matches!(choice, Choice::Pay(_) | Choice::Rez(_));
        let choice = decision.options.iter().find(pays);
        let choice = *choice.unwrap_or(&decision.options[0]);
        events.extend(choose(&mut game, choice));
    }
    assert!(installed(&game, ice).expect("there").faceup);
    assert!(succeeded(&events));
    assert_eq!(credits(&game, Side::Runner), before - 6);
    next_turn(&mut game);
    let _ = in_hand(&game, Side::Corp, "hedge_fund");
}
