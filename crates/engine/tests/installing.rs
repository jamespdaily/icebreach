//! Installing cards, servers, memory and cards that replace each other.

mod common;

use common::{
    choose, corp_deck, in_hand, install, installed, kind, offers, pass_to, remote, runner_deck,
    started, started_with,
};
use icebreach_engine::{Choice, DecisionKind, Deck, Destination, Event, Game, ServerId, Side};

const HQ: Destination = Destination::Server(ServerId::Hq);

fn corp_game(corp: Deck, needed: &[&str]) -> Game {
    started_with(corp, runner_deck("sure_gamble", 30), needed)
}

fn runner_game(runner: Deck, needed: &[&str]) -> Game {
    let mut game = started_with(corp_deck("hedge_fund", 60), runner, needed);
    pass_to(&mut game, Side::Runner);
    game
}

fn begin(game: &mut Game, side: Side, card: &str, at: Destination) -> Vec<Event> {
    let card = in_hand(game, side, card);
    choose(game, Choice::Install { card, at })
}

fn destinations(game: &Game, card: &str) -> Vec<Destination> {
    let wanted = in_hand(game, Side::Corp, card);
    let options = &game.decision().expect("the game is not over").options;
    options
        .iter()
        .filter_map(|choice| match choice {
            Choice::Install { card, at } if *card == wanted => Some(*at),
            _ => None,
        })
        .collect()
}

#[test]
fn agendas_and_assets_go_only_in_remotes() {
    let deck = corp_deck("offworld_office", 15).with("nico_campaign", 15);
    let mut game = corp_game(deck, &["offworld_office", "nico_campaign"]);
    for card in ["offworld_office", "nico_campaign"] {
        assert_eq!(destinations(&game, card), [Destination::NewRemote]);
    }
    install(&mut game, "offworld_office", Destination::NewRemote);
    assert_eq!(
        destinations(&game, "nico_campaign"),
        [remote(1), Destination::NewRemote]
    );
}

#[test]
fn upgrades_and_ice_go_anywhere() {
    let deck = corp_deck("palisade", 15).with("manegarm_skunkworks", 15);
    let game = corp_game(deck, &["palisade", "manegarm_skunkworks"]);
    for card in ["palisade", "manegarm_skunkworks"] {
        assert_eq!(destinations(&game, card).len(), 4);
    }
}

#[test]
fn installing_costs_a_click_and_the_runner_sees_only_a_card() {
    let mut game = corp_game(corp_deck("offworld_office", 30), &[]);
    let events = begin(
        &mut game,
        Side::Corp,
        "offworld_office",
        Destination::NewRemote,
    );
    let server = ServerId::Remote(1);
    assert!(events.contains(&Event::ServerCreated { server }));
    let shown = events
        .iter()
        .map(|event| event.seen_by(Side::Runner))
        .find_map(|event| match event {
            Event::Installed { card, server, .. } => Some((card.known, server)),
            _ => None,
        });
    assert_eq!(shown, Some((None, Some(server))));

    let own = game.view(Side::Corp).own;
    assert_eq!((own.clicks, own.credits, own.hand.len()), (2, 5, 5));
    let root = |side| game.view(side).servers[3].root[0];
    assert!(root(Side::Corp).card.known.is_some());
    assert!(root(Side::Runner).card.known.is_none());
}

#[test]
fn an_agenda_an_asset_and_an_upgrade_look_the_same_to_the_runner() {
    let looks = ["offworld_office", "nico_campaign", "manegarm_skunkworks"].map(|card| {
        let mut game = corp_game(corp_deck(card, 30), &[]);
        let events = begin(&mut game, Side::Corp, card, Destination::NewRemote);
        let seen: Vec<Event> = events.iter().map(|e| e.seen_by(Side::Runner)).collect();
        format!("{seen:?} {:?}", game.view(Side::Runner).servers)
    });
    assert_eq!(looks[0], looks[1]);
    assert_eq!(looks[0], looks[2]);
}

#[test]
fn ice_goes_outermost_and_costs_1_for_each_piece_already_there() {
    let mut game = corp_game(corp_deck("palisade", 30), &[]);
    let placed: Vec<_> = (0..3).map(|_| install(&mut game, "palisade", HQ)).collect();
    let view = game.view(Side::Corp);
    let order: Vec<_> = view.servers[0].ice.iter().map(|ice| ice.card.id).collect();
    assert_eq!(order, placed);
    assert_eq!(view.own.credits, 5 - (1 + 2));
}

#[test]
fn trashing_ice_first_makes_the_new_ice_cheaper() {
    let mut game = corp_game(corp_deck("palisade", 30), &[]);
    let old = install(&mut game, "palisade", HQ);
    begin(&mut game, Side::Corp, "palisade", HQ);
    let events = choose(&mut game, Choice::Trash(old));
    assert!(matches!(
        events[0].seen_by(Side::Runner),
        Event::Trashed { card, faceup: false, .. } if card.known.is_none()
    ));
    let view = game.view(Side::Runner);
    assert_eq!(view.servers[0].ice.len(), 1);
    assert_eq!(view.opponent.credits, 5);
    assert_eq!(view.opponent.facedown_discards, 1);
}

