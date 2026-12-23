//! Ice, subroutines and icebreakers.

mod common;

use common::{
    choose, corp_deck, go_on, install, installed, kind, offers, pass_to, play, ready_to_act, run,
    runner_deck, started, started_with, until,
};
use icebreach_engine::Choice::{Break, Continue, Done, JackOut, Pass};
use icebreach_engine::{
    Ability, Choice, Cost, DecisionKind, Destination, Effect, Event, Game, ObjectId, ServerId, Side,
};

const HQ: Destination = Destination::Server(ServerId::Hq);

/// A paid ability of this card: its first that breaks, or its first that does
/// not.
fn paid(game: &Game, card: ObjectId, breaks: bool) -> Choice {
    let def = installed(game, card).and_then(|installed| installed.card.known);
    let abilities = &def.expect("the card is installed").def.abilities;
    let ability = abilities.iter().position(|ability| {
        matches!(ability, Ability::Paid { effects, .. }
            if matches!(effects[0], Effect::Break { .. }) == breaks)
    });
    Choice::UsePaid {
        card,
        ability: ability.expect("the card has one"),
    }
}

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

fn runner_credits(game: &Game) -> u32 {
    game.view(Side::Runner).own.credits
}

fn ended_unsuccessfully(events: &[Event]) -> bool {
    let ended = |e: &Event| {
        matches!(
            e,
            Event::RunEnded {
                successful: false,
                ..
            }
        )
    };
    events.iter().any(ended)
}

fn resolved(events: &[Event]) -> usize {
    let resolved = |e: &&Event| matches!(e, Event::SubroutineResolved { .. });
    events.iter().filter(resolved).count()
}

/// Rezzes the ice being approached, which must be offered.
fn rez(game: &mut Game, ice: ObjectId) -> Vec<Event> {
    until(game, DecisionKind::Window);
    choose(game, Choice::Rez(ice))
}

/// The Runner's turn, with this ice on HQ and this deck of Runner cards.
fn against_ice(ice: &str, runner: &str) -> (Game, ObjectId) {
    let mut game = started(corp_deck(ice, 40), runner_deck(runner, 40));
    let ice = install(&mut game, ice, HQ);
    pass_to(&mut game, Side::Runner);
    (game, ice)
}

/// Passes turns until the Runner has at least this many credits at the start
/// of their turn.
fn save_up(game: &mut Game, credits: u32) {
    while runner_credits(game) < credits {
        pass_to(game, Side::Corp);
        pass_to(game, Side::Runner);
    }
}

#[test]
fn unrezzed_ice_is_passed() {
    let (mut game, ice) = against_ice("palisade", "sure_gamble");
    assert!(!offers(&game, Choice::Rez(ice)));
    run(&mut game, ServerId::Hq);
    assert!(offers(&game, Choice::Rez(ice)));
    let events = go_on(&mut game, &[Pass, Continue]);
    assert!(events.contains(&Event::IcePassed { rezzed: false }));
    assert!(events.iter().any(|e| matches!(e, Event::Accessed { .. })));
}

