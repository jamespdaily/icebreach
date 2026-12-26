//! What each player may see, and what may be taken back.

mod common;

use common::{
    can_be_undone, choose, corp_deck, economy_game, install, installed, pass_to, play, runner_deck,
    started_with,
};
use icebreach_engine::{
    CardDef, Cards, Choice, Counter, Destination, Event, Game, Hunch, ObjectId, ServerId, Side,
    cards,
};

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
    assert!(can_be_undone(&choose(&mut game, Choice::GainCredit)));
    assert!(can_be_undone(&play(&mut game, "hedge_fund")));
    assert!(!can_be_undone(&choose(&mut game, Choice::Draw)));
}

#[test]
fn a_copy_goes_its_own_way() {
    let mut game = economy_game();
    choose(&mut game, Choice::GainCredit);
    let before = game.replay();
    let mut copy = game.clone();
    choose(&mut copy, Choice::GainCredit);
    assert_eq!(game.replay(), before);

    choose(&mut game, Choice::GainCredit);
    assert_eq!(copy.replay(), game.replay());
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

/// The cards a player cannot see are what it takes them to be, and those it can
/// see stay as they are.
#[test]
fn a_game_can_be_imagined_with_another_deck() {
    struct AllIce;
    impl Hunch for AllIce {
        fn facedown(
            &mut self,
            _: ObjectId,
            suits: &dyn Fn(&CardDef) -> bool,
            _: &mut dyn FnMut() -> f32,
        ) -> &'static CardDef {
            let pharos = cards::find("pharos").expect("it is in the game");
            assert!(suits(pharos));
            assert!(!suits(cards::find("nico_campaign").expect("so is this")));
            pharos
        }

        fn elsewhere(&mut self, count: usize, _: &mut dyn FnMut() -> f32) -> Vec<&'static CardDef> {
            vec![cards::find("pharos").expect("it is in the game"); count]
        }

        fn decklist(&self) -> Vec<(String, usize)> {
            vec![("pharos".to_owned(), 40)]
        }
    }
    let corp = corp_deck("palisade", 20).with("hedge_fund", 20);
    let runner = runner_deck("sure_gamble", 40);
    let mut game = started_with(corp, runner, &["palisade", "hedge_fund"]);
    install(&mut game, "palisade", Destination::Server(ServerId::Hq));
    play(&mut game, "hedge_fund");
    pass_to(&mut game, Side::Runner);
    let imagined = game.imagine_with(1, &mut AllIce);
    // Nor does the real list stay behind for anyone to find.
    assert_eq!(imagined.setup().corp.cards, [("pharos".to_owned(), 40)]);
    assert_eq!(imagined.setup().runner, game.setup().runner);
    let corp = imagined.view(Side::Corp);
    let hand = corp.own.hand.iter().map(|card| card.def.id);
    let table = corp.in_servers().filter_map(|card| card.card.known);
    let hidden: Vec<_> = hand.chain(table.map(|card| card.def.id)).collect();
    assert!(hidden.len() > 1 && hidden.iter().all(|card| *card == "pharos"));
    assert_eq!(corp.own.discard[0].def.id, "hedge_fund");
}

/// Some upgrades only go in some servers, and nobody expects them elsewhere.
#[test]
fn facedown_cards_are_not_taken_for_ones_that_cannot_be_there() {
    struct Asked(Vec<[bool; 2]>);
    impl Hunch for Asked {
        fn facedown(
            &mut self,
            _: ObjectId,
            suits: &dyn Fn(&CardDef) -> bool,
            _: &mut dyn FnMut() -> f32,
        ) -> &'static CardDef {
            let find = |id| cards::find(id).expect("it is in the game");
            let suits = ["la_costa_grid", "the_red_room"].map(|id| suits(find(id)));
            self.0.push(suits);
            find("manegarm_skunkworks")
        }

        fn elsewhere(&mut self, count: usize, _: &mut dyn FnMut() -> f32) -> Vec<&'static CardDef> {
            vec![cards::find("hedge_fund").expect("it is in the game"); count]
        }

        fn decklist(&self) -> Vec<(String, usize)> {
            Vec::new()
        }
    }
    let corp = corp_deck("manegarm_skunkworks", 40);
    let runner = runner_deck("sure_gamble", 40);
    let mut game = started_with(corp, runner, &["manegarm_skunkworks"; 2]);
    let upgrade = "manegarm_skunkworks";
    install(&mut game, upgrade, Destination::Server(ServerId::Hq));
    install(&mut game, upgrade, Destination::NewRemote);
    pass_to(&mut game, Side::Runner);
    let mut asked = Asked(Vec::new());
    let _ = game.imagine_with(1, &mut asked);
    assert_eq!(asked.0, [[false, true], [true, false]]);
}
