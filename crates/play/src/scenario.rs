//! A position a few turns in, for tests that need ice to run at.

use icebreach_engine::{Choice, DecisionKind, Destination, Game, ServerId, Setup, Side};

use crate::decks::Matchup;

/// The deal where the script below leads to a turn worth playing.
const SEED: u64 = 81_423;

/// The turn the player takes over on, counted across both players.
const PLAYER_TURN: u32 = 6;

/// The two starter decks, a few turns in. The Corp will score next turn, and
/// the next agenda wins.
pub fn start() -> Game {
    play_to_the_turn(SEED).expect("the scenario's seed follows its script")
}

fn play_to_the_turn(seed: u64) -> Option<Game> {
    let setup = Setup {
        points_to_win: 1,
        ..Matchup::STARTER.setup(seed)
    };
    let (mut game, _) = Game::new(setup).ok()?;
    loop {
        let decision = game.decision()?;
        let view = game.view(decision.side);
        if decision.kind != DecisionKind::Action {
            let calm = [Choice::Keep, Choice::Pass, Choice::Done];
            let choice = calm.into_iter().find(|c| decision.options.contains(c));
            game.choose(choice.unwrap_or(decision.options[0])).ok()?;
            continue;
        }
        if view.turn == PLAYER_TURN {
            return Some(game);
        }
        let choice = match decision.side {
            Side::Corp => corp_action(&game, view.turn, view.own.clicks)?,
            Side::Runner => runner_action(&game),
        };
        game.choose(choice).ok()?;
    }
}

/// Brân 1.0 behind Karunā, and an agenda one advancement short.
fn corp_action(game: &Game, turn: u32, clicks: u32) -> Option<Choice> {
    let remote = Destination::Server(ServerId::Remote(1));
    let advance = |game: &Game| {
        let options = &game.decision()?.options;
        options
            .iter()
            .copied()
            .find(|c| matches!(c, Choice::Advance(_)))
    };
    match (turn, clicks) {
        (1 | 3, 3) => play(game, "hedge_fund"),
        (1, 2) => install(game, "bran_1_0", Destination::NewRemote),
        (1, 1) => install(game, "karuna", remote),
        (3, 2) => install(game, "offworld_office", remote),
        (3, 1) | (5, 2 | 3) => advance(game),
        _ => Some(Choice::GainCredit),
    }
}

/// Sets up without running, as a careful beginner might.
fn runner_action(game: &Game) -> Choice {
    let hand = game.view(Side::Runner).own.hand;
    play(game, "sure_gamble")
        .or_else(|| install(game, "cleaver", Destination::Rig))
        .or_else(|| install(game, "telework_contract", Destination::Rig))
        .or_else(|| (hand.len() < 5).then_some(Choice::Draw))
        .unwrap_or(Choice::GainCredit)
}

fn play(game: &Game, card: &str) -> Option<Choice> {
    offered(game, card, Choice::Play)
}

fn install(game: &Game, card: &str, at: Destination) -> Option<Choice> {
    offered(game, card, |card| Choice::Install { card, at })
}

fn offered(
    game: &Game,
    card: &str,
    choice: impl Fn(icebreach_engine::ObjectId) -> Choice,
) -> Option<Choice> {
    let decision = game.decision()?;
    let hand = game.view(decision.side).own.hand;
    let mut copies = hand.iter().filter(|c| c.def.id == card);
    copies
        .next()
        .map(|card| choice(card.id))
        .filter(|choice| decision.options.contains(choice))
}
