//! The Runner's cards in Uprising.

mod common;

use common::{
    CORP, HQ, RIG, act, choose, credits, hand_size, in_hand, install, installed, kind, offers,
    on_card, play, quietly, ready_to_act, run, run_through, table, table_for, through,
};
use icebreach_engine::{
    Choice, Counter, DecisionKind, Destination, Event, Game, ObjectId, Refusal, ServerId, Side,
};

const RD: Destination = Destination::Server(ServerId::Rd);

fn clicks(game: &Game) -> u32 {
    game.view(Side::Runner).own.clicks
}

fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

fn count(events: &[Event], wanted: impl Fn(&Event) -> bool) -> usize {
    events.iter().filter(|event| wanted(event)).count()
}

fn accessed(events: &[Event]) -> usize {
    count(events, |event| matches!(event, Event::Accessed { .. }))
}

fn broken(events: &[Event]) -> usize {
    count(events, |event| {
        matches!(event, Event::SubroutineBroken { .. })
    })
}

fn bypassed(events: &[Event]) -> usize {
    count(events, |event| matches!(event, Event::IceBypassed { .. }))
}

fn heap(game: &Game) -> Vec<&'static str> {
    let view = game.view(Side::Runner);
    view.own.discard.iter().map(|card| card.def.id).collect()
}

fn removed(game: &Game) -> Vec<&'static str> {
    let view = game.view(Side::Runner);
    view.own.removed.iter().map(|card| card.def.id).collect()
}

fn deck_size(game: &Game) -> usize {
    game.view(Side::Runner).own.deck_size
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

/// The Runner's next turn, with nothing optional done on the way.
fn a_turn_later(game: &mut Game) {
    quietly(game, Side::Corp);
    quietly(game, Side::Runner);
}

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

/// Runs into this ice on HQ and stops at the first window of the encounter.
fn encounter(game: &mut Game, ice: ObjectId) {
    run(game, ServerId::Hq);
    loop {
        let run = game.view(Side::Runner).run.expect("running");
        if run.encounter.is_some() && kind(game) == Some(DecisionKind::Window) {
            return;
        }
        let wanted = [Choice::Rez(ice), Choice::Continue, Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(game, *choice));
        choose(game, choice.expect("nothing else to decide"));
    }
}

fn earn(game: &mut Game) {
    ready_to_act(game);
    choose(game, Choice::GainCredit);
}

/// Every card on offer.
fn targets(game: &Game) -> Vec<ObjectId> {
    let options = &game.decision().expect("there is a choice").options;
    let targets = options.iter().filter_map(|choice| match choice {
        Choice::Target(id) | Choice::Install { card: id, .. } => Some(*id),
        _ => None,
    });
    targets.collect()
}

fn take_first(game: &mut Game) -> Vec<Event> {
    let first = game.decision().expect("there is a choice").options[0];
    choose(game, first)
}

#[test]
fn afterimage_bypasses_a_sentry_for_2_stealth_credits() {
    let (mut game, ice) = against("tithe", &["afterimage", "mantle", "mantle"]);
    install(&mut game, "mantle", RIG);
    install(&mut game, "mantle", RIG);
    a_turn_later(&mut game);
    let afterimage = install(&mut game, "afterimage", RIG);
    let bypass = [Choice::Trigger(afterimage), Choice::Rez(ice)];
    let before = credits(&game, Side::Runner);
    let events = run_through(&mut game, ServerId::Hq, &bypass);
    assert_eq!(bypassed(&events), 1);
    assert_eq!(credits(&game, Side::Runner), before);
    // The credits are gone, and the pool will not do.
    let events = run_through(&mut game, ServerId::Hq, &bypass);
    assert_eq!(bypassed(&events), 0);
}

#[test]
fn afterimage_breaks_two_and_grows_only_with_stealth_credits() {
    let (mut game, ice) = against("tithe", &["afterimage", "mantle"]);
    install(&mut game, "mantle", RIG);
    let breaker = install(&mut game, "afterimage", RIG);
    a_turn_later(&mut game);
    encounter(&mut game, ice);
    let before = credits(&game, Side::Runner);
    use_paid(&mut game, breaker, 2);
    assert_eq!(strength(&game, breaker), Some(4));
    assert!(!can_use(&game, breaker, 2));
    assert_eq!(credits(&game, Side::Runner), before);
    assert_eq!(break_all(&mut game, breaker, 1), 2);
}

#[test]
fn aniccam_draws_for_the_first_event_trashed_each_turn() {
    let mut game = runner_turn(&[], &["aniccam", "sure_gamble", "sure_gamble"]);
    install(&mut game, "aniccam", RIG);
    a_turn_later(&mut game);
    let before = hand_size(&game, Side::Runner);
    play(&mut game, "sure_gamble");
    assert_eq!(hand_size(&game, Side::Runner), before);
    play(&mut game, "sure_gamble");
    assert_eq!(hand_size(&game, Side::Runner), before - 1);
}

/// Installs Boomerang and chooses this ice for it.
fn throw(game: &mut Game, ice: ObjectId) -> ObjectId {
    let boomerang = install(game, "boomerang", RIG);
    if offers(game, Choice::Target(ice)) {
        choose(game, Choice::Target(ice));
    }
    boomerang
}

#[test]
fn boomerang_works_once_on_the_ice_it_was_thrown_at_and_comes_back() {
    let (mut game, ice) = against("tithe", &["boomerang"]);
    let boomerang = throw(&mut game, ice);
    encounter(&mut game, ice);
    assert_eq!(break_all(&mut game, boomerang, 1), 2);
    assert_eq!(heap(&game), ["boomerang"]);
    let deck = deck_size(&game);
    while !matches!(kind(&game), Some(DecisionKind::Target)) {
        let least = [Choice::Continue, Choice::Pass];
        let least = least.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, least.expect("nothing else to decide"));
    }
    take_first(&mut game);
    assert_eq!(deck_size(&game), deck + 1);
    assert!(heap(&game).is_empty());
}

