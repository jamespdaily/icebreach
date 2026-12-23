//! The ice in Rebellion Without Rehearsal.

mod common;

use common::{
    HQ, RIG, choose, credits, damage, face, go_on, hand_size, in_hand, install, installed, kind,
    next_action, offers, on_card, paid, play, run, run_through, skip_to, table, take_trigger,
    through,
};
use icebreach_engine::{
    Choice, Counter, DamageKind, DecisionKind, Destination, Event, Game, ObjectId, ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);

/// This ice on HQ, a rich Corp, and a Runner about to act.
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

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

fn rig(game: &Game) -> usize {
    game.view(Side::Runner).rig.len()
}

fn tags(game: &Game) -> u32 {
    game.view(Side::Corp).tags
}

/// The ice on a server, outermost last.
fn ice_on(game: &Game, server: ServerId) -> Vec<ObjectId> {
    let view = game.view(Side::Corp);
    let found = view.servers.iter().find(|it| it.id == server);
    let ice = &found.expect("there").ice;
    ice.iter().map(|ice| ice.card.id).collect()
}

#[test]
fn boto_ends_the_run_for_a_card() {
    let (mut game, ice) = against("boto", &["coalescence"]);
    install(&mut game, "coalescence", RIG);
    let held = hand_size(&game, Side::Corp);
    face(&mut game, ServerId::Hq, ice);
    let mut events = Vec::new();
    while !offers(&game, Choice::Option(0)) {
        events.extend(choose(&mut game, Choice::Pass));
    }
    assert_eq!(damage(&events), Some((DamageKind::Net, 2)));
    assert_eq!(game.decision().expect("asked").side, Side::Corp);
    events.extend(choose(&mut game, Choice::Option(0)));
    let card = game.decision().expect("which card").options[0];
    events.extend(choose(&mut game, card));
    events.extend(through(&mut game, &[]));
    assert!(!succeeded(&events));
    assert_eq!(hand_size(&game, Side::Corp), held - 1);
}

#[test]
fn capacitor_charges_with_tags() {
    let runner = ["eye_for_an_eye", "coalescence"];
    let mut game = table(&["capacitor", "hedge_fund"], &runner);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "capacitor", RD);
    next_action(&mut game, Side::Runner);
    install(&mut game, "coalescence", RIG);
    face(&mut game, ServerId::Rd, ice);
    assert_eq!(strength(&game, ice), Some(3));
    let before = credits(&game, Side::Corp);
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Corp), before);
    play(&mut game, "eye_for_an_eye");
    through(&mut game, &[]);
    assert_eq!(tags(&game), 1);
    assert_eq!(strength(&game, ice), Some(5));
    let before = credits(&game, Side::Corp);
    let events = run_through(&mut game, ServerId::Rd, &[]);
    assert!(!succeeded(&events));
    assert_eq!(credits(&game, Side::Corp), before + 1);
}

#[test]
fn cloud_eater_bites_again_the_turn_it_is_rezzed() {
    let (mut game, ice) = against("cloud_eater", &["coalescence", "coalescence"]);
    install(&mut game, "coalescence", RIG);
    install(&mut game, "coalescence", RIG);
    face(&mut game, ServerId::Hq, ice);
    skip_to(&mut game, DecisionKind::Pay);
    // One subroutine trashed one, tagged twice and dealt 3 damage.
    assert_eq!((rig(&game), tags(&game)), (1, 2));
    choose(&mut game, Choice::Pass);
    through(&mut game, &[]);
    assert_eq!(rig(&game), 0);
    // Next turn it does that no more.
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    for _ in 0..3 {
        choose(&mut game, Choice::Draw);
    }
    let before = tags(&game);
    let events = hit(&mut game, ice, &[]);
    assert!(succeeded(&events));
    assert_eq!(tags(&game), before + 2);
}

#[test]
fn hammer_lets_other_breakers_break_only_one() {
    let (mut game, ice) = against("hammer", &["boi_tata"]);
    let killer = install(&mut game, "boi_tata", RIG);
    choose(&mut game, Choice::GainCredit);
    choose(&mut game, Choice::GainCredit);
    choose(&mut game, Choice::GainCredit);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    for _ in 0..2 {
        choose(&mut game, Choice::GainCredit);
    }
    face(&mut game, ServerId::Hq, ice);
    let boost = paid(&game, killer).expect("it can get stronger");
    choose(&mut game, boost);
    let interface = paid(&game, killer).expect("it can break");
    choose(&mut game, interface);
    choose(&mut game, Choice::Break(0));
    choose(&mut game, Choice::Break(1));
    let run = game.view(Side::Runner).run.expect("running");
    let broken = run.encounter.expect("an encounter").broken;
    assert_eq!(broken, [true, true, false], "a killer breaks more");
    let events = through(&mut game, &[]);
    assert!(succeeded(&events));
    assert_eq!((tags(&game), rig(&game)), (0, 1), "killers are safe");
}

#[test]
fn hammer_stops_a_bioroid_breaker_after_one() {
    let (mut game, ice) = against("hammer", &["mayfly"]);
    let ai = install(&mut game, "mayfly", RIG);
    for _ in 0..2 {
        next_action(&mut game, Side::Corp);
        next_action(&mut game, Side::Runner);
    }
    face(&mut game, ServerId::Hq, ice);
    let mut broken = 0;
    while let Some(ability) = paid(&game, ai).filter(|_| credits(&game, Side::Runner) > 0) {
        choose(&mut game, ability);
        if kind(&game) == Some(DecisionKind::Break) {
            let first = game.decision().expect("breaking").options[0];
            choose(&mut game, first);
        }
        let run = game.view(Side::Runner).run.expect("running");
        let encounter = run.encounter.expect("an encounter");
        broken = encounter.broken.iter().filter(|broken| **broken).count();
    }
    assert_eq!(broken, 1);
    through(&mut game, &[]);
}

