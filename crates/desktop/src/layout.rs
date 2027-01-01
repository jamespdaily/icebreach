//! Where every card on the table goes. It knows nothing about drawing.
//!
//! Places are in table units, seen from above: x to the right, y away from the
//! player. The player always sits at the bottom, so each side has a layout of its
//! own. The Corp's needs more room below the net, for its servers.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use bevy::math::Vec2;
use icebreach_engine::{DecisionKind, ServerId, Side};
use icebreach_play::Landing;
use icebreach_play::show::{Board, CardShown, Name, Scene, ServerShown, Spot, is_ice};

use crate::game::Screen;

/// Height of an upright card for a width of 1.
pub const CARD: f32 = 1.397;
/// Height of a piece of ice, which lies sideways, for a width of 1.
pub const ICE: f32 = 1.0 / CARD;
/// How wide ice is that lies there as a card, while there is room.
pub const ICE_WIDEST: f32 = 1.04;
/// How wide a server is while there is room.
pub const WIDEST: f32 = 2.0;
/// The most room the Corp's own ice takes, as a line that says what it is.
pub const STRIP: Vec2 = Vec2::new(1.78, 0.407);
/// How much of that is its picture.
pub const STRIP_ART: f32 = 0.415;
/// How high the player's cards are held above the table.
pub const HELD: f32 = 0.4;
/// Where a card is held up for everyone to see.
const SHOW: Vec2 = Vec2::new(0.0, -0.1);
/// How wide it is there.
const SHOWN: f32 = 1.95;
/// How far from the middle that is while the words of a piece of ice are there.
const CLEAR_OF_ICE: f32 = 1.3;

/// Where one side's identity and numbers are.
pub struct Corner {
    /// The middle of the portrait.
    pub portrait: Vec2,
    /// Where the credits come out from behind it, and the middle of the number.
    pub console: Vec2,
    pub credits: Vec2,
    /// The first agenda this side has.
    agendas: Vec2,
}

/// The table as one side sees it.
pub struct Layout {
    pub you: Side,
    /// Where the net runs, and servers stand in it.
    pub net: f32,
    /// Which way a run goes from there: 1 is up, and -1 down.
    pub inwards: f32,
    /// Where the pictures of the Runner's and the Corp's place go: the middle and
    /// the height.
    pub runner_place: (f32, f32),
    pub corp_place: (f32, f32),
    /// Where the servers go.
    servers: (f32, f32),
    /// The innermost ice, and as far out as any goes.
    ice: (f32, f32),
    /// Where the cards in servers are, and how wide.
    pub root_y: f32,
    pub root: f32,
    /// The names of the servers.
    pub names: f32,
    /// Where the Runner's installed cards may go, how wide they are in one row and
    /// in two, and where those two are from the middle.
    rig: (f32, f32),
    rig_y: f32,
    rig_widest: (f32, f32),
    rig_rows: (f32, f32),
    pub stack: Vec2,
    pub heap: Vec2,
    /// How wide cards in the stack and heap are.
    pub pile: f32,
    /// How far the player's hand reaches, how far up its middle is, and how much
    /// lower it is held during a run.
    hand: (f32, f32),
    pub hand_y: f32,
    lower: f32,
    pub runner: Corner,
    pub corp: Corner,
    /// The first operation that stays in play.
    lasting: Vec2,
    /// What ends the turn or goes on, at the end of the net.
    pub key: Vec2,
    /// Where things to choose between begin that are about nothing on the table.
    pub lines: Vec2,
    /// Cards dropped nearer to the player than this go back to their hand.
    pub edge: f32,
    /// The part of the table where a card goes that has no one place there: the
    /// middle and the size.
    pub open: (Vec2, Vec2),
    /// The line saying what just happened, in pixels from the top: clear of the
    /// backs of the Runner's cards if those are up there.
    pub saying: f32,
    /// What a card held up says, in pixels from the top: under the key that
    /// ends the turn.
    pub words: f32,
    /// Ice that is being faced stands to the right of lanes this far to the left,
    /// and to the left of the others, and this high.
    pub hologram: (f32, f32),
    /// How high it stands where it would cover what both sides have.
    pub hologram_aside: f32,
    /// The goal of a lesson, in pixels from the right.
    pub goal: f32,
    /// The lower left corner of hints about servers and cards, on a side with only
    /// one place that nothing else needs.
    pub hints: Option<Vec2>,
    /// How a lesson went.
    pub outcome: Vec2,
}

/// How high the middle of the Runner's grip is for the Corp, and the number of
/// cards in it.
pub const GRIP_Y: f32 = 4.22;
pub const GRIP_COUNT_Y: f32 = 3.50;

impl Corner {
    /// The player's own, right under the net. What they look at and click on every
    /// turn is there.
    const fn near(net: f32) -> Self {
        Self::at(net - 0.74)
    }

    /// The opponent's, right over the net, so that both can be seen at a glance.
    const fn far(net: f32) -> Self {
        Self::at(net + 0.80)
    }

    /// Both are alike, and one is right over the other.
    const fn at(y: f32) -> Self {
        Self {
            portrait: Vec2::new(-6.4, y),
            console: Vec2::new(-5.88, y + 0.30),
            credits: Vec2::new(-5.59, y + 0.08),
            agendas: Vec2::new(-3.95, y + 0.10),
        }
    }
}

/// How wide a card in the player's hand is.
pub const HAND_WIDTH: f32 = 1.05;
/// How many core damage can be told apart where it leaves its marks.
pub const MOST_MARKS: usize = 5;
/// How large a portrait is.
pub const PORTRAIT: f32 = 1.14;

/// Where the Runner's cards, the Corp's and the net between them meet.
const RUNNERS_NET: f32 = -0.06;
const CORPS_NET: f32 = 1.244;

