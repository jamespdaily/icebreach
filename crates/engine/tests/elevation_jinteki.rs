//! The Jinteki cards of Elevation.

mod common;

use common::{
    HQ, RIG, advance, choose, corp_deck, credits, damage, facing, go_on, hand_size, in_hand,
    install, installed, kind, next_action, offers, on_card, on_other, paid, play, ready_to_act,
    rez, run, runner_deck, score, score_one, skip_to, started_with, take_trigger, until,
};
use icebreach_engine::{
    Choice, Counter, DamageKind, DecisionKind, Deck, Destination, Event, Game, ServerId, Side,
};

fn corp_turn(corp: Deck, needed: &[&str]) -> Game {
    started_with(corp, runner_deck("sure_gamble", 40), needed)
}

fn grip(game: &Game) -> usize {
    hand_size(game, Side::Runner)
}

#[test]
fn au_co_turns_damage_and_lost_cards_into_better_draws() {
    let deck = Deck::new("au_co_the_gold_standard_in_clones")
        .with("hansei_review", 20)
        .with("karuna", 25);
    let mut game = corp_turn(deck, &["hansei_review", "karuna"]);
    let au_co = game.view(Side::Corp).own.identity.id;
    let power = |game: &Game| on_other(game, au_co, Counter::Power);
    let ice = install(&mut game, "karuna", HQ);
    // Gains 10 credits and trashes a card from HQ.
    play(&mut game, "hansei_review");
    while power(&game) == 0 {
        let choice = game.decision().expect("trashing").options[0];
        choose(&mut game, choice);
    }
    next_action(&mut game, Side::Runner);
    assert_eq!(power(&game), 1);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    let events = until(&mut game, DecisionKind::Action);
    assert_eq!(damage(&events), Some((DamageKind::Net, 2)));
    // Karunā does damage twice.
    assert_eq!(power(&game), 3);

    skip_to(&mut game, DecisionKind::Trigger);
    let (hand, archives, deck) = {
        let own = game.view(Side::Corp).own;
        (own.hand.len(), own.discard.len(), own.deck_size)
    };
    take_trigger(&mut game);
    assert_eq!(power(&game), 1);
    let looking = game.view(Side::Corp).own.searching;
    assert_eq!(looking.len(), 3);
    let choice = Choice::Target(looking[0].id);
    let events = choose(&mut game, choice);
    let own = game.view(Side::Corp).own;
    // One more from the mandatory draw.
    assert_eq!(own.hand.len(), hand + 3);
    assert_eq!(own.discard.len(), archives + 1);
    assert_eq!(own.deck_size, deck - 4);
    assert!(own.searching.is_empty());
    let hidden = events.iter().map(|event| event.seen_by(Side::Runner));
    let known =
        |event: Event| matches!(event, Event::Returned { card, .. } if card.known.is_some());
    assert!(
        !hidden.into_iter().any(known),
        "the Runner sees none of them"
    );
}

#[test]
fn pt_untaian_advances_a_facedown_card_with_few_cards_in_hand() {
    let deck = Deck::new("pt_untaian_lifes_building_blocks").with("greenmail", 45);
    let mut game = corp_turn(deck, &[]);
    let agenda = install(&mut game, "greenmail", Destination::NewRemote);
    install(&mut game, "greenmail", Destination::NewRemote);
    install(&mut game, "greenmail", Destination::NewRemote);
    assert_eq!(hand_size(&game, Side::Corp), 3);
    skip_to(&mut game, DecisionKind::Trigger);
    let before = credits(&game, Side::Corp);
    take_trigger(&mut game);
    choose(&mut game, Choice::Target(agenda));
    assert_eq!(on_card(&game, agenda, Counter::Advancement), 1);
    assert_eq!(credits(&game, Side::Corp), before - 1);

    let deck = Deck::new("pt_untaian_lifes_building_blocks").with("greenmail", 45);
    let mut game = corp_turn(deck, &[]);
    install(&mut game, "greenmail", Destination::NewRemote);
    let started = game.view(Side::Corp).turn;
    while kind(&game) != Some(DecisionKind::Trigger) && game.view(Side::Corp).turn == started {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(&mut game, choice);
    }
    assert_ne!(kind(&game), Some(DecisionKind::Trigger), "5 cards in HQ");
}

