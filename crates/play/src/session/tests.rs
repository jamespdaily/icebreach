use std::collections::BTreeMap;
use std::thread;

use icebreach_engine::ability::{Amount, Constant, Duration, Filter, Forbidden};
use icebreach_engine::{
    Ability, CardType, Condition, DamageKind, DecisionKind, Deck, Effect, Setup, cards,
};

use super::consequence::losses;
use super::options::{CARRY_ON, outcome};
use super::waiting::{obvious, own_cards};
use super::*;
use crate::reading;
use crate::scenario;
use crate::show::{Name, Unit};

#[test]
fn what_unbroken_ice_does_is_told_as_it_is_printed() {
    let told = |id: &str, rig: &[Filter]| {
        let def = cards::find(id).expect("it exists");
        let effects: Vec<&Effect> = def.subroutines().flatten().collect();
        losses(&effects, |like| rig.contains(like) || *like == Filter::Any)
    };
    let line = |line: &str| vec![line.to_owned()];
    assert_eq!(
        told("ansel_1_0", &[]),
        (line("The Corp trashes one of your cards."), false)
    );
    assert_eq!(
        told("ballista", &[Filter::Program]),
        (
            line("The Corp trashes one of your programs or ends the run."),
            false
        )
    );
    assert_eq!(told("ballista", &[]), (vec![], true));
    // The Corp picks how much to draw, which ends nothing.
    assert_eq!(told("vampyronassa", &[]), (vec![], false));
    // Two that do the same are told once.
    assert_eq!(
        told("bloop", &[Filter::Program]).0.len(),
        1,
        "both of its trashes are of programs"
    );
}

#[test]
fn what_happens_otherwise_is_told_as_it_is_printed() {
    let run = Effect::Forbid(Duration::Run, Forbidden::StealingAndTrashing);
    assert!(outcome(&[run]).contains("steal or trash"));
    let scoring = outcome(&[Effect::Forbid(Duration::Turn, Forbidden::Scoring)]);
    assert!(!scoring.contains("steal"), "{scoring}");
    let kind = DamageKind::Net;
    let two = Effect::Damage(kind, Amount::Fixed(2));
    assert_eq!(outcome(&[two]), "you take 2 net damage");
    let each = Amount::Each(1, icebreach_engine::ability::Count::Icebreakers);
    let each = outcome(&[Effect::Damage(kind, each)]);
    assert!(!each.contains('0'), "{each}");
}

#[test]
fn a_region_takes_the_place_of_another_and_of_nothing_else() {
    let def = |id: &str| cards::find(id).expect("it exists");
    let mut view = scenario::start().view(Side::Corp);
    let hq = view.servers.iter_mut().find(|it| it.id == ServerId::Hq);
    let hq = hq.expect("there is always an HQ");
    let ice = hq.ice.first().copied();
    let ice = ice.or_else(|| view.servers.iter().flat_map(|it| &it.ice).next().copied());
    let mut there = ice.expect("something is installed");
    there.card = SeenCard::from(Card {
        def: def("mahkota_langit_grid"),
        ..view.own.identity
    });
    view.servers[0].root.push(there);
    let at = view.servers[0].id;
    let gone = |id| as_corp::replaced(&view, at, def(id)).map(|old| old.id);
    assert_eq!(gone("tranquility_home_grid"), Some("mahkota_langit_grid"));
    assert_eq!(gone("manegarm_skunkworks"), None);
}

/// A turn with ice to run at: Brân 1.0 behind Karunā on Server 1.
fn midgame() -> Session {
    Session::from_game(scenario::start(), Side::Runner, Opponent::Corp)
}

fn position(session: &Session, label: &str) -> usize {
    let mut options = session.options.iter();
    let found = options.position(|o| o.shown.label == label);
    found.unwrap_or_else(|| panic!("{label} is not on offer"))
}

fn pick(session: &mut Session, label: &str) -> Vec<Beat> {
    session.choose(position(session, label))
}

/// Plays to the end with random picks, and checks every option on the way.
fn play(session: &mut Session, random: u64) -> WinReason {
    play_telling(session, random, &mut |_| ())
}