static RUNNERS: Layout = Layout {
    you: Side::Runner,
    net: RUNNERS_NET,
    inwards: 1.0,
    runner_place: (-2.178, 4.237),
    corp_place: (2.044, 4.504),
    servers: (-3.34, 6.85),
    ice: (2.09, 0.84),
    root_y: 3.10,
    root: 0.77,
    names: 0.28,
    // Right of what both sides have, and left of the keys.
    rig: (-3.3, 5.7),
    rig_y: -1.32,
    rig_widest: (1.08, 0.76),
    rig_rows: (0.58, -0.56),
    stack: Vec2::new(5.2, -3.41),
    heap: Vec2::new(6.15, -3.41),
    pile: 0.74,
    hand: (-4.4, 4.0),
    hand_y: -3.2,
    lower: 0.5,
    runner: Corner::near(RUNNERS_NET),
    corp: Corner::far(RUNNERS_NET),
    lasting: Vec2::new(-5.0, 1.95),
    key: Vec2::new(6.24, RUNNERS_NET - 0.08),
    lines: Vec2::new(-6.9, -2.2),
    edge: -2.5,
    open: (Vec2::new(-0.07, -1.42), Vec2::new(11.0, 2.08)),
    saying: 8.0,
    words: 616.0,
    hologram: (-0.8, 1.12),
    hologram_aside: 1.96,
    goal: 18.0,
    hints: None,
    // Right of the rig.
    outcome: Vec2::new(1.75, -0.5),
};

static CORPS: Layout = Layout {
    you: Side::Corp,
    net: CORPS_NET,
    inwards: -1.0,
    runner_place: (2.044, 4.237),
    corp_place: (-1.375, 5.25),
    servers: (-3.34, 5.9),
    ice: (-1.163, 0.615),
    root_y: -2.044,
    root: 0.785,
    names: 0.96,
    rig: (-3.3, 4.7),
    rig_y: 2.33,
    rig_widest: (0.86, 0.60),
    rig_rows: (0.45, -0.45),
    stack: Vec2::new(5.2, 2.70),
    heap: Vec2::new(6.1, 2.70),
    pile: 0.69,
    hand: (-4.6, 4.6),
    hand_y: -3.6,
    lower: 0.25,
    runner: Corner::far(CORPS_NET),
    corp: Corner::near(CORPS_NET),
    // Right of the player's hand.
    lasting: Vec2::new(6.4, -2.6),
    key: Vec2::new(6.24, CORPS_NET),
    lines: Vec2::new(-6.9, -0.9),
    edge: -2.95,
    open: (Vec2::new(-1.44, -0.92), Vec2::new(9.7, 3.44)),
    saying: 92.0,
    words: 443.0,
    hologram: (-0.9, -0.32),
    hologram_aside: -1.18,
    // Past the stack and the heap.
    goal: 336.0,
    // Under what there is to choose from.
    hints: Some(Vec2::new(-6.9, -3.9)),
    outcome: Vec2::new(-6.9, -1.55),
};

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
    /// The Corp's own ice, as a line that says what it is.
    Strip,
    Root,
    /// One of the cards in HQ or the grip, from behind, or what stands for HQ on
    /// the Corp's own side.
    Hq,
    Grip,
    Archives,
    Scored,
    /// Held up for everyone to see.
    Show,
}

impl Zone {
    /// Whether cards are installed here.
    pub fn is_installed(self) -> bool {
        matches!(self, Self::Rig | Self::Hosted | Self::Root) || self.is_ice()
    }

    pub fn is_ice(self) -> bool {
        matches!(self, Self::Ice | Self::Strip)
    }
}

/// One card's place.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Names the card for as long as it stays where it is.
    pub key: String,
    /// Which card it is, or `None` if it is face down.
    pub name: Option<Name>,
    /// Whether only the player knows, because it lies face down.
    pub hidden: bool,
    /// Whose card it is.
    pub side: Side,
    pub zone: Zone,
    pub at: Vec2,
    /// How far above the table.
    pub height: f32,
    pub width: f32,
    /// Turned anticlockwise, in radians.
    pub turn: f32,
}

impl Place {
    /// Whether nobody sees the face of what lies here.
    pub const fn is_unseen(&self) -> bool {
        self.name.is_none() || self.hidden
    }

    /// How much of the table it covers while it lies straight.
    pub fn size(&self) -> Vec2 {
        match self.zone {
            Zone::Ice => Vec2::new(self.width, self.width * ICE),
            Zone::Strip => Vec2::new(self.width, STRIP.y),
            _ => Vec2::new(self.width, self.width * CARD),
        }
    }
}

/// One server's strip of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub x: f32,
    pub width: f32,
}

impl Layout {
    /// The left end of the clicks left, under what the player has.
    pub fn clicks(&self) -> Vec2 {
        Vec2::new(-5.77, self.net - 1.46)
    }

    /// The right edge of what both sides have, with any agendas.
    pub fn beside_numbers(&self) -> f32 {
        self.runner.agendas.x + MOST_BESIDE + AGENDA / 2.0
    }

    /// The height of the names of servers, under their cards while the player's own
    /// lie over the middle of the table.
    pub fn names_for(&self, grip: Grip) -> f32 {
        match grip {
            Grip::Laid => self.root_y - self.root * CARD / 2.0 - 0.18,
            _ => self.names,
        }
    }

    /// The right end of the label that counts the player's hand, by its left end.
    pub fn hand_label(&self, scene: &Scene) -> Vec2 {
        let held = held(scene, self);
        let left = held.first().map_or(0.0, |card| card.at.x);
        let top = self.hand_at(Grip::of(scene)) + HAND_WIDTH * CARD / 2.0;
        Vec2::new(left - HAND_WIDTH / 2.0 - 0.12, top - 0.25)
    }

    /// How high the middle of the player's hand is.
    fn hand_at(&self, grip: Grip) -> f32 {
        match grip {
            Grip::Low => self.hand_y - self.lower,
            _ => self.hand_y,
        }
    }

    /// How large ice is in a lane this wide.
    pub fn ice_size(&self, lane: Lane) -> Vec2 {
        let room = lane.width - 0.2;
        match self.you {
            Side::Runner => Vec2::new(1.0, ICE) * room.min(ICE_WIDEST),
            Side::Corp => STRIP.with_x(room.min(STRIP.x)),
        }
    }

    /// The left end of the line saying what is wrong with the player: tags, core
    /// damage or bad publicity.
    pub fn troubles(&self) -> Vec2 {
        Vec2::new(-6.9, self.clicks().y - 0.38)
    }

    /// The lower edge of everything the player has.
    pub fn under_numbers(&self, scene: &Scene) -> f32 {
        if is_troubled(scene, self.you) {
            self.troubles().y - 0.16
        } else {
            self.clicks().y - 0.16
        }
    }

    /// The right end of a hint about the key that ends the turn, level with it.
    pub fn turn_hint(&self) -> Vec2 {
        self.key - Vec2::X * 1.1
    }

