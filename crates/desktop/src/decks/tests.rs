use icebreach_engine::IceKind;
use icebreach_play::Matchup;
use icebreach_play::helper::Need;

use super::page::{problems_of, said_of};
use super::*;
use crate::helper::SUGGESTED;
use crate::netrunnerdb::tests::with_a_deck;

fn editing(list: &Decklist) -> (Bench, Library) {
    let mut library = Library::new(None);
    let id = library.add(list.clone());
    let mut bench = Bench::default();
    bench.edit(id, &mut library);
    (bench, library)
}

fn app(bench: Bench, library: Library) -> App {
    let table = Table::empty(
        Screen::Editor,
        Side::Runner,
        Matchup::STARTER.players(),
        false,
    );
    let mut app = App::new();
    app.insert_resource(bench)
        .insert_resource(library)
        .insert_resource(Site::new(None))
        .insert_resource(table)
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<Grid>()
        .init_resource::<Clipboard>()
        .add_message::<KeyboardInput>()
        .add_message::<Pick>()
        .add_systems(Update, (type_in, act, fill).chain());
    app
}

fn doing(app: &mut App, acts: &[Act]) {
    for act in acts {
        app.world_mut().write_message(Pick::Deck(*act));
        app.update();
    }
}

fn list(app: &App) -> &Decklist {
    let editing = app.world().resource::<Bench>().editing.as_ref();
    &editing.expect("a deck is being changed").list
}

#[test]
fn a_deck_is_made_from_nothing_and_kept() {
    let mut app = app(Bench::default(), Library::new(None));
    let loup = "rene_loup_arcemont_party_animal";
    let gamble = "sure_gamble";
    doing(&mut app, &[Act::New, Act::Begin(loup)]);
    assert_eq!(app.world().resource::<Table>().on, Screen::Editor);
    // No more than three.
    doing(&mut app, &[Act::Add(gamble); 5]);
    assert_eq!(list(&app).copies_of(gamble), 3);
    doing(&mut app, &[Act::Remove(gamble)]);
    let kept = |app: &App| {
        let library = app.world().resource::<Library>();
        let (_, list) = library.own(Side::Runner).next().expect("it was kept");
        list
    };
    assert_eq!(*kept(&app), *list(&app));
    assert_eq!(kept(&app).copies_of(gamble), 2);
    doing(&mut app, &[Act::Undo]);
    assert_eq!(kept(&app).copies_of(gamble), 3);
    // Nothing for the other side gets in, nor anyone else's agendas.
    doing(&mut app, &[Act::Add("hedge_fund"), Act::Add(loup)]);
    assert_eq!(list(&app).size(), 3);
    doing(&mut app, &[Act::Undo, Act::Undo, Act::Undo, Act::Undo]);
    assert_eq!(list(&app).size(), 0);
}

#[test]
fn a_deck_that_comes_with_the_game_is_never_changed() {
    let mut library = Library::new(None);
    let (id, before) = library
        .built_in(Side::Runner)
        .next()
        .expect("there are some");
    let mut bench = Bench::default();
    bench.edit(id, &mut library);
    let card = icebreach_engine::cards::find(&before.deck.cards[0].0)
        .expect("it is a card")
        .id;
    let mut app = app(bench, library);
    doing(&mut app, &[Act::Remove(card)]);
    let library = app.world().resource::<Library>();
    assert_eq!(library.find(id), Some(&before));
    let (_, own) = library.own(Side::Runner).next().expect("a copy was made");
    assert_eq!(own.size(), before.size() - 1);
}

#[test]
fn a_published_deck_is_played_as_a_copy_of_ones_own() {
    let list = Matchup::ANARCH_AGAINST_WEYLAND.runner();
    let (site, id) = with_a_deck(list, &[]);
    let bench = Bench {
        tab: Tab::Published,
        ..Bench::default()
    };
    let mut app = app(bench, Library::new(None));
    app.insert_resource(site);
    app.world_mut().resource_mut::<Table>().on = Screen::Decks;
    doing(&mut app, &[Act::Whole]);
    let shown = &app.world().resource::<Grid>().cells;
    assert_eq!(shown[0].item, Item::Deck(id));
    assert_eq!(app.world().resource::<Bench>().chosen, Some(id));
    // However often it is asked for, there is one copy.
    let keep = Act::Keep(id, Then::Stay);
    doing(&mut app, &[keep, keep, Act::Keep(id, Then::Play)]);
    let library = app.world().resource::<Library>();
    let own: Vec<_> = library.own(Side::Runner).collect();
    assert_eq!(own.len(), 1);
    assert!(own[0].1.is_same(list));
    let mut picks = app.world_mut().resource_mut::<Messages<Pick>>();
    let play = |pick| matches!(pick, Pick::Go(Go::Play(id)) if id == own[0].0);
    assert!(picks.drain().any(play));
}