#[test]
fn boomerang_does_nothing_to_other_ice() {
    let mut game = table(&["tithe", "palisade"], &["boomerang"]);
    let tithe = install(&mut game, "tithe", HQ);
    let palisade = install(&mut game, "palisade", RD);
    quietly(&mut game, Side::Runner);
    let boomerang = throw(&mut game, palisade);
    run(&mut game, ServerId::Hq);
    while game.view(Side::Runner).run.is_some() {
        assert!(!can_use(&game, boomerang, 1));
        let wanted = [Choice::Rez(tithe), Choice::Continue, Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, choice.expect("nothing else to decide"));
    }
}

#[test]
fn bravado_pays_for_every_ice_passed() {
    let (mut game, _) = against("tithe", &["bravado"]);
    let before = credits(&game, Side::Runner);
    play(&mut game, "bravado");
    // Only HQ has ice.
    let elsewhere = Choice::Run(ServerId::Rd);
    assert!(!offers(&game, elsewhere));
    through(&mut game, &[Choice::Run(ServerId::Hq)]);
    assert_eq!(credits(&game, Side::Runner), before - 3 + 7);
}

#[test]
fn buffer_drive_saves_a_card_and_brings_one_back() {
    let cards = ["buffer_drive", "moshing", "daily_casts", "daily_casts"];
    let mut game = runner_turn(&[], &cards);
    let drive = install(&mut game, "buffer_drive", RIG);
    let deck = deck_size(&game);
    play(&mut game, "moshing");
    while kind(&game) != Some(DecisionKind::Trigger) {
        take_first(&mut game);
    }
    choose(&mut game, Choice::Trigger(drive));
    assert_eq!(targets(&game).len(), 3);
    take_first(&mut game);
    through(&mut game, &[]);
    // One went in and three were drawn.
    assert_eq!(deck_size(&game), deck + 1 - 3);
    assert_eq!(heap(&game).len(), 3);

    earn(&mut game);
    let deck = deck_size(&game);
    use_paid(&mut game, drive, 1);
    take_first(&mut game);
    assert_eq!(deck_size(&game), deck + 1);
    assert_eq!(removed(&game), ["buffer_drive"]);
}