    /// The table as this side sees it.
    pub const fn of(side: Side) -> &'static Self {
        match side {
            Side::Runner => &RUNNERS,
            Side::Corp => &CORPS,
        }
    }

    /// The strip of one of this many servers. The first few are installed without
    /// moving the others. The Corp sees them the other way round, with room for
    /// one more after the last.
    pub fn lane(&self, number: usize, of: usize) -> Lane {
        let (left, right) = self.servers;
        match self.you {
            Side::Runner => {
                /// The middle of them, while there is room.
                const MIDDLE: f32 = 0.2;
                let shown = of.max(4) as f32;
                let width = ((right - left) / shown).min(WIDEST);
                let across = width * shown;
                // Where there is room beside the ice, only that has to stay clear.
                let blank = (width - self.ice_size(Lane { x: 0.0, width }).x) / 2.0;
                let first = (MIDDLE - across / 2.0).min(right - across);
                let first = first.max(left - blank);
                Lane {
                    x: first + width * (number as f32 + 0.5),
                    width,
                }
            }
            Side::Corp => {
                /// The same, with the room for one more.
                const MIDDLE: f32 = 1.02;
                let shown = (of + 1) as f32;
                let width = ((right - left) / shown).min(WIDEST);
                let across = width * shown;
                let last = (MIDDLE + across / 2.0).max(left + across).min(right);
                Lane {
                    x: last - width * (number as f32 + 0.5),
                    width,
                }
            }
        }
    }

    pub fn lanes(&self, servers: usize) -> Vec<Lane> {
        (0..servers)
            .map(|number| self.lane(number, servers))
            .collect()
    }

    /// The strip of a server, if there is one.
    pub fn lane_of(&self, board: &Board, server: ServerId) -> Option<Lane> {
        let servers = &board.servers;
        let number = servers.iter().position(|it| it.id == server)?;
        Some(self.lane(number, servers.len()))
    }

    /// Where a piece of ice lies. The innermost is number 0.
    pub fn ice_y(&self, lane: Lane, number: usize, of: usize) -> f32 {
        let (first, last) = self.ice;
        let gap = match self.you {
            Side::Runner => 0.09,
            Side::Corp => 0.037,
        };
        let room = (last - first).abs() / (of as f32 - 1.0).max(1.0);
        first - self.inwards * (self.ice_size(lane).y + gap).min(room) * number as f32
    }

    /// The edge of a piece of ice that a run comes up against.
    pub fn ice_front(&self, lane: Lane, number: usize, of: usize) -> f32 {
        self.ice_y(lane, number, of) - self.inwards * self.ice_size(lane).y / 2.0
    }

    /// Where a run ends in a server.
    pub fn end(&self) -> f32 {
        self.root_y - self.inwards * 0.1
    }

    /// Where the Runner can still turn back, past the last ice.
    pub fn door(&self) -> f32 {
        self.root_y - self.inwards * (self.root * CARD / 2.0 + 0.12)
    }

    /// The corner of the table that belongs to a side.
    pub const fn corner(&self, side: Side) -> &Corner {
        match side {
            Side::Runner => &self.runner,
            Side::Corp => &self.corp,
        }
    }

    /// Whether something is on the Runner's side of the net.
    pub fn is_the_runners(&self, at: Vec2) -> bool {
        (at.y - self.net) * self.inwards < 0.0
    }

    /// Where the player's cards are discarded to: the middle and the size.
    pub fn discards(&self, board: &Board) -> (Vec2, Vec2) {
        let (at, wide) = match self.you {
            Side::Runner => (self.heap, self.pile),
            Side::Corp => {
                let x = self
                    .lane_of(board, ServerId::Archives)
                    .map_or(0.0, |lane| lane.x);
                (Vec2::new(x, self.root_y), self.root)
            }
        };
        (at, Vec2::new(wide, wide * CARD))
    }

    /// Where a new card would lie at a server. It is sideways if it is ice.
    pub fn slot(&self, board: &Board, spot: &Spot) -> Slot {
        let servers = &board.servers;
        let number = spot.server.and_then(|server| {
            let mut servers = servers.iter();
            servers.position(|it| it.id == server)
        });
        let lane = self.lane(number.unwrap_or(servers.len()), servers.len());
        let server = number.map(|number| &servers[number]);
        if spot.ice {
            let count = server.map_or(0, |server| server.ice.len());
            return Slot {
                lane,
                at: Vec2::new(lane.x, self.ice_y(lane, count, count + 1)),
                size: self.ice_size(lane),
            };
        }
        Slot {
            lane,
            at: Vec2::new(lane.x, self.root_y),
            size: Vec2::new(self.root, self.root * CARD),
        }
    }

    /// Where the ice lies that has to make room for one more piece, while a card
    /// is held that can go here.
    pub fn aside(&self, board: &Board, landings: &[Landing]) -> HashMap<String, f32> {
        let servers = &board.servers;
        let mut aside = HashMap::new();
        for spot in landings.iter().filter_map(|landing| landing.at.as_ref()) {
            let here = |server: &ServerShown| spot.server == Some(server.id);
            let Some(number) = servers.iter().position(here).filter(|_| spot.ice) else {
                continue;
            };
            let (lane, ice) = (self.lane(number, servers.len()), &servers[number].ice);
            aside.extend(ice.iter().enumerate().map(|(i, piece)| {
                let y = self.ice_y(lane, i, ice.len() + 1);
                (piece.id.clone(), y)
            }));
        }
        aside
    }
}

/// Where a card can be put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub lane: Lane,
    pub at: Vec2,
    pub size: Vec2,
}

/// Where the identity cards lie while decks are picked, and how wide they are: the
/// player's, and their opponent's.
pub const YOUR_SEAT: Vec2 = Vec2::new(-5.39, -2.1);
pub const THEIR_SEAT: Vec2 = Vec2::new(5.39, 2.1);
pub const SEAT: f32 = 2.34;
/// Whoever the player was last, large, while nothing is being played.
pub const LAST: Vec2 = Vec2::new(3.26, -0.15);