#[test]
fn ice_is_rezzed_only_when_it_is_approached() {
    let mut game = started(corp_deck("tithe", 40), runner_deck("sure_gamble", 40));
    let inner = install(&mut game, "tithe", HQ);
    let outer = install(&mut game, "tithe", HQ);
    let elsewhere = install(&mut game, "tithe", Destination::Server(ServerId::Rd));
    pass_to(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    let offered = |game: &Game| [inner, outer, elsewhere].map(|i| offers(game, Choice::Rez(i)));
    assert_eq!(offered(&game), [false, true, false]);
    choose(&mut game, Pass);
    choose(&mut game, Continue);
    assert_eq!(offered(&game), [true, false, false]);
}

#[test]
fn an_unbroken_palisade_ends_the_run() {
    let (mut game, ice) = against_ice("palisade", "sure_gamble");
    run(&mut game, ServerId::Hq);
    let events = rez(&mut game, ice);
    assert_eq!(resolved(&events), 1);
    assert!(ended_unsuccessfully(&events));
    assert_eq!(kind(&game), Some(DecisionKind::Action));
    // It stays rezzed for the next run.
    let events = run(&mut game, ServerId::Hq);
    assert!(ended_unsuccessfully(&events));
}

#[test]
fn palisade_is_stronger_on_a_remote() {
    let mut game = started(corp_deck("palisade", 40), runner_deck("sure_gamble", 40));
    let central = install(&mut game, "palisade", HQ);
    let far = install(&mut game, "palisade", Destination::NewRemote);
    pass_to(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    rez(&mut game, central);
    ready_to_act(&mut game);
    pass_to(&mut game, Side::Corp);
    pass_to(&mut game, Side::Runner);
    run(&mut game, ServerId::Remote(1));
    rez(&mut game, far);
    assert_eq!(strength(&game, central), Some(2));
    assert_eq!(strength(&game, far), Some(4));
}

#[test]
fn tread_lightly_makes_ice_cost_3_more_to_rez() {
    let mut game = started(corp_deck("palisade", 40), runner_deck("tread_lightly", 40));
    let ice = install(&mut game, "palisade", HQ);
    // 7 credits: enough for 6, but not for a second rez.
    pass_to(&mut game, Side::Runner);
    assert_eq!(game.view(Side::Corp).own.credits, 7);
    play(&mut game, "tread_lightly");
    choose(&mut game, Choice::Run(ServerId::Hq));
    rez(&mut game, ice);
    assert_eq!(game.view(Side::Corp).own.credits, 1);
}

#[test]
fn an_icebreaker_must_be_strong_enough_and_the_right_kind() {
    let runner = runner_deck("cleaver", 20).with("unity", 20);
    let mut game = started_with(
        corp_deck("palisade", 40),
        runner,
        &["palisade", "cleaver", "unity"],
    );
    install(&mut game, "palisade", Destination::NewRemote);
    pass_to(&mut game, Side::Runner);
    save_up(&mut game, 12);
    let cleaver = install(&mut game, "cleaver", Destination::Rig);
    let unity = install(&mut game, "unity", Destination::Rig);
    run(&mut game, ServerId::Remote(1));
    let ice = game.view(Side::Corp).servers[3].ice[0].card.id;
    rez(&mut game, ice);

    // Strength 3 against 4.
    assert!(!offers(&game, paid(&game, cleaver, true)));
    let choice = paid(&game, cleaver, false);
    choose(&mut game, choice);
    assert_eq!(strength(&game, cleaver), Some(4));
    let choice = paid(&game, unity, false);
    choose(&mut game, choice);
    choose(&mut game, choice);
    assert_eq!(strength(&game, unity), Some(5));
    // Unity is strong enough, but this is not a code gate.
    assert!(!offers(&game, paid(&game, unity, true)));

    let before = runner_credits(&game);
    let choice = paid(&game, cleaver, true);
    let events = choose(&mut game, choice);
    assert!(events.contains(&Event::SubroutineBroken {
        card: ice,
        index: 0
    }));
    assert_eq!(runner_credits(&game), before - 1);
    let events = go_on(&mut game, &[Pass]);
    assert_eq!(resolved(&events), 0);
    assert_eq!(kind(&game), Some(DecisionKind::JackOut));
    // The extra strength is gone.
    assert_eq!(strength(&game, cleaver), Some(3));
}

#[test]
fn unity_gains_1_strength_for_each_icebreaker() {
    let runner = runner_deck("unity", 20).with("cleaver", 20);
    let mut game = started_with(
        corp_deck("whitespace", 40),
        runner,
        &["unity", "unity", "cleaver"],
    );
    let ice = install(&mut game, "whitespace", HQ);
    pass_to(&mut game, Side::Runner);
    save_up(&mut game, 12);
    let unity = install(&mut game, "unity", Destination::Rig);
    let other = install(&mut game, "unity", Destination::Rig);
    install(&mut game, "cleaver", Destination::Rig);
    run(&mut game, ServerId::Hq);
    rez(&mut game, ice);
    let choice = paid(&game, unity, false);
    choose(&mut game, choice);
    assert_eq!(strength(&game, unity), Some(4));
    assert_eq!(strength(&game, other), Some(1));
}

#[test]
fn whitespace_counts_credits_after_taking_some() {
    for (credits, ends) in [(9, true), (10, false)] {
        let (mut game, ice) = against_ice("whitespace", "vrcation");
        save_up(&mut game, 9);
        while runner_credits(&game) < credits {
            choose(&mut game, Choice::GainCredit);
        }
        assert_eq!(runner_credits(&game), credits, "saved exactly enough");
        run(&mut game, ServerId::Hq);
        let events = rez(&mut game, ice);
        assert_eq!(runner_credits(&game), credits - 3);
        assert_eq!(ended_unsuccessfully(&events), ends);
    }
}

#[test]
fn whitespace_ignores_credits_on_overclock() {
    let (mut game, ice) = against_ice("whitespace", "overclock");
    play(&mut game, "overclock");
    choose(&mut game, Choice::Run(ServerId::Hq));
    let events = rez(&mut game, ice);
    assert_eq!(runner_credits(&game), 1);
    assert!(ended_unsuccessfully(&events));
    assert!(game.view(Side::Runner).play_area.is_empty());
}

#[test]
fn jacking_out_of_karuna_skips_its_second_subroutine() {
    let (mut game, ice) = against_ice("karuna", "sure_gamble");
    run(&mut game, ServerId::Hq);
    rez(&mut game, ice);
    assert_eq!(kind(&game), Some(DecisionKind::JackOut));
    assert_eq!(game.view(Side::Runner).own.hand.len(), 3);
    let events = choose(&mut game, JackOut);
    assert_eq!(resolved(&events), 0);
    assert!(ended_unsuccessfully(&events));

    run(&mut game, ServerId::Hq);
    let events = choose(&mut game, Continue);
    assert_eq!(resolved(&events), 1);
    assert!(game.outcome().is_some(), "4 damage to 3 cards");
}

#[test]
fn diviner_ends_the_run_only_for_an_odd_cost() {
    for (card, ends) in [("jailbreak", false), ("mayfly", true)] {
        let (mut game, ice) = against_ice("diviner", card);
        run(&mut game, ServerId::Hq);
        let events = rez(&mut game, ice);
        assert_eq!(game.view(Side::Runner).own.hand.len(), 4);
        assert_eq!(ended_unsuccessfully(&events), ends, "{card}");
    }
}

#[test]
fn tithe_does_1_damage_and_pays_the_corp() {
    let (mut game, ice) = against_ice("tithe", "sure_gamble");
    run(&mut game, ServerId::Hq);
    let credits = game.view(Side::Corp).own.credits;
    rez(&mut game, ice);
    assert_eq!(game.view(Side::Corp).own.credits, credits);
    assert_eq!(game.view(Side::Runner).own.hand.len(), 4);
}

#[test]
fn mayfly_is_trashed_once_after_the_run_ends() {
    let (mut game, ice) = against_ice("tithe", "mayfly");
    let mayfly = install(&mut game, "mayfly", Destination::Rig);
    run(&mut game, ServerId::Hq);
    rez(&mut game, ice);
    let choice = paid(&game, mayfly, true);
    choose(&mut game, choice);
    // Two subroutines, so the Runner picks which one to break first.
    assert_eq!(kind(&game), Some(DecisionKind::Break));
    assert!(!offers(&game, Done));
    choose(&mut game, Break(1));
    choose(&mut game, choice);
    let mut events = until(&mut game, DecisionKind::JackOut);
    assert!(installed(&game, mayfly).is_some());
    events.extend(choose(&mut game, Continue));
    let at = |wanted: fn(&Event) -> bool| events.iter().position(wanted);
    let ended = at(|e| matches!(e, Event::RunEnded { .. }));
    let trashed = at(|e| {
        matches!(
            e,
            Event::Trashed {
                side: Side::Runner,
                ..
            }
        )
    });
    assert!(ended.is_some() && ended < trashed);
    assert_eq!(resolved(&events), 0);
    assert_eq!(game.view(Side::Runner).own.discard.len(), 1);
}

/// Encounters Brân 1.0 on HQ, with more ice in the Corp's hand.
fn at_bran(runner: &str) -> (Game, ObjectId) {
    let corp = corp_deck("bran_1_0", 20).with("palisade", 20);
    let needed = ["bran_1_0", "palisade", "palisade"];
    let mut game = started_with(corp, runner_deck(runner, 40), &needed);
    let bran = install(&mut game, "bran_1_0", HQ);
    pass_to(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    rez(&mut game, bran);
    (game, bran)
}

#[test]
fn clicks_break_bran_and_cleaver_breaks_two_at_once() {
    let (mut game, bran) = at_bran("sure_gamble");
    let by_hand = paid(&game, bran, true);
    for index in [1, 2] {
        choose(&mut game, by_hand);
        choose(&mut game, Break(index));
    }
    assert_eq!(game.view(Side::Runner).own.clicks, 1);
    choose(&mut game, Pass);
    // The Corp decides whether to install ice.
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    choose(&mut game, Pass);
    assert_eq!(kind(&game), Some(DecisionKind::JackOut));

    let corp = corp_deck("bran_1_0", 40);
    let mut game = started(corp, runner_deck("cleaver", 40));
    let bran = install(&mut game, "bran_1_0", HQ);
    pass_to(&mut game, Side::Runner);
    save_up(&mut game, 12);
    let cleaver = install(&mut game, "cleaver", Destination::Rig);
    run(&mut game, ServerId::Hq);
    rez(&mut game, bran);
    let boost = paid(&game, cleaver, false);
    for _ in 0..3 {
        choose(&mut game, boost);
    }
    let credits = runner_credits(&game);
    let choice = paid(&game, cleaver, true);
    choose(&mut game, choice);
    choose(&mut game, Break(1));
    assert!(offers(&game, Done), "it breaks up to 2");
    choose(&mut game, Break(2));
    assert_eq!(runner_credits(&game), credits - 1);
    assert_eq!(kind(&game), Some(DecisionKind::Window));
}

/// Breaks both subroutines that end the run, then lets the Corp install ice.
fn install_inward(game: &mut Game, bran: ObjectId) {
    let by_hand = paid(game, bran, true);
    for index in [1, 2] {
        choose(game, by_hand);
        choose(game, Break(index));
    }
    choose(game, Pass);
    let palisade = common::in_hand(game, Side::Corp, "palisade");
    choose(game, Choice::Target(palisade));
    assert_eq!(kind(game), Some(DecisionKind::MakeRoom));
}

#[test]
fn ice_bran_installs_is_approached_next_and_costs_credits_to_rez() {
    let (mut game, bran) = at_bran("sure_gamble");
    let credits = game.view(Side::Corp).own.credits;
    install_inward(&mut game, bran);
    choose(&mut game, Done);
    assert_eq!(game.view(Side::Corp).own.credits, credits);
    let ice = game.view(Side::Corp).servers[0].ice.clone();
    assert_eq!(ice[1].card.id, bran);
    // The Runner cannot see what it is.
    assert_eq!(game.view(Side::Runner).servers[0].ice[0].card.known, None);
    let events = choose(&mut game, Continue);
    let approached = Event::IceApproached {
        card: ice[0].card.id,
    };
    assert!(events.contains(&approached));
    assert_eq!(
        offers(&game, Choice::Rez(ice[0].card.id)),
        credits >= 3,
        "Palisade costs 3"
    );
}

#[test]
fn replacing_bran_with_the_new_ice_still_leaves_it_ahead() {
    let (mut game, bran) = at_bran("sure_gamble");
    install_inward(&mut game, bran);
    choose(&mut game, Choice::Trash(bran));
    go_on(&mut game, &[Done]);
    let ice = game.view(Side::Corp).servers[0].ice.clone();
    assert_eq!(ice.len(), 1);
    let events = go_on(&mut game, &[Continue]);
    let approached = Event::IceApproached {
        card: ice[0].card.id,
    };
    assert!(events.contains(&approached));
}

#[test]
fn a_jailbreak_stopped_by_ice_draws_nothing() {
    let mut game = started(corp_deck("palisade", 40), runner_deck("jailbreak", 40));
    let ice = install(&mut game, "palisade", Destination::Server(ServerId::Rd));
    pass_to(&mut game, Side::Runner);
    play(&mut game, "jailbreak");
    choose(&mut game, Choice::Run(ServerId::Rd));
    let events = rez(&mut game, ice);
    assert!(ended_unsuccessfully(&events));
    assert!(!events.iter().any(|e| matches!(e, Event::Accessed { .. })));
    assert_eq!(game.view(Side::Runner).own.hand.len(), 4);
}

#[test]
fn strength_can_be_taken_back_but_passing_unrezzed_ice_cannot() {
    let (mut game, ice) = against_ice("tithe", "mayfly");
    let mayfly = install(&mut game, "mayfly", Destination::Rig);
    run(&mut game, ServerId::Hq);
    rez(&mut game, ice);
    let choice = paid(&game, mayfly, false);
    choose(&mut game, choice);
    assert_eq!(strength(&game, mayfly), Some(2));
    assert!(game.undo(Side::Runner));
    assert_eq!(strength(&game, mayfly), Some(1));

    let (mut game, _) = against_ice("tithe", "mayfly");
    run(&mut game, ServerId::Hq);
    choose(&mut game, Pass);
    assert!(!game.can_undo(Side::Runner));
}

#[test]
fn bran_can_only_be_broken_by_hand_with_clicks_left() {
    let (mut game, bran) = at_bran("sure_gamble");
    let by_hand = paid(&game, bran, true);
    for _ in 0..3 {
        assert!(offers(&game, by_hand));
        choose(&mut game, by_hand);
        if kind(&game) == Some(DecisionKind::Break) {
            let next = first_unbroken(&game);
            choose(&mut game, Break(next));
        }
    }
    assert_eq!(game.view(Side::Runner).own.clicks, 0);
    let known = installed(&game, bran).and_then(|b| b.card.known);
    let cost = known
        .expect("rezzed")
        .def
        .abilities
        .iter()
        .find_map(|a| match a {
            Ability::Paid { costs, .. } => Some(costs.clone()),
            _ => None,
        });
    assert_eq!(cost, Some(vec![Cost::LoseClicks(1)]));
}

fn first_unbroken(game: &Game) -> usize {
    let run = game.view(Side::Runner).run.expect("a run");
    let broken = run.encounter.expect("an encounter").broken;
    broken.iter().position(|broken| !broken).expect("one left")
}