fn play_telling(
    session: &mut Session,
    mut random: u64,
    tell: &mut dyn FnMut(&Session),
) -> WinReason {
    let mut picks = 0;
    while !session.options.is_empty() {
        tell(session);
        for offer in &session.options {
            let Shown { label, detail, .. } = &offer.shown;
            let raw = |text: &str| {
                let named = cards::all().iter().map(|def| def.title);
                let odd = named.filter(|title| title.contains(['{', '(']));
                let text = odd.fold(text.to_owned(), |text, title| text.replace(title, ""));
                // The Corp is never told about itself as someone else.
                let wrong = [
                    "the Corp",
                    "The Corp",
                    "your grip",
                    "your stack",
                    "your heap",
                ];
                let wrong = |text: &str| wrong.iter().any(|wrong| text.contains(wrong));
                text.contains(['{', '('])
                    || text.contains("hidden card")
                    || session.you == Side::Corp && wrong(&text)
            };
            assert!(
                label != CARRY_ON && !raw(label) && !raw(detail),
                "{:?} reads as {label:?}, {detail:?} at {:?}",
                offer.choices,
                session.game.decision()
            );
        }
        for (index, offer) in session.options.iter().enumerate() {
            let looks = |offer: &Offer| format!("{:?}", offer.shown);
            let mut before = session.options[..index].iter();
            if let Some(twin) = before.find(|twin| looks(twin) == looks(offer)) {
                assert!(
                    is_about_copies(&twin.choices, &offer.choices),
                    "{:?} and {:?} both read as {:?}",
                    twin.choices,
                    offer.choices,
                    offer.shown
                );
            }
        }
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let option = usize::try_from(random % session.options.len() as u64).expect("small");
        session.choose(option);
        picks += 1;
        assert!(picks < 6_000, "the game goes on for ever");
    }
    session.game.outcome().expect("nothing left to do").reason
}

/// Whether these do the same, but for which copy of a card it is with.
fn is_about_copies(one: &[Choice], other: &[Choice]) -> bool {
    let without_ids = |choices: &[Choice]| {
        let text = format!("{choices:?}");
        let parts = text.split("ObjectId(").map(|part| {
            let id = part.find(|letter: char| !letter.is_ascii_digit());
            part[id.unwrap_or(0)..].to_owned()
        });
        parts.collect::<Vec<_>>()
    };
    without_ids(one) == without_ids(other)
}

#[test]
fn every_game_ends_and_every_option_reads_as_words() {
    thread::scope(|scope| {
        for matchups in Matchup::ALL.chunks(10) {
            scope.spawn(move || {
                for matchup in matchups {
                    for seed in 1..=30 {
                        for you in [Side::Runner, Side::Corp] {
                            let setup = matchup.setup(seed);
                            play(&mut Session::simple(setup, you), seed * 7_919);
                        }
                    }
                }
            });
        }
    });
}

/// Any cards at all, so that every one of them gets to be read.
fn anything(random: &mut u64) -> Setup {
    let mut next = |among: usize| {
        *random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
        usize::try_from((*random >> 33) % among as u64).expect("small")
    };
    let mut deck = |side: Side| {
        let is_identity = |def: &CardDef| matches!(def.card_type, CardType::Identity { .. });
        let all = || cards::all().iter().filter(move |def| def.side == side);
        let identities: Vec<_> = all().filter(|c| is_identity(c) && !c.back).collect();
        let others: Vec<_> = all().filter(|def| !is_identity(def)).collect();
        let deck = Deck::new(identities[next(identities.len())].id);
        (0..18).fold(deck, |deck, _| deck.with(others[next(others.len())].id, 3))
    };
    Setup {
        corp: deck(Side::Corp),
        runner: deck(Side::Runner),
        points_to_win: 7,
        seed: 1,
    }
}

