//! The Runner's cards in Vantage Point.

mod common;

use common::{
    HQ, RIG, choose, credits, go_on, hand_size, in_hand, install, installed, kind, meet,
    next_action, next_turn, offers, on_card, paid, play, ready_to_act, run, run_through, table,
    table_for, through, until,
};
use icebreach_engine::{
    Card, Cards, Choice, Counter, DamageKind, DecisionKind, Destination, Event, Game, ObjectId,
    ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);
const NEW: Destination = Destination::NewRemote;

fn clicks(game: &Game, side: Side) -> u32 {
    game.view(side).own.clicks
}

fn bad_publicity(game: &Game) -> u32 {
    game.view(Side::Runner).bad_publicity
}

/// What a card in the heap, or removed from the game, is.
fn ids(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().map(|card| card.def.id).collect()
}

fn use_paid(game: &mut Game, card: ObjectId) -> Vec<Event> {
    let choice = paid(game, card).expect("it can be used");
    choose(game, choice)
}

#[test]
fn chain_reaction_needs_every_central_and_costs_a_card() {
    let mut game = table(
        &["paywall", "paywall"],
        &["chain_reaction", "borrowed_goods"],
    );
    install(&mut game, "paywall", HQ);
    install(&mut game, "paywall", RD);
    next_action(&mut game, Side::Runner);
    let goods = install(&mut game, "borrowed_goods", RIG);
    through(&mut game, &[]);
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    for server in [ServerId::Hq, ServerId::Rd] {
        run_through(&mut game, server, &[]);
    }
    let event = in_hand(&game, Side::Runner, "chain_reaction");
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Play(event)), "not Archives yet");
    run_through(&mut game, ServerId::Archives, &[]);
    play(&mut game, "chain_reaction");
    through(&mut game, &[]);
    let view = game.view(Side::Corp);
    assert!(view.servers.iter().all(|server| server.ice.is_empty()));
    assert!(installed(&game, goods).is_none(), "the Corp trashed it");
}

#[test]
fn take_a_dive_gives_bad_publicity_after_a_subroutine_and_that_pays_for_runs() {
    let mut game = table(&["vertigo"], &["take_a_dive", "take_a_dive"]);
    let ice = install(&mut game, "vertigo", HQ);
    next_action(&mut game, Side::Runner);
    let hq = Choice::Run(ServerId::Hq);
    let rd = Choice::Run(ServerId::Rd);
    play(&mut game, "take_a_dive");
    through(&mut game, &[rd]);
    assert_eq!(bad_publicity(&game), 0, "nothing resolved");
    play(&mut game, "take_a_dive");
    through(&mut game, &[hq, Choice::Rez(ice)]);
    assert_eq!(bad_publicity(&game), 1);
    let view = game.view(Side::Runner);
    assert_eq!(ids(&view.own.removed), ["take_a_dive"; 2]);
    assert!(view.own.discard.is_empty());

    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    let pool = credits(&game, Side::Runner);
    run(&mut game, ServerId::Rd);
    let view = game.view(Side::Runner);
    assert_eq!(view.run.expect("running").fund, 1);
    assert_eq!(view.funds, pool + 1);
    through(&mut game, &[]);
    assert_eq!(credits(&game, Side::Runner), pool, "the rest is not kept");
}

#[test]
fn the_tungsten_tailor_weakens_ice_and_pays_once_for_breaking_what_has_no_strength() {
    let cards = ["the_tungsten_tailor", "corsair", "sure_gamble"];
    let mut game = table(&["paywall"], &cards);
    let ice = install(&mut game, "paywall", HQ);
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    install(&mut game, "the_tungsten_tailor", RIG);
    let breaker = install(&mut game, "corsair", RIG);
    run(&mut game, ServerId::Hq);
    meet(&mut game, ice);
    assert_eq!(installed(&game, ice).expect("ice").strength, Some(0));
    let before = credits(&game, Side::Runner);
    use_paid(&mut game, breaker);
    assert_eq!(credits(&game, Side::Runner), before, "1 spent and 1 gained");
}

