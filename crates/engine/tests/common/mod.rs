#![allow(dead_code, reason = "each test file uses some of these")]

use icebreach_engine::{
    Card, Choice, Counter, DamageKind, DecisionKind, Deck, Destination, Event, Game, InstalledView,
    ObjectId, ServerId, Setup, Side,
};

/// Whether nothing came of this that keeps a player from taking it back.
pub fn can_be_undone(events: &[Event]) -> bool {
    !events.iter().any(Event::prevents_undo)
}

pub const CORP: &str = "the_syndicate_profit_over_principle";
pub const RUNNER: &str = "the_catalyst_convention_breaker";

pub fn corp_deck(card: &str, copies: usize) -> Deck {
    Deck::new(CORP).with(card, copies)
}

pub fn runner_deck(card: &str, copies: usize) -> Deck {
    Deck::new(RUNNER).with(card, copies)
}

pub fn mixed_setup(seed: u64) -> Setup {
    Setup {
        seed,
        points_to_win: 7,
        corp: corp_deck("hedge_fund", 20).with("government_subsidy", 14),
        runner: runner_deck("sure_gamble", 10)
            .with("creative_commission", 10)
            .with("vrcation", 10),
    }
}

/// The two starter decks.
pub fn starter_setup(seed: u64) -> Setup {
    let corp = [
        ("offworld_office", 3),
        ("send_a_message", 2),
        ("superconducting_hub", 2),
        ("nico_campaign", 2),
        ("regolith_mining_license", 2),
        ("urtica_cipher", 2),
        ("bran_1_0", 2),
        ("diviner", 2),
        ("karuna", 2),
        ("palisade", 3),
        ("tithe", 2),
        ("whitespace", 2),
        ("government_subsidy", 2),
        ("hedge_fund", 3),
        ("seamless_launch", 2),
        ("manegarm_skunkworks", 1),
    ];
    let runner = [
        ("creative_commission", 2),
        ("jailbreak", 3),
        ("overclock", 2),
        ("sure_gamble", 3),
        ("tread_lightly", 2),
        ("vrcation", 2),
        ("docklands_pass", 1),
        ("pennyshaver", 1),
        ("carmen", 2),
        ("cleaver", 2),
        ("mayfly", 2),
        ("unity", 2),
        ("red_team", 1),
        ("smartware_distributor", 2),
        ("telework_contract", 2),
        ("verbal_plasticity", 1),
    ];
    let deck = |identity, cards: &[(&str, usize)]| {
        cards
            .iter()
            .fold(Deck::new(identity), |deck, (card, copies)| {
                deck.with(*card, *copies)
            })
    };
    Setup {
        seed,
        points_to_win: 6,
        corp: deck(CORP, &corp),
        runner: deck(RUNNER, &runner),
    }
}

/// A game where both players kept their hands, at the Corp's first action.
pub fn started(corp: Deck, runner: Deck) -> Game {
    started_with(corp, runner, &[])
}

/// As [`started`], with these cards in the starting hands: the first seed
/// that deals them is used.
pub fn started_with(corp: Deck, runner: Deck, needed: &[&str]) -> Game {
    for seed in 1..10_000 {
        let setup = Setup {
            seed,
            points_to_win: 7,
            corp: corp.clone(),
            runner: runner.clone(),
        };
        let (mut game, _) = Game::new(setup).expect("the decks are legal");
        let dealt = needed.iter().all(|card| {
            let copies = |cards: &[&str]| cards.iter().filter(|c| *c == card).count();
            let hands: Vec<&str> = [Side::Corp, Side::Runner]
                .iter()
                .flat_map(|side| game.view(*side).own.hand)
                .map(|card| card.def.id)
                .collect();
            copies(&hands) >= copies(needed)
        });
        if dealt {
            choose(&mut game, Choice::Keep);
            choose(&mut game, Choice::Keep);
            return game;
        }
    }
    panic!("no seed deals {needed:?}");
}

pub fn choose(game: &mut Game, choice: Choice) -> Vec<Event> {
    game.choose(choice).expect("the choice is legal")
}

pub fn play(game: &mut Game, card: &str) -> Vec<Event> {
    let side = ready_to_act(game);
    let card = in_hand(game, side, card);
    choose(game, Choice::Play(card))
}

/// Passes any window before the active player's next action.
pub fn ready_to_act(game: &mut Game) -> Side {
    while kind(game) == Some(DecisionKind::Window) {
        choose(game, Choice::Pass);
    }
    game.view(Side::Corp).active
}