#[test]
fn whatever_cannot_be_used_says_why() {
    let mut told = BTreeMap::new();
    for seed in 1..=300 {
        let mut random = seed * 7_919;
        let (game, _) = Game::new(anything(&mut random)).expect("they can be played");
        let you = if seed % 2 == 0 {
            Side::Corp
        } else {
            Side::Runner
        };
        let mut session = Session::from_game(game, you, Opponent::simple(you));
        play_telling(&mut session, random, &mut |session| {
            let view = session.game.view(you);
            for id in own_cards(&view) {
                let card = show::id(id);
                let offered = session.options.iter().any(|it| it.shown.is_about(&card));
                let why = session.why_not(&card);
                assert_eq!(why.is_none(), offered, "{:?}", find(&view, id));
                if let Some(why) = why {
                    let name = find(&view, id).expect("theirs").id;
                    told.entry((format!("{you:?}"), why)).or_insert(name);
                }
            }
            let theirs = view.in_servers().chain(&view.rig);
            for card in theirs.filter_map(|it| it.card.known) {
                if let Some(why) = session.why_not(&show::id(card.id)) {
                    told.entry((format!("{you:?}"), why)).or_insert(card.def.id);
                }
            }
            for server in &view.servers {
                if let Some(why) = session.why_no_run(server.id) {
                    told.entry((format!("{you:?}"), why)).or_insert("a run");
                }
            }
        });
    }
    for ((you, why), name) in told {
        println!("{you} {name}: {why}");
    }
}

#[test]
fn every_card_reads_as_words() {
    let mut prompts = std::collections::BTreeSet::new();
    for seed in 1..=800 {
        let mut random = seed * 7_919;
        let (game, _) = Game::new(anything(&mut random)).expect("they can be played");
        let you = if seed % 2 == 0 {
            Side::Corp
        } else {
            Side::Runner
        };
        let mut session = Session::from_game(game, you, Opponent::simple(you));
        play_telling(&mut session, random, &mut |session| {
            let decision = session.game.decision().expect("something to pick");
            let (title, detail) = session.asks.clone();
            let labels = session.options.iter().take(3);
            let labels: Vec<_> = labels.map(|offer| offer.shown.label.clone()).collect();
            let asker = decision.asked_by.map(|asked| asked.card.def.id);
            if prompts.insert((format!("{you:?} {:?}", decision.kind), asker, title.clone())) {
                println!(
                    "{you:?} {:?} {asker:?} | {title} | {detail} | {labels:?}",
                    decision.kind
                );
            }
        });
    }
}

/// Being allowed to stop is no reason to stop for them: Game Over asks which
/// cards to save.
#[test]
fn nobody_stops_picking_cards_for_the_player() {
    let mut asked = std::collections::BTreeSet::new();
    for seed in 1..=200 {
        let mut random = seed * 7_919;
        let (mut game, _) = Game::new(anything(&mut random)).expect("they can be played");
        while let Some(decision) = game.decision() {
            let may_stop = decision.kind == DecisionKind::Target
                && decision.options.len() > 1
                && decision.options.contains(&Choice::Done);
            if may_stop {
                assert_ne!(
                    obvious(&game),
                    Some(Choice::Done),
                    "{:?}",
                    decision.asked_by
                );
                asked.insert(format!("{:?}", decision.side));
            }
            random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
            let option = (random >> 33) % decision.options.len() as u64;
            let choice = decision.options[usize::try_from(option).expect("small")];
            game.choose(choice).expect("on offer");
        }
    }
    assert_eq!(asked.len(), 2);
}

#[test]
fn a_runner_who_never_runs_loses_to_scored_agendas() {
    let scored = (1..=10).filter(|seed| {
        let mut session = Session::new(*seed);
        while !session.options.is_empty() {
            let mut options = session.options.iter();
            let calm = ["Gain 1 credit", "End turn"];
            let calm = options.position(|o| calm.contains(&&*o.shown.label));
            session.choose(calm.unwrap_or(0));
        }
        let outcome = session.game.outcome().expect("it ended");
        (outcome.winner, outcome.reason) == (Side::Corp, WinReason::AgendaPoints)
    });
    assert!(scored.count() >= 9);
}

/// Plays a game with random picks and returns what each beat was about:
/// its kind and first card, and what it said.
fn random_game(matchup: Matchup, seed: u64) -> Vec<(BeatKind, Name, String)> {
    let mut session = Session::between(matchup, seed);
    let mut random = seed * 7_919;
    let mut log = Vec::new();
    while !session.options.is_empty() {
        random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
        let option = usize::try_from((random >> 33) % session.options.len() as u64);
        for beat in session.choose(option.expect("small")) {
            let card = beat.cards.first().unwrap_or(&"");
            log.push((beat.kind, *card, beat.say));
        }
    }
    log
}