/// Where the two identities go when there is no game: only their portraits at
/// home and once it is over, when whoever `won` is larger, and the whole cards
/// where decks are picked. A surprise lies face down. The player comes first.
pub fn seats(
    on: Screen,
    you: Side,
    identity: impl Fn(Side) -> Option<Name>,
    won: bool,
) -> Vec<Place> {
    let place = |side: Side, whole, at, width| Place {
        key: format!("{side:?} on {on:?}"),
        name: identity(side),
        hidden: false,
        side,
        zone: match (whole, side) {
            (false, _) => Zone::Identity,
            (true, Side::Runner) => Zone::Rig,
            (true, Side::Corp) => Zone::Root,
        },
        at,
        height: 0.1,
        width,
        turn: 0.0,
    };
    let they = you.opponent();
    match on {
        Screen::Home => {
            let them = place(they, false, Vec2::new(5.84, 2.28), 1.66);
            let them = Some(them).filter(|them| them.name.is_some());
            let player = place(you, false, LAST, 4.7);
            std::iter::once(player).chain(them).collect()
        }
        Screen::Matchup => vec![
            place(you, true, YOUR_SEAT, SEAT),
            place(they, true, THEIR_SEAT, SEAT),
        ],
        Screen::Result => {
            let (large, small) = if won { (3.2, 1.95) } else { (2.37, 2.65) };
            vec![
                place(you, false, Vec2::new(4.35, -1.3), large),
                place(they, false, Vec2::new(5.3, 2.25), small),
            ]
        }
        Screen::Game
        | Screen::Decks
        | Screen::Editor
        | Screen::Trial
        | Screen::Learn
        | Screen::Credits => Vec::new(),
    }
}

/// Where everything on the table goes.
pub fn places(scene: &Scene) -> Vec<Place> {
    let layout = Layout::of(scene.you);
    let mut places = corp(&scene.board, layout);
    let on_ice = hosted(&scene.rig, &places);
    places.extend(on_ice);
    let rig = rig(&scene.rig, layout);
    places.extend(on_rig(&scene.rig, &rig));
    places.extend(rig);
    places.extend(hand(scene, layout));
    if scene.you == Side::Corp {
        places.extend(grip(scene.grip));
    }
    places.push(Place {
        key: scene.identity_id.clone(),
        name: Some(scene.identity),
        hidden: false,
        side: Side::Runner,
        zone: Zone::Identity,
        at: layout.runner.portrait,
        height: 0.1,
        width: PORTRAIT,
        turn: 0.0,
    });
    places.extend(agendas(Side::Runner, &scene.stolen, layout));
    let fresh = scene.heap.len().saturating_sub(3);
    places.extend(
        scene
            .heap
            .iter()
            .enumerate()
            .skip(fresh)
            .map(|(i, &name)| Place {
                key: heap_key(i),
                name: Some(name),
                hidden: false,
                side: Side::Runner,
                zone: Zone::Heap,
                at: layout.heap,
                height: 0.015 * (i - fresh) as f32,
                width: layout.pile,
                turn: ((i * 37 % 11) as f32 - 5.0) * 0.018,
            }),
    );
    places
}

/// The place of a card that is held up, by the key it has on the table if it
/// lies there otherwise.
pub fn shown(scene: &Scene, name: Name, key: Option<&str>) -> Place {
    Place {
        key: key.map_or_else(|| format!("show {name}"), str::to_owned),
        name: Some(name),
        hidden: false,
        side: side_of(name),
        zone: Zone::Show,
        at: held_up(scene, Layout::of(scene.you)),
        height: 4.4,
        width: SHOWN,
        turn: if is_ice(name) { -FRAC_PI_2 } else { 0.0 },
    }
}

/// How far to each side a card that is held up reaches.
pub fn shown_to(name: Name) -> f32 {
    let across = if is_ice(name) { CARD } else { 1.0 };
    SHOWN * across / 2.0
}

/// Where a card is held up: in the middle, or over the Runner's half while the
/// Corp's has the words of the ice being faced.
fn held_up(scene: &Scene, layout: &Layout) -> Vec2 {
    let at_ice = scene.run.as_ref().is_some_and(|run| run.at_ice);
    if at_ice {
        Vec2::new(SHOW.x, -CLEAR_OF_ICE * layout.inwards)
    } else {
        SHOW
    }
}

/// Whose card this is.
fn side_of(name: Name) -> Side {
    icebreach_engine::cards::find(name).map_or(Side::Corp, |def| def.side)
}

/// The backs of the cards the Runner holds, over the edge of the table.
fn grip(count: usize) -> Vec<Place> {
    let step = (1.9 / (count as f32 - 1.0).max(1.0)).min(0.32);
    (0..count)
        .map(|i| {
            let off = i as f32 - (count as f32 - 1.0) / 2.0;
            Place {
                key: format!("grip {i}"),
                name: None,
                hidden: false,
                side: Side::Runner,
                zone: Zone::Grip,
                at: Vec2::new(off * step, GRIP_Y + 0.02 * off.abs()),
                height: 0.3 + 0.008 * i as f32,
                width: 0.78,
                turn: 0.05 * off * (step / 0.32),
            }
        })
        .collect()
}

/// How wide the agendas of each side are.
const AGENDA: f32 = 0.55;
/// How far the last can be from the first.
const MOST_BESIDE: f32 = 0.33;

/// How far apart agendas lie, so that any number of them fit between the numbers
/// of a side and the servers.
fn beside(count: usize) -> f32 {
    (MOST_BESIDE / (count as f32 - 1.0).max(1.0)).min(0.2)
}

/// The agendas of a side, fanned out by its points.
fn agendas(side: Side, names: &[Name], layout: &Layout) -> Vec<Place> {
    let middle = (names.len() as f32 - 1.0) / 2.0;
    let place = |(i, &name)| Place {
        key: agenda_key(side, i),
        name: Some(name),
        hidden: false,
        side: Side::Corp,
        zone: match side {
            Side::Runner => Zone::Stolen,
            Side::Corp => Zone::Scored,
        },
        at: layout.corner(side).agendas + Vec2::X * (beside(names.len()) * i as f32),
        height: 0.03 * i as f32,
        width: AGENDA,
        turn: 0.05 * (middle - i as f32).clamp(-1.0, 1.0),
    };
    names.iter().enumerate().map(place).collect()
}

/// Whether there is something wrong with a side that is told beside its numbers.
pub fn is_troubled(scene: &Scene, side: Side) -> bool {
    match side {
        Side::Runner => scene.tags + scene.core_damage > 0,
        Side::Corp => scene.board.bad_publicity > 0,
    }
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
        let asked = scene.prompt.as_ref().map(|prompt| prompt.kind);
        match asked {
            Some(DecisionKind::Mulligan) => Self::Laid,
            Some(DecisionKind::TrashFromHand) => Self::Fan,
            _ if scene.run.is_some() => Self::Low,
            _ => Self::Fan,
        }
    }
}

