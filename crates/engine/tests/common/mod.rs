#![allow(dead_code, reason = "each test file uses some of these")]

use icebreach_engine::{Choice, DecisionKind, Deck, Event, Game, Setup, Side};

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
        corp: corp_deck("hedge_fund", 20).with("government_subsidy", 14),
        runner: runner_deck("sure_gamble", 10)
            .with("creative_commission", 10)
            .with("vrcation", 10),
    }
}

/// A game where both players kept their hands, at the Corp's first action.
pub fn started(corp: Deck, runner: Deck) -> Game {
    let seed = 1;
    let (mut game, _) = Game::new(Setup { seed, corp, runner }).expect("the decks are legal");
    choose(&mut game, Choice::Keep);
    choose(&mut game, Choice::Keep);
    game
}

pub fn choose(game: &mut Game, choice: Choice) -> Vec<Event> {
    game.choose(choice).expect("the choice is legal")
}

pub fn play(game: &mut Game, card: &str) -> Vec<Event> {
    let side = game.decision().expect("the game is not over").side;
    let hand = game.view(side).own.hand;
    let card = hand.iter().find(|c| c.def.id == card).expect("in hand");
    choose(game, Choice::Play(card.id))
}

/// Gains credits and discards the first card offered until `side` acts next.
pub fn pass_to(game: &mut Game, side: Side) {
    loop {
        let decision = game.decision().expect("the game is not over");
        if decision.kind == DecisionKind::Action && decision.side == side {
            return;
        }
        let choice = decision.options[0];
        choose(game, choice);
    }
}
