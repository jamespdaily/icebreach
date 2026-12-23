//! Properties that must hold in every game, checked over many random ones.

mod common;

use common::{choose, starter_setup};
use icebreach_engine::{
    DecisionKind, Destination, Game, Outcome, Replay, ReplayError, SeenCard, ServerId, Setup, Side,
    WinReason,
};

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
    let scored = own.score_area.iter().chain(&view.opponent.score_area);
    let installed = match side {
        Side::Corp => view
            .servers
            .iter()
            .map(|server| server.ice.len() + server.root.len())
            .sum(),
        Side::Runner => view.rig.len(),
    };
    let in_play = view
        .play_area
        .iter()
        .filter(|played| played.card.def.side == side);
    let installing = view.installing.iter().filter(|card| card.side == side);
    own.deck_size
        + own.hand.len()
        + own.discard.len()
        + scored.filter(|card| card.def.side == side).count()
        + installed
        + in_play.count()
        + installing.count()
}

/// The starter decks. In half of the games some of their cards make way for
/// the Anarch and Weyland ones, and ice that tags and does core damage.
fn setup(seed: u64) -> Setup {
    let mut setup = starter_setup(seed);
    if seed % 2 == 1 {
        let swaps = [
            ("palisade", "ping"),
            ("tithe", "bumi_1_0"),
            ("karuna", "ballista"),
            ("whitespace", "pharos"),
            ("superconducting_hub", "above_the_law"),
            ("regolith_mining_license", "clearinghouse"),
            ("seamless_launch", "retribution"),
            ("manegarm_skunkworks", "malapert_data_vault"),
            ("overclock", "wildcat_strike"),
            ("pennyshaver", "carnivore"),
            ("mayfly", "botulus"),
            ("unity", "buzzsaw"),
            ("telework_contract", "fermenter"),
            ("smartware_distributor", "leech"),
            ("verbal_plasticity", "cookbook"),
        ];
        let cards = setup.corp.cards.iter_mut().chain(&mut setup.runner.cards);
        for (card, _) in cards {
            if let Some((_, new)) = swaps.iter().find(|(old, _)| old == card) {
                *card = (*new).to_owned();
            }
        }
    }
    setup
}

/// What must be true of the table at every decision.
fn check_view(game: &Game) {
    if game.decision().is_none() {
        // Winning comes before tidying up in a checkpoint [10.3.1c].
        return;
    }
    let view = game.view(Side::Runner);
    if let Some(run) = game.view(Side::Corp).run {
        let from_deck = |card: &SeenCard| card.known.is_none();
        assert!(run.server == ServerId::Rd || !run.accessed.iter().any(from_deck));
    }
    let making_room = game.decision().map(|d| d.kind) == Some(DecisionKind::MakeRoom);
    assert!(view.memory_used <= view.memory_limit || making_room);
    let ice = || view.servers.iter().flat_map(|server| &server.ice);
    for host in view.rig.iter().filter_map(|card| card.host) {
        assert!(ice().any(|ice| ice.card.id == host));
    }
    for server in &view.servers {
        let remote = matches!(server.id, ServerId::Remote(_));
        let being_filled = view
            .installing
            .is_some_and(|card| card.at == Destination::Server(server.id));
        assert!(!remote || being_filled || !(server.ice.is_empty() && server.root.is_empty()));
        for card in server.ice.iter().chain(&server.root) {
            // The Runner knows a facedown card only while breaching its server.
            let accessed = view.run.as_ref().is_some_and(|run| {
                run.server == server.id && run.accessed.iter().any(|a| a.id == card.card.id)
            });
            assert_eq!(card.card.known.is_some(), card.faceup || accessed);
        }
    }
}

fn play_randomly(seed: u64) -> Game {
    let (mut game, _) = Game::new(setup(seed)).expect("the decks are legal");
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
    let mut outcomes = Vec::new();
    let (mut tagged, mut hurt) = (0, 0);
    for seed in 0..500 {
        let game = play_randomly(seed);
        outcomes.push(game.outcome().expect("the game is over"));
        let view = game.view(Side::Runner);
        tagged += u32::from(view.tags > 0);
        hurt += u32::from(view.core_damage > 0);
    }
    assert!(tagged > 10 && hurt > 10, "{tagged} tagged, {hurt} hurt");
    // A random Corp is robbed long before it scores enough to win, so that
    // ending is tested in `scoring.rs`.
    for (winner, reason) in [
        (Side::Corp, WinReason::Flatlined),
        (Side::Runner, WinReason::AgendaPoints),
        (Side::Runner, WinReason::CorpDeckedOut),
    ] {
        assert!(outcomes.contains(&Outcome { winner, reason }), "{reason:?}");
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