fn needs_every_central(def: &CardDef) -> bool {
    let needs = |constant: &Constant| matches!(constant, Constant::PlayOnlyIf(Condition::All(_)));
    def.constants().any(needs)
}

/// A card the Corp never gets to use, whatever the deck, is one it does not
/// know how to play.
#[test]
fn both_sides_get_to_use_all_their_cards() {
    let mut uses = BTreeMap::new();
    let logs = thread::scope(|scope| {
        let games = Matchup::ALL.chunks(9).map(|matchups| {
            scope.spawn(move || {
                let log = |matchup| (1..=60).flat_map(move |seed| random_game(matchup, seed));
                let logs = matchups.iter().map(|m| (*m, log(*m).collect::<Vec<_>>()));
                logs.collect::<Vec<_>>()
            })
        });
        let games: Vec<_> = games.collect();
        let logs = games
            .into_iter()
            .map(|games| games.join().expect("they are played"));
        logs.flatten().collect::<Vec<_>>()
    });
    for (matchup, log) in logs {
        for def in matchup.cards() {
            let wanted = match def.card_type {
                CardType::Identity { .. } => continue,
                // It does its work face down.
                _ if reading::is_trap(def) => continue,
                // Nobody gets into all three central servers in one turn
                // by picking at random.
                _ if needs_every_central(def) => continue,
                CardType::Agenda { .. } => BeatKind::Scored,
                CardType::Asset { .. } | CardType::Upgrade { .. } | CardType::Ice { .. } => {
                    BeatKind::Rezzed
                }
                CardType::Event | CardType::Operation { .. } => BeatKind::Played,
                _ => BeatKind::Installed,
            };
            let used =
                |(kind, card, _): &&(BeatKind, Name, String)| *kind == wanted && *card == def.id;
            let times = log.iter().filter(used).count();
            println!("{matchup} {} {times}", def.id);
            *uses.entry(def.id).or_insert(0) += times;
        }
    }
    let unused = uses.into_iter().filter(|(_, times)| *times == 0);
    let unused: Vec<_> = unused.map(|(card, _)| card).collect();
    assert!(unused.is_empty(), "never used: {unused:?}");
}

/// Counters, purges and searches reach the player too.
#[test]
fn what_cards_do_is_told() {
    let games = |matchup| (1..=60).flat_map(move |seed| random_game(matchup, seed));
    let log: Vec<_> = games(Matchup::ANARCH_AGAINST_WEYLAND)
        .chain(games(Matchup::CRIMINAL_AGAINST_NBN))
        .chain(games(Matchup::SHAPER_AGAINST_HAAS_BIOROID))
        .collect();
    for wanted in [
        (BeatKind::Found, "hedge_fund"),
        (BeatKind::Purged, ""),
        (BeatKind::VirusPlaced, "botulus"),
        (BeatKind::VirusSpent, "botulus"),
        (BeatKind::VirusPlaced, "fermenter"),
        (BeatKind::VirusPlaced, "leech"),
        (BeatKind::VirusSpent, "leech"),
        (BeatKind::VirusPlaced, "conduit"),
        (BeatKind::VirusPlaced, "tranquilizer"),
        (BeatKind::StrengthLost, ""),
    ] {
        let times = log
            .iter()
            .filter(|(kind, card, _)| (*kind, *card) == wanted);
        let times = times.count();
        assert!(times > 0, "{wanted:?} never happened");
    }
    assert!(log.iter().any(|(_, _, say)| say.contains("meat damage")));
}

#[test]
fn central_servers_lie_in_the_order_players_know() {
    let servers = midgame().scene().board.servers;
    let names: Vec<_> = servers.iter().map(|server| server.id).collect();
    assert_eq!(names[..3], [ServerId::Archives, ServerId::Rd, ServerId::Hq]);
    assert!(servers[3..].iter().all(|server| server.id.is_remote()));
}