/// The Runner is running HQ after Proprionegation was scored, with ice on
/// Archives if asked for.
fn running_with_proprionegation(ice: bool) -> Game {
    let deck = corp_deck("proprionegation", 15).with("palisade", 30);
    let mut game = corp_turn(deck, &["proprionegation", "palisade", "palisade"]);
    install(&mut game, "palisade", HQ);
    if ice {
        let archives = Destination::Server(ServerId::Archives);
        install(&mut game, "palisade", archives);
    }
    score_one(&mut game, "proprionegation", 4);
    next_action(&mut game, Side::Runner);
    let agenda = game.view(Side::Corp).own.score_area[0].id;
    assert_eq!(paid(&game, agenda), None, "nobody is running");
    run(&mut game, ServerId::Hq);
    while paid(&game, agenda).is_none() {
        choose(&mut game, Choice::Pass);
    }
    let away = paid(&game, agenda).expect("there is a run");
    choose(&mut game, away);
    assert_eq!(on_other(&game, agenda, Counter::Agenda), 0);
    game
}

#[test]
fn proprionegation_moves_the_runner_to_archives() {
    let game = running_with_proprionegation(true);
    let running = game.view(Side::Runner).run.expect("still running");
    assert_eq!(running.server, ServerId::Archives);
    let archives = &game.view(Side::Runner).servers[2];
    assert_eq!(running.ice, Some(archives.ice[0].card.id));

    let mut game = running_with_proprionegation(false);
    assert_eq!(kind(&game), Some(DecisionKind::JackOut));
    let events = choose(&mut game, Choice::Continue);
    let successful = Event::RunSucceeded {
        server: ServerId::Archives,
    };
    let more = until(&mut game, DecisionKind::Action);
    assert!(events.iter().chain(&more).any(|event| *event == successful));
}

#[test]
fn sericulture_expansion_advances_a_card_twice() {
    let deck = corp_deck("sericulture_expansion", 45);
    let mut game = corp_turn(deck, &[]);
    let other = install(&mut game, "sericulture_expansion", Destination::NewRemote);
    let scored = score_one(&mut game, "sericulture_expansion", 4);
    assert_eq!(on_other(&game, scored, Counter::Agenda), 1);
    skip_to(&mut game, DecisionKind::Trigger);
    take_trigger(&mut game);
    choose(&mut game, Choice::Target(other));
    assert_eq!(on_card(&game, other, Counter::Advancement), 2);
}

#[test]
fn byte_springs_wherever_it_is_accessed_but_in_archives() {
    for server in [ServerId::Rd, ServerId::Hq] {
        let mut game = corp_turn(corp_deck("byte", 45), &[]);
        next_action(&mut game, Side::Runner);
        run(&mut game, server);
        until(&mut game, DecisionKind::Trigger);
        let seen = game.view(Side::Corp).accessing.expect("accessing");
        assert!(seen.known.is_some(), "it is revealed");
        let (before, cards) = (credits(&game, Side::Corp), grip(&game));
        take_trigger(&mut game);
        assert_eq!(credits(&game, Side::Corp), before - 4);
        assert_eq!(game.view(Side::Runner).tags, 1);
        assert_eq!(grip(&game), cards - 3);
        // It costs nothing to trash.
        choose(&mut game, Choice::TrashAccessed);
        next_action(&mut game, Side::Runner);
        let run_archives = |game: &mut Game| {
            run(game, ServerId::Archives);
            go_on(game, &[Choice::Continue, Choice::Pass])
        };
        let events = run_archives(&mut game);
        assert_eq!(damage(&events), None);
    }
}

#[test]
fn phat_gioan_turns_its_counters_into_damage() {
    let deck = corp_deck("phat_gioan_baotixita", 25).with("greenmail", 20);
    let mut game = corp_turn(deck, &["phat_gioan_baotixita", "greenmail"]);
    let asset = install(&mut game, "phat_gioan_baotixita", Destination::NewRemote);
    let agenda = install(&mut game, "greenmail", Destination::NewRemote);
    rez(&mut game, asset);
    advance(&mut game, agenda, 1);
    next_action(&mut game, Side::Runner);
    assert_eq!(on_card(&game, asset, Counter::Power), 1);
    next_action(&mut game, Side::Corp);
    advance(&mut game, agenda, 1);
    score(&mut game, agenda);
    while kind(&game) != Some(DecisionKind::Option) {
        let choice = game.decision().expect("two abilities").options[0];
        choose(&mut game, choice);
    }
    // One counter: keep it, or remove it.
    let options = vec![Choice::Option(0), Choice::Option(1)];
    assert_eq!(game.decision().expect("a choice").options, options);
    let before = grip(&game);
    choose(&mut game, Choice::Option(1));
    go_on(&mut game, &[Choice::Trigger(asset)]);
    assert_eq!(on_card(&game, asset, Counter::Power), 0);
    assert_eq!(grip(&game), before - 2);
}