#[test]
fn corsair_weakens_only_barriers_and_only_with_stealth_credits() {
    let mut game = table(&["reverb"], &["corsair", "touchstone", "sure_gamble"]);
    let ice = install(&mut game, "reverb", HQ);
    next_action(&mut game, Side::Runner);
    let stone = install(&mut game, "touchstone", RIG);
    let breaker = install(&mut game, "corsair", RIG);
    let save = |game: &mut Game, times: usize| {
        for _ in 0..times {
            ready_to_act(game);
            choose(game, Choice::GainCredit);
        }
    };
    save(&mut game, 2);
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(ice)]);
    assert!(
        game.view(Side::Runner).run.is_none(),
        "nothing to weaken it with, so the run just ended"
    );
    save(&mut game, 3);
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    assert_eq!(on_card(&game, stone, Counter::Credit), 1);
    let pool = credits(&game, Side::Runner);
    run(&mut game, ServerId::Hq);
    until(&mut game, DecisionKind::Window);
    use_paid(&mut game, breaker);
    assert_eq!(installed(&game, ice).expect("ice").strength, Some(0));
    assert_eq!(credits(&game, Side::Runner), pool);
    assert_eq!(on_card(&game, stone, Counter::Credit), 0);
}

#[test]
fn lampades_trashes_for_the_printed_cost_in_stealth_credits() {
    // Aircheck's credits are stealth credits.
    let mut game = table(&["paywall"], &["lampades", "aircheck"]);
    for _ in 0..3 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::GainCredit);
    }
    next_action(&mut game, Side::Runner);
    let lamp = install(&mut game, "lampades", RIG);
    assert_eq!(on_card(&game, lamp, Counter::Power), 3);
    let pool = credits(&game, Side::Runner);
    play(&mut game, "aircheck");
    let events = through(
        &mut game,
        &[Choice::Run(ServerId::Hq), Choice::TrashAccessedWith(lamp)],
    );
    assert_eq!(
        credits(&game, Side::Runner),
        pool - 1,
        "only for playing it"
    );
    let accessed = events.iter().find_map(|event| match event {
        Event::Accessed { card, .. } => Some(card.known.expect("the Runner sees it").def),
        _ => None,
    });
    let cheap = accessed.expect("one card").cost <= 4;
    let used = on_card(&game, lamp, Counter::Power) == 2;
    assert_eq!(used, cheap, "Hedge Fund costs 5");
}

#[test]
fn hackerspace_hosts_one_of_each_for_less() {
    let mut game = table(&[], &["hackerspace", "nurse_hanh", "stick_and_poke"]);
    next_action(&mut game, Side::Runner);
    let space = install(&mut game, "hackerspace", RIG);
    let limit = |game: &Game| game.view(Side::Runner).own.maximum_hand_size;
    let before = credits(&game, Side::Runner);
    let nurse = install(&mut game, "nurse_hanh", Destination::On(space));
    assert_eq!(credits(&game, Side::Runner), before, "1 less");
    assert_eq!(installed(&game, nurse).expect("there").host, Some(space));
    assert_eq!(limit(&game), 5);
    install(&mut game, "stick_and_poke", Destination::On(space));
    assert_eq!(limit(&game), 7);
}

#[test]
fn nurse_hanh_draws_when_two_cards_turn_up_in_archives() {
    let mut game = table(&[], &["nurse_hanh"]);
    // The Corp draws up to 9 and discards 4 face down.
    for _ in 0..3 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::Draw);
    }
    next_action(&mut game, Side::Runner);
    install(&mut game, "nurse_hanh", RIG);
    let before = hand_size(&game, Side::Runner);
    run_through(&mut game, ServerId::Archives, &[]);
    assert_eq!(hand_size(&game, Side::Runner), before + 2);
    run_through(&mut game, ServerId::Archives, &[]);
    assert_eq!(hand_size(&game, Side::Runner), before + 2, "all face up");
}