pub fn in_hand(game: &Game, side: Side, card: &str) -> ObjectId {
    let hand = game.view(side).own.hand;
    hand.iter().find(|c| c.def.id == card).expect("in hand").id
}

/// Installs a card without trashing anything, and returns it.
pub fn install(game: &mut Game, card: &str, at: Destination) -> ObjectId {
    let side = ready_to_act(game);
    let card = in_hand(game, side, card);
    let mut events = choose(game, Choice::Install { card, at });
    if kind(game) == Some(DecisionKind::MakeRoom) {
        events.extend(choose(game, Choice::Done));
    }
    events
        .iter()
        .find_map(|event| match event {
            Event::Installed { card, .. } => Some(card.id),
            _ => None,
        })
        .expect("the card was installed")
}

pub fn kind(game: &Game) -> Option<DecisionKind> {
    game.decision().map(|decision| decision.kind)
}

pub fn offers(game: &Game, choice: Choice) -> bool {
    game.decision().is_some_and(|d| d.options.contains(&choice))
}

/// The first action on this card that can be taken.
pub fn action_on(game: &Game, card: ObjectId) -> Option<Choice> {
    let options = &game.decision()?.options;
    let on_it = |choice: &&Choice| matches!(choice, Choice::Use { card: it, .. } if *it == card);
    options.iter().find(on_it).copied()
}

pub fn can_act(game: &Game, card: ObjectId) -> bool {
    action_on(game, card).is_some()
}

/// Takes the first action on this card that can be taken.
pub fn act(game: &mut Game, card: ObjectId) -> Vec<Event> {
    ready_to_act(game);
    let action = action_on(game, card).expect("there is an action on the card");
    choose(game, action)
}

pub fn remote(number: u32) -> Destination {
    Destination::Server(ServerId::Remote(number))
}

/// An installed card as its controller sees it.
pub fn installed(game: &Game, id: ObjectId) -> Option<InstalledView> {
    let view = game.view(Side::Corp);
    let servers = view.servers.into_iter().flat_map(|s| [s.ice, s.root]);
    servers.flatten().chain(view.rig).find(|c| c.card.id == id)
}

/// Starts a run with a click.
pub fn run(game: &mut Game, server: ServerId) -> Vec<Event> {
    ready_to_act(game);
    choose(game, Choice::Run(server))
}

/// Takes the first of these choices that is offered until none is, and
/// returns everything that happened.
pub fn go_on(game: &mut Game, choices: &[Choice]) -> Vec<Event> {
    let mut events = Vec::new();
    while let Some(choice) = choices.iter().find(|choice| offers(game, **choice)) {
        events.extend(choose(game, *choice));
    }
    events
}

/// Carries on with the run, using nothing, until this kind of decision.
pub fn until(game: &mut Game, wanted: DecisionKind) -> Vec<Event> {
    let mut events = Vec::new();
    while kind(game) != Some(wanted) {
        let choices = [Choice::Continue, Choice::Pass];
        let choice = choices.into_iter().find(|choice| offers(game, *choice));
        events.extend(choose(
            game,
            choice.unwrap_or_else(|| panic!("the run stopped at {:?}", game.decision())),
        ));
    }
    events
}

/// Passes in windows until `side` can next take an action or the game ends.
/// Spends the opponent's clicks on credits.
pub fn next_action(game: &mut Game, side: Side) {
    while let Some(decision) = game.decision() {
        if decision.kind == DecisionKind::Action && decision.side == side {
            return;
        }
        let choice = decision.options[0];
        choose(game, choice);
    }
}

/// Gains credits and discards the first card offered until `side` acts next.
pub fn pass_to(game: &mut Game, side: Side) {
    next_action(game, side);
    assert!(game.outcome().is_none(), "the game ended");
}

/// The Runner's first turn, with this Corp card installed somewhere.
pub fn facing(corp: &str, at: Destination, runner: Deck, needed: &[&str]) -> (Game, ObjectId) {
    let mut hands = vec!["hedge_fund", corp];
    hands.extend(needed);
    let corp_cards = corp_deck("hedge_fund", 10).with(corp, 30);
    let mut game = started_with(corp_cards, runner, &hands);
    play(&mut game, "hedge_fund");
    let card = install(&mut game, corp, at);
    next_action(&mut game, Side::Runner);
    (game, card)
}

