//! Properties that must hold in every game, checked over many random ones.

mod common;

use common::{choose, starter_setup};
use icebreach_engine::{Destination, Game, Replay, ReplayError, ServerId, Side, WinReason};

/// A small generator, so the tests choose independently of the game's own.
fn next(state: &mut u64) -> usize {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) as usize
}

fn cards_owned(game: &Game, side: Side) -> usize {
    let view = game.view(side);
    let own = view.own;
    let installed = match side {
        Side::Corp => view
            .servers
            .iter()
            .map(|server| server.ice.len() + server.root.len())
            .sum(),
        Side::Runner => view.rig.len(),
    };
    let in_play = view.play_area.iter().filter(|card| card.def.side == side);
    let installing = view.installing.iter().filter(|card| card.side == side);
    own.deck_size
        + own.hand.len()
        + own.discard.len()
        + own.score_area.len()
        + installed
        + in_play.count()
        + installing.count()
}

/// What must be true of the table at every decision.
fn check_view(game: &Game) {
    if game.decision().is_none() {
        // Winning comes before tidying up in a checkpoint [10.3.1c].
        return;
    }
    let view = game.view(Side::Runner);
    assert!(view.memory_used <= view.memory_limit);
    for server in &view.servers {
        let remote = matches!(server.id, ServerId::Remote(_));
        let being_filled = view
            .installing
            .is_some_and(|card| card.at == Destination::Server(server.id));
        assert!(!remote || being_filled || !(server.ice.is_empty() && server.root.is_empty()));
        for card in server.ice.iter().chain(&server.root) {
            assert_eq!(card.card.known.is_some(), card.faceup);
        }
    }
}

fn play_randomly(seed: u64) -> Game {
    let (mut game, _) = Game::new(starter_setup(seed)).expect("the decks are legal");
    let mut random = seed;
    for _ in 0..5_000 {
        let Some(decision) = game.decision() else {
            return game;
        };
        let choice = decision.options[next(&mut random) % decision.options.len()];
        choose(&mut game, choice);
        assert_eq!(cards_owned(&game, Side::Corp), 34, "seed {seed}");
        assert_eq!(cards_owned(&game, Side::Runner), 30, "seed {seed}");
        check_view(&game);
    }
    panic!("seed {seed} did not finish");
}

#[test]
fn random_games_finish_and_never_lose_a_card() {
    let mut reasons = Vec::new();
    for seed in 0..500 {
        let outcome = play_randomly(seed).outcome().expect("the game is over");
        reasons.push(outcome.reason);
    }
    // Both ways of ending are being exercised.
    assert!(reasons.contains(&WinReason::AgendaPoints));
    assert!(reasons.contains(&WinReason::CorpDeckedOut));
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