#[test]
fn stick_and_poke_adds_a_first_subroutine_once_a_turn() {
    let mut game = table(&["vertigo"], &["stick_and_poke"]);
    let ice = install(&mut game, "vertigo", HQ);
    next_action(&mut game, Side::Runner);
    install(&mut game, "stick_and_poke", RIG);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    let hurt = |events: &[Event]| {
        let net = |event: &&Event| {
            matches!(
                event,
                Event::Damaged {
                    kind: DamageKind::Net,
                    amount: 1,
                    ..
                }
            )
        };
        events.iter().filter(net).count()
    };
    let resolved = |events: &[Event]| {
        let sub = |event: &&Event| matches!(event, Event::SubroutineResolved { .. });
        events.iter().filter(sub).count()
    };
    assert_eq!((hurt(&events), resolved(&events)), (1, 2));
    assert_eq!(hand_size(&game, Side::Runner), 4, "lost one, drew one");
    let events = run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!((hurt(&events), resolved(&events)), (0, 1));
}

#[test]
fn vic_draws_and_sheds_a_tag_once_a_turn() {
    let vic = "virtual_intelligence_p_i_you_can_call_me_vic";
    let mut game = table_for(common::CORP, &[], vic, &["borrowed_goods"]);
    next_action(&mut game, Side::Runner);
    install(&mut game, "borrowed_goods", RIG);
    assert_eq!(game.view(Side::Runner).tags, 1, "Borrowed Goods tags");
    assert_eq!(game.view(Side::Runner).memory_limit, 5);
    let me = game.view(Side::Runner).own.identity.id;
    let (cards, pool) = (hand_size(&game, Side::Runner), credits(&game, Side::Runner));
    ready_to_act(&mut game);
    choose(&mut game, Choice::Use(me));
    ready_to_act(&mut game);
    assert_eq!(game.view(Side::Runner).tags, 0);
    assert_eq!(hand_size(&game, Side::Runner), cards + 1);
    assert_eq!(credits(&game, Side::Runner), pool - 1);
    assert_eq!(clicks(&game, Side::Runner), 2);
    assert!(!offers(&game, Choice::Use(me)));
}

#[test]
fn kompromat_has_the_corp_derez_or_take_bad_publicity() {
    for derez in [true, false] {
        let mut game = table(&["vertigo", "vertigo"], &["kompromat"]);
        let ice = install(&mut game, "vertigo", HQ);
        install(&mut game, "vertigo", NEW);
        next_action(&mut game, Side::Runner);
        play(&mut game, "kompromat");
        let decision = game.decision().expect("which server");
        assert_eq!(decision.options.len(), 2, "only those with ice");
        choose(&mut game, Choice::Run(ServerId::Hq));
        let option = Choice::Option(usize::from(!derez));
        through(&mut game, &[Choice::Rez(ice), option]);
        assert_eq!(bad_publicity(&game), u32::from(!derez));
        assert_eq!(installed(&game, ice).expect("there").faceup, !derez);
        assert_eq!(ids(&game.view(Side::Runner).own.removed), ["kompromat"]);
    }
}

#[test]
fn sell_out_trashes_a_resource() {
    let mut game = table(&[], &["sell_out", "nurse_hanh"]);
    next_action(&mut game, Side::Runner);
    let event = in_hand(&game, Side::Runner, "sell_out");
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Play(event)));
    let nurse = install(&mut game, "nurse_hanh", RIG);
    let (cards, pool) = (hand_size(&game, Side::Runner), credits(&game, Side::Runner));
    play(&mut game, "sell_out");
    through(&mut game, &[Choice::Target(nurse)]);
    assert!(game.view(Side::Runner).rig.is_empty());
    assert_eq!(credits(&game, Side::Runner), pool - 1 + 4);
    assert_eq!(hand_size(&game, Side::Runner), cards - 1 + 2);
}

#[test]
fn tailgate_costs_less_for_ice_on_hq_and_accesses_three_cards() {
    let mut game = table(&["vertigo", "vertigo"], &["tailgate"]);
    install(&mut game, "vertigo", HQ);
    install(&mut game, "vertigo", HQ);
    next_action(&mut game, Side::Runner);
    let pool = credits(&game, Side::Runner);
    let mut events = play(&mut game, "tailgate");
    events.extend(through(&mut game, &[]));
    assert_eq!(credits(&game, Side::Runner), pool - 1);
    let seen = |event: &&Event| matches!(event, Event::Accessed { .. });
    assert_eq!(events.iter().filter(seen).count(), 3);
}