/// Trojans lie across the text of their ice, clear of its art and strength and of
/// its name, which runs down the right side.
fn hosted(cards: &[CardShown], on: &[Place]) -> Vec<Place> {
    on.iter()
        .filter(|place| place.zone.is_ice())
        .flat_map(|ice| {
            let here = cards
                .iter()
                .filter(|card| card.host.as_ref() == Some(&ice.key));
            let (width, first, step) = match ice.zone {
                // Over the picture, clear of the words.
                Zone::Strip => {
                    let first = (STRIP_ART - ice.width) / 2.0;
                    (STRIP.y / CARD * 0.94, first, 0.09)
                }
                _ => (ice.width * 0.34, 0.21 * ice.width, -0.26),
            };
            here.enumerate().map(move |(i, card)| Place {
                key: card.id.clone(),
                name: Some(card.name),
                hidden: false,
                side: side_of(card.name),
                zone: Zone::Hosted,
                at: ice.at + Vec2::X * (first + step * i as f32),
                height: ice.height + 0.05 + 0.02 * i as f32,
                width,
                turn: 0.0,
            })
        })
        .collect()
}

/// What is on a card in the rig, installed there or not.
fn on_top<'a>(cards: &'a [CardShown], card: &'a CardShown) -> impl Iterator<Item = &'a CardShown> {
    let attached = cards
        .iter()
        .filter(|other| other.host.as_ref() == Some(&card.id));
    attached.chain(&card.hosted)
}