#[test]
fn cordyceps_swaps_ice_after_a_run_on_a_central_server() {
    let mut game = table(&["tithe", "palisade"], &["cordyceps"]);
    let tithe = install(&mut game, "tithe", HQ);
    let palisade = install(&mut game, "palisade", RD);
    quietly(&mut game, Side::Runner);
    let virus = install(&mut game, "cordyceps", RIG);
    let choices = [
        Choice::Trigger(virus),
        Choice::Target(tithe),
        Choice::Target(palisade),
    ];
    run_through(&mut game, ServerId::Hq, &choices);
    let view = game.view(Side::Corp);
    let on = |server: ServerId| {
        let mut servers = view.servers.iter();
        let server = servers.find(|it| it.id == server).expect("it is there");
        server.ice[0].card.id
    };
    assert_eq!([on(ServerId::Hq), on(ServerId::Rd)], [palisade, tithe]);
    assert_eq!(on_card(&game, virus, Counter::Virus), 1);
    let events = run_through(&mut game, ServerId::Hq, &choices);
    assert_eq!(accessed(&events), 1);
    assert_eq!(on_card(&game, virus, Counter::Virus), 1);
}

#[test]
fn cybertrooper_talut_gives_link_and_a_new_icebreaker_strength() {
    let mut game = table(
        &["winchester", "hedge_fund"],
        &["cybertrooper_talut", "makler"],
    );
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "winchester", HQ);
    quietly(&mut game, Side::Runner);
    install(&mut game, "cybertrooper_talut", RIG);
    a_turn_later(&mut game);
    a_turn_later(&mut game);
    let breaker = install(&mut game, "makler", RIG);
    assert_eq!(strength(&game, breaker), Some(4));
    let events = run_through(&mut game, ServerId::Hq, &[Choice::Rez(ice), Choice::Bid(0)]);
    let links = events.iter().filter_map(|event| match event {
        Event::Traced { link, .. } => Some(*link),
        _ => None,
    });
    assert_eq!(links.collect::<Vec<_>>(), [1, 1, 1]);
}

#[test]
fn daily_casts_pays_2_a_turn_until_it_is_empty() {
    let mut game = runner_turn(&[], &["daily_casts"]);
    let casts = install(&mut game, "daily_casts", RIG);
    for left in [6, 4, 2] {
        a_turn_later(&mut game);
        assert_eq!(on_card(&game, casts, Counter::Credit), left);
    }
    a_turn_later(&mut game);
    assert!(installed(&game, casts).is_none());
}

#[test]
fn devil_charm_weakens_ice_for_the_rest_of_the_run() {
    let (mut game, ice) = against("engram_flush", &["devil_charm"]);
    let charm = install(&mut game, "devil_charm", RIG);
    run(&mut game, ServerId::Hq);
    while !offers(&game, Choice::Trigger(charm)) {
        let wanted = [Choice::Rez(ice), Choice::Continue, Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, choice.unwrap_or(Choice::Option(0)));
    }
    choose(&mut game, Choice::Trigger(charm));
    assert_eq!(strength(&game, ice), Some(0));
    assert_eq!(removed(&game), ["devil_charm"]);
}

#[test]
fn dreamnet_draws_and_pays_a_digital_runner() {
    for (identity, more) in [(common::RUNNER, 0), ("nova_initiumia_catalyst_impetus", 1)] {
        let mut game = table_for(CORP, &[], identity, &["dreamnet"]);
        quietly(&mut game, Side::Runner);
        install(&mut game, "dreamnet", RIG);
        let (cards, before) = (hand_size(&game, Side::Runner), credits(&game, Side::Runner));
        run_through(&mut game, ServerId::Archives, &[]);
        run_through(&mut game, ServerId::Archives, &[]);
        assert_eq!(hand_size(&game, Side::Runner), cards + 1);
        assert_eq!(credits(&game, Side::Runner), before + more);
    }
}

#[test]
fn euler_breaks_for_nothing_the_turn_it_is_installed() {
    let (mut game, ice) = against("whitespace", &["euler"]);
    let euler = install(&mut game, "euler", RIG);
    let before = credits(&game, Side::Runner);
    encounter(&mut game, ice);
    assert_eq!(break_all(&mut game, euler, 0), 1);
    assert_eq!(break_all(&mut game, euler, 0), 1);
    assert_eq!(credits(&game, Side::Runner), before);
    through(&mut game, &[]);

    a_turn_later(&mut game);
    encounter(&mut game, ice);
    assert!(!can_use(&game, euler, 0));
    let before = credits(&game, Side::Runner);
    assert_eq!(break_all(&mut game, euler, 1), 2);
    assert_eq!(credits(&game, Side::Runner), before - 2);
}