/// Has the ice at the Runner's position rezzed, and stops at the encounter.
pub fn meet(game: &mut Game, ice: ObjectId) {
    go_on(game, &[Choice::Rez(ice)]);
    until(game, DecisionKind::Window);
    assert!(
        game.view(Side::Runner)
            .run
            .expect("running")
            .encounter
            .is_some()
    );
}

/// Runs into ice, has it rezzed if it can be, and stops at a window in the
/// encounter. The Runner needs something to use there, such as Coalescence.
pub fn face(game: &mut Game, server: ServerId, ice: ObjectId) {
    run(game, server);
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

/// The next time `side` acts, with everything optional passed up on the way.
pub fn quietly(game: &mut Game, side: Side) {
    while let Some(decision) = game.decision() {
        if decision.kind == DecisionKind::Action && decision.side == side {
            return;
        }
        let pass = decision.options.contains(&Choice::Pass);
        let choice = if pass {
            Choice::Pass
        } else {
            decision.options[0]
        };
        choose(game, choice);
    }
}

/// The number of a card's paid ability, among everything it does.
pub fn paid(game: &Game, card: ObjectId) -> Option<Choice> {
    let options = &game.decision()?.options;
    let of_card = |c: &&Choice| matches!(c, Choice::UsePaid { card: it, .. } if *it == card);
    options.iter().find(of_card).copied()
}

/// Advances a card this many times, over as many turns as it takes.
pub fn advance(game: &mut Game, card: ObjectId, times: usize) {
    let mut left = times;
    while left > 0 {
        ready_to_act(game);
        if kind(game) != Some(DecisionKind::Action) || game.view(Side::Corp).active == Side::Runner
        {
            next_action(game, Side::Runner);
            next_action(game, Side::Corp);
        }
        if offers(game, Choice::Advance(card)) {
            choose(game, Choice::Advance(card));
            left -= 1;
        } else {
            choose(game, Choice::GainCredit);
        }
    }
}

/// Scores as soon as the Corp may.
pub fn score(game: &mut Game, agenda: ObjectId) -> Vec<Event> {
    while !offers(game, Choice::Score(agenda)) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(game, choice);
    }
    choose(game, Choice::Score(agenda))
}

pub const HQ: Destination = Destination::Server(ServerId::Hq);
pub const RIG: Destination = Destination::Rig;
pub const ARCHIVES: Destination = Destination::Server(ServerId::Archives);
pub const CENTRALS: [ServerId; 3] = [ServerId::Hq, ServerId::Rd, ServerId::Archives];
pub const FIRST: ServerId = ServerId::Remote(1);
pub const NEW: Destination = Destination::NewRemote;
pub const NO: Choice = Choice::Option(1);
pub const RD: Destination = Destination::Server(ServerId::Rd);
pub const YES: Choice = Choice::Option(0);

pub fn credits(game: &Game, side: Side) -> u32 {
    game.view(side).own.credits
}

/// Ends the Corp's turn and the Runner's, spending clicks on credits.
pub fn next_turn(game: &mut Game) {
    next_action(game, Side::Runner);
    next_action(game, Side::Corp);
}

pub fn on_card(game: &Game, card: ObjectId, counter: Counter) -> u32 {
    installed(game, card).expect("installed").counters[counter]
}

pub fn take_trigger(game: &mut Game) -> Vec<Event> {
    let decision = game.decision().expect("there is a choice");
    assert_eq!(decision.kind, DecisionKind::Trigger);
    let trigger = decision.options[0];
    assert_ne!(trigger, Choice::Pass);
    choose(game, trigger)
}

/// Passes until this card can be rezzed, and rezzes it.
pub fn rez(game: &mut Game, card: ObjectId) -> Vec<Event> {
    while !offers(game, Choice::Rez(card)) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(game, choice);
    }
    choose(game, Choice::Rez(card))
}

pub fn damage(events: &[Event]) -> Option<(DamageKind, u32)> {
    events.iter().find_map(|event| match event {
        Event::Damaged { kind, amount, .. } => Some((*kind, *amount)),
        _ => None,
    })
}

/// Counters on an identity or on an agenda in a score area.
pub fn on_other(game: &Game, card: ObjectId, counter: Counter) -> u32 {
    let view = game.view(Side::Corp);
    let found = view.on_others.iter().find(|(id, _)| *id == card);
    found.expect("it can have counters").1[counter]
}