/// Once nothing is left to spend the encounter is over at once, and that
/// must not hide the option.
#[test]
fn whatever_breaks_the_last_subroutine_is_offered() {
    let mut met = 0;
    for seed in 1..=120 {
        let mut session = Session::between(Matchup::ANARCH_AGAINST_WEYLAND, seed);
        let mut random = seed * 7_919;
        while !session.options.is_empty() {
            if breaks_all_at_once(&session.game) {
                let mut offers = session.options.iter();
                let all = |o: &Offer| {
                    o.shown
                        .breaks
                        .as_ref()
                        .is_some_and(|b| b.iter().all(|b| *b))
                };
                assert!(offers.any(all), "seed {seed}: {:?}", session.options);
                met += 1;
            }
            random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
            let len = session.options.len() as u64;
            session.choose(usize::try_from((random >> 33) % len).expect("small"));
        }
    }
    assert!(met > 20, "only met {met} times");
}

/// Whether using one ability now would break all that is unbroken.
fn breaks_all_at_once(game: &Game) -> bool {
    let run = game.view(Side::Runner).run;
    let Some(encounter) = run.and_then(|run| run.encounter) else {
        return false;
    };
    let left = encounter.broken.iter().filter(|broken| !**broken).count();
    let options = game.decision().map_or(&[][..], |d| &d.options);
    let mut paid = options
        .iter()
        .filter(|c| matches!(c, Choice::UsePaid { .. }));
    paid.any(|choice| {
        let events = game.clone().choose(*choice).expect("on offer");
        let broken = |e: &&Event| matches!(e, Event::SubroutineBroken { .. });
        left > 0 && events.iter().filter(broken).count() == left
    })
}

#[test]
fn a_saved_game_carries_on_from_the_same_place() {
    let mut session = Session::new(5);
    for _ in 0..12 {
        session.choose(0);
    }
    let saved = serde_json::to_string(&session.replay()).expect("plain data");
    let resumed = Session::resume(
        serde_json::from_str(&saved).expect("just saved"),
        Side::Runner,
    );
    let scene = |session: &Session| {
        let mut scene = session.scene();
        // Only choices made since resuming can be taken back.
        scene.can_undo = false;
        serde_json::to_string(&scene).expect("plain data")
    };
    assert_eq!(scene(&session), scene(&resumed.expect("same rules")));
}

#[test]
fn the_turn_waits_for_the_player_to_end_it() {
    let mut session = midgame();
    for _ in 0..4 {
        pick(&mut session, "Gain 1 credit");
    }
    assert_eq!(session.options.len(), 1);
    assert!(session.scene().yours() && session.scene().can_undo);
    let beats = pick(&mut session, "End turn");
    assert!(
        beats
            .iter()
            .any(|beat| beat.kind == BeatKind::Turn && !beat.runner)
    );
    assert!(!session.scene().can_undo);
}

/// [5.6.1b]: the window before the turn formally begins.
#[test]
fn the_corp_rezzes_assets_in_time_to_be_paid_that_turn() {
    let rezzed_first = (1..200).find_map(|seed| {
        let mut session = Session::new(seed);
        pick(&mut session, "Keep hand");
        for _ in 0..30 {
            let calm = ["Gain 1 credit", "End turn"];
            let option = session
                .options
                .iter()
                .position(|o| calm.contains(&&*o.shown.label))
                .unwrap_or(0);
            let beats = session.choose(option);
            let at = |wanted: &dyn Fn(&Beat) -> bool| beats.iter().position(wanted);
            let nico = |beat: &Beat| beat.cards == ["nico_campaign"];
            let rezzed = at(&|beat| beat.kind == BeatKind::Rezzed && nico(beat));
            if let Some(rezzed) = rezzed {
                let turn = at(&|beat| beat.kind == BeatKind::Turn && !beat.runner);
                let paid = at(&|beat| beat.kind == BeatKind::CreditsGained && nico(beat));
                return Some((rezzed, turn, paid));
            }
        }
        None
    });
    let (rezzed, turn, paid) = rezzed_first.expect("some game has Nico Campaign");
    assert!(Some(rezzed) < turn && turn < paid);
}