#[test]
fn a_deck_that_was_pasted_is_looked_at_before_it_is_kept() {
    let corp = Matchup::STARTER.corp();
    let missing = [("Black Lotus".to_owned(), 2)];
    let text = as_text(corp, &missing);
    let mut site = Site::new(None);
    let paste = site.paste(&text);
    let mut bench = Bench::default();
    bench.take_in(paste, &site);
    assert_eq!(bench.side, Side::Corp);
    let library = Library::new(None);
    let (list, left_out) = bench.listed(&library, &site).expect("it is listed");
    assert_eq!(list.written(), corp.written());
    assert_eq!(left_out, missing);
    // It goes out as it came in.
    assert_eq!(as_text(list, left_out), text);

    let keep = Act::Keep(bench.chosen.expect("it is listed"), Then::Stay);
    let mut app = app(bench, library);
    app.insert_resource(site);
    app.world_mut().resource_mut::<Table>().on = Screen::Decks;
    assert_eq!(app.world().resource::<Library>().own(Side::Corp).count(), 0);
    doing(&mut app, &[keep]);
    let bench = app.world().resource::<Bench>();
    assert!(bench.chosen.is_some_and(DeckId::is_own));

    let mut bench = Bench::default();
    bench.take_in(Paste::Nothing, &Site::new(None));
    assert!(bench.notice.is_some() && bench.chosen.is_none());
}

#[test]
fn decks_like_the_one_being_changed_are_looked_for_and_left_again() {
    let list = Matchup::STARTER.runner();
    let (bench, library) = editing(list);
    let mut app = app(bench, library);
    doing(&mut app, &[Act::Alike]);
    assert_eq!(app.world().resource::<Table>().on, Screen::Decks);
    let wanted = |app: &App| app.world().resource::<Bench>().wanted.alike;
    let (who, deck) = wanted(&app).expect("it looks for somebody");
    assert_eq!(who, list.deck.identity);
    // Back leads to the deck.
    doing(&mut app, &[Act::Back]);
    let mut picks = app.world_mut().resource_mut::<Messages<Pick>>();
    assert!(
        picks
            .drain()
            .any(|pick| matches!(pick, Pick::Go(Go::Edit(id)) if id == deck))
    );
    doing(&mut app, &[Act::Anyone]);
    assert_eq!(wanted(&app), None);
}

#[test]
fn a_kept_deck_remembers_who_published_it() {
    let (site, id) = with_a_deck(Matchup::STARTER.runner(), &[]);
    let mut app = app(Bench::default(), Library::new(None));
    app.insert_resource(site);
    doing(&mut app, &[Act::Keep(id, Then::Stay)]);
    let library = app.world().resource::<Library>();
    let (_, list) = library.own(Side::Runner).next().expect("it was kept");
    assert_eq!(list.source.as_ref().expect("somebody did").by, "Someone");
}

#[test]
fn only_one_line_is_written_down() {
    let mut words = "sure".to_owned();
    write_down(&mut words, " gam\nble");
    assert_eq!(words, "sure gam");
    write_down(&mut words, &"\u{101}".repeat(99));
    assert_eq!(words.chars().count(), 40);
}

#[test]
fn another_order_begins_with_another_deck() {
    let (_, id) = with_a_deck(Matchup::STARTER.runner(), &[]);
    let bench = Bench {
        tab: Tab::Published,
        chosen: Some(id),
        ..Bench::default()
    };
    let mut app = app(bench, Library::new(None));
    doing(&mut app, &[Act::Sort(Sort::Lately)]);
    let chosen = |app: &App| app.world().resource::<Bench>().chosen;
    assert_eq!(chosen(&app), Some(id));
    doing(&mut app, &[Act::Sort(Sort::MostLiked)]);
    assert_ne!(chosen(&app), Some(id));
}