#[test]
fn a_new_asset_must_replace_the_agenda_in_its_server() {
    let deck = corp_deck("offworld_office", 15).with("nico_campaign", 15);
    let mut game = corp_game(deck, &["offworld_office", "nico_campaign"]);
    let agenda = install(&mut game, "offworld_office", Destination::NewRemote);
    begin(&mut game, Side::Corp, "nico_campaign", remote(1));
    assert_eq!(kind(&game), Some(DecisionKind::MakeRoom));
    assert!(!offers(&game, Choice::Done));
    let events = choose(&mut game, Choice::Trash(agenda));
    // The server outlives its last card while a new one is on its way.
    let removed = |event: &Event| matches!(event, Event::ServerRemoved { .. });
    assert!(!events.iter().any(removed));
    let view = game.view(Side::Corp);
    assert_eq!(view.servers.len(), 4);
    assert_eq!(view.servers[3].id, ServerId::Remote(1));
    assert_eq!(view.servers[3].root.len(), 1);
}

#[test]
fn an_upgrade_shares_a_server_with_an_agenda() {
    let deck = corp_deck("offworld_office", 15).with("manegarm_skunkworks", 15);
    let mut game = corp_game(deck, &["offworld_office", "manegarm_skunkworks"]);
    install(&mut game, "offworld_office", Destination::NewRemote);
    install(&mut game, "manegarm_skunkworks", remote(1));
    assert_eq!(game.view(Side::Corp).servers[3].root.len(), 2);
}

#[test]
fn runner_cards_are_paid_for_and_face_up() {
    let mut game = runner_game(runner_deck("cleaver", 30), &[]);
    let breaker = install(&mut game, "cleaver", Destination::Rig);
    let view = game.view(Side::Corp);
    assert_eq!((view.opponent.credits, view.opponent.clicks), (2, 3));
    assert_eq!((view.memory_used, view.memory_limit), (1, 4));
    assert!(installed(&game, breaker).is_some_and(|c| c.faceup && c.card.known.is_some()));
    // 2 credits are not enough for another.
    let another = in_hand(&game, Side::Runner, "cleaver");
    let at = Destination::Rig;
    assert!(!offers(&game, Choice::Install { card: another, at }));
}

#[test]
fn programs_must_fit_in_memory() {
    let mut game = runner_game(runner_deck("mayfly", 30), &[]);
    let first = install(&mut game, "mayfly", Destination::Rig);
    install(&mut game, "mayfly", Destination::Rig);
    assert_eq!(game.view(Side::Runner).memory_used, 4);
    begin(&mut game, Side::Runner, "mayfly", Destination::Rig);
    assert!(!offers(&game, Choice::Done));
    choose(&mut game, Choice::Trash(first));
    choose(&mut game, Choice::Done);
    let view = game.view(Side::Runner);
    assert_eq!((view.memory_used, view.rig.len()), (4, 2));
}

#[test]
fn a_console_gives_memory_and_a_second_one_replaces_it() {
    let mut game = runner_game(runner_deck("pennyshaver", 30), &[]);
    let first = install(&mut game, "pennyshaver", Destination::Rig);
    assert_eq!(game.view(Side::Runner).memory_limit, 5);
    choose(&mut game, Choice::GainCredit);
    let second = install(&mut game, "pennyshaver", Destination::Rig);
    assert!(installed(&game, first).is_none());
    assert!(installed(&game, second).is_some());
    let view = game.view(Side::Runner);
    assert_eq!((view.memory_limit, view.own.discard.len()), (5, 1));
}

#[test]
fn only_the_newest_copy_of_a_unique_card_stays() {
    let mut game = started(
        corp_deck("manegarm_skunkworks", 60),
        runner_deck("sure_gamble", 30),
    );
    let old = install(&mut game, "manegarm_skunkworks", Destination::NewRemote);
    let new = install(&mut game, "manegarm_skunkworks", Destination::NewRemote);
    // Face down, both may stay.
    assert_eq!(game.view(Side::Corp).servers.len(), 5);
    choose(&mut game, Choice::Rez(new));
    let events = choose(&mut game, Choice::Rez(old));
    // The first server was rezzed last, so the other copy goes, and its
    // server with it.
    assert!(installed(&game, new).is_none());
    assert!(installed(&game, old).is_some_and(|card| card.faceup));
    let server = ServerId::Remote(2);
    assert!(events.contains(&Event::ServerRemoved { server }));
}

#[test]
fn a_half_finished_install_can_be_undone() {
    let mut game = corp_game(corp_deck("palisade", 30), &[]);
    let old = install(&mut game, "palisade", HQ);
    let before = game.replay();
    begin(&mut game, Side::Corp, "palisade", HQ);
    choose(&mut game, Choice::Trash(old));
    assert!(game.undo(Side::Corp));
    assert!(game.undo(Side::Corp));
    assert_eq!(game.replay(), before);
    assert!(installed(&game, old).is_some());
}