#[test]
fn gachapon_installs_one_card_and_keeps_only_three_more() {
    // Nearly everything in the stack can be installed.
    let mut game = runner_turn(&[], &["gachapon", "mantle", "daily_casts"]);
    let gachapon = install(&mut game, "gachapon", RIG);
    earn(&mut game);
    let deck = deck_size(&game);
    use_paid(&mut game, gachapon, 0);
    let installs = kind(&game) == Some(DecisionKind::Install);
    if installs {
        take_first(&mut game);
    }
    while kind(&game) == Some(DecisionKind::MakeRoom) {
        choose(&mut game, Choice::Done);
    }
    for _ in 0..3 {
        assert_eq!(kind(&game), Some(DecisionKind::Target));
        take_first(&mut game);
    }
    assert_eq!(deck_size(&game), deck - 3);
    assert_eq!(removed(&game).len(), if installs { 2 } else { 3 });
}

#[test]
fn harmony_ar_therapy_shuffles_different_cards_back() {
    let cards = ["harmony_ar_therapy", "moshing", "daily_casts", "mantle"];
    let mut game = runner_turn(&[], &cards);
    play(&mut game, "moshing");
    for _ in 0..3 {
        let options = game.decision().expect("trashing").options.clone();
        let kept = in_hand(&game, Side::Runner, "harmony_ar_therapy");
        let other = options.into_iter().find(|it| *it != Choice::Target(kept));
        choose(&mut game, other.expect("there are others"));
    }
    through(&mut game, &[]);
    let mut names = heap(&game);
    names.sort_unstable();
    names.dedup();
    let deck = deck_size(&game);
    play(&mut game, "harmony_ar_therapy");
    while kind(&game) == Some(DecisionKind::Target) {
        take_first(&mut game);
    }
    assert_eq!(deck_size(&game), deck + names.len());
    assert_eq!(removed(&game), ["harmony_ar_therapy"]);
}

#[test]
fn hoshiko_shiro_turns_over_when_she_accesses_and_when_she_does_not() {
    let identity = "hoshiko_shiro_untold_protagonist";
    let mut game = table_for(CORP, &[], identity, &[]);
    let side = |game: &Game| game.view(Side::Runner).own.identity.def.id;
    quietly(&mut game, Side::Runner);
    run_through(&mut game, ServerId::Hq, &[]);
    while game.view(Side::Corp).active == Side::Runner {
        take_first(&mut game);
    }
    assert_eq!(side(&game), "hoshiko_shiro_mahou_shoujo");
    // Two for turning over, less the one she loses.
    let (cards, before) = (hand_size(&game, Side::Runner), credits(&game, Side::Runner));
    quietly(&mut game, Side::Runner);
    assert_eq!(hand_size(&game, Side::Runner), cards + 1);
    assert_eq!(credits(&game, Side::Runner), before - 1);
    quietly(&mut game, Side::Corp);
    assert_eq!(side(&game), identity);
}

#[test]
fn hoshiko_shiro_has_link_only_once_turned_over() {
    let identity = "hoshiko_shiro_untold_protagonist";
    let mut game = table_for(CORP, &["winchester", "hedge_fund"], identity, &[]);
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, "winchester", HQ);
    let links = |game: &mut Game| {
        quietly(game, Side::Runner);
        let events = run_through(game, ServerId::Hq, &[Choice::Rez(ice), Choice::Bid(0)]);
        let link = events.iter().find_map(|event| match event {
            Event::Traced { link, .. } => Some(*link),
            _ => None,
        });
        link.expect("there was a trace")
    };
    assert_eq!(links(&mut game), 0);
    // An access turns the identity over at the end of the turn.
    run_through(&mut game, ServerId::Rd, &[]);
    quietly(&mut game, Side::Corp);
    assert_eq!(links(&mut game), 1);
}