#[test]
fn rotary_trades_tags_for_accesses_until_the_corp_smashes_it() {
    let mut game = table(&[], &["rotary"]);
    next_action(&mut game, Side::Runner);
    let console = install(&mut game, "rotary", RIG);
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Trigger(console)]);
    let seen = |event: &&Event| matches!(event, Event::Accessed { .. });
    assert_eq!(events.iter().filter(seen).count(), 2);
    assert_eq!(game.view(Side::Runner).tags, 1);
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Use(console)), "only the Corp can");
    next_action(&mut game, Side::Corp);
    let pool = credits(&game, Side::Corp);
    choose(&mut game, Choice::Use(console));
    assert_eq!(credits(&game, Side::Corp), pool - 2);
    assert!(installed(&game, console).is_none());
}

#[test]
fn baker_goes_from_archives_to_hq_for_a_stealth_credit() {
    let mut game = table(&[], &["baker", "touchstone", "sure_gamble"]);
    next_action(&mut game, Side::Runner);
    let baker = install(&mut game, "baker", RIG);
    install(&mut game, "touchstone", RIG);
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    choose(&mut game, Choice::Use(baker));
    let events = through(&mut game, &[Choice::Run(ServerId::Hq)]);
    let went = |events: &[Event], to: ServerId| {
        let mut events = events.iter();
        events.any(|event| matches!(event, Event::RunSucceeded { server } if *server == to))
    };
    assert!(went(&events, ServerId::Archives), "it cannot pay");
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    ready_to_act(&mut game);
    choose(&mut game, Choice::Use(baker));
    let events = through(&mut game, &[Choice::Run(ServerId::Hq)]);
    assert!(went(&events, ServerId::Hq));
    assert!(!went(&events, ServerId::Archives));
    ready_to_act(&mut game);
    assert!(!offers(&game, Choice::Use(baker)));
}

#[test]
fn underdome_irregulars_stay_while_ice_is_being_rezzed() {
    let mut game = table(&["vertigo"], &["underdome_irregulars"]);
    let ice = install(&mut game, "vertigo", HQ);
    next_action(&mut game, Side::Runner);
    let resource = install(&mut game, "underdome_irregulars", RIG);
    run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice)]);
    while clicks(&game, Side::Runner) > 0 {
        ready_to_act(&mut game);
        choose(&mut game, Choice::GainCredit);
    }
    let cards = hand_size(&game, Side::Runner);
    through(&mut game, &[]);
    choose(&mut game, Choice::EndTurn);
    assert_eq!(kind(&game), Some(DecisionKind::Option));
    choose(&mut game, Choice::Option(0));
    assert_eq!(hand_size(&game, Side::Runner), cards + 2);
    assert!(installed(&game, resource).is_some());
    next_turn(&mut game);
    next_action(&mut game, Side::Corp);
    assert!(installed(&game, resource).is_none(), "a quiet turn");
}

#[test]
fn hiram_looks_at_rd_for_every_piece_of_hardware() {
    let hiram = "hiram_0mission_svensson_shadow_of_the_past";
    let cards = ["touchstone", "methuselah", "touchstone"];
    let mut game = table_for(common::CORP, &[], hiram, &cards);
    next_action(&mut game, Side::Runner);
    let looked = |events: &[Event]| {
        let at_rd = |event: &&Event| {
            matches!(
                event,
                Event::LookedAt {
                    side: Side::Runner,
                    deck: Side::Corp,
                    cards: Cards::Known(cards),
                } if cards.len() == 1
            )
        };
        events.iter().filter(at_rd).count()
    };
    choose(&mut game, Choice::GainCredit);
    ready_to_act(&mut game);
    let card = in_hand(&game, Side::Runner, "methuselah");
    let events = choose(&mut game, Choice::Install { card, at: RIG });
    assert_eq!(looked(&events), 1);
    let seen = |game: &Game| game.view(Side::Runner).rig[0].card.id;
    let console = seen(&game);
    // Methuselah trashes hardware from the grip as a run begins.
    run(&mut game, ServerId::Archives);
    choose(&mut game, Choice::Trigger(console));
    let trashed = game.decision().expect("which").options[0];
    let events = choose(&mut game, trashed);
    assert_eq!(looked(&events), 1);
    assert_eq!(on_card(&game, console, Counter::Credit), 2);
    assert_eq!(game.view(Side::Runner).memory_limit, 5);
}

