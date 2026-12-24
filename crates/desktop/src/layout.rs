//! Where every card on the table goes. It knows nothing about drawing.
//!
//! Places are in table units, seen from above: x to the right, y away from the
//! player.

use bevy::math::Vec2;
use icebreach_play::show::{Board, CardShown, Name, Scene};

use crate::game::Screen;

/// Height of an upright card for a width of 1.
pub const CARD: f32 = 1.397;
/// Height of a piece of ice, which lies sideways, for a width of 1.
pub const ICE: f32 = 1.0 / CARD;

/// Where the Runner's cards may go.
const RIG: (f32, f32) = (-5.45, 5.45);
const RIG_Y: f32 = -1.32;
/// Where the servers go. The Corp's identity and points are to the right.
pub const SERVERS: (f32, f32) = (-6.6, 4.75);
/// The middle of them, while there is room.
const SERVERS_X: f32 = -0.4;
/// How wide a server is while there is room.
pub const WIDEST: f32 = 1.6;
/// With fewer servers than this, there is still room left for as many.
const FEWEST: usize = 4;
/// Where the cards in servers are, and how wide.
pub const ROOT_Y: f32 = 3.10;
pub const ROOT: f32 = 0.77;
/// Where the net runs, and servers stand in it.
pub const PORT_Y: f32 = -0.06;
pub const STACK: Vec2 = Vec2::new(5.2, -3.41);
pub const HEAP: Vec2 = Vec2::new(6.15, -3.41);
/// How wide cards in the stack and heap are.
pub const PILE: f32 = 0.74;
/// How far the grip reaches, between the Runner's credits and the stack.
const GRIP: (f32, f32) = (-3.25, 4.0);
/// How far up the middle of the grip is.
pub const GRIP_Y: f32 = -3.2;
/// How high the grip is held above the table.
pub const HELD: f32 = 0.4;
/// The Runner, and how large they are.
pub const RUNNER: Vec2 = Vec2::new(-6.16, -3.0);
pub const RUNNER_SIZE: f32 = 1.14;
/// Where their credits come out from behind them, and the middle of the number.
pub const CONSOLE: Vec2 = Vec2::new(-5.64, -2.70);
pub const CREDITS: Vec2 = Vec2::new(-5.35, -2.92);
/// The Corp, and where its credits come out.
pub const CORP: Vec2 = Vec2::new(6.41, 3.2);
pub const CORP_SIZE: f32 = 1.0;
pub const CORP_CONSOLE: Vec2 = Vec2::new(5.97, 3.51);
pub const CORP_CREDITS: Vec2 = Vec2::new(5.2, 3.3);
/// Across the Runner, while they are tagged.
pub const TAGGED: Vec2 = Vec2::new(-6.2, -3.24);
/// The clicks left, over what ends the turn.
pub const CLICKS: Vec2 = Vec2::new(7.0, 0.42);
/// What ends the turn.
pub const KEY: Vec2 = Vec2::new(6.24, PORT_Y);
/// Where a card is held up for everyone to see.
const SHOW: Vec2 = Vec2::new(0.0, -0.1);

/// The part of the table a card is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Hand,
    Rig,
    /// On another card: a trojan on its ice, or anything on a card in the rig.
    Hosted,
    Identity,
    Stolen,
    Heap,
    Ice,
    Root,
    /// One of the cards in HQ, from behind.
    Hq,
    Archives,
    Scored,
    /// Held up for everyone to see.
    Show,
}

/// One card's place.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Names the card for as long as it stays where it is.
    pub key: String,
    /// Which card it is, or `None` if it is face down.
    pub name: Option<Name>,
    pub zone: Zone,
    pub at: Vec2,
    /// How far above the table.
    pub height: f32,
    pub width: f32,
    /// Turned anticlockwise, in radians.
    pub turn: f32,
}

/// One server's strip of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub x: f32,
    pub width: f32,
}

/// Shares the middle of the Corp's side out between its servers. The first few
/// are installed without moving the others.
pub fn lanes(servers: usize) -> Vec<Lane> {
    let shown = servers.max(FEWEST) as f32;
    let width = ((SERVERS.1 - SERVERS.0) / shown).min(WIDEST);
    let across = width * shown;
    let left = (SERVERS_X - across / 2.0)
        .min(SERVERS.1 - across)
        .max(SERVERS.0);
    (0..servers)
        .map(|i| Lane {
            x: left + width * (i as f32 + 0.5),
            width,
        })
        .collect()
}