#[test]
fn peer_review_shows_all_but_one_card() {
    let deck = corp_deck("peer_review", 20).with("nico_campaign", 25);
    let needed = ["peer_review", "nico_campaign", "nico_campaign"];
    let mut game = corp_turn(deck, &needed);
    let before = credits(&game, Side::Corp);
    play(&mut game, "peer_review");
    let kept = in_hand(&game, Side::Corp, "nico_campaign");
    let hand = hand_size(&game, Side::Corp);
    let events = choose(&mut game, Choice::Target(kept));
    let revealed = events.iter().find_map(|event| match event {
        Event::Revealed { cards, .. } => Some(cards),
        _ => None,
    });
    let revealed = revealed.expect("the others are shown");
    assert_eq!(revealed.len(), hand - 1);
    assert!(!revealed.iter().any(|card| card.id == kept));
    assert_eq!(game.view(Side::Runner).revealed.len(), hand - 1);
    assert_eq!(credits(&game, Side::Corp), before + 3);
    let central = Choice::Install { card: kept, at: HQ };
    assert_eq!(kind(&game), Some(DecisionKind::Install));
    assert!(!offers(&game, central));
    let at = Destination::NewRemote;
    choose(&mut game, Choice::Install { card: kept, at });
    assert!(game.view(Side::Runner).revealed.is_empty());
}

/// The Runner approaches ice in front of a rezzed Mitra Aman.
fn approaching_mitra() -> Game {
    let deck = corp_deck("mitra_aman", 15)
        .with("palisade", 15)
        .with("karuna", 15);
    let mut game = corp_turn(deck, &["mitra_aman", "palisade", "karuna"]);
    let at = Destination::Server(ServerId::Remote(1));
    let upgrade = install(&mut game, "mitra_aman", Destination::NewRemote);
    let ice = install(&mut game, "palisade", at);
    rez(&mut game, upgrade);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Remote(1));
    until(&mut game, DecisionKind::Trigger);
    let running = game.view(Side::Runner).run.expect("running");
    assert_eq!(running.ice, Some(ice));
    game
}

#[test]
fn mitra_aman_swaps_the_ice_the_runner_is_approaching() {
    let mut game = approaching_mitra();
    let before = credits(&game, Side::Corp);
    take_trigger(&mut game);
    assert_eq!(credits(&game, Side::Corp), before + 3);
    let card = in_hand(&game, Side::Corp, "karuna");
    let hand = hand_size(&game, Side::Corp);
    let events = choose(&mut game, Choice::Target(card));
    let swapped = events.iter().find(|e| matches!(e, Event::SwappedIn { .. }));
    let Event::SwappedIn { card, back, .. } = swapped.expect("swapped").seen_by(Side::Runner)
    else {
        unreachable!();
    };
    assert!(card.known.is_none() && back.known.is_none());
    assert_eq!(hand_size(&game, Side::Corp), hand);
    in_hand(&game, Side::Corp, "palisade");
    let view = game.view(Side::Corp);
    let ice = &view.servers[3].ice[0];
    assert_eq!(ice.card.known.expect("theirs").def.id, "karuna");
    assert_eq!(view.run.expect("running").ice, Some(ice.card.id));
    // It can be rezzed there and then.
    let ice = ice.card.id;
    assert!(offers(&game, Choice::Rez(ice)));
    let events = choose(&mut game, Choice::Rez(ice));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::IceEncountered { .. }))
    );
}

#[test]
fn empiricist_puts_a_card_back_and_hurts() {
    let runner = runner_deck("sure_gamble", 40);
    let (mut game, ice) = facing("empiricist", HQ, runner, &["empiricist"]);
    run(&mut game, ServerId::Hq);
    let hand = hand_size(&game, Side::Corp);
    choose(&mut game, Choice::Rez(ice));
    assert_eq!(kind(&game), Some(DecisionKind::Target));
    assert!(offers(&game, Choice::Pass));
    let card = in_hand(&game, Side::Corp, "empiricist");
    choose(&mut game, Choice::Target(card));
    assert_eq!(hand_size(&game, Side::Corp), hand);
    assert_eq!(game.view(Side::Runner).tags, 1);
    assert_eq!(grip(&game), 2);
}