#[test]
fn keiko_pays_once_a_turn_for_companions() {
    let mut game = runner_turn(&[], &["keiko", "mystic_maemi", "sure_gamble"]);
    let before = credits(&game, Side::Runner);
    install(&mut game, "keiko", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 3 + 1);
    install(&mut game, "mystic_maemi", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 3 + 1 - 1);
    a_turn_later(&mut game);
    let before = credits(&game, Side::Runner);
    play(&mut game, "sure_gamble");
    through(&mut game, &[]);
    // One of the five came from Maemi, and Keiko paid for that.
    assert_eq!(credits(&game, Side::Runner), before - 4 + 9 + 1);
}

#[test]
fn makler_gains_a_credit_for_the_first_barrier_it_beats() {
    let (mut game, ice) = against("palisade", &["makler"]);
    let makler = install(&mut game, "makler", RIG);
    a_turn_later(&mut game);
    a_turn_later(&mut game);
    for back in [1, 0] {
        encounter(&mut game, ice);
        let before = credits(&game, Side::Runner);
        break_all(&mut game, makler, 0);
        assert_eq!(credits(&game, Side::Runner), before - 2 + back);
        through(&mut game, &[]);
    }
}

#[test]
fn mantle_pays_for_using_programs_and_not_for_installing_them() {
    let (mut game, ice) = against("whitespace", &["mantle", "euler"]);
    let mantle = install(&mut game, "mantle", RIG);
    let before = credits(&game, Side::Runner);
    let euler = install(&mut game, "euler", RIG);
    assert_eq!(credits(&game, Side::Runner), before - 2);
    encounter(&mut game, ice);
    let before = credits(&game, Side::Runner);
    use_paid(&mut game, euler, 2);
    if kind(&game) == Some(DecisionKind::SplitPayment) {
        take_first(&mut game);
    }
    assert_eq!(credits(&game, Side::Runner), before);
    assert_eq!(on_card(&game, mantle, Counter::Credit), 0);
}

#[test]
fn moshing_takes_three_cards_and_gives_three() {
    let mut game = runner_turn(&[], &["moshing"]);
    let (cards, before) = (hand_size(&game, Side::Runner), credits(&game, Side::Runner));
    play(&mut game, "moshing");
    while kind(&game) == Some(DecisionKind::TrashFromHand) || targets_only(&game) {
        take_first(&mut game);
    }
    assert_eq!(hand_size(&game, Side::Runner), cards - 1);
    assert_eq!(credits(&game, Side::Runner), before + 3);
}

fn targets_only(game: &Game) -> bool {
    kind(game) == Some(DecisionKind::Target)
}

#[test]
fn moshing_does_not_pay_for_itself() {
    let mut game = runner_turn(&[], &["moshing", "moshing"]);
    play(&mut game, "moshing");
    while kind(&game) != Some(DecisionKind::Action) {
        take_first(&mut game);
    }
    while hand_size(&game, Side::Runner) > 3 {
        let hand = game.view(Side::Runner).own.hand;
        let other = hand.iter().find(|card| {
            let [play, install] = [
                Choice::Play(card.id),
                Choice::Install {
                    card: card.id,
                    at: RIG,
                },
            ];
            card.def.id != "moshing" && (offers(&game, play) || offers(&game, install))
        });
        let Some(card) = other.map(|card| card.id) else {
            return;
        };
        if offers(&game, Choice::Play(card)) {
            choose(&mut game, Choice::Play(card));
        } else {
            choose(&mut game, Choice::Install { card, at: RIG });
        }
        through(&mut game, &[]);
    }
    let moshing = in_hand(&game, Side::Runner, "moshing");
    assert!(!offers(&game, Choice::Play(moshing)));
}

#[test]
fn mu_safecracker_sees_one_more_card_for_stealth_credits() {
    let mut game = runner_turn(&[], &["mu_safecracker", "mantle", "mantle"]);
    let cracker = install(&mut game, "mu_safecracker", RIG);
    install(&mut game, "mantle", RIG);
    let open = [Choice::Trigger(cracker)];
    // R&D takes two.
    let events = run_through(&mut game, ServerId::Rd, &open);
    assert_eq!(accessed(&events), 1);
    let events = run_through(&mut game, ServerId::Hq, &open);
    assert_eq!(accessed(&events), 2);
    a_turn_later(&mut game);
    install(&mut game, "mantle", RIG);
    let events = run_through(&mut game, ServerId::Rd, &open);
    assert_eq!(accessed(&events), 2);
}

