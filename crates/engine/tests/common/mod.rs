#![allow(dead_code, reason = "each test file uses some of these")]

use icebreach_engine::{
    Choice, DecisionKind, Deck, Destination, Event, Game, InstalledView, ObjectId, ServerId, Setup,
    Side,
};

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
        events.extend(choose(game, choice.expect("the run goes on")));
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