/// How wide ice is in a lane this wide.
pub fn ice_width(lane: Lane) -> f32 {
    (lane.width - 0.2).min(1.04)
}

/// How far from the player a piece of ice lies. The innermost is number 0.
pub fn ice_y(lane: Lane, number: usize, of: usize) -> f32 {
    const FIRST: f32 = 2.09;
    const LAST: f32 = 0.84;
    let height = ice_width(lane) * ICE;
    let room = (FIRST - LAST) / (of as f32 - 1.0).max(1.0);
    FIRST - (height + 0.09).min(room) * number as f32
}

/// The edge of a piece of ice that a run comes up against.
pub fn ice_front(lane: Lane, number: usize, of: usize) -> f32 {
    ice_y(lane, number, of) - ice_width(lane) * ICE / 2.0
}

/// Where the identity cards lie while decks are picked, and how wide they are.
pub const RUNNER_SEAT: Vec2 = Vec2::new(-5.39, -2.1);
pub const CORP_SEAT: Vec2 = Vec2::new(5.39, 2.1);
pub const SEAT: f32 = 2.34;
/// Whoever played last, large, while nothing is being played.
pub const LAST: Vec2 = Vec2::new(3.26, -0.15);

/// Where the two identities go when there is no game: only their portraits at
/// home and once it is over, when whoever `won` is larger, and the whole cards
/// where decks are picked. A Corp that is a surprise lies face down. The Runner
/// comes first.
pub fn seats(on: Screen, runner: Name, corp: Option<Name>, won: bool) -> Vec<Place> {
    let place = |key: &str, name, zone, at, width| Place {
        key: key.to_owned(),
        name,
        zone,
        at,
        height: 0.1,
        width,
        turn: 0.0,
    };
    let runner = Some(runner);
    match on {
        Screen::Home => {
            let at = Vec2::new(5.84, 2.28);
            let runner = place("runner at home", runner, Zone::Identity, LAST, 4.7);
            let corp = corp.map(|corp| place("corp at home", Some(corp), Zone::Identity, at, 1.66));
            std::iter::once(runner).chain(corp).collect()
        }
        Screen::Matchup => vec![
            place("runner's seat", runner, Zone::Rig, RUNNER_SEAT, SEAT),
            place("corp's seat", corp, Zone::Root, CORP_SEAT, SEAT),
        ],
        Screen::Result => {
            let (large, small) = if won { (3.2, 1.95) } else { (2.37, 2.65) };
            let (low, high) = (Vec2::new(4.35, -1.3), Vec2::new(5.3, 2.25));
            vec![
                place("runner at the end", runner, Zone::Identity, low, large),
                place("corp at the end", corp, Zone::Identity, high, small),
            ]
        }
        Screen::Game | Screen::Decks | Screen::Editor => Vec::new(),
    }
}

/// Where everything goes. `show` is a card being held up.
pub fn places(scene: &Scene, show: Option<Name>) -> Vec<Place> {
    let mut places = corp(&scene.board);
    let on_ice = hosted(&scene.rig, &places);
    places.extend(on_ice);
    let rig = rig(&scene.rig);
    places.extend(on_rig(&scene.rig, &rig));
    places.extend(rig);
    places.extend(hand(&scene.hand, Grip::of(scene)));
    places.push(Place {
        key: scene.identity_id.clone(),
        name: Some(scene.identity),
        zone: Zone::Identity,
        at: RUNNER,
        height: 0.1,
        width: RUNNER_SIZE,
        turn: 0.0,
    });
    places.extend(scene.stolen.iter().enumerate().map(|(i, &name)| Place {
        key: format!("stolen {i}"),
        name: Some(name),
        zone: Zone::Stolen,
        at: Vec2::new(-6.6 + beside(scene.stolen.len()) * i as f32, -1.2),
        height: 0.03 * i as f32,
        width: 0.56,
        turn: 0.0,
    }));
    let fresh = scene.heap.len().saturating_sub(3);
    places.extend(
        scene
            .heap
            .iter()
            .enumerate()
            .skip(fresh)
            .map(|(i, &name)| Place {
                key: format!("heap {i}"),
                name: Some(name),
                zone: Zone::Heap,
                at: HEAP,
                height: 0.015 * (i - fresh) as f32,
                width: PILE,
                turn: ((i * 37 % 11) as f32 - 5.0) * 0.018,
            }),
    );
    places.extend(show.map(|name| Place {
        key: format!("show {name}"),
        name: Some(name),
        zone: Zone::Show,
        at: SHOW,
        height: 4.4,
        width: 1.95,
        turn: 0.0,
    }));
    places
}