#[test]
fn the_corp_is_told_what_its_ice_would_cost_the_runner() {
    let mut told = Vec::new();
    for seed in 1..=40 {
        let mut session = Session::simple(Matchup::STARTER.setup(seed), Side::Corp);
        play_telling(&mut session, seed * 7_919, &mut |session| {
            let (title, detail) = session.asks.clone();
            let decision = session.game.decision();
            let window = decision.is_some_and(|it| it.kind == DecisionKind::Window);
            if window && title.starts_with("Rez ") {
                told.push(detail);
            }
        });
    }
    assert!(told.iter().all(|detail| detail.contains("The Runner has ")));
    for some in [
        "Cleaver can break it for ",
        "They can\u{2019}t break all of it now.",
    ] {
        assert!(
            told.iter().any(|detail| detail.starts_with(some)),
            "{told:?}"
        );
    }
}

/// Plays a game at random that stops at every window, and looks at each.
fn at_every_window(matchup: Matchup, seed: u64, you: Side, look: &mut dyn FnMut(&Session)) {
    let mut session = Session::simple(matchup.setup(seed), you);
    session.stop_at_every_window(true);
    play_telling(&mut session, seed * 7_919, &mut |session| {
        let mut decision = session.game.decision().into_iter();
        if decision.any(|it| it.kind == DecisionKind::Window) {
            look(session);
        }
    });
}

#[test]
fn the_price_on_a_card_is_what_it_costs_to_rez_now() {
    let (mut seen, mut changed) = (0, 0);
    for (seed, matchup) in (1..).zip(Matchup::ALL) {
        at_every_window(matchup, seed, Side::Corp, &mut |session| {
            let view = session.game.view(Side::Corp);
            let board = show::board(&view);
            let pieces = board.servers.iter().flat_map(|server| {
                let ice = server.ice.iter().map(|ice| (&ice.id, ice.rez));
                ice.chain(server.root.iter().map(|card| (&card.id, card.rez)))
            });
            let prices: BTreeMap<_, _> = pieces.collect();
            for offer in &session.options {
                let [Choice::Rez(card)] = offer.choices[..] else {
                    continue;
                };
                let mut costs = offer.shown.costs.iter();
                let paid = costs.find(|(_, unit)| *unit == Unit::Credit);
                let paid = paid.map_or(0, |(credits, _)| *credits);
                let title = &offer.shown.label;
                assert_eq!(prices[&show::id(card)], Some(paid), "{title} in {matchup}");
                seen += 1;
                changed += u32::from(find(&view, card).is_some_and(|def| def.cost != paid));
            }
        });
    }
    assert!(seen > 0 && changed > 0, "{changed} of {seen}");
}

#[test]
fn a_question_about_a_window_fits_what_can_be_done_in_it() {
    let mut asked = BTreeMap::new();
    for (seed, matchup) in (1..).zip(Matchup::ALL) {
        at_every_window(matchup, seed, Side::Runner, &mut |session| {
            let view = session.game.view(Side::Runner);
            let (title, _) = session.asks.clone();
            *asked.entry(title.clone()).or_insert(0) += 1;
            if title == "The Corp's turn is about to end" {
                assert_eq!((view.active, view.opponent.clicks), (Side::Corp, 0));
            }
        });
        at_every_window(matchup, seed, Side::Corp, &mut |session| {
            let (title, _) = session.asks.clone();
            if title.starts_with("Rez ") {
                let mut labels = session.options.iter().map(|offer| &offer.shown.label);
                let wanted = title.trim_end_matches('?');
                assert!(labels.any(|label| label == wanted), "{title}");
            }
        });
    }
    assert!(asked.contains_key("Use an ability?"), "{asked:?}");
}

#[test]
fn the_forecast_prices_only_ice_the_runner_can_see() {
    let mut session = midgame();
    assert!(session.forecast(ServerId::Remote(1)).is_empty());
    for label in ["Run Server 1", "Let them fire", "Jack out"] {
        pick(&mut session, label);
    }
    // Karunā is face up now, and nothing in the rig breaks a sentry.
    let tolls = session.forecast(ServerId::Remote(1));
    assert_eq!(tolls.len(), 1);
    assert!(tolls[0].costs.is_none());
}