/// What is on a card in the rig lies across its foot,
/// clear of its name and art, and closer together the more there are.
fn on_rig(cards: &[CardShown], rig: &[Place]) -> Vec<Place> {
    let on = |place: &Place| cards.iter().find(|card| card.id == place.key);
    rig.iter()
        .filter_map(|host| Some((host, on(host)?)))
        .flat_map(|(host, card)| {
            let width = host.width * 0.42;
            let on_it: Vec<&CardShown> = on_top(cards, card).collect();
            let count = on_it.len() as f32;
            let step = (0.94 * host.width - width) / (count - 1.0).max(2.0);
            on_it.into_iter().enumerate().map(move |(i, card)| {
                let off = (i as f32 - (count - 1.0) / 2.0) * step;
                Place {
                    key: card.id.clone(),
                    name: Some(card.name),
                    hidden: false,
                    side: side_of(card.name),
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

/// Which of the four kinds a card in the rig is: icebreakers, other programs,
/// hardware and resources.
fn kind_of(card: &CardShown) -> usize {
    match card.kind {
        "Icebreaker" => 0,
        "Hardware" => 2,
        "Resource" => 3,
        _ => 1,
    }
}

/// Cards of the same name that lie on top of each other, or one card.
type Copies<'a> = Vec<&'a CardShown>;

/// How much of a card can be seen beside the copy that lies on it, in cards:
/// more if there are counters to read.
fn peek(copies: &Copies) -> f32 {
    let counters = |card: &&CardShown| card.credits + card.virus + card.power > 0;
    if copies.iter().any(counters) {
        0.64
    } else {
        0.30
    }
}

/// How wide copies are, in cards.
fn copies_wide(copies: &Copies) -> f32 {
    1.0 + peek(copies) * (copies.len() - 1) as f32
}

/// The cards in the rig by kind, with copies together. One that something lies on
/// or is noted about stays apart.
fn sorted(cards: &[CardShown]) -> [Vec<Copies<'_>>; 4] {
    let mut kinds: [Vec<Copies>; 4] = Default::default();
    let plain = |card: &CardShown| card.note.is_empty() && on_top(cards, card).next().is_none();
    for card in cards.iter().filter(|card| card.host.is_none()) {
        let kind = &mut kinds[kind_of(card)];
        let same = kind
            .iter_mut()
            .find(|copies| copies[0].name == card.name && plain(copies[0]) && plain(card));
        match same {
            Some(copies) => copies.push(card),
            None => kind.push(vec![card]),
        }
    }
    kinds
}

/// Where the cards of one kind begin, and which kind that is.
struct Row {
    kind: usize,
    left: f32,
    y: f32,
}

/// Icebreakers and other programs, nearest to the servers, over hardware and
/// resources. Few cards, or those of only one of these rows, lie in one row. They
/// are large, and shrink to make room.
fn rows(kinds: &[Vec<Copies>; 4], layout: &Layout) -> (f32, Vec<Row>) {
    const BETWEEN_KINDS: f32 = 0.34;
    const ONE_ROW: usize = 6;
    let any = |row: &[usize]| row.iter().any(|&kind| !kinds[kind].is_empty());
    let few = kinds.iter().map(Vec::len).sum::<usize>() <= ONE_ROW;
    let one_row = few || !any(&[0, 1]) || !any(&[2, 3]);
    let (upper, lower) = layout.rig_rows;
    let (in_rows, widest): (&[(&[usize], f32)], f32) = if one_row {
        (&[(&[0, 1, 2, 3], 0.0)], layout.rig_widest.0)
    } else {
        (&[(&[0, 1], upper), (&[2, 3], lower)], layout.rig_widest.1)
    };
    let cards = |kind: usize| kinds[kind].iter().map(copies_wide).sum::<f32>();
    let gaps = |kind: usize| GAP * kinds[kind].len().saturating_sub(1) as f32;
    let breaks = |row: &[usize]| {
        let there = row.iter().filter(|&&kind| !kinds[kind].is_empty()).count();
        BETWEEN_KINDS * there.saturating_sub(1) as f32
    };

    let (left, right) = layout.rig;
    let room = right - left;
    let fits = |row: &[usize]| {
        let between = row.iter().map(|&kind| gaps(kind)).sum::<f32>() + breaks(row);
        (room - between) / row.iter().map(|&kind| cards(kind)).sum::<f32>().max(1.0)
    };
    let width = in_rows
        .iter()
        .map(|(row, _)| fits(row))
        .fold(widest, f32::min);
    let wide = |kind: usize| cards(kind) * width + gaps(kind);

    // What is below something else begins where that does, if there is room.
    let columns = [wide(0).max(wide(2)), wide(1).max(wide(3))];
    let second = columns[0] + BETWEEN_KINDS;
    let aligned = !one_row && any(&[0, 2]) && any(&[1, 3]) && second + columns[1] <= room;
    let mut rows = Vec::new();
    for (row, off) in in_rows {
        let whole = if aligned {
            second + columns[1]
        } else {
            row.iter().map(|&kind| wide(kind)).sum::<f32>() + breaks(row)
        };
        // In the middle of the screen, if it can be.
        let begins = (-whole / 2.0).min(right - whole).max(left);
        let mut x = begins;
        for (column, &kind) in row.iter().enumerate() {
            if kinds[kind].is_empty() {
                continue;
            }
            if aligned && column == 1 {
                x = begins + second;
            }
            let y = layout.rig_y + off;
            rows.push(Row { kind, left: x, y });
            x += wide(kind) + BETWEEN_KINDS;
        }
    }
    (width, rows)
}

/// Between two cards of a kind.
const GAP: f32 = 0.10;

fn rig(cards: &[CardShown], layout: &Layout) -> Vec<Place> {
    let kinds = sorted(cards);
    let (width, rows) = rows(&kinds, layout);
    let mut places = Vec::new();
    for row in rows {
        let mut x = row.left + width / 2.0;
        for copies in &kinds[row.kind] {
            for (under, card) in copies.iter().enumerate() {
                places.push(Place {
                    key: card.id.clone(),
                    name: Some(card.name),
                    hidden: false,
                    side: Side::Runner,
                    zone: Zone::Rig,
                    at: Vec2::new(x + peek(copies) * width * under as f32, row.y),
                    height: 0.02 * (copies.len() - 1 - under) as f32,
                    width,
                    turn: 0.0,
                });
            }
            x += copies_wide(copies) * width + GAP;
        }
    }
    places
}

/// How many places in the player's hand core damage has burnt out.
fn burnt_out(scene: &Scene) -> usize {
    if scene.you == Side::Runner && Grip::of(scene) != Grip::Laid {
        (scene.core_damage as usize).min(MOST_MARKS)
    } else {
        0
    }
}

/// Every place in the player's hand, with those that are burnt out at its end.
fn held(scene: &Scene, layout: &Layout) -> Vec<Place> {
    let count = scene.hand.len() + burnt_out(scene);
    match Grip::of(scene) {
        Grip::Laid => laid(count, layout.you),
        grip => layout.fan(count, layout.hand_at(grip)),
    }
}

/// The places in the Runner's hand that no card can have any more. They lie under
/// those that can.
pub fn burnt(scene: &Scene) -> Vec<Place> {
    if burnt_out(scene) == 0 {
        return Vec::new();
    }
    let layout = Layout::of(scene.you);
    let places = held(scene, layout).into_iter().skip(scene.hand.len());
    places
        .enumerate()
        .map(|(i, place)| Place {
            height: HELD - 0.02 * (i + 1) as f32,
            ..place
        })
        .collect()
}

fn hand(scene: &Scene, layout: &Layout) -> Vec<Place> {
    scene
        .hand
        .iter()
        .zip(held(scene, layout))
        .map(|(card, place)| Place {
            key: card.id.clone(),
            name: Some(card.name),
            ..place
        })
        .collect()
}

/// Side by side and large enough to read, between the portraits and what there is
/// to choose from.
fn laid(count: usize, side: Side) -> Vec<Place> {
    const GAP: f32 = 0.12;
    const MIDDLE: f32 = -0.75;
    let step = (6.7 / count.max(1) as f32).min(1.22 + GAP);
    let middle = (count as f32 - 1.0) / 2.0;
    (0..count)
        .map(|i| Place {
            key: String::new(),
            name: None,
            hidden: false,
            side,
            zone: Zone::Hand,
            at: Vec2::new(MIDDLE + (i as f32 - middle) * step, -0.35),
            height: 2.6,
            width: step - GAP,
            turn: 0.0,
        })
        .collect()
}

impl Layout {
    /// A fan bends as much however many cards are in it, so that a large one does
    /// not curl up. Each card lies clear above the one to its left.
    pub fn fan(&self, count: usize, y: f32) -> Vec<Place> {
        const WIDTH: f32 = HAND_WIDTH;
        const ABOVE: f32 = 0.02;
        let (left, right) = self.hand;
        let gaps = (count as f32 - 1.0).max(1.0);
        let step = ((right - left - WIDTH) / gaps).min(0.92);
        // In the middle of the screen, for as long as there is room.
        let half = (step * (count as f32 - 1.0) + WIDTH) / 2.0;
        let centre = 0.0_f32.min(right - half).max(left + half);
        let bend = (count as f32 / 7.0).min(1.0);
        (0..count)
            .map(|i| {
                let off = (i as f32 - (count as f32 - 1.0) / 2.0) / (gaps / 2.0);
                Place {
                    key: String::new(),
                    name: None,
                    hidden: false,
                    side: self.you,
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
}

/// What a card in the heap goes by.
pub fn heap_key(number: usize) -> String {
    format!("heap {number}")
}

/// What the card of an agenda in this side's score area goes by.
pub fn agenda_key(side: Side, number: usize) -> String {
    match side {
        Side::Runner => format!("stolen {number}"),
        Side::Corp => format!("scored {number}"),
    }
}

fn corp(board: &Board, layout: &Layout) -> Vec<Place> {
    let mut places = vec![Place {
        key: "corp".to_owned(),
        name: Some(board.identity),
        hidden: false,
        side: Side::Corp,
        zone: Zone::Identity,
        at: layout.corp.portrait,
        height: 0.1,
        width: PORTRAIT,
        turn: 0.0,
    }];
    // Between the servers and the Corp's identity, for as long as they are in force.
    places.extend(board.lasting.iter().enumerate().map(|(i, &name)| Place {
        key: format!("lasting {name}"),
        name: Some(name),
        hidden: false,
        side: Side::Corp,
        zone: Zone::Scored,
        at: layout.lasting - Vec2::Y * (0.2 * i as f32),
        height: 0.03 * i as f32,
        width: 0.5,
        turn: 0.0,
    }));
    places.extend(agendas(Side::Corp, &board.scored, layout));
    let (root, root_y) = (layout.root, layout.root_y);
    let lanes = layout.lanes(board.servers.len());
    for (server, lane) in board.servers.iter().zip(lanes) {
        places.extend(server.ice.iter().enumerate().map(|(i, piece)| Place {
            key: piece.id.clone(),
            name: piece.ice.as_ref().map(|ice| ice.name),
            hidden: piece.ice.is_some() && !piece.faceup,
            side: Side::Corp,
            zone: match layout.you {
                Side::Runner => Zone::Ice,
                Side::Corp => Zone::Strip,
            },
            at: Vec2::new(lane.x, layout.ice_y(lane, i, server.ice.len())),
            height: 0.012 * i as f32,
            width: layout.ice_size(lane).x,
            turn: 0.0,
        }));
        let middle = (server.root.len() as f32 - 1.0) / 2.0;
        let step = ((lane.width - root) / server.root.len().max(1) as f32).min(0.4);
        places.extend(server.root.iter().enumerate().map(|(i, card)| {
            // Upgrades in the root of a central server sit beside its cards.
            let aside = if server.id.is_remote() { 0.0 } else { 0.32 };
            Place {
                key: card.id.clone(),
                name: card.name,
                hidden: card.name.is_some() && !card.faceup,
                side: Side::Corp,
                zone: Zone::Root,
                at: Vec2::new(lane.x + aside + (i as f32 - middle) * step, root_y),
                height: 0.05 * i as f32,
                width: root,
                turn: 0.0,
            }
        }));
        if server.id == ServerId::Hq && layout.you == Side::Corp {
            // Its cards are in the player's hand.
            places.push(Place {
                key: "hq".to_owned(),
                name: Some(board.identity),
                hidden: false,
                side: Side::Corp,
                zone: Zone::Hq,
                at: Vec2::new(lane.x, root_y),
                height: 0.0,
                width: root,
                turn: 0.0,
            });
        } else if server.id == ServerId::Hq {
            // Fanned out, so that it can be seen how many there are.
            let step = (0.5 / (board.hand as f32 - 1.0).max(1.0)).min(0.11);
            places.extend((0..board.hand).map(|i| {
                let off = i as f32 - (board.hand as f32 - 1.0) / 2.0;
                Place {
                    key: format!("hq {i}"),
                    name: None,
                    hidden: false,
                    side: Side::Corp,
                    zone: Zone::Hq,
                    at: Vec2::new(lane.x + off * step, root_y),
                    height: 0.008 * i as f32,
                    width: root,
                    turn: -0.035 * off * (step / 0.11),
                }
            }));
        }
        if server.id == ServerId::Archives {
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
                name: board.facedown.get(i).copied(),
                hidden: i < board.facedown.len(),
                side: Side::Corp,
                zone: Zone::Archives,
                at: Vec2::new(lane.x + left, root_y),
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
                        hidden: false,
                        side: Side::Corp,
                        zone: Zone::Archives,
                        at: Vec2::new(lane.x + right, root_y),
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
    use icebreach_play::{Matchup, Session};

    use super::*;
    use crate::table::VIEW;

    const BOTH: [&Layout; 2] = [Layout::of(Side::Runner), Layout::of(Side::Corp)];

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
            credits: 0,
            virus: 0,
            power: 0,
            host: None,
            hosted: Vec::new(),
            strength: None,
            note: String::new(),
        }
    }

    /// One that no other is a copy of.
    fn named(id: usize, kind: &'static str) -> CardShown {
        CardShown {
            name: id.to_string().leak(),
            ..card(id, kind)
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
                .map(|(id, kind)| named(id, kind))
                .collect();
            for layout in BOTH {
                let places = rig(&cards, layout);
                assert_eq!(places.len(), cards.len());
                let (left, right) = layout.rig;
                for (i, a) in places.iter().enumerate() {
                    assert!(a.at.x - a.width / 2.0 >= left - 0.001);
                    assert!(a.at.x + a.width / 2.0 <= right + 0.001);
                    assert!(
                        places[i + 1..].iter().all(|b| !overlap(a, b, CARD)),
                        "{places:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn copies_lie_together_and_icebreakers_apart_from_other_programs() {
        let breaker = |id| card(id, "Icebreaker");
        let leech = |id| CardShown {
            name: "leech",
            ..card(id, "Program")
        };
        let cards = [breaker(0), leech(1), breaker(2), leech(3)];
        for layout in BOTH {
            let places = rig(&cards, layout);
            let at = |key: &str| {
                let found = places.iter().find(|place| place.key == key);
                found.expect("it is on the table")
            };
            for (over, under) in [("0", "2"), ("1", "3")] {
                assert!(overlap(at(over), at(under), CARD));
                assert!(at(over).height > at(under).height);
            }
            assert!(!overlap(at("2"), at("1"), CARD));
        }
        // A copy would hide what lies on a card or is said of it.
        let laden = CardShown {
            hosted: vec![card(5, "Event")],
            ..breaker(4)
        };
        let noted = CardShown {
            note: "HQ".to_owned(),
            ..breaker(6)
        };
        for apart in [laden, noted] {
            let places = rig(&[breaker(0), apart], BOTH[0]);
            assert!(!overlap(&places[0], &places[1], CARD));
        }
    }

    #[test]
    fn cards_only_shrink_where_there_is_no_room() {
        let layout = BOTH[0];
        let some = |kinds: &[(&'static str, usize)]| {
            let kinds = kinds.iter();
            let each = kinds.flat_map(|&(kind, count)| std::iter::repeat_n(kind, count));
            let cards = each.enumerate().map(|(id, kind)| named(id, kind));
            rig(&cards.collect::<Vec<_>>(), layout)
        };
        // No row is left empty.
        for only in [
            some(&[("Resource", 7)]),
            some(&[("Icebreaker", 3), ("Program", 4)]),
            some(&[("Hardware", 1), ("Resource", 6)]),
        ] {
            assert!(only.iter().all(|place| place.at.y == layout.rig_y));
            assert!(only[0].width > layout.rig_widest.1);
        }
        // Those in one row take no room from the other.
        let apart = some(&[("Icebreaker", 5), ("Resource", 8)]);
        assert_eq!(apart[0].width, layout.rig_widest.1);
        // Hardware begins where the icebreakers do, and resources where the other
        // programs do.
        let all = some(&[
            ("Icebreaker", 3),
            ("Program", 2),
            ("Hardware", 1),
            ("Resource", 3),
        ]);
        assert_eq!(all[0].at.x, all[5].at.x);
        assert_eq!(all[3].at.x, all[6].at.x);
    }

    #[test]
    fn a_card_alone_is_larger_than_one_among_many() {
        let many: Vec<CardShown> = (0..12).map(|i| named(i, "Program")).collect();
        for layout in BOTH {
            let few = rig(&many[..1], layout);
            assert!(few[0].width > rig(&many, layout)[0].width);
        }
    }

    #[test]
    fn the_players_hand_stays_clear_of_what_is_beside_it() {
        for layout in BOTH {
            let (left, right) = layout.hand;
            for count in 1..20 {
                for place in layout.fan(count, 0.0) {
                    assert!(place.at.x - place.width / 2.0 >= left - 0.001, "{count}");
                    assert!(place.at.x + place.width / 2.0 <= right + 0.001, "{count}");
                }
            }
        }
        let runner = Layout::of(Side::Runner);
        assert!(runner.hand.1 < runner.stack.x - runner.pile / 2.0);
    }

    #[test]
    fn core_damage_burns_places_out_of_the_hand() {
        let mut scene = Scene::empty(Side::Runner, None, None);
        scene.hand = (0..3).map(|i| named(i, "Program")).collect();
        let whole = hand(&scene, Layout::of(Side::Runner));
        assert!(burnt(&scene).is_empty());
        scene.core_damage = 2;
        let left = hand(&scene, Layout::of(Side::Runner));
        let gone = burnt(&scene);
        assert_eq!((left.len(), gone.len()), (3, 2));
        assert!(left[0].at.x < whole[0].at.x);
        for slot in &gone {
            assert!(slot.at.x > left[2].at.x && slot.height < left[2].height);
        }
        // The Corp's own hand is not the one that was hurt.
        scene.you = Side::Corp;
        assert!(burnt(&scene).is_empty());
    }

    #[test]
    fn an_opening_grip_lies_side_by_side() {
        for count in 1..10 {
            let places = laid(count, Side::Corp);
            for (i, a) in places.iter().enumerate() {
                assert!(places[i + 1..].iter().all(|b| !overlap(a, b, CARD)));
            }
        }
    }

    #[test]
    fn agendas_by_a_portrait_always_fit() {
        let (runners, corps) = (Layout::of(Side::Runner), Layout::of(Side::Corp));
        // The edge of the picture.
        let edge = VIEW.x / 2.0;
        for count in 1..=7 {
            let reach = beside(count) * (count as f32 - 1.0) + AGENDA / 2.0;
            for layout in [runners, corps] {
                for corner in [&layout.runner, &layout.corp] {
                    // Right of the credits, and left of cards that are played.
                    assert!(corner.agendas.x - AGENDA / 2.0 > corner.console.x + 1.59);
                    assert!(corner.agendas.x + reach < layout.rig.0, "{count}");
                    let ice = |of| layout.lane(if layout.inwards > 0.0 { 0 } else { of }, of);
                    for lane in (3..=8).map(ice) {
                        let left = lane.x - layout.ice_size(lane).x / 2.0;
                        assert!(corner.agendas.x + reach < left, "{count} at {left}");
                    }
                }
            }
        }
        assert!(corps.hand.1 < corps.lasting.x - 0.25);
        assert!(corps.lasting.x + 0.25 < edge);
        assert!(runners.lasting.x + 0.25 < runners.servers.0);
    }

    #[test]
    fn trojans_stay_on_their_ice() {
        let ice = Place {
            key: "ice".to_owned(),
            name: None,
            hidden: false,
            side: Side::Corp,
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
        assert_eq!(rig(&cards, BOTH[0]).len(), 1);
        let strip = Place {
            zone: Zone::Strip,
            ..ice
        };
        for place in hosted(&cards, std::slice::from_ref(&strip)) {
            assert!((place.at.x - strip.at.x).abs() + place.width / 2.0 <= strip.width / 2.0);
            assert!(place.width * CARD <= STRIP.y);
        }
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
            let rig = rig(&cards, BOTH[0]);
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
        let rig = rig(&cards, BOTH[0]);
        assert_eq!(rig.len(), 1);
        let on_it = on_rig(&cards, &rig);
        assert_eq!(on_it.len(), 1);
        assert_eq!(on_it[0].key, "1");
    }

    #[test]
    fn every_server_stays_on_the_corps_side() {
        for layout in BOTH {
            let (left, right) = layout.servers;
            // The Corp's have room for one more.
            let more = usize::from(layout.you == Side::Corp);
            for count in 3..12 {
                for number in 0..count + more {
                    let lane = layout.lane(number, count);
                    // Ice is the widest thing in one.
                    let half = layout.ice_size(lane).x / 2.0;
                    assert!(
                        lane.x + half <= right + 0.001 && lane.x - half >= left - 0.001,
                        "{number} of {count}"
                    );
                    let outside = |of| {
                        let front = layout.ice_front(lane, of - 1, of);
                        layout.is_the_runners(Vec2::new(lane.x, front))
                    };
                    assert!(!(1..=6).any(outside));
                }
            }
        }
    }

    #[test]
    fn a_new_card_lies_clear_of_the_ice_and_names_there_are() {
        for layout in BOTH {
            for count in 3..9 {
                let lane = layout.lane(0, count);
                for of in 1..=4 {
                    let last = layout.ice_front(lane, of - 1, of);
                    let name = (last - layout.names) * layout.inwards;
                    assert!(name > 0.12, "{:?}: {of} pieces reach {name}", layout.you);
                }
                let root = layout.root_y - layout.inwards * layout.root * CARD / 2.0;
                let innermost = layout.ice.0 + layout.inwards * layout.ice_size(lane).y / 2.0;
                assert!((root - innermost) * layout.inwards > 0.0);
            }
        }
    }

    #[test]
    fn no_two_cards_share_a_name_through_a_whole_game() {
        for you in [Side::Runner, Side::Corp] {
            let mut session = Session::simple(Matchup::STARTER.setup(3), you);
            for turn in 0..400 {
                let scene = session.scene();
                let places = places(&scene);
                let mut keys: Vec<String> = places.into_iter().map(|p| p.key).collect();
                let count = keys.len();
                keys.sort();
                keys.dedup();
                assert_eq!(keys.len(), count);
                let Some(prompt) = scene.prompt else { break };
                session.choose(turn * 7 % prompt.options.len());
            }
        }
    }
}