/// How far apart agendas lie, so that any number of them fit by a portrait.
fn beside(count: usize) -> f32 {
    (0.6 / (count as f32 - 1.0).max(1.0)).min(0.24)
}

/// How the player holds their cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// Laid out over the table, to decide whether to keep them.
    Laid,
    /// A fan at the player's edge of the table.
    Fan,
    /// Out of the way, while a run is on.
    Low,
}

impl Grip {
    pub fn of(scene: &Scene) -> Self {
        let asked = scene.prompt.as_ref().map(|prompt| prompt.kind.as_str());
        match asked {
            Some("Mulligan") => Self::Laid,
            Some("TrashFromHand") => Self::Fan,
            _ if scene.run.is_some() => Self::Low,
            _ => Self::Fan,
        }
    }
}

/// Trojans lie across the text of their ice, clear of its art and strength and of
/// its name, which runs down the right side.
fn hosted(cards: &[CardShown], on: &[Place]) -> Vec<Place> {
    on.iter()
        .filter(|place| place.zone == Zone::Ice)
        .flat_map(|ice| {
            let here = cards
                .iter()
                .filter(|card| card.host.as_ref() == Some(&ice.key));
            here.enumerate().map(|(i, card)| {
                let width = ice.width * 0.34;
                Place {
                    key: card.id.clone(),
                    name: Some(card.name),
                    zone: Zone::Hosted,
                    at: ice.at + Vec2::new(0.38 * ice.width - width / 2.0 - 0.26 * i as f32, 0.0),
                    height: ice.height + 0.05 + 0.02 * i as f32,
                    width,
                    turn: 0.0,
                }
            })
        })
        .collect()
}

/// What is on a card in the rig, installed there or not, lies across its foot,
/// clear of its name and art, and closer together the more there are.
fn on_rig(cards: &[CardShown], rig: &[Place]) -> Vec<Place> {
    let on = |place: &Place| cards.iter().find(|card| card.id == place.key);
    rig.iter()
        .filter_map(|host| Some((host, on(host)?)))
        .flat_map(|(host, card)| {
            let width = host.width * 0.42;
            let attached = cards
                .iter()
                .filter(|other| other.host.as_ref() == Some(&card.id));
            let on_it: Vec<&CardShown> = attached.chain(&card.hosted).collect();
            let count = on_it.len() as f32;
            let step = (0.94 * host.width - width) / (count - 1.0).max(2.0);
            on_it.into_iter().enumerate().map(move |(i, card)| {
                let off = (i as f32 - (count - 1.0) / 2.0) * step;
                Place {
                    key: card.id.clone(),
                    name: Some(card.name),
                    zone: Zone::Hosted,
                    at: host.at + Vec2::new(off, -0.38 * host.width),
                    height: host.height + 0.05 + 0.02 * i as f32,
                    width,
                    turn: 0.0,
                }
            })
        })
        .collect()
}

/// Cards by what they are, in the middle, each kind starting where the last ended. With
/// few cards they are large; they shrink to make room.
fn rig(cards: &[CardShown]) -> Vec<Place> {
    const GAP: f32 = 0.10;
    const BETWEEN_KINDS: f32 = 0.34;
    const ONE_ROW: usize = 6;
    let (resources, tools): (Vec<_>, Vec<_>) = cards
        .iter()
        .filter(|card| card.host.is_none())
        .partition(|card| card.kind == "Resource");
    let (hardware, programs): (Vec<_>, Vec<_>) =
        tools.into_iter().partition(|card| card.kind == "Hardware");
    // Resources have a row to themselves once there are too many for one row.
    let rows = if programs.len() + hardware.len() + resources.len() <= ONE_ROW {
        vec![vec![programs, hardware, resources]]
    } else {
        vec![vec![programs, hardware], vec![resources]]
    };
    let rows: Vec<Vec<Vec<&CardShown>>> = rows
        .into_iter()
        .map(|row| row.into_iter().filter(|kind| !kind.is_empty()).collect())
        .filter(|row: &Vec<_>| !row.is_empty())
        .collect();
    let widest: f32 = if rows.len() > 1 { 0.70 } else { 1.08 };
    rows.iter()
        .enumerate()
        .flat_map(|(r, row)| {
            let count = row.iter().map(Vec::len).sum::<usize>() as f32;
            let breaks = BETWEEN_KINDS * (row.len() - 1) as f32;
            let fits = (RIG.1 - RIG.0 - breaks) / count - GAP;
            let width = fits.min(widest);
            let y = match rows.len() {
                1 => RIG_Y,
                _ => RIG_Y + if r == 0 { 0.42 } else { -0.62 },
            };
            let across = (width + GAP) * count - GAP + breaks;
            let mut x = (RIG.0 + RIG.1 - across) / 2.0;
            let mut places = Vec::new();
            for kind in row {
                for card in kind {
                    places.push(Place {
                        key: card.id.clone(),
                        name: Some(card.name),
                        zone: Zone::Rig,
                        at: Vec2::new(x + width / 2.0, y),
                        height: 0.0,
                        width,
                        turn: 0.0,
                    });
                    x += width + GAP;
                }
                x += BETWEEN_KINDS;
            }
            places
        })
        .collect()
}