/// Takes the first option until this kind of decision.
pub fn skip_to(game: &mut Game, wanted: DecisionKind) {
    while kind(game) != Some(wanted) {
        let choice = game.decision().expect("the game goes on").options[0];
        choose(game, choice);
    }
}

/// Installs an agenda, advances it this many times and scores it.
pub fn score_one(game: &mut Game, agenda: &str, advanced: usize) -> ObjectId {
    let agenda = install(game, agenda, Destination::NewRemote);
    advance(game, agenda, advanced);
    score(game, agenda);
    let scored = game.view(Side::Corp).own.score_area;
    scored.last().expect("just scored").id
}

/// How many cards are in a player's hand.
pub fn hand_size(game: &Game, side: Side) -> usize {
    game.view(side).own.hand.len()
}

/// The Corp's first turn, with decks of these cards and some credits, and one of
/// each in hand. Name a card twice to have two.
pub fn table(corp: &[&str], runner: &[&str]) -> Game {
    table_for(CORP, corp, RUNNER, runner)
}

/// The same, with these identities.
pub fn table_for(corp_id: &str, corp: &[&str], runner_id: &str, runner: &[&str]) -> Game {
    let fill =
        |deck: Deck, cards: &[&str]| cards.iter().fold(deck, |deck, card| deck.with(*card, 9));
    let corp_cards = fill(Deck::new(corp_id).with("hedge_fund", 45), corp);
    let runner_cards = fill(Deck::new(runner_id).with("sure_gamble", 45), runner);
    started_with(corp_cards, runner_cards, &[corp, runner].concat())
}

/// Makes the first of these choices that is offered, or else does as little as
/// possible, until someone's next action.
pub fn through(game: &mut Game, choices: &[Choice]) -> Vec<Event> {
    let mut events = Vec::new();
    while let Some(decision) = game.decision() {
        if matches!(decision.kind, DecisionKind::Action | DecisionKind::EndTurn) {
            break;
        }
        let least = [Choice::Continue, Choice::Pass, Choice::Done];
        let mut wanted = choices.iter().chain(&least);
        let choice = wanted.find(|choice| decision.options.contains(choice));
        let choice = *choice.unwrap_or(&decision.options[0]);
        events.extend(choose(game, choice));
    }
    events
}

/// Runs with a click and sees it through.
pub fn run_through(game: &mut Game, server: ServerId, choices: &[Choice]) -> Vec<Event> {
    let mut events = run(game, server);
    events.extend(through(game, choices));
    events
}

pub fn accessed(events: &[Event]) -> usize {
    let seen = |event: &&Event| matches!(event, Event::Accessed { .. });
    events.iter().filter(seen).count()
}

pub fn advancements(game: &Game, card: ObjectId) -> u32 {
    on_card(game, card, Counter::Advancement)
}

/// This ice on HQ and rezzed, as the Runner has begun a run against it with
/// this many credits more than the ice asks of the Corp.
pub fn against(ice: &str, runner: &[&str]) -> (Game, ObjectId) {
    let mut game = table(&[ice, "hedge_fund", "hedge_fund"], runner);
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, HQ);
    next_action(&mut game, Side::Runner);
    (game, ice)
}

/// The Runner's first turn, with this ice on HQ and a rich Corp.
pub fn quietly_against(ice: &str, runner: &[&str]) -> (Game, ObjectId) {
    let mut game = table(&[ice, "hedge_fund", "hedge_fund"], runner);
    play(&mut game, "hedge_fund");
    play(&mut game, "hedge_fund");
    let ice = install(&mut game, ice, HQ);
    quietly(&mut game, Side::Runner);
    (game, ice)
}

/// The Runner's first turn against a Corp with nothing installed.
pub fn against_an_open_corp(runner: Deck, needed: &[&str]) -> Game {
    let mut game = started_with(corp_deck("hedge_fund", 40), runner, needed);
    next_action(&mut game, Side::Runner);
    game
}

/// Breaks everything it can with this ability, a subroutine at a time.
pub fn break_all(game: &mut Game, card: ObjectId, ability: usize) -> usize {
    let mut events = use_paid(game, card, ability);
    while kind(game) == Some(DecisionKind::Break) {
        let next = game.decision().expect("breaking").options[0];
        events.extend(choose(game, next));
    }
    broken(&events)
}

pub fn broken(events: &[Event]) -> usize {
    let broken = |event: &&Event| matches!(event, Event::SubroutineBroken { .. });
    events.iter().filter(broken).count()
}

pub fn can_use(game: &Game, card: ObjectId, ability: usize) -> bool {
    offers(game, Choice::UsePaid { card, ability })
}

