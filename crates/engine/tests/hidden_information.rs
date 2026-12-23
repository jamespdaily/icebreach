//! What each player may see, and what may be taken back.

mod common;

use common::{
    choose, corp_deck, install, installed, mixed_setup, pass_to, play, runner_deck, started,
    started_with,
};
use icebreach_engine::{Cards, Choice, Counter, Destination, Event, Game, ServerId, Side};

fn economy_game() -> Game {
    started(corp_deck("hedge_fund", 30), runner_deck("sure_gamble", 30))
}

#[test]
fn only_the_player_who_draws_sees_the_card() {
    let mut game = economy_game();
    let events = choose(&mut game, Choice::Draw);
    let drew = events
        .iter()
        .find(|e| matches!(e, Event::Drew { .. }))
        .expect("a card was drawn");
    assert_eq!(&drew.seen_by(Side::Corp), drew);
    let hidden = Event::Drew {
        side: Side::Corp,
        cards: Cards::Hidden(1),
    };
    assert_eq!(drew.seen_by(Side::Runner), hidden);
}

#[test]
fn corp_discards_are_face_down_and_played_cards_are_not() {
    let mut game = economy_game();
    play(&mut game, "hedge_fund");
    choose(&mut game, Choice::Draw);
    choose(&mut game, Choice::GainCredit);
    choose(&mut game, Choice::EndTurn);
    let discard = game.decision().expect("the Corp must discard").options[0];
    let events = choose(&mut game, discard);

    let hidden = Event::Discarded {
        side: Side::Corp,
        cards: Cards::Hidden(1),
    };
    assert!(events.iter().any(|e| e.seen_by(Side::Runner) == hidden));
    let archives = game.view(Side::Runner).opponent;
    assert_eq!((archives.discard.len(), archives.facedown_discards), (1, 1));
    assert_eq!(game.view(Side::Corp).own.discard.len(), 2);
}

#[test]
fn runner_discards_are_face_up() {
    let mut game = economy_game();
    pass_to(&mut game, Side::Runner);
    choose(&mut game, Choice::Draw);
    pass_to(&mut game, Side::Corp);
    let heap = game.view(Side::Corp).opponent;
    assert_eq!((heap.discard.len(), heap.facedown_discards), (1, 0));
}

#[test]
fn a_choice_can_be_undone_until_something_is_revealed() {
    let mut game = economy_game();
    let before = game.replay();
    assert!(!game.can_undo(Side::Corp));

    choose(&mut game, Choice::GainCredit);
    play(&mut game, "hedge_fund");
    assert!(!game.can_undo(Side::Runner));
    assert!(game.undo(Side::Corp));
    let own = game.view(Side::Corp).own;
    assert_eq!((own.credits, own.clicks, own.hand.len()), (6, 2, 6));
    assert!(game.undo(Side::Corp));
    assert_eq!(game.replay(), before);

    choose(&mut game, Choice::Draw);
    assert!(!game.undo(Side::Corp));
}

#[test]
fn undo_also_takes_back_what_the_opponent_did_since() {
    let (mut game, _) = Game::new(mixed_setup(1)).expect("the decks are legal");
    let before = game.replay();
    choose(&mut game, Choice::Keep);
    assert!(game.undo(Side::Corp));
    assert_eq!(game.replay(), before);
    assert_eq!(game.decision().map(|d| d.side), Some(Side::Corp));
}

#[test]
fn a_fork_goes_its_own_way_and_takes_nothing_back() {
    let mut game = economy_game();
    choose(&mut game, Choice::GainCredit);
    let before = game.replay();
    let mut fork = game.fork();
    choose(&mut fork, Choice::GainCredit);
    assert_eq!(game.replay(), before);
    assert!(!fork.undo(Side::Corp) && game.undo(Side::Corp));

    choose(&mut game, Choice::GainCredit);
    choose(&mut game, Choice::GainCredit);
    assert_eq!(fork.replay(), game.replay());
}

/// The only ice that can be advanced has to be the ice that was.
#[test]
fn an_imagined_game_puts_advanced_ice_where_it_was_advanced() {
    let corp = corp_deck("palisade", 20)
        .with("hedge_fund", 20)
        .with("pharos", 1);
    let runner = runner_deck("sure_gamble", 40);
    let mut game = started_with(corp, runner, &["pharos", "palisade"]);
    install(&mut game, "palisade", Destination::Server(ServerId::Hq));
    let pharos = install(&mut game, "pharos", Destination::NewRemote);
    choose(&mut game, Choice::Advance(pharos));
    pass_to(&mut game, Side::Runner);
    for seed in 0..200 {
        let imagined = installed(&game.imagine(seed), pharos).expect("it stays put");
        assert_eq!(imagined.card.known.map(|card| card.def.id), Some("pharos"));
    }
}

/// Seamless Launch puts counters on any card, even one that nothing else can
/// advance.
#[test]
fn an_imagined_game_allows_for_counters_on_anything() {
    let corp = corp_deck("nico_campaign", 20).with("seamless_launch", 20);
    let runner = runner_deck("sure_gamble", 40);
    let mut game = started_with(corp, runner, &["nico_campaign", "seamless_launch"]);
    let nico = install(&mut game, "nico_campaign", Destination::NewRemote);
    pass_to(&mut game, Side::Runner);
    pass_to(&mut game, Side::Corp);
    play(&mut game, "seamless_launch");
    choose(&mut game, Choice::Target(nico));
    pass_to(&mut game, Side::Runner);
    let advancement =
        |game: &Game| installed(game, nico).map(|card| card.counters[Counter::Advancement]);
    assert_eq!(advancement(&game), Some(2));
    assert_eq!(advancement(&game.imagine(1)), Some(2));
}