#[test]
fn aircheck_locks_the_pool_and_may_go_on_to_a_remote() {
    let mut game = table(&["paywall"], &["aircheck"]);
    let ice = install(&mut game, "paywall", HQ);
    install(&mut game, "paywall", NEW);
    next_action(&mut game, Side::Runner);
    let pool = credits(&game, Side::Runner);
    play(&mut game, "aircheck");
    choose(&mut game, Choice::Run(ServerId::Hq));
    let mut events = go_on(
        &mut game,
        &[
            Choice::Rez(ice),
            Choice::Continue,
            Choice::Pay(icebreach_engine::Cost::Credits(1)),
        ],
    );
    events.extend(until(&mut game, DecisionKind::Server));
    assert_eq!(
        credits(&game, Side::Runner),
        pool - 1,
        "neither lost nor spent"
    );
    assert_eq!(
        game.view(Side::Runner).play_area[0].counters[Counter::Credit],
        3
    );
    assert!(offers(&game, Choice::Pass));
    choose(&mut game, Choice::Run(ServerId::Remote(1)));
    let view = game.view(Side::Runner);
    assert_eq!(view.run.expect("again").server, ServerId::Remote(1));
    through(&mut game, &[]);
    assert_eq!(game.view(Side::Runner).own.discard.len(), 1);
}

#[test]
fn beta_build_borrows_a_program_for_one_run() {
    let mut game = table(&[], &["beta_build", "sipa"]);
    next_action(&mut game, Side::Runner);
    let deck = game.view(Side::Runner).own.deck_size;
    let pool = credits(&game, Side::Runner);
    play(&mut game, "beta_build");
    let found = game.decision().expect("searching").options[0];
    choose(&mut game, found);
    let install = game.decision().expect("installing").options[0];
    choose(&mut game, install);
    go_on(&mut game, &[Choice::Done]);
    let view = game.view(Side::Runner);
    assert_eq!((view.rig.len(), view.own.credits), (1, pool - 3));
    through(&mut game, &[]);
    let view = game.view(Side::Runner);
    assert!(view.rig.is_empty());
    assert_eq!(view.own.deck_size, deck, "back on top");
    ready_to_act(&mut game);
    choose(&mut game, Choice::Draw);
    let hand = game.view(Side::Runner).own.hand;
    assert_eq!(hand.last().expect("drawn").def.id, "sipa");
}

#[test]
fn read_write_share_hides_cards_and_shuffles_them_back() {
    let mut game = table(&[], &["read_write_share"]);
    next_action(&mut game, Side::Runner);
    let program = install(&mut game, "read_write_share", RIG);
    let cards = hand_size(&game, Side::Runner);
    choose(&mut game, Choice::Trigger(program));
    let hidden = game.decision().expect("which").options[0];
    let events = choose(&mut game, hidden);
    assert_eq!(hand_size(&game, Side::Runner), cards, "one down, one drawn");
    let seen_by = |side| game.view(side).hosted[0].card.known;
    assert!(seen_by(Side::Runner).is_some());
    assert!(seen_by(Side::Corp).is_none());
    let shown = events.iter().map(|event| event.seen_by(Side::Corp));
    let secret = |event: Event| matches!(event, Event::Hosted { card, .. } if card.known.is_none());
    assert!(shown.into_iter().any(secret));
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    let deck = game.view(Side::Runner).own.deck_size;
    let hosted = game.view(Side::Runner).hosted.len();
    run(&mut game, ServerId::Archives);
    use_paid(&mut game, program);
    let view = game.view(Side::Runner);
    assert!(view.hosted.is_empty());
    assert_eq!(view.own.deck_size, deck + hosted);
    assert_eq!(view.own.discard.len(), 1, "only the program");
}