fn hand(cards: &[CardShown], grip: Grip) -> Vec<Place> {
    let places = match grip {
        Grip::Laid => laid(cards.len()),
        Grip::Fan => fan(cards.len(), GRIP_Y),
        Grip::Low => fan(cards.len(), GRIP_Y - 0.5),
    };
    cards
        .iter()
        .zip(places)
        .map(|(card, place)| Place {
            key: card.id.clone(),
            name: Some(card.name),
            ..place
        })
        .collect()
}

/// Side by side and large enough to read, over the middle of the table and clear
/// of the scores.
fn laid(count: usize) -> Vec<Place> {
    const GAP: f32 = 0.12;
    let step = (8.0 / count.max(1) as f32).min(1.48 + GAP);
    let middle = (count as f32 - 1.0) / 2.0;
    (0..count)
        .map(|i| Place {
            key: String::new(),
            name: None,
            zone: Zone::Hand,
            at: Vec2::new((i as f32 - middle) * step, -0.5),
            height: 2.6,
            width: step - GAP,
            turn: 0.0,
        })
        .collect()
}

/// A fan bends as much however many cards are in it, so that a large one does
/// not curl up. Each card lies clear above the one to its left.
pub fn fan(count: usize, y: f32) -> Vec<Place> {
    const WIDTH: f32 = 1.05;
    const ABOVE: f32 = 0.02;
    let gaps = (count as f32 - 1.0).max(1.0);
    let step = ((GRIP.1 - GRIP.0 - WIDTH) / gaps).min(0.92);
    // In the middle of the screen, for as long as there is room.
    let half = (step * (count as f32 - 1.0) + WIDTH) / 2.0;
    let centre = 0.0_f32.min(GRIP.1 - half).max(GRIP.0 + half);
    let bend = (count as f32 / 7.0).min(1.0);
    (0..count)
        .map(|i| {
            let off = (i as f32 - (count as f32 - 1.0) / 2.0) / (gaps / 2.0);
            Place {
                key: String::new(),
                name: None,
                zone: Zone::Hand,
                at: Vec2::new(
                    centre + off * step * gaps / 2.0,
                    y - 0.12 * bend * off * off,
                ),
                height: HELD + ABOVE * i as f32,
                width: WIDTH,
                turn: -0.07 * bend * off,
            }
        })
        .collect()
}