#[test]
fn logjam_grows_with_what_archives_shows() {
    let (mut game, ice) = against("logjam", &["coalescence"]);
    install(&mut game, "coalescence", RIG);
    face(&mut game, ServerId::Hq, ice);
    // Two Hedge Funds are one card type.
    assert_eq!(on_card(&game, ice, Counter::Advancement), 2);
    assert_eq!(strength(&game, ice), Some(2));
    let before = credits(&game, Side::Corp);
    let events = through(&mut game, &[]);
    assert!(!succeeded(&events));
    assert_eq!(credits(&game, Side::Corp), before + 2);
}

#[test]
fn lycian_multi_munition_is_what_the_corp_says_for_a_turn() {
    // Barrier, then code gate, then all three.
    for (option, stops, costs_a_click) in [(0, true, false), (1, false, true), (6, true, true)] {
        let (mut game, ice) = against("lycian_multi_munition", &[]);
        let clicks = game.view(Side::Runner).own.clicks;
        let before = credits(&game, Side::Runner);
        let events = hit(&mut game, ice, &[Choice::Option(option)]);
        assert_eq!(succeeded(&events), !stops, "option {option}");
        let own = game.view(Side::Runner).own;
        let lost = u32::from(costs_a_click);
        assert_eq!(own.clicks, clicks - 1 - lost);
        assert_eq!(own.credits, before - lost);
        next_action(&mut game, Side::Corp);
        let ice = installed(&game, ice).expect("there");
        assert!(!ice.faceup, "it hides when the turn ends");
    }
}

#[test]
fn piranhas_end_the_run_of_a_smaller_hand() {
    let (mut game, ice) = against("piranhas", &["coalescence", "coalescence"]);
    install(&mut game, "coalescence", RIG);
    install(&mut game, "coalescence", RIG);
    let cost = icebreach_engine::Cost::TakeBadPublicity(1);
    let choices = [Choice::RezWith { card: ice, cost }, Choice::Option(0)];
    let events = run_through(&mut game, ServerId::Hq, &choices);
    assert_eq!(damage(&events), Some((DamageKind::Net, 1)));
    let more = hand_size(&game, Side::Corp) > hand_size(&game, Side::Runner);
    assert_eq!(succeeded(&events), !more);
}

#[test]
fn seraph_offers_three_ways_to_hurt() {
    let (mut game, ice) = against("seraph", &[]);
    let before = credits(&game, Side::Runner);
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(ice)]);
    skip_to(&mut game, DecisionKind::Pay);
    let decision = game.decision().expect("asked").clone();
    assert_eq!(decision.side, Side::Runner);
    assert_eq!(decision.options.len(), 3);
    let mut events = choose(&mut game, Choice::Pass);
    events.extend(through(&mut game, &[]));
    assert_eq!((before, credits(&game, Side::Runner)), (5, 0));
    assert_eq!(damage(&events), Some((DamageKind::Net, 2)));
    assert_eq!(tags(&game), 1);
    assert!(succeeded(&events));
}

#[test]
fn sorocaban_blade_trashes_one_card_an_encounter() {
    let runner = ["friend_of_a_friend", "coalescence"];
    let (mut game, ice) = against("sorocaban_blade", &runner);
    install(&mut game, "friend_of_a_friend", RIG);
    install(&mut game, "coalescence", RIG);
    hit(&mut game, ice, &[]);
    assert_eq!(rig(&game), 1);
    hit(&mut game, ice, &[]);
    assert_eq!(rig(&game), 0);
}

#[test]
fn descent_ends_runs_and_buries_agendas() {
    let mut game = table(&["descent", "kingmaking"], &[]);
    let card = in_hand(&game, Side::Corp, "descent");
    let deck = game.view(Side::Corp).own.deck_size;
    choose(&mut game, Choice::Use(card));
    let agenda = in_hand(&game, Side::Corp, "kingmaking");
    let mut events = go_on(&mut game, &[Choice::Target(agenda)]);
    events.extend(go_on(&mut game, &[Choice::Done]));
    assert!(events.iter().any(|e| matches!(e, Event::Revealed { .. })));
    assert_eq!(game.view(Side::Corp).own.deck_size, deck - 1 + 1);
}

#[test]
fn descent_returns_to_hq() {
    let (mut game, ice) = against("descent", &[]);
    let events = hit(&mut game, ice, &[]);
    assert!(!succeeded(&events));
    while !offers(&game, Choice::Trigger(ice)) {
        let least = game.decision().expect("the game goes on").options[0];
        choose(&mut game, least);
    }
    let held = hand_size(&game, Side::Corp);
    take_trigger(&mut game);
    assert!(installed(&game, ice).is_none());
    assert_eq!(
        hand_size(&game, Side::Corp),
        held + 2,
        "and the turn's draw"
    );
}

#[test]
fn tributary_flows_to_where_the_runner_goes() {
    let mut game = table(&["tributary", "palisade", "hedge_fund"], &[]);
    play(&mut game, "hedge_fund");
    let river = install(&mut game, "tributary", HQ);
    let wall = install(&mut game, "palisade", RD);
    next_action(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(river)]);
    next_action(&mut game, Side::Corp);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Rd);
    choose(&mut game, Choice::Trigger(river));
    assert_eq!(ice_on(&game, ServerId::Rd), [wall, river]);
    assert_eq!(ice_on(&game, ServerId::Hq), []);
    through(&mut game, &[Choice::Rez(wall)]);
    assert_eq!(strength(&game, wall), Some(2), "only during the run");
}