#[test]
fn a_way_to_break_ice_says_which_cards_it_uses() {
    let mut session = midgame();
    for label in [
        "Run Server 1",
        "Let them fire",
        "Stay in the encounter",
        "Continue",
    ] {
        pick(&mut session, label);
    }
    let scene = session.scene();
    let cleaver = scene.rig.iter().find(|card| card.name == "cleaver");
    let cleaver = &cleaver.expect("it is installed").id;
    let options = scene.prompt.expect("the ice can be broken").options;
    let going_on: Vec<_> = options.iter().filter(|option| option.goes_on).collect();
    assert_eq!(going_on.len(), 1);
    assert_eq!(going_on[0].label, "Let them fire");
    assert!(options.iter().any(|option| option.with.contains(cleaver)));
    for option in &options {
        // This ice can also be broken with clicks, which uses no card.
        let uses = option.detail.contains("Cleaver");
        assert_eq!(option.with.contains(cleaver), uses, "{option:?}");
        let in_rig = |id: &String| scene.rig.iter().any(|card| card.id == *id);
        assert!(option.with.iter().all(in_rig), "{option:?}");
    }
}

#[test]
fn a_saved_game_goes_on_as_if_it_had_never_been_away() {
    let effort = Effort {
        games: 1,
        rounds: 1,
        turns: 1,
        threads: 1,
        misjudges: 0.0,
        narrows: true,
        finishes: 0,
    };
    for (number, matchup) in Matchup::ALL.into_iter().enumerate().step_by(5) {
        let mut session = Session::thinking(matchup.setup(number as u64), Side::Runner, effort);
        let mut random = number as u64 + 1;
        let mut choose = |sessions: &mut [&mut Session]| {
            random = random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let options = sessions[0].options.len().max(1);
            for session in sessions {
                session.choose((random >> 33) as usize % options);
            }
        };
        for _ in 0..40 {
            let before = session.clone();
            choose(&mut [&mut session]);
            if session.is_over() {
                session = before;
                break;
            }
        }
        let looks = |session: &Session| {
            let scene = Scene {
                can_undo: false,
                ..session.scene()
            };
            serde_json::to_string(&scene).expect("plain data")
        };
        // What the opponent knows of the player's deck.
        let remembers = |session: &Session| {
            let Opponent::Thinking(thinker) = &session.opponent else {
                unreachable!("it thinks ahead");
            };
            let all = icebreach_engine::cards::all().iter();
            let seen = all.map(|def| (def.id, thinker.memory().most_seen(def)));
            seen.filter(|(_, copies)| *copies > 0).collect::<Vec<_>>()
        };
        let text = serde_json::to_string(&session.save()).expect("plain data");
        let saved = serde_json::from_str(&text).expect("it was just written");
        let mut restored = Session::restore(saved, effort).expect("nothing has changed");
        assert_eq!(restored.save(), session.save(), "{matchup}");
        assert_eq!(remembers(&restored), remembers(&session), "{matchup}");
        assert!(!remembers(&session).is_empty(), "{matchup}");
        for _ in 0..6 {
            assert_eq!(looks(&restored), looks(&session), "{matchup}");
            choose(&mut [&mut session, &mut restored]);
        }
    }
}

#[test]
fn a_game_that_plays_out_differently_is_not_picked_up() {
    let saved = Session::between(Matchup::STARTER, 4).save();
    let effort = Effort::default();
    let other_seed = Saved {
        stands: Session::between(Matchup::STARTER, 5).save().stands,
        ..saved.clone()
    };
    let refused = Session::restore(other_seed, effort).map(|_| ());
    assert_eq!(refused, Err(RestoreError::Changed));
    let mut old = saved;
    old.replay.rules = "old".to_owned();
    let refused = Session::restore(old, effort).map(|_| ());
    assert!(matches!(refused, Err(RestoreError::Replay(_))));
}

#[test]
fn undo_goes_back_to_the_same_choices() {
    let mut session = midgame();
    let before = serde_json::to_string(&session.scene().prompt).expect("plain data");
    pick(&mut session, "Gain 1 credit");
    assert!(session.undo() && !session.undo());
    let after = serde_json::to_string(&session.scene().prompt).expect("plain data");
    assert_eq!(before, after);
}