fn corp(board: &Board) -> Vec<Place> {
    let mut places = vec![Place {
        key: "corp".to_owned(),
        name: Some(board.identity),
        zone: Zone::Identity,
        at: CORP,
        height: 0.1,
        width: CORP_SIZE,
        turn: 0.0,
    }];
    // Between the servers and the Corp's identity, for as long as they are in force.
    places.extend(board.lasting.iter().enumerate().map(|(i, &name)| Place {
        key: format!("lasting {name}"),
        name: Some(name),
        zone: Zone::Scored,
        at: Vec2::new(5.2, 2.0 - 0.2 * i as f32),
        height: 0.03 * i as f32,
        width: 0.5,
        turn: 0.0,
    }));
    places.extend(board.scored.iter().enumerate().map(|(i, &name)| Place {
        key: format!("scored {i}"),
        name: Some(name),
        zone: Zone::Scored,
        at: Vec2::new(6.18 + beside(board.scored.len()) * i as f32, 1.3),
        height: 0.03 * i as f32,
        width: 0.56,
        turn: 0.0,
    }));
    for (server, lane) in board.servers.iter().zip(lanes(board.servers.len())) {
        places.extend(server.ice.iter().enumerate().map(|(i, piece)| Place {
            key: piece.id.clone(),
            name: piece.ice.as_ref().map(|ice| ice.name),
            zone: Zone::Ice,
            at: Vec2::new(lane.x, ice_y(lane, i, server.ice.len())),
            height: 0.012 * i as f32,
            width: ice_width(lane),
            turn: 0.0,
        }));
        let middle = (server.root.len() as f32 - 1.0) / 2.0;
        let step = ((lane.width - ROOT) / server.root.len().max(1) as f32).min(0.4);
        places.extend(server.root.iter().enumerate().map(|(i, card)| {
            // Upgrades in the root of a central server sit beside its cards.
            let aside = if server.remote { 0.0 } else { 0.32 };
            Place {
                key: card.id.clone(),
                name: card.name,
                zone: Zone::Root,
                at: Vec2::new(lane.x + aside + (i as f32 - middle) * step, ROOT_Y),
                height: 0.05 * i as f32,
                width: ROOT,
                turn: 0.0,
            }
        }));
        if server.name == "HQ" {
            // Fanned out, so that it can be seen how many there are.
            let step = (0.5 / (board.hand as f32 - 1.0).max(1.0)).min(0.11);
            places.extend((0..board.hand).map(|i| {
                let off = i as f32 - (board.hand as f32 - 1.0) / 2.0;
                Place {
                    key: format!("hq {i}"),
                    name: None,
                    zone: Zone::Hq,
                    at: Vec2::new(lane.x + off * step, ROOT_Y),
                    height: 0.008 * i as f32,
                    width: ROOT,
                    turn: -0.035 * off * (step / 0.11),
                }
            }));
        }
        if server.name == "Archives" {
            let (known, hidden) = &board.archives;
            let first = known.len().saturating_sub(3);
            // Side by side once there are cards of both kinds.
            let (left, right) = if known.is_empty() || *hidden == 0 {
                (0.0, 0.0)
            } else {
                (-0.26, 0.26)
            };
            places.extend((0..*hidden).map(|i| Place {
                key: format!("archives hidden {i}"),
                name: None,
                zone: Zone::Archives,
                at: Vec2::new(lane.x + left, ROOT_Y),
                height: 0.004 * i as f32,
                width: 0.7,
                turn: 0.05,
            }));
            places.extend(
                known
                    .iter()
                    .enumerate()
                    .skip(first)
                    .map(|(i, &name)| Place {
                        key: format!("archives {i}"),
                        name: Some(name),
                        zone: Zone::Archives,
                        at: Vec2::new(lane.x + right, ROOT_Y),
                        height: 0.015 * (i - first) as f32 + 0.1,
                        width: 0.7,
                        turn: ((i * 37 % 11) as f32 - 5.0) * 0.015,
                    }),
            );
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use icebreach_play::Session;

    use super::*;

    fn overlap(a: &Place, b: &Place, tall: f32) -> bool {
        let apart = (a.at - b.at).abs();
        apart.x < (a.width + b.width) / 2.0 - 0.001
            && apart.y < (a.width + b.width) / 2.0 * tall - 0.001
    }

    fn card(id: usize, kind: &'static str) -> CardShown {
        CardShown {
            id: id.to_string(),
            name: "cleaver",
            kind,
            cost: 0,
            credits: 0,
            virus: 0,
            power: 0,
            host: None,
            hosted: Vec::new(),
            strength: None,
            note: String::new(),
            style: "",
        }
    }

    /// The most the starter deck can have out at once: 5 programs, 2 pieces
    /// of hardware and 6 resources.
    #[test]
    fn installed_cards_never_cover_each_other() {
        for (programs, hardware, resources) in
            [(5, 2, 6), (1, 0, 0), (0, 0, 9), (3, 1, 0), (9, 4, 1)]
        {
            let kinds = [
                ("Program", programs),
                ("Hardware", hardware),
                ("Resource", resources),
            ];
            let cards: Vec<CardShown> = kinds
                .into_iter()
                .flat_map(|(kind, count)| std::iter::repeat_n(kind, count))
                .enumerate()
                .map(|(id, kind)| card(id, kind))
                .collect();
            let places = rig(&cards);
            assert_eq!(places.len(), cards.len());
            for (i, a) in places.iter().enumerate() {
                assert!(a.at.x - a.width / 2.0 >= RIG.0 - 0.001 && a.at.x + a.width / 2.0 <= RIG.1);
                assert!(
                    places[i + 1..].iter().all(|b| !overlap(a, b, CARD)),
                    "{places:?}"
                );
            }
        }
    }

    #[test]
    fn a_card_alone_is_larger_than_one_among_many() {
        let few = rig(&[card(0, "Program")]);
        let many: Vec<CardShown> = (0..12).map(|i| card(i, "Program")).collect();
        assert!(few[0].width > rig(&many)[0].width);
    }

    #[test]
    fn the_grip_stays_clear_of_the_stack() {
        for count in 1..20 {
            for place in fan(count, 0.0) {
                assert!(place.at.x - place.width / 2.0 >= GRIP.0 - 0.001, "{count}");
                assert!(place.at.x + place.width / 2.0 <= GRIP.1 + 0.001, "{count}");
            }
        }
        const { assert!(GRIP.1 < STACK.x - PILE / 2.0) };
    }

    #[test]
    fn an_opening_grip_lies_side_by_side() {
        for count in 1..10 {
            let places = laid(count);
            for (i, a) in places.iter().enumerate() {
                assert!(places[i + 1..].iter().all(|b| !overlap(a, b, CARD)));
            }
        }
    }

    #[test]
    fn agendas_by_a_portrait_always_fit() {
        for count in 1..=7 {
            let reach = beside(count) * (count as f32 - 1.0) + 0.28;
            assert!(6.18 + reach < 7.11, "scored: {count}");
            assert!(-6.6 + reach < RIG.0, "stolen: {count}");
        }
    }

    #[test]
    fn trojans_stay_on_their_ice() {
        let ice = Place {
            key: "ice".to_owned(),
            name: None,
            zone: Zone::Ice,
            at: Vec2::new(1.0, 2.0),
            height: 0.0,
            width: 1.6,
            turn: 0.0,
        };
        let trojan = |id| CardShown {
            host: Some("ice".to_owned()),
            ..card(id, "Program")
        };
        let cards = [trojan(0), card(1, "Program"), trojan(2)];
        let on_ice = hosted(&cards, std::slice::from_ref(&ice));
        assert_eq!(on_ice.len(), 2);
        for place in &on_ice {
            assert!((place.at.x - ice.at.x).abs() + place.width / 2.0 <= ice.width / 2.0 + 0.001);
            assert!(place.width * CARD <= ice.width * ICE);
        }
        assert_eq!(rig(&cards).len(), 1);
    }

    #[test]
    fn cards_taken_from_the_corp_stay_on_what_took_them() {
        for count in 1..8 {
            let cards = [
                card(0, "Program"),
                CardShown {
                    hosted: (2..count + 2).map(|id| card(id, "Ice")).collect(),
                    ..card(1, "Hardware")
                },
            ];
            let rig = rig(&cards);
            let host = &rig[1];
            let taken = on_rig(&cards, &rig);
            assert_eq!(taken.len(), count);
            for place in taken {
                let off = (place.at - host.at).abs();
                assert!(off.x + place.width / 2.0 <= host.width / 2.0);
                assert!(off.y + place.width * CARD / 2.0 <= host.width * CARD / 2.0);
            }
        }
    }

    #[test]
    fn hardware_can_go_on_an_icebreaker() {
        let cards = [
            card(0, "Program"),
            CardShown {
                host: Some("0".to_owned()),
                ..card(1, "Hardware")
            },
        ];
        let rig = rig(&cards);
        assert_eq!(rig.len(), 1);
        let on_it = on_rig(&cards, &rig);
        assert_eq!(on_it.len(), 1);
        assert_eq!(on_it[0].key, "1");
    }

    #[test]
    fn every_server_stays_on_the_corps_side() {
        for count in 3..12 {
            for (number, lane) in lanes(count).into_iter().enumerate() {
                assert!(
                    lane.x + lane.width / 2.0 <= SERVERS.1 + 0.001
                        && lane.x - lane.width / 2.0 >= SERVERS.0 - 0.001,
                    "{number} of {count}"
                );
                assert!((1..=6).all(|of| ice_front(lane, of - 1, of) > PORT_Y));
            }
        }
    }

    #[test]
    fn no_two_cards_share_a_name_through_a_whole_game() {
        let mut session = Session::new(3);
        for turn in 0..400 {
            let scene = session.scene();
            let mut keys: Vec<String> = places(&scene, None).into_iter().map(|p| p.key).collect();
            let count = keys.len();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), count);
            let Some(prompt) = scene.prompt else { break };
            session.choose(turn * 7 % prompt.options.len());
        }
    }
}
