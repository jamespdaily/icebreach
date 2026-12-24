//! Properties that must hold in every game, checked over many random ones.

mod common;

use common::{choose, starter_setup};
use icebreach_engine::{
    CardDef, CardType, DecisionKind, Deck, Destination, Event, Game, Outcome, Replay, ReplayError,
    SeenCard, ServerId, Setup, Side, WinReason, cards,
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
    let hosted = view.hosted.iter().filter(|card| card.side == side);
    own.deck_size
        + hosted.count()
        + own.hand.len()
        + own.discard.len()
        + own.removed.len()
        + scored.filter(|card| card.def.side == side).count()
        + installed
        + in_play.count()
        + installing.count()
}

/// Every other card in System Gateway, with each identity in turn.
fn other_factions(seed: u64) -> Setup {
    let corp = [
        "luminal_transubstantiation",
        "longevity_serum",
        "tomorrows_headline",
        "orbital_superiority",
        "ansel_1_0",
        "sprint",
        "hansei_review",
        "neurospike",
        "anoetic_void",
        "spin_doctor",
        "funhouse",
        "predictive_planogram",
        "public_trail",
        "amaze_amusements",
    ];
    let runner = [
        "mutual_favor",
        "marjanah",
        "tranquilizer",
        "dzmz_optimizer",
        "pantograph",
        "conduit",
        "echelon",
        "t400_memory_diamond",
    ];
    let corps = [
        "haas_bioroid_precision_design",
        "jinteki_restoring_humanity",
        "nbn_reality_plus",
    ];
    let runners = [
        "zahya_sadeghi_versatile_smuggler",
        "tao_salonga_telepresence_magician",
    ];
    let turn = seed as usize / 8;
    let corp_deck = Deck::new(corps[turn % 3])
        .with("hedge_fund", 6)
        .with("palisade", 6);
    let runner_deck = Deck::new(runners[turn % 2])
        .with("sure_gamble", 8)
        .with("cleaver", 8);
    Setup {
        seed,
        points_to_win: 6,
        corp: corp
            .iter()
            .fold(corp_deck, |deck, card| deck.with(*card, 2)),
        runner: runner
            .iter()
            .fold(runner_deck, |deck, card| deck.with(*card, 3)),
    }
}

/// The cards of Elevation, with each identity in turn.
fn elevation(seed: u64) -> Setup {
    let corp = [
        "greenmail",
        "off_the_books",
        "anthill_excavation_contract",
        "plutus",
        "biawak",
        "kessleroid",
        "syailendra",
        "bumi_1_0",
        "key_performance_indicators",
        "measured_response",
        "flyswatter",
        "lamplighter",
        "petty_cash",
        "mahkota_langit_grid",
    ];
    let runner = [
        "clean_getaway",
        "lie_low",
        "maintenance_access",
        "transfer_of_wealth",
        "detente",
        "maglectric_rapid_748_mod",
        "sang_kancil",
        "fransofia_ward",
        "open_market",
        "side_hustle",
    ];
    let corps = [
        "bangun_when_disaster_strikes",
        "the_zwicky_group_invisible_hands",
    ];
    let runners = [
        "barry_baz_wong_tri_maf_veteran",
        "muslihat_multifarious_marketeer",
    ];
    let turn = seed as usize / 8;
    let corp_deck = Deck::new(corps[turn % 2]).with("hedge_fund", 6);
    let runner_deck = Deck::new(runners[turn / 2 % 2])
        .with("sure_gamble", 8)
        .with("cleaver", 4)
        .with("carmen", 4);
    Setup {
        seed,
        points_to_win: 6,
        corp: corp
            .iter()
            .fold(corp_deck, |deck, card| deck.with(*card, 3)),
        runner: runner
            .iter()
            .fold(runner_deck, |deck, card| deck.with(*card, 3)),
    }
}

/// The Anarch and Shaper cards of Elevation, with each identity in turn.
fn elevation_rigs(seed: u64) -> Setup {
    let runner = [
        "charm_offensive",
        "scrounge",
        "shred",
        "bling",
        "gourmand",
        "hantu",
        "rising_tide",
        "cacophony",
        "rent_rioters",
        "illumination",
        "ritual",
        "gamedragon_pro",
        "madani",
        "azimat",
        "chromatophores",
        "devadatta_drone",
        "principia",
        "knickknack_obrian",
    ];
    let runners = [
        "ryo_phoenix_ono_out_of_the_ashes",
        "topan_ormas_leader",
        "dewi_subrotoputri_pedagogical_dhalang",
        "magdalene_keino_chemutai_cryptarchitect",
    ];
    let runner_deck = Deck::new(runners[seed as usize / 8 % 4]).with("sure_gamble", 6);
    let corp = if seed.is_multiple_of(2) {
        elevation(seed).corp
    } else {
        starter_setup(seed).corp
    };
    Setup {
        seed,
        points_to_win: 6,
        corp,
        runner: runner
            .iter()
            .fold(runner_deck, |deck, card| deck.with(*card, 3)),
    }
}