#[test]
fn sipa_swaps_the_outermost_ice_once_it_is_fully_broken() {
    let cards = ["sipa", "corsair", "sure_gamble"];
    let mut game = table(&["paywall", "vertigo"], &cards);
    let far = install(&mut game, "vertigo", RD);
    let near = install(&mut game, "paywall", HQ);
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let sipa = install(&mut game, "sipa", RIG);
    let breaker = install(&mut game, "corsair", RIG);
    // Paywall is too strong for Corsair alone, so it is paid, not broken.
    run(&mut game, ServerId::Hq);
    go_on(&mut game, &[Choice::Rez(near)]);
    assert!(paid(&game, breaker).is_none());
    let events = through(&mut game, &[Choice::Trigger(sipa), Choice::Target(far)]);
    let swapped = |event: &Event| matches!(event, Event::Swapped { .. });
    assert!(!events.iter().any(swapped));
}

#[test]
fn sipa_swaps_with_the_tailors_help() {
    let cards = ["sipa", "corsair", "sure_gamble", "the_tungsten_tailor"];
    let mut game = table(&["paywall", "vertigo"], &cards);
    let far = install(&mut game, "vertigo", RD);
    let near = install(&mut game, "paywall", HQ);
    next_action(&mut game, Side::Runner);
    play(&mut game, "sure_gamble");
    let sipa = install(&mut game, "sipa", RIG);
    let breaker = install(&mut game, "corsair", RIG);
    install(&mut game, "the_tungsten_tailor", RIG);
    next_turn(&mut game);
    next_action(&mut game, Side::Runner);
    run(&mut game, ServerId::Hq);
    meet(&mut game, near);
    use_paid(&mut game, breaker);
    through(&mut game, &[Choice::Trigger(sipa), Choice::Target(far)]);
    let view = game.view(Side::Corp);
    let ice_on = |server: ServerId| {
        let it = view.servers.iter().find(|it| it.id == server);
        it.expect("there").ice[0].card.id
    };
    assert_eq!((ice_on(ServerId::Hq), ice_on(ServerId::Rd)), (far, near));
}

#[test]
fn stowaway_pays_for_every_successful_run_there() {
    let mut game = table(&["paywall"], &["stowaway"]);
    let ice = install(&mut game, "paywall", HQ);
    next_action(&mut game, Side::Runner);
    let program = in_hand(&game, Side::Runner, "stowaway");
    ready_to_act(&mut game);
    assert!(!offers(
        &game,
        Choice::Install {
            card: program,
            at: RIG
        }
    ));
    install(&mut game, "stowaway", Destination::On(ice));
    let pool = credits(&game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[]);
    assert_eq!(credits(&game, Side::Runner), pool + 2);
    run_through(&mut game, ServerId::Rd, &[]);
    assert_eq!(credits(&game, Side::Runner), pool + 2);
}

#[test]
fn word_on_the_street_pays_out_when_the_corp_takes_its_time() {
    let mut game = table(&["superconducting_hub"], &["word_on_the_street"]);
    let agenda = install(&mut game, "superconducting_hub", NEW);
    next_action(&mut game, Side::Runner);
    let word = install(&mut game, "word_on_the_street", RIG);
    next_action(&mut game, Side::Corp);
    common::advance(&mut game, agenda, 3);
    let (cards, pool) = (hand_size(&game, Side::Runner), credits(&game, Side::Runner));
    common::score(&mut game, agenda);
    through(&mut game, &[]);
    assert!(installed(&game, word).is_none());
    assert_eq!(credits(&game, Side::Runner), pool + 4);
    assert_eq!(hand_size(&game, Side::Runner), cards + 1);
    assert_eq!(game.view(Side::Corp).own.points, 1);
}

#[test]
fn word_on_the_street_is_worth_minus_1_to_a_corp_in_a_hurry() {
    let mut game = table(&["greenmail"], &["word_on_the_street"]);
    next_action(&mut game, Side::Runner);
    install(&mut game, "word_on_the_street", RIG);
    next_action(&mut game, Side::Corp);
    let agenda = install(&mut game, "greenmail", NEW);
    common::advance(&mut game, agenda, 2);
    common::score(&mut game, agenda);
    through(&mut game, &[]);
    let view = game.view(Side::Corp);
    assert_eq!((view.own.points, view.own.score_area.len()), (0, 2));
    assert!(view.rig.is_empty());
}