#[test]
fn decks_with_cards_that_are_not_there_are_only_shown_when_asked_for() {
    let list = Matchup::ANARCH_AGAINST_WEYLAND.runner();
    let (site, id) = with_a_deck(list, &[("Black Lotus", 2)]);
    let library = Library::new(None);
    let mut bench = Bench {
        tab: Tab::Published,
        ..Bench::default()
    };
    assert!(decks(&bench, &library, &site).is_empty());
    bench.wanted.incomplete = true;
    assert_eq!(decks(&bench, &library, &site).len(), 1);
    let lines = problems_of(list, site.find(id));
    assert_eq!(lines, ["2 cards not in Icebreach"]);
}

#[test]
fn nothing_changes_a_deck_that_was_left() {
    let (bench, library) = editing(Matchup::STARTER.runner());
    let mut app = app(bench, library);
    doing(&mut app, &[Act::Back, Act::Add("sure_gamble"), Act::Undo]);
    let library = app.world().resource::<Library>();
    let (_, kept) = library.own(Side::Runner).next().expect("it is there");
    assert_eq!(*kept, *Matchup::STARTER.players().runner);
}

#[test]
fn deleting_has_to_be_asked_for_twice() {
    let (bench, library) = editing(Matchup::STARTER.runner());
    let id = bench.chosen.expect("it was just made");
    let mut app = app(bench, library);
    let there = |app: &App| app.world().resource::<Library>().find(id).is_some();
    // Doing anything else in between begins again.
    doing(
        &mut app,
        &[Act::Delete(id), Act::Choose(id), Act::Delete(id)],
    );
    assert!(there(&app));
    doing(&mut app, &[Act::Delete(id)]);
    assert!(!there(&app));
}

#[test]
fn typing_looks_for_a_card_and_names_the_deck() {
    let (bench, library) = editing(Matchup::STARTER.runner());
    let mut app = app(bench, library);
    let press = |app: &mut App, key: Key, text: Option<&str>| {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyA,
            logical_key: key,
            state: ButtonState::Pressed,
            text: text.map(Into::into),
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    };
    let write = |app: &mut App, words: &str| {
        for letter in words.chars() {
            let letter = letter.to_string();
            press(app, Key::Character((&*letter).into()), Some(&letter));
        }
    };
    write(&mut app, "sure gam");
    let first = app.world().resource::<Grid>().cells[0].item;
    assert_eq!(first, Item::Card("sure_gamble"));
    assert!(app.world_mut().resource_mut::<Bench>().stop());

    doing(&mut app, &[Act::Rename]);
    for _ in 0..60 {
        press(&mut app, Key::Backspace, None);
    }
    write(&mut app, "Mine");
    press(&mut app, Key::Enter, Some("\r"));
    app.update();
    assert_eq!(list(&app).name, "Mine");
    // A deck always has a name.
    doing(&mut app, &[Act::Rename]);
    for _ in 0..60 {
        press(&mut app, Key::Backspace, None);
    }
    press(&mut app, Key::Enter, Some("\r"));
    app.update();
    assert_eq!(list(&app).name, "Mine");
    // Going back keeps what was typed.
    doing(&mut app, &[Act::Rename]);
    write(&mut app, " too");
    doing(&mut app, &[Act::Back]);
    let library = app.world().resource::<Library>();
    let (_, kept) = library.own(Side::Runner).next().expect("it was kept");
    assert_eq!(kept.name, "Mine too");
    assert!(!app.world_mut().resource_mut::<Bench>().stop());
}

#[test]
fn every_card_can_be_found_by_its_name_and_only_where_it_may_go() {
    for matchup in [Matchup::STARTER, Matchup::ANARCH_AGAINST_WEYLAND] {
        for deck in [matchup.corp(), matchup.runner()] {
            let (mut bench, _) = editing(deck);
            let editing = bench.editing.as_mut().expect("it is being changed");
            let pool = editing.pool();
            for (card, _) in &deck.deck.cards {
                assert!(pool.iter().any(|def| def.id == card), "{card}");
            }
            let side = side_of(deck);
            assert!(pool.iter().all(|def| def.side == side));
            for def in pool.into_iter().step_by(9) {
                editing.search = def.title.to_uppercase();
                assert_eq!(editing.pool()[0].id, def.id);
            }
            editing.search = "no card says this".to_owned();
            assert!(editing.pool().is_empty());
        }
    }
}