#[test]
fn mystic_maemi_wants_a_card_or_leaves_with_three_credits() {
    let mut game = runner_turn(&[], &["mystic_maemi"]);
    let maemi = install(&mut game, "mystic_maemi", RIG);
    a_turn_later(&mut game);
    a_turn_later(&mut game);
    assert_eq!(on_card(&game, maemi, Counter::Credit), 2);
    a_turn_later(&mut game);
    common::skip_to(&mut game, DecisionKind::Option);
    choose(&mut game, Choice::Option(1));
    assert!(installed(&game, maemi).is_none());
}

#[test]
fn paladin_poemu_pays_for_installing_but_not_connections() {
    let cards = ["paladin_poemu", "cybertrooper_talut", "mantle"];
    let mut game = runner_turn(&[], &cards);
    let poemu = install(&mut game, "paladin_poemu", RIG);
    a_turn_later(&mut game);
    install(&mut game, "cybertrooper_talut", RIG);
    assert_eq!(on_card(&game, poemu, Counter::Credit), 1);
    let before = credits(&game, Side::Runner);
    let card = in_hand(&game, Side::Runner, "mantle");
    ready_to_act(&mut game);
    choose(&mut game, Choice::Install { card, at: RIG });
    through(&mut game, &[]);
    assert_eq!(on_card(&game, poemu, Counter::Credit), 0);
    assert_eq!(credits(&game, Side::Runner), before);
}

#[test]
fn paladin_poemu_costs_a_card_with_three_credits() {
    let mut game = runner_turn(&[], &["paladin_poemu"]);
    install(&mut game, "paladin_poemu", RIG);
    for _ in 0..3 {
        a_turn_later(&mut game);
    }
    quietly(&mut game, Side::Corp);
    assert!(game.view(Side::Runner).rig.is_empty());
}

/// Installs a card, paying from other cards first.
fn put(game: &mut Game, card: &str) -> ObjectId {
    ready_to_act(game);
    let card = in_hand(game, Side::Runner, card);
    let mut events = choose(game, Choice::Install { card, at: RIG });
    while !matches!(
        kind(game),
        Some(DecisionKind::Action | DecisionKind::Window)
    ) {
        let done = offers(game, Choice::Done).then_some(Choice::Done);
        let first = game.decision().expect("there is a choice").options[0];
        events.extend(choose(game, done.unwrap_or(first)));
    }
    let installed = events.iter().find_map(|event| match event {
        Event::Installed { card, .. } => Some(card.id),
        _ => None,
    });
    installed.expect("the card was installed")
}

#[test]
fn odore_breaks_for_nothing_beside_three_virtual_resources() {
    let virtuals = ["cybertrooper_talut", "cookbook", "paladin_poemu"];
    let (mut game, ice) = against("tithe", &["odore", virtuals[0], virtuals[1], virtuals[2]]);
    let odore = put(&mut game, "odore");
    a_turn_later(&mut game);
    a_turn_later(&mut game);
    for card in &virtuals[..2] {
        put(&mut game, card);
    }
    a_turn_later(&mut game);
    a_turn_later(&mut game);
    encounter(&mut game, ice);
    use_paid(&mut game, odore, 2);
    assert!(can_use(&game, odore, 0) && !can_use(&game, odore, 1));
    through(&mut game, &[]);
    put(&mut game, virtuals[2]);
    encounter(&mut game, ice);
    use_paid(&mut game, odore, 2);
    let before = credits(&game, Side::Runner);
    assert_eq!(break_all(&mut game, odore, 1), 1);
    assert_eq!(credits(&game, Side::Runner), before);
}