#[test]
fn mycoweb_borrows_from_other_ice() {
    let deck = corp_deck("mycoweb", 12)
        .with("tithe", 12)
        .with("whitespace", 12)
        .with("hedge_fund", 9);
    let needed = ["mycoweb", "tithe", "whitespace", "hedge_fund"];
    let mut game = corp_turn(deck, &needed);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "mycoweb", HQ);
    let sentry = install(&mut game, "tithe", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    next_action(&mut game, Side::Corp);
    let gate = install(&mut game, "whitespace", Destination::NewRemote);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    // Nothing in Archives, so the first question is what to rez.
    assert_eq!(kind(&game), Some(DecisionKind::Rez));
    let before = credits(&game, Side::Corp);
    choose(&mut game, Choice::Rez(sentry));
    assert_eq!(credits(&game, Side::Corp), before, "2 less than 1 is 0");
    assert_eq!(kind(&game), Some(DecisionKind::Subroutine));
    let options = &game.decision().expect("a choice").options;
    assert!(options.iter().all(|choice| matches!(
        choice,
        Choice::Resolve { card, .. } if *card == sentry
    )));
    let cards = grip(&game);
    let hurt = Choice::Resolve {
        card: sentry,
        subroutine: 0,
    };
    choose(&mut game, hurt);
    assert_eq!(grip(&game), cards - 1);
    assert!(installed(&game, gate).is_some());
    assert_ne!(kind(&game), Some(DecisionKind::Subroutine), "not itself");
}

#[test]
fn semak_samun_needs_a_fracter_or_three_cards() {
    let runner = runner_deck("mayfly", 20).with("cleaver", 20);
    let (mut game, ice) = facing("semak_samun", HQ, runner, &["mayfly", "cleaver"]);
    let ai = install(&mut game, "mayfly", RIG);
    ready_to_act(&mut game);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    while kind(&game) == Some(DecisionKind::Window) {
        let options = &game.decision().expect("a window").options;
        for option in options.clone() {
            let mut game = game.clone();
            if option != Choice::Pass {
                choose(&mut game, option);
                assert_ne!(kind(&game), Some(DecisionKind::Break));
                assert!(
                    !game
                        .view(Side::Runner)
                        .run
                        .and_then(|run| run.encounter)
                        .is_some_and(|encounter| encounter.broken[0])
                );
            }
        }
        choose(&mut game, Choice::Pass);
    }
    assert!(installed(&game, ai).is_some());
    assert_eq!(kind(&game), Some(DecisionKind::Pay));
    let cards = grip(&game);
    let suffer = game.decision().expect("a price").options[0];
    choose(&mut game, suffer);
    assert_eq!(grip(&game), cards - 3);
    assert!(game.view(Side::Runner).run.is_some(), "the run goes on");
}

#[test]
fn a_fracter_breaks_semak_samun() {
    let runner = runner_deck("cleaver", 45);
    let (mut game, ice) = facing("semak_samun", HQ, runner, &[]);
    let fracter = install(&mut game, "cleaver", RIG);
    run(&mut game, ServerId::Hq);
    choose(&mut game, Choice::Rez(ice));
    let broken = std::iter::from_fn(|| {
        let ability = paid(&game, fracter)?;
        Some(choose(&mut game, ability))
    });
    let broke = |event: &Event| matches!(event, Event::SubroutineBroken { .. });
    assert!(broken.flatten().any(|event| broke(&event)));
}

/// Drawing it makes it another object, so there is nothing left to trash
/// [7.1.7].
#[test]
fn an_accessed_card_the_corp_draws_is_no_longer_accessed() {
    let mut game = corp_turn(Deck::new("nbn_reality_plus").with("byte", 45), &[]);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Rd);
    until(&mut game, DecisionKind::Trigger);
    take_trigger(&mut game);
    until(&mut game, DecisionKind::Option);
    let cards = hand_size(&game, Side::Corp);
    choose(&mut game, Choice::Option(1));
    assert_eq!(hand_size(&game, Side::Corp), cards + 2);
    assert_eq!(game.view(Side::Runner).accessing, None);
    assert!(!offers(&game, Choice::TrashAccessed));
    next_action(&mut game, Side::Corp);
}