/// The Haas-Bioroid, Jinteki and NBN cards of Elevation, with each identity in
/// turn, against every Runner deck above.
fn elevation_corps(seed: u64) -> Setup {
    let corp = [
        "aggressive_trendsetting",
        "project_ingatan",
        "proprionegation",
        "sericulture_expansion",
        "embedded_reporting",
        "next_big_thing",
        "humanoid_resources",
        "otto_campaign",
        "nanomanagement",
        "top_down_solutions",
        "scatter_field",
        "mercia_b4ll4rd",
        "byte",
        "phat_gioan_baotixita",
        "peer_review",
        "mitra_aman",
        "empiricist",
        "mycoweb",
        "semak_samun",
        "idiosyncresis",
        "public_access_plaza",
        "bigger_picture",
        "ip_enforcement",
        "touch_ups",
        "n_pot",
        "doomscroll",
    ];
    let corps = [
        "leo_construction_labor_solutions",
        "poetri_luxury_brands_all_the_rage",
        "au_co_the_gold_standard_in_clones",
        "pt_untaian_lifes_building_blocks",
        "nebula_talent_management_making_stars",
        "synapse_global_faster_than_thought",
    ];
    let turn = seed / 8;
    let corp_deck = Deck::new(corps[turn as usize % 6]).with("bran_1_0", 3);
    let runner = match turn / 6 % 4 {
        0 => starter_setup(seed).runner,
        1 => other_factions(seed).runner,
        2 => elevation(seed).runner,
        _ => elevation_rigs(seed).runner,
    };
    Setup {
        seed,
        points_to_win: 6,
        corp: corp
            .iter()
            .fold(corp_deck, |deck, card| deck.with(*card, 2)),
        runner,
    }
}

/// Any cards at all from every set, so that each gets to meet the others. Most
/// come from the newest set.
fn anything(seed: u64) -> Setup {
    let mut random = seed;
    let mut deck = |side: Side| {
        let all = || cards::all().iter().filter(move |card| card.side == side);
        let is_identity = |card: &CardDef| matches!(card.card_type, CardType::Identity { .. });
        let identities: Vec<_> = all().filter(|c| is_identity(c) && !c.back).collect();
        let others: Vec<_> = all().filter(|card| !is_identity(card)).collect();
        let newest = &others[others.len() - 35..];
        let identity = identities[next(&mut random) % identities.len()].id;
        let mut deck = Deck::new(identity);
        for turn in 0..20 {
            let from = if turn % 3 == 0 { &others[..] } else { newest };
            let card = from[next(&mut random) % from.len()].id;
            deck = deck.with(card, 2 + turn % 2);
        }
        deck
    };
    Setup {
        seed,
        points_to_win: 6,
        corp: deck(Side::Corp),
        runner: deck(Side::Runner),
    }
}

/// The starter decks, then the same with some of their cards making way for
/// the Anarch and Weyland ones and ice that tags and does core damage, then
/// the other factions, then Elevation, one half of its
/// Runners at a time, then the rest of its Corps, and then anything at all.
fn setup(seed: u64) -> Setup {
    match seed % 8 {
        2 => return other_factions(seed),
        3 => return elevation(seed),
        4 => return elevation_rigs(seed),
        5 => return elevation_corps(seed),
        6 | 7 => return anything(seed),
        _ => {}
    }
    let mut setup = starter_setup(seed);
    if seed % 8 == 1 {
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
        assert!(run.bound_for == ServerId::Rd || !run.accessed.iter().any(from_deck));
    }
    let making_room = game.decision().map(|d| d.kind) == Some(DecisionKind::MakeRoom);
    assert!(view.memory_used <= view.memory_limit || making_room);
    let hosts = || {
        let ice = view.servers.iter().flat_map(|server| &server.ice);
        ice.chain(&view.rig).map(|host| host.card.id)
    };
    let hosted = view.hosted.iter().map(|card| card.on);
    for host in view.rig.iter().filter_map(|card| card.host).chain(hosted) {
        assert!(hosts().any(|id| id == host));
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
                run.bound_for == server.id && run.accessed.iter().any(|a| a.id == card.card.id)
            });
            assert_eq!(card.card.known.is_some(), card.faceup || accessed);
        }
    }
}

/// Each player's credits and clicks, the Corp's first.
fn wealth(game: &Game) -> [i64; 4] {
    let view = game.view(Side::Corp);
    let (corp, runner) = (view.own, view.opponent);
    [corp.credits, corp.clicks, runner.credits, runner.clicks].map(i64::from)
}

/// Adds up what the events say came of a player's credits and clicks.
fn follow(wealth: &mut [i64; 4], events: &[Event]) {
    for event in events {
        let (side, what, amount) = match *event {
            Event::CreditsGained { side, amount } | Event::CreditsTaken { side, amount, .. } => {
                (side, 0, i64::from(amount))
            }
            Event::CreditsSpent { side, amount } | Event::CreditsLost { side, amount } => {
                (side, 0, -i64::from(amount))
            }
            Event::ClicksGained { side, amount } => (side, 1, i64::from(amount)),
            Event::ClicksSpent { side, amount } | Event::ClicksLost { side, amount } => {
                (side, 1, -i64::from(amount))
            }
            _ => continue,
        };
        wealth[usize::from(side == Side::Runner) * 2 + what] += amount;
    }
}

fn play_randomly(seed: u64) -> Game {
    let setup = setup(seed);
    let sizes: [usize; 2] =
        [&setup.corp, &setup.runner].map(|deck| deck.cards.iter().map(|(_, copies)| copies).sum());
    let (mut game, _) = Game::new(setup).expect("the decks are legal");
    let mut random = seed;
    let mut expected = wealth(&game);
    for _ in 0..5_000 {
        let Some(decision) = game.decision() else {
            return game;
        };
        let choice = decision.options[next(&mut random) % decision.options.len()];
        follow(&mut expected, &choose(&mut game, choice));
        assert_eq!(wealth(&game), expected, "seed {seed}, {choice:?}");
        let owned = [Side::Corp, Side::Runner].map(|side| cards_owned(&game, side));
        assert_eq!(owned, sizes, "seed {seed}");
        check_view(&game);
    }
    panic!("seed {seed} did not finish");
}

#[test]
fn random_games_finish_and_never_lose_a_card() {
    let mut outcomes = Vec::new();
    let (mut tagged, mut hurt) = (0, 0);
    for seed in 0..960 {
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