#[test]
fn a_run_shows_only_ice_still_faced_and_says_what_breaking_costs() {
    let (mut passed, mut lost) = (0, 0);
    for (number, matchup) in Matchup::ALL.into_iter().take(8).enumerate() {
        let mut session = Session::between(matchup, number as u64);
        play_telling(&mut session, 11 * number as u64 + 5, &mut |session| {
            let scene = session.scene();
            if scene
                .prompt
                .is_some_and(|prompt| prompt.title == "Ice passed")
            {
                passed += 1;
                assert!(
                    scene
                        .run
                        .is_some_and(|run| !run.at_ice && run.ice.is_none())
                );
            }
            for offer in &session.options {
                let shown = &offer.shown;
                if shown.breaks.is_some() && shown.costs.iter().any(|cost| cost.1 == Unit::Click) {
                    lost += 1;
                    assert!(shown.detail.contains("Lose "), "{}", shown.detail);
                }
            }
        });
    }
    assert!(passed > 0 && lost > 0, "{passed} passed, {lost} lost");
}

/// Every way to drop every card, in random games, does what it says without
/// asking where, and is a single step to take back.
#[test]
fn dropping_a_card_answers_where_it_goes() {
    let (mut on_cards, mut anywhere, mut runs) = (0, 0, 0);
    for (number, matchup) in Matchup::ALL.into_iter().enumerate() {
        let mut session = Session::between(matchup, number as u64);
        let mut random = 7 * number as u64 + 1;
        for _ in 0..60 {
            let held = show::hand(&session.game.view(Side::Runner));
            for landing in held.iter().flat_map(|card| session.landings(&card.id)) {
                let mut after = session.clone();
                let steps = after.undo.len();
                after.choose_onto(landing.option, landing.on.as_deref(), &mut |_| ());
                assert!(after.undo.is_empty() || after.undo.len() == steps + 1);
                if landing.on.is_some() {
                    on_cards += 1;
                    continue;
                }
                anywhere += 1;
                // One that makes a run asks for the server on the table.
                let asked = after.scene().prompt;
                if let Some(asked) = asked.filter(|asked| asked.kind == DecisionKind::Server) {
                    runs += 1;
                    let servers = asked.options.iter().filter(|o| o.server.is_some());
                    assert!(servers.count() > 0, "{} runs nowhere", landing.does);
                }
            }
            if session.options.is_empty() {
                break;
            }
            random = random.wrapping_mul(6_364_136_223_846_793_005) + 1;
            let option = (random >> 33) % session.options.len() as u64;
            session.choose(usize::try_from(option).expect("small"));
        }
    }
    assert!(
        on_cards > 20 && anywhere > 100 && runs > 50,
        "{on_cards} on cards, {anywhere} anywhere, {runs} to make a run"
    );
}

#[test]
fn cards_in_hand_show_what_they_cost_now() {
    let session = midgame();
    let cost = |label: &str| {
        session.options[position(&session, label)]
            .shown
            .costs
            .clone()
    };
    assert_eq!(
        cost("Install Carmen"),
        [(1, Unit::Click), (5, Unit::Credit)]
    );
    assert_eq!(
        cost("Play Overclock"),
        [(1, Unit::Click), (1, Unit::Credit)]
    );
    assert_eq!(cost("Run Server 1"), [(1, Unit::Click)]);
}

#[test]
fn a_successful_run_makes_carmen_cheaper() {
    let mut session = midgame();
    pick(&mut session, "Run Archives");
    while !session
        .options
        .iter()
        .any(|o| o.shown.label == "Install Carmen")
    {
        session.choose(0);
    }
    let carmen = position(&session, "Install Carmen");
    let costs = &session.options[carmen].shown.costs;
    assert_eq!(costs, &[(1, Unit::Click), (3, Unit::Credit)]);
}

#[test]
fn a_way_to_break_ice_says_what_kind_of_counters_it_spends() {
    let mut view = scenario::start().view(Side::Runner);
    let on = view.rig[0].card.id;
    let known = view.rig[0].card.known.as_mut().expect("the Runner's own");
    known.def = cards::find("poison_vial").expect("it exists");
    let paid = |ability: &Ability| matches!(ability, Ability::Paid { .. });
    let ability = known.def.abilities.iter().position(paid);
    let ability = ability.expect("it breaks subroutines");
    let twice = [Choice::UsePaid { card: on, ability }; 2];
    let spent = offers::counters_spent(&view, on, &twice);
    assert_eq!(spent, (Counter::Power, 2));
}