#[test]
fn beginnings_of_words_are_found_before_their_ends() {
    let (mut bench, _) = editing(Matchup::ANARCH_AGAINST_WEYLAND.corp());
    let editing = bench.editing.as_mut().expect("it is being changed");
    editing.search = "ice".to_owned();
    let pool = editing.pool();
    let place = |id: &str| pool.iter().position(|def| def.id == id);
    assert!(place("palisade").expect("it is ice") < place("offworld_office").expect("it ends so"));
    editing.search = "space".to_owned();
    assert!(editing.pool().iter().any(|def| def.id == "whitespace"));
}

#[test]
fn hiding_a_faction_and_picking_a_kind_leave_the_others_out() {
    let (mut bench, _) = editing(Matchup::ANARCH_AGAINST_WEYLAND.runner());
    let editing = bench.editing.as_mut().expect("it is being changed");
    assert_eq!(editing.pool()[0].faction, Faction::Anarch);
    editing.kind = Some("Icebreaker");
    editing.hidden = vec![Faction::Anarch, Faction::NeutralRunner];
    let pool = editing.pool();
    assert!(!pool.is_empty());
    for def in pool {
        assert!(def.is_icebreaker());
        assert!(matches!(def.faction, Faction::Criminal | Faction::Shaper));
    }
}

#[test]
fn suggestions_are_shown_until_they_are_left() {
    let (bench, library) = editing(Matchup::ANARCH_AGAINST_WEYLAND.runner());
    let mut app = app(bench, library);
    app.update();
    let items = |app: &App| -> Vec<Item> {
        let cells = &app.world().resource::<Grid>().cells;
        cells.iter().map(|cell| cell.item).collect()
    };
    let all = items(&app);
    let often = Topic::With {
        card: "fermenter",
        rarely: false,
    };
    doing(&mut app, &[Act::Suggest(often)]);
    let found = items(&app);
    assert_eq!(found[0], Item::Card("fermenter"));
    assert!(found.contains(&Item::Card("cookbook")) && found.len() < all.len());
    assert_eq!(app.world().resource::<Grid>().shape, SUGGESTED);
    // They stay where they are as cards go in and out.
    doing(
        &mut app,
        &[Act::Remove("fermenter"), Act::Add("verbal_plasticity")],
    );
    assert_eq!(items(&app), found);
    // Factions can be left out of them too.
    doing(&mut app, &[Act::Hide(Faction::Anarch)]);
    assert!(!items(&app).contains(&Item::Card("cookbook")));
    doing(&mut app, &[Act::Hide(Faction::Anarch), Act::Back]);
    assert_eq!(items(&app), all);
    assert_eq!(app.world().resource::<Table>().on, Screen::Editor);

    let sentries = Topic::More(Need::Breaks(IceKind::Sentry));
    doing(&mut app, &[Act::Suggest(sentries)]);
    assert!(items(&app).contains(&Item::Card("botulus")));
    assert!(app.world_mut().resource_mut::<Bench>().stop());
    app.update();
    assert_eq!(items(&app), all);

    // What was typed among them goes with them.
    for leave in [Act::All, Act::Back] {
        doing(&mut app, &[Act::Suggest(often)]);
        let mut bench = app.world_mut().resource_mut::<Bench>();
        let editing = bench.editing.as_mut().expect("a deck is open");
        editing.search = "no card says this".to_owned();
        doing(&mut app, &[leave]);
        assert_eq!(items(&app), all);
    }
}

#[test]
fn what_is_wrong_is_said_in_a_few_words() {
    let mut list = Matchup::ANARCH_AGAINST_WEYLAND.corp().clone();
    let first = list.deck.cards[0].0.clone();
    list.set_copies(&first, 0);
    let said: Vec<_> = list.deck.problems().iter().map(said_of).collect();
    assert!(said[0].ends_with("cards short") || said[0].ends_with("card short"));
    for side in [Side::Runner, Side::Corp] {
        for cell in someone(side) {
            assert!(matches!(cell.item, Item::Someone(_)));
        }
    }
}