#[test]
fn paules_cafe_installs_cheaper_the_first_time_with_friends_about() {
    let cards = ["paules_cafe", "cybertrooper_talut", "makler", "penrose"];
    let mut game = runner_turn(&[], &cards);
    let cafe = install(&mut game, "paules_cafe", RIG);
    install(&mut game, "cybertrooper_talut", RIG);
    for card in ["makler", "penrose"] {
        act(&mut game, cafe);
        let card = in_hand(&game, Side::Runner, card);
        choose(&mut game, Choice::Target(card));
    }
    for _ in 0..4 {
        a_turn_later(&mut game);
    }
    earn(&mut game);
    // One for the cafe, and one less for the connection.
    for (printed, less) in [("makler", 1), ("penrose", 0)] {
        let before = credits(&game, Side::Runner);
        use_paid(&mut game, cafe, 1);
        let view = game.view(Side::Runner);
        let mut hosted = view.hosted.iter();
        let on_it = hosted.find(|it| it.card.known.is_some_and(|card| card.def.id == printed));
        if let Some(on_it) = on_it
            && kind(&game) == Some(DecisionKind::Install)
        {
            let card = on_it.card.id;
            choose(&mut game, Choice::Install { card, at: RIG });
        }
        through_installing(&mut game);
        let cost = if printed == "makler" { 5 } else { 3 };
        assert_eq!(before - credits(&game, Side::Runner), 1 + cost - less);
    }
}

fn through_installing(game: &mut Game) {
    while kind(game) == Some(DecisionKind::MakeRoom) {
        choose(game, Choice::Done);
    }
}

#[test]
fn penrose_breaks_barriers_only_the_turn_it_is_installed() {
    let (mut game, ice) = against("palisade", &["penrose"]);
    let penrose = install(&mut game, "penrose", RIG);
    encounter(&mut game, ice);
    assert_eq!(break_all(&mut game, penrose, 0), 1);
    through(&mut game, &[]);
    a_turn_later(&mut game);
    run(&mut game, ServerId::Hq);
    while game.view(Side::Runner).run.is_some() {
        assert!(!can_use(&game, penrose, 0));
        let wanted = [Choice::Continue, Choice::Pass];
        let choice = wanted.into_iter().find(|choice| offers(&game, *choice));
        choose(&mut game, choice.expect("nothing else to decide"));
    }
}

#[test]
fn penumbral_toolkit_is_free_after_a_run_on_hq_and_pays_in_runs() {
    let (mut game, ice) = against("whitespace", &["penumbral_toolkit", "euler"]);
    let euler = install(&mut game, "euler", RIG);
    encounter(&mut game, ice);
    break_all(&mut game, euler, 0);
    break_all(&mut game, euler, 0);
    through(&mut game, &[]);
    let before = credits(&game, Side::Runner);
    let kit = install(&mut game, "penumbral_toolkit", RIG);
    assert_eq!(credits(&game, Side::Runner), before);
    encounter(&mut game, ice);
    for _ in 0..4 {
        use_paid(&mut game, euler, 2);
        if kind(&game) == Some(DecisionKind::SplitPayment) {
            take_first(&mut game);
        }
    }
    assert_eq!(credits(&game, Side::Runner), before);
    assert!(installed(&game, kit).is_none());
}

#[test]
fn prognostic_q_loop_shows_the_top_card_and_may_install_it() {
    let mut game = runner_turn(&[], &["prognostic_q_loop", "mantle"]);
    let q_loop = install(&mut game, "prognostic_q_loop", RIG);
    let events = run_through(&mut game, ServerId::Archives, &[Choice::Trigger(q_loop)]);
    let looked = |event: &Event| matches!(event, Event::LookedAt { .. });
    assert_eq!(count(&events, looked), 1);
    a_turn_later(&mut game);
    earn(&mut game);
    let deck = deck_size(&game);
    use_paid(&mut game, q_loop, 1);
    let events = take_first(&mut game);
    let shown = events.iter().find_map(|event| match event {
        Event::Revealed { cards, .. } => cards.first(),
        _ => None,
    });
    let program = shown.expect("it was revealed").def.id == "mantle";
    assert_eq!(kind(&game) == Some(DecisionKind::Install), program);
    if program {
        take_first(&mut game);
        assert_eq!(deck_size(&game), deck - 1);
    }
    assert!(!can_use(&game, q_loop, 1));
}

