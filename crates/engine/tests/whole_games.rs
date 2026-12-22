//! Properties that must hold in every game, checked over many random ones.

mod common;

use common::{choose, mixed_setup};
use icebreach_engine::{Game, Replay, ReplayError, Side};

/// A small generator, so the tests choose independently of the game's own.
fn next(state: &mut u64) -> usize {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) as usize
}

fn cards_owned(game: &Game, side: Side) -> usize {
    let own = game.view(side).own;
    own.deck_size + own.hand.len() + own.discard.len()
}

fn play_randomly(seed: u64) -> Game {
    let (mut game, _) = Game::new(mixed_setup(seed)).expect("the decks are legal");
    let mut random = seed;
    for _ in 0..2_000 {
        let Some(decision) = game.decision() else {
            return game;
        };
        let choice = decision.options[next(&mut random) % decision.options.len()];
        choose(&mut game, choice);
        assert_eq!(cards_owned(&game, Side::Corp), 34, "seed {seed}");
        assert_eq!(cards_owned(&game, Side::Runner), 30, "seed {seed}");
    }
    panic!("seed {seed} did not finish");
}

#[test]
fn random_games_finish_and_never_lose_a_card() {
    for seed in 0..500 {
        assert!(play_randomly(seed).outcome().is_some());
    }
}

#[test]
fn a_saved_replay_reproduces_the_game() {
    for seed in 0..50 {
        let game = play_randomly(seed);
        let saved = serde_json::to_string(&game.replay()).expect("replays serialize");
        let replay: Replay = serde_json::from_str(&saved).expect("replays deserialize");
        let again = Game::from_replay(replay).expect("the replay is valid");
        assert_eq!(again.outcome(), game.outcome());
        for side in [Side::Corp, Side::Runner] {
            let (a, b) = (again.view(side), game.view(side));
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
        }
    }
}

#[test]
fn a_replay_from_other_rules_is_refused() {
    let mut replay = play_randomly(1).replay();
    replay.rules = "25.08".into();
    let refused = Game::from_replay(replay).expect_err("the rules differ");
    assert_eq!(refused, ReplayError::RulesVersion("25.08".into()));
}