pub fn clicks(game: &Game, side: Side) -> u32 {
    game.view(side).own.clicks
}

/// The Corp's first turn.
pub fn corp_turn(corp: Deck, needed: &[&str]) -> Game {
    started_with(corp, runner_deck("sure_gamble", 40), needed)
}

pub fn economy_game() -> Game {
    started(corp_deck("hedge_fund", 30), runner_deck("sure_gamble", 30))
}

pub fn faceup(game: &Game, card: ObjectId) -> bool {
    installed(game, card).expect("installed").faceup
}

pub fn hand(game: &Game) -> Vec<&'static str> {
    ids(&game.view(Side::Corp).own.hand)
}

pub fn heap(game: &Game) -> Vec<&'static str> {
    ids(&game.view(Side::Runner).own.discard)
}

/// Runs HQ, has the ice rezzed and makes these choices.
pub fn hit(game: &mut Game, ice: ObjectId, choices: &[Choice]) -> Vec<Event> {
    let wanted = [&[Choice::Rez(ice)], choices].concat();
    run_through(game, ServerId::Hq, &wanted)
}

/// Every hit, in order.
pub fn hits(events: &[Event]) -> Vec<(DamageKind, u32)> {
    let hits = events.iter().filter_map(|event| match event {
        Event::Damaged { kind, amount, .. } => Some((*kind, *amount)),
        _ => None,
    });
    hits.collect()
}

/// The ice on a server, outermost last.
pub fn ice_on(game: &Game, server: ServerId) -> Vec<ObjectId> {
    let view = game.view(Side::Corp);
    let found = view.servers.iter().find(|it| it.id == server);
    let ice = &found.expect("there").ice;
    ice.iter().map(|ice| ice.card.id).collect()
}

/// What a card in the heap, or removed from the game, is.
pub fn ids(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().map(|card| card.def.id).collect()
}

/// Draws until the Runner holds this card, and stops at an action.
pub fn in_hand_or_draw(game: &mut Game, card: &str) -> ObjectId {
    loop {
        ready_to_act(game);
        if game.view(Side::Runner).active == Side::Runner && clicks(game, Side::Runner) > 0 {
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

pub fn resolved(events: &[Event]) -> usize {
    let resolved = |event: &&Event| matches!(event, Event::SubroutineResolved { .. });
    events.iter().filter(resolved).count()
}

/// The Runner's first turn, with these cards in both hands.
pub fn runner_turn(corp: &[&str], runner: &[&str]) -> Game {
    let mut game = table(corp, runner);
    quietly(&mut game, Side::Runner);
    game
}

pub fn strength(game: &Game, card: ObjectId) -> Option<u32> {
    installed(game, card).expect("installed").strength
}

pub fn succeeded(events: &[Event]) -> bool {
    let success = |event: &Event| matches!(event, Event::RunSucceeded { .. });
    events.iter().any(success)
}

pub fn tags(game: &Game) -> u32 {
    game.view(Side::Corp).tags
}

/// Uses a card's nth ability, counting everything it does.
pub fn use_paid(game: &mut Game, card: ObjectId, ability: usize) -> Vec<Event> {
    choose(game, Choice::UsePaid { card, ability })
}

/// Takes the first option until this is offered, and takes it.
pub fn wait_for(game: &mut Game, choice: Choice) -> Vec<Event> {
    let mut events = Vec::new();
    while !offers(game, choice) {
        let least = game.decision().expect("the game goes on").options[0];
        events.extend(choose(game, least));
    }
    events.extend(choose(game, choice));
    events
}

/// Does as little as possible, once.
pub fn least(game: &mut Game) {
    let options = &game.decision().expect("the game goes on").options;
    let least = [Choice::Continue, Choice::Pass, Choice::Done];
    let choice = least.iter().find(|choice| options.contains(choice));
    let choice = *choice.unwrap_or(&options[0]);
    choose(game, choice);
}

/// Does as little as possible until this is offered.
pub fn until_offered(game: &mut Game, wanted: Choice) {
    while !offers(game, wanted) {
        least(game);
    }
}

/// Lets turns go by until the Corp has this many credits, and stops at one of
/// its actions.
pub fn save_up(game: &mut Game, wanted: u32) {
    ready_to_act(game);
    while credits(game, Side::Corp) < wanted {
        quietly(game, Side::Runner);
        quietly(game, Side::Corp);
    }
}