#[test]
fn self_modifying_code_becomes_another_program() {
    let mut game = runner_turn(&[], &["self_modifying_code", "mantle"]);
    let code = install(&mut game, "self_modifying_code", RIG);
    earn(&mut game);
    let before = credits(&game, Side::Runner);
    use_paid(&mut game, code, 0);
    let mantle = game.view(Side::Runner).own.searching;
    let mantle = mantle.iter().find(|card| card.def.id == "mantle");
    let card = mantle.expect("there is one").id;
    choose(&mut game, Choice::Install { card, at: RIG });
    through_installing(&mut game);
    assert_eq!(credits(&game, Side::Runner), before - 3);
    let rig = game.view(Side::Runner).rig;
    assert_eq!(rig.len(), 1);
    assert_eq!(heap(&game), ["self_modifying_code"]);
}

#[test]
fn simulchip_brings_back_the_program_it_trashed() {
    let mut game = runner_turn(&[], &["simulchip", "simulchip", "mantle"]);
    let chip = install(&mut game, "simulchip", RIG);
    earn(&mut game);
    assert!(!can_use(&game, chip, 0) && !can_use(&game, chip, 1));
    install(&mut game, "mantle", RIG);
    let before = credits(&game, Side::Runner);
    use_paid(&mut game, chip, 1);
    through_installing(&mut game);
    take_first(&mut game);
    take_first(&mut game);
    through_installing(&mut game);
    assert_eq!(credits(&game, Side::Runner), before);
    let mut heap = heap(&game);
    heap.sort_unstable();
    assert_eq!(heap, ["simulchip"]);
}

#[test]
fn simulchip_is_free_once_a_program_has_been_trashed() {
    let cards = ["simulchip", "self_modifying_code", "mantle"];
    let mut game = runner_turn(&[], &cards);
    let chip = install(&mut game, "simulchip", RIG);
    let code = install(&mut game, "self_modifying_code", RIG);
    earn(&mut game);
    use_paid(&mut game, code, 0);
    choose(&mut game, Choice::Pass);
    assert!(can_use(&game, chip, 0) && !can_use(&game, chip, 1));
    use_paid(&mut game, chip, 0);
    if kind(&game) == Some(DecisionKind::Install) {
        take_first(&mut game);
    }
    through_installing(&mut game);
    assert_eq!(heap(&game), ["simulchip"]);
}

#[test]
fn simulchip_says_what_keeps_the_way_to_use_it_now() {
    let cards = ["simulchip", "simulchip", "self_modifying_code"];
    let mut game = runner_turn(&[], &cards);
    let chip = install(&mut game, "simulchip", RIG);
    let other = install(&mut game, "simulchip", RIG);
    let code = install(&mut game, "self_modifying_code", RIG);
    earn(&mut game);
    use_paid(&mut game, code, 0);
    choose(&mut game, Choice::Pass);
    use_paid(&mut game, chip, 0);
    if kind(&game) == Some(DecisionKind::Install) {
        take_first(&mut game);
    }
    through_installing(&mut game);
    assert_eq!(heap(&game), ["simulchip"]);
    // Not that a program was trashed, which only rules out the dearer way.
    let refusals = game.refusals(Side::Runner, other);
    assert_eq!(refusals[0], Refusal::NothingToDo);
}

#[test]
fn swift_gives_a_click_back_for_the_first_run_event() {
    let (mut game, _) = against("tithe", &["swift", "bravado", "bravado"]);
    install(&mut game, "swift", RIG);
    a_turn_later(&mut game);
    for left in [4, 3] {
        play(&mut game, "bravado");
        through(&mut game, &[Choice::Run(ServerId::Hq)]);
        assert_eq!(clicks(&game), left);
    }
}

#[test]
fn the_back_counts_hardware_used_in_runs_and_shuffles_it_back() {
    let (mut game, ice) = against("tithe", &["the_back", "boomerang", "simulchip"]);
    let back = install(&mut game, "the_back", RIG);
    let boomerang = throw(&mut game, ice);
    encounter(&mut game, ice);
    break_all(&mut game, boomerang, 1);
    assert_eq!(on_card(&game, back, Counter::Power), 1);
    through(&mut game, &[]);
    a_turn_later(&mut game);
    a_turn_later(&mut game);
    play(&mut game, "sure_gamble");
    let deck = deck_size(&game);
    act(&mut game, back);
    // The event stays behind.
    assert_eq!(targets(&game).len(), 1);
    take_first(&mut game);
    assert_eq!(deck_size(&game), deck + 1);
    assert_eq!(removed(&game), ["the_back"]);
}
