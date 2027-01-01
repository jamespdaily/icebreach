//! Words and numbers over the table, and the lists of choices that are not
//! made on the table itself.

use bevy::prelude::*;
use bevy::text::LineHeight;
use icebreach_engine::{DamageKind, DecisionKind, ServerId, Side, cards};
use icebreach_play::show::{BeatKind, Board, CardShown, Name, Scene, ServerShown, Unit, title};
use icebreach_play::text::{self, count, damage, numbers_line, type_line};

use crate::cards::{Card, CardArt, Glide, Hovered};
use crate::choices::{self, Face, Pen, column};
use crate::console;
use crate::counters::Control;
use crate::drag::{Dragging, Raised};
use crate::game::{Happened, Playback, Screen, Table};
use crate::layout::{
    CARD, GRIP_COUNT_Y, Grip, Place, STRIP, STRIP_ART, Zone, agenda_key, is_troubled, shown_to,
};
use crate::lesson;
use crate::likes::Stats;
use crate::result;
use crate::shafts::ServerPad;
use crate::table::{CAMERA, TEAL, VIEW, at};
use crate::theme::Theme;
use crate::why_not::Refused;
use crate::words::{Look, Piece, text_of};

/// The screen height everything is sized for.
pub const HEIGHT: f32 = 1080.0;
/// All of it, where the window is not wider or taller than the table.
pub const SCREEN: Vec2 = Vec2::new(1920.0, HEIGHT);
/// How many pixels of that screen one step on the table takes.
pub const PIXELS: f32 = HEIGHT / VIEW.y;
pub const INK: Color = Color::srgb(0.93, 0.96, 1.0);
pub const SOFT: Color = Color::srgb(0.72, 0.86, 0.95);
pub const PINK: Color = Color::srgb(1.0, 0.36, 0.62);
pub const LIME: Color = Color::srgb(0.84, 1.0, 0.30);
pub const RED: Color = Color::srgb(1.0, 0.27, 0.22);
/// The colour of a printed virus counter.
const VIRUS: Color = Color::srgb(1.0, 0.55, 0.22);
const POWER: Color = Color::srgb(0.45, 0.85, 1.0);
/// Something that is bad for whoever has it.
pub const WARNING: Color = Color::srgb(1.0, 0.72, 0.2);
/// Of the sign for being liked.
const HEART: Color = Color::srgb(1.0, 0.45, 0.58);
pub const PANEL: Color = Color::srgba(0.015, 0.02, 0.045, 0.90);

/// Every size that words are written in, so that the same kind of thing always
/// looks the same.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// What the game is called.
    Name,
    /// How much damage is done.
    Blow,
    /// Across the whole screen.
    Headline,
    /// The credits someone has.
    Purse,
    Title,
    /// Any other number of something.
    Figure,
    /// On keys, and what is happening.
    Strong,
    Words,
    /// The names of small things.
    Label,
    /// Labels and details.
    Small,
}

impl Size {
    pub fn px(self) -> f32 {
        match self {
            Self::Name => 112.0,
            Self::Blow => 190.0,
            Self::Headline => 72.0,
            Self::Purse => 42.0,
            Self::Title => 32.0,
            Self::Figure => 26.0,
            Self::Strong => 22.0,
            Self::Words => 20.0,
            Self::Label => 17.0,
            Self::Small => 16.0,
        }
    }

    fn bold(self) -> bool {
        !matches!(self, Self::Words | Self::Small)
    }
}

#[derive(Resource)]
pub struct Letters {
    normal: Handle<Font>,
    bold: Handle<Font>,
    pub credit: Handle<Image>,
    pub click: Handle<Image>,
    pub memory: Handle<Image>,
    pub agenda: Handle<Image>,
    advancement: Handle<Image>,
    virus: Handle<Image>,
    hq: Handle<Image>,
    rd: Handle<Image>,
    archives: Handle<Image>,
    subroutine: Handle<Image>,
    trash: Handle<Image>,
    recurring: Handle<Image>,
    link: Handle<Image>,
    like: Handle<Image>,
    favourite: Handle<Image>,
    comment: Handle<Image>,
    tournament: Handle<Image>,
}

impl FromWorld for Letters {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let symbol = |name: &str| assets.load(format!("symbols/{name}.png"));
        Self {
            normal: assets.load("fonts/Inter-SemiBold.otf"),
            bold: assets.load("fonts/Inter-Bold.otf"),
            credit: symbol("credit"),
            click: symbol("click"),
            memory: symbol("mu"),
            agenda: symbol("agenda"),
            advancement: symbol("advancement"),
            virus: symbol("virus"),
            hq: symbol("hq"),
            rd: symbol("rd"),
            archives: symbol("archives"),
            subroutine: symbol("subroutine"),
            trash: symbol("trash_ability"),
            recurring: symbol("recurring"),
            link: symbol("link"),
            like: symbol("like"),
            favourite: symbol("favourite"),
            comment: symbol("comment"),
            tournament: symbol("tournament"),
        }
    }
}

impl Letters {
    pub fn text(&self, words: &str, size: Size, colour: Color) -> impl Bundle + use<> {
        self.print(
            words,
            if size.bold() {
                &self.bold
            } else {
                &self.normal
            },
            size,
            colour,
        )
    }

    fn print(
        &self,
        words: &str,
        font: &Handle<Font>,
        size: Size,
        colour: Color,
    ) -> impl Bundle + use<> {
        (
            Text::new(words),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(size.px()),
                ..default()
            },
            TextColor(colour),
            // Whatever is behind it changes all the time.
            TextShadow {
                offset: Vec2::splat(1.5),
                color: Color::srgba(0.0, 0.0, 0.05, 0.8),
            },
            Pickable::IGNORE,
        )
    }

    /// More words for a text that was made with [`Letters::text`].
    pub fn span(&self, words: &str, size: Size, colour: Color) -> impl Bundle + use<> {
        (
            TextSpan::new(words),
            TextFont {
                font: self.normal.clone().into(),
                font_size: FontSize::Px(size.px()),
                ..default()
            },
            TextColor(colour),
            Pickable::IGNORE,
        )
    }

    pub fn symbol(&self, image: &Handle<Image>, size: f32, colour: Color) -> impl Bundle + use<> {
        (
            ImageNode {
                color: colour,
                ..ImageNode::new(image.clone())
            },
            Node {
                width: px(size),
                height: px(size),
                ..default()
            },
            Pickable::IGNORE,
        )
    }

    /// Part of what a card says.
    fn piece(&self, word: &mut ChildSpawnerCommands, piece: &Piece) {
        const SIZE: Size = Size::Words;
        match piece {
            Piece::Letters { text, look } => {
                let (font, colour) = match look {
                    Look::Plain => (&self.normal, INK),
                    Look::Strong => (&self.bold, LIME),
                    Look::Aside => (&self.normal, SOFT),
                };
                word.spawn(self.print(text, font, SIZE, colour));
            }
            Piece::Symbol(symbol) => {
                let image = match symbol.as_str() {
                    "mu" => &self.memory,
                    "subroutine" => &self.subroutine,
                    "trash" => &self.trash,
                    "recurring-credit" => &self.recurring,
                    "link" => &self.link,
                    "click" => &self.click,
                    "virus" => &self.virus,
                    _ => &self.credit,
                };
                word.spawn(self.symbol(image, SIZE.px(), INK));
            }
        }
    }

    /// The arrow that begins every subroutine.
    pub fn subroutine(&self) -> impl Bundle + use<> {
        self.symbol(&self.subroutine, 23.0, INK)
    }

    /// That a deck was played in a tournament and how many people like it, if
    /// so, before other small words.
    pub fn liked(&self, row: &mut ChildSpawnerCommands, stats: Stats) {
        if stats.tournament {
            row.spawn(self.symbol(&self.tournament, 17.0, WARNING));
        }
        if stats.likes > 0 {
            self.counted(row, (&self.like, HEART), stats.likes);
        }
    }

    /// All that people made of a deck.
    pub fn made_of(&self, row: &mut ChildSpawnerCommands, stats: Stats) {
        for (image, colour, count) in [
            (&self.like, HEART, stats.likes),
            (&self.favourite, SOFT, stats.favourites),
            (&self.comment, SOFT, stats.comments),
        ] {
            self.counted(row, (image, colour), count);
        }
        if stats.tournament {
            row.spawn(self.symbol(&self.tournament, 18.0, WARNING));
            row.spawn(self.text("Tournament deck", Size::Small, WARNING));
        }
    }

    fn counted(
        &self,
        row: &mut ChildSpawnerCommands,
        (image, colour): (&Handle<Image>, Color),
        count: u32,
    ) {
        row.spawn(self.symbol(image, 16.0, colour));
        let count = self.text(&count.to_string(), Size::Small, INK);
        let after = Node {
            margin: UiRect::right(px(5)),
            ..default()
        };
        row.spawn((count, after));
    }

    /// What something costs, after its name.
    pub fn costs(
        &self,
        row: &mut ChildSpawnerCommands,
        costs: &[(u32, Unit)],
        size: Size,
        colour: Color,
    ) {
        for (count, unit) in costs.iter().filter(|(count, _)| *count > 0) {
            row.spawn(self.text(&count.to_string(), size, colour));
            self.unit(row, *unit, size.px() * 0.9, colour);
        }
    }

    /// The name of a pile of cards, and how many are in it.
    fn pile(
        &self,
        row: &mut ChildSpawnerCommands,
        symbol: Option<&Handle<Image>>,
        name: &str,
        count: Option<usize>,
    ) {
        if let Some(symbol) = symbol {
            row.spawn(self.symbol(symbol, 20.0, SOFT));
        }
        row.spawn(self.text(name, Size::Words, SOFT));
        if let Some(count) = count {
            row.spawn(self.text(&count.to_string(), Size::Strong, INK));
        }
    }

    /// What a price is counted in, after the number.
    fn unit(&self, row: &mut ChildSpawnerCommands, unit: Unit, size: f32, colour: Color) {
        let symbol = match unit {
            Unit::Credit => &self.credit,
            Unit::Click => &self.click,
            Unit::Virus => &self.virus,
            // The game has no symbol for these.
            Unit::Power => {
                row.spawn(self.text("power", Size::Small, colour));
                return;
            }
        };
        row.spawn(self.symbol(symbol, size, colour));
    }
}

/// Drawn again whenever the table changes.
#[derive(Component)]
pub struct Redrawn;

/// Keeps a label over a point of the table.
#[derive(Component)]
pub struct Pin(pub Vec3);

/// The text of the card being pointed at.
#[derive(Component)]
pub struct Closer;

/// What a server would cost to run on, while it is pointed at.
#[derive(Component)]
pub struct Forecast;

/// Sizes everything to the window.
pub fn fit(window: Single<&Window>, mut scale: ResMut<UiScale>) {
    let wide = HEIGHT * VIEW.x / VIEW.y;
    let to = (window.height() / HEIGHT)
        .min(window.width() / wide)
        .max(0.3);
    if (scale.0 - to).abs() > 0.001 {
        scale.0 = to;
    }
}

pub fn pin(
    camera: Single<(&Camera, &GlobalTransform)>,
    scale: Res<UiScale>,
    mut pins: Query<(&Pin, &mut Node)>,
) {
    let (camera, place) = *camera;
    for (pin, mut node) in &mut pins {
        let Ok(spot) = camera.world_to_viewport(place, pin.0) else {
            continue;
        };
        let (left, top) = (px(spot.x / scale.0), px(spot.y / scale.0));
        if node.left != left || node.top != top {
            node.left = left;
            node.top = top;
        }
    }
}

/// Keeps something where it would be on a screen of that size, however the
/// window is shaped: this far from its left and top edges.
pub fn kept_at(left: f32, top: f32) -> Pin {
    let (x, y) = (left / PIXELS - VIEW.x / 2.0, VIEW.y / 2.0 - top / PIXELS);
    Pin(at(x, y, 0.0))
}

/// A line across the middle of the screen, this far from its top.
fn across(top: f32) -> impl Bundle {
    (
        kept_at(0.0, top),
        Node {
            position_type: PositionType::Absolute,
            width: px(SCREEN.x),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn pinned(spot: Vec3) -> impl Bundle {
    (Redrawn, pinned_at(spot))
}

/// A row of things centred on a point of the table.
pub fn pinned_at(spot: Vec3) -> impl Bundle {
    (
        Pin(spot),
        Node {
            position_type: PositionType::Absolute,
            align_items: AlignItems::Center,
            column_gap: px(6),
            padding: UiRect::axes(px(9), px(3)),
            border_radius: BorderRadius::all(px(7)),
            ..default()
        },
        UiTransform::from_translation(Val2::percent(-50.0, -50.0)),
        Pickable::IGNORE,
    )
}

pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    art: Res<CardArt>,
    mut faces: ResMut<Assets<Face>>,
    old: Query<Entity, With<Redrawn>>,
    pads: Query<(&ServerPad, &Hovered)>,
    mut before: Local<(bool, Option<ServerId>)>,
) {
    let busy = playback.busy();
    let pointed = pads.iter().find(|(_, hovered)| hovered.0);
    let pointed = pointed.map(|(pad, _)| pad.0);
    let now = (busy, pointed);
    let lobby = table.on != Screen::Game;
    if !table.is_changed() && !theme.is_changed() && (lobby || *before == now) {
        return;
    }
    *before = now;
    let pointed = now.1;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if lobby {
        return;
    }
    let scene = &table.scene;
    let l = &*letters;
    servers(&mut commands, &table, l, pointed);
    piles(&mut commands, &table, l);
    on_cards(&mut commands, &table, l);
    if scene.you == Side::Corp {
        own_ice(&mut commands, &table, l);
    }
    if !table.caption.is_empty() && (busy || scene.run.is_none()) {
        commands.spawn((
            Redrawn,
            Caption,
            across(table.layout().saying),
            children![(
                backed(),
                children![l.text(&table.caption, Size::Strong, INK)]
            )],
        ));
        if busy && !scene.yours() {
            commands.spawn((
                Redrawn,
                Caption,
                kept_at(0.0, table.layout().words),
                Node {
                    position_type: PositionType::Absolute,
                    width: px(SCREEN.x - 24.0),
                    justify_content: JustifyContent::End,
                    ..default()
                },
                Pickable::IGNORE,
                children![(
                    backed(),
                    children![l.text("Space to skip ahead", Size::Small, SOFT)]
                )],
            ));
        }
    }
    let theme = *theme;
    let mut pen = Pen {
        letters: l,
        theme,
        faces: &mut faces,
    };
    choices::ice(&mut commands, &table, busy, &art, &pen);
    console::draw(&mut commands, &table, busy, &mut pen);
    let over = !busy && (scene.ending.is_some() || table.outcome().is_some());
    if let Some(taking) = table.taking() {
        lesson::guide(&mut commands, &table, taking, busy, &mut pen);
    }
    match table.taking() {
        _ if !over => choices::draw(&mut commands, &table, busy, &mut pen),
        Some(taken) => lesson::go_on(&mut commands, &table, taken, &mut pen),
        None => result::way_back(&mut commands, &mut pen),
    }
}

/// The name of every server, and how many cards are in it if that is known.
fn servers(commands: &mut Commands, table: &Table, l: &Letters, pointed: Option<ServerId>) {
    let board = &table.scene.board;
    let layout = table.layout();
    let strips = layout.lanes(board.servers.len());
    let names = layout.names_for(Grip::of(&table.scene));
    for (server, lane) in board.servers.iter().zip(&strips) {
        let here = pointed == Some(server.id);
        let behind = |name| lane.x.abs() < shown_to(name) + 0.725;
        let covered = table.show.is_some_and(behind);
        // Whether to run on it is written there instead.
        let runs = table.you() == Side::Runner && table.about_server(server.id).is_some();
        let asked = here && runs;
        if covered || asked {
            continue;
        }
        let central = match server.id {
            ServerId::Hq => Some(&l.hq),
            ServerId::Rd => Some(&l.rd),
            ServerId::Archives => Some(&l.archives),
            ServerId::Remote(_) => None,
        };
        let cards = cards_in(board, server.id);
        commands
            .spawn((pinned(at(lane.x, names, 0.0)), plate()))
            .with_children(|row| {
                l.pile(row, central, &text::server(server.id), cards);
                if table.you() == Side::Corp && server.id == ServerId::Hq {
                    hand_limit(row, board.hand, table.scene.maximum_hand_size, l);
                }
                if board.mark == Some(server.id) {
                    row.spawn(l.text("your mark", Size::Small, LIME));
                }
            });
    }
}

/// How many cards the player may keep at the end of their turn, standing out while
/// they hold more.
fn hand_limit(row: &mut ChildSpawnerCommands, held: usize, limit: i32, l: &Letters) {
    let over = i32::try_from(held).is_ok_and(|held| held > limit);
    let colour = if over { WARNING } else { SOFT };
    let limit = format!("max {limit}");
    row.spawn(l.text(&limit, Size::Small, colour));
}

/// How many cards are in a central server, not counting its root.
fn cards_in(board: &Board, server: ServerId) -> Option<usize> {
    match server {
        ServerId::Hq => Some(board.hand),
        ServerId::Rd => Some(board.deck),
        ServerId::Archives => Some(board.archives.0.len() + board.archives.1),
        ServerId::Remote(_) => None,
    }
}

/// Dark behind words that lie on the scene, which can be bright.
pub fn plate() -> impl Bundle {
    BackgroundColor(PANEL.with_alpha(0.86))
}

/// A box of its own for words that are not on anything else.
pub fn backed() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(14), px(5)),
            border_radius: BorderRadius::all(px(7)),
            ..default()
        },
        plate(),
        Pickable::IGNORE,
    )
}

/// What lies on an installed card, by the key of that.
#[derive(Component)]
pub struct OnCard(String);

/// Hides what lies on installed cards where a card raised from the hand, or held
/// up for everyone to see, covers them, and until the card itself has come down.
pub fn cover(
    raised: Res<Raised>,
    cards: Query<(&Card, &Transform, &Glide)>,
    mut chips: Query<(&mut Pin, &OnCard, Has<OnIce>, &mut Visibility)>,
) {
    let up = |card: &Card, glide: &Glide| card.place.zone == Zone::Show || glide.is_flying();
    let flying = cards.iter().filter(|(card, _, glide)| up(card, glide));
    let flying: Vec<_> = flying.map(|(card, ..)| card.place.key.as_str()).collect();
    let above = cards.iter().filter(|(card, ..)| {
        card.place.zone == Zone::Show || raised.0.as_ref() == Some(&card.place.key)
    });
    let above = above.map(|(_, place, _)| {
        // Ice is held up sideways.
        let across = place.rotation * Vec3::X * place.scale.x;
        let along = place.rotation * Vec3::Z * place.scale.z * CARD;
        (place.translation, (across.abs() + along.abs()).xz())
    });
    let above: Vec<_> = above.collect();
    let covers = |spot, wide| {
        let mut above = above.iter();
        above.any(|(middle, size)| hides(*middle, *size + wide, spot))
    };
    for (mut pin, on, on_ice, mut seen) in &mut chips {
        if on_ice {
            let mut cards = cards.iter();
            let Some((_, ice, _)) = cards.find(|(card, ..)| card.place.key == on.0) else {
                continue;
            };
            pin.0 = ice.translation;
        }
        // Not half of a line of words.
        let wide = if on_ice { STRIP - 0.2 } else { Vec2::ZERO };
        seen.set_if_neq(if covers(pin.0, wide) || flying.contains(&on.0.as_str()) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

/// Whether a card of this size, held flat above the table, hides a count lying
/// at this spot from the camera.
fn hides(middle: Vec3, size: Vec2, spot: Vec3) -> bool {
    // What is nearer to the camera looks larger, and further from the middle.
    let nearer = |height: f32| CAMERA / (CAMERA - height);
    let away = spot.xz() * nearer(spot.y) - middle.xz() * nearer(middle.y);
    // A little of the count would stick out from under the edge.
    let reach = size / 2.0 * nearer(middle.y) + Vec2::new(0.2, 0.1);
    away.abs().cmplt(reach).all()
}

/// Whether nothing is held up in front of this server: a card for everyone to see,
/// or the picture of the ice being faced.
fn in_sight(table: &Table, server: &ServerShown) -> bool {
    let facing = table.scene.run.as_ref().filter(|run| run.at_ice);
    table.show.is_none() && facing.is_none_or(|run| run.server == server.id)
}

/// What is lying on installed cards, over their art so that no printed number
/// is covered.
fn on_cards(commands: &mut Commands, table: &Table, l: &Letters) {
    let scene = &table.scene;
    let servers = || {
        let servers = scene.board.servers.iter();
        servers.filter(|server| in_sight(table, server))
    };
    // Everything about the Corp's own ice is written on it.
    let ice = || {
        let theirs = scene.you == Side::Runner;
        servers()
            .flat_map(|server| &server.ice)
            .filter(move |_| theirs)
    };
    let roots = servers().flat_map(|server| &server.root);
    let roots = roots.map(|card| {
        (
            &card.id,
            card.credits,
            match card.requirement {
                // The player knows it is an agenda.
                Some(needed) => format!("{}/{needed}", card.advancement),
                None => counted(card.advancement),
            },
            card.virus,
            card.power,
            match card.bad_publicity {
                0 => String::new(),
                left => format!("{left} bad publicity"),
            },
        )
    });
    let on_ice = ice().map(|piece| {
        let note = piece.note.clone();
        let advancement = counted(piece.advancement);
        (&piece.id, 0, advancement, piece.virus, piece.power, note)
    });
    let in_reach = |card: &&CardShown| {
        let protected = |server: &ServerShown| {
            let mut ice = server.ice.iter();
            ice.any(|piece| card.host.as_ref() == Some(&piece.id))
        };
        let mut servers = scene.board.servers.iter();
        !servers.any(|server| protected(server) && !in_sight(table, server))
    };
    let rig = scene.rig.iter().filter(in_reach);
    let rig = rig.flat_map(|card| std::iter::once(card).chain(&card.hosted));
    let rig = rig.map(|card| {
        let note = card.note.clone();
        (
            &card.id,
            card.credits,
            String::new(),
            card.virus,
            card.power,
            note,
        )
    });
    let counts = roots.chain(on_ice).chain(rig);
    let counts = counts.map(|(id, credits, advancement, virus, power, note)| {
        let on = [
            (counted(credits), Some(&l.credit), INK),
            (advancement, Some(&l.advancement), WARNING),
            (counted(virus), Some(&l.virus), VIRUS),
            // The game has no symbol for these.
            (counted(power), None, POWER),
        ];
        (id.clone(), on.to_vec(), note)
    });
    let on_agendas = |side: Side, on: &[u32]| {
        let agendas = on.iter().enumerate();
        let agendas = agendas.map(|(i, &agenda)| {
            let on = vec![(counted(agenda), Some(&l.agenda), INK)];
            (agenda_key(side, i), on, String::new())
        });
        agendas.collect::<Vec<_>>()
    };
    let identity = vec![(counted(scene.board.on_identity), None, POWER)];
    let counts: Vec<_> = counts
        .chain(on_agendas(Side::Corp, &scene.board.on_scored))
        .chain(on_agendas(Side::Runner, &scene.on_stolen))
        .chain([("corp".to_owned(), identity, String::new())])
        .filter(|(_, on, note)| !note.is_empty() || on.iter().any(|(count, ..)| !count.is_empty()))
        .collect();
    let places = table.places();
    let place_of = |id: &str| places.iter().find(|place| place.key == id);
    // Whether another card in the same server leaves only its left side to see.
    let covered = |place: &Place| {
        let mut others = places.iter().filter(|other| other.zone == Zone::Root);
        let after = |other: &Place| (0.01..0.5).contains(&(other.at.x - place.at.x));
        place.zone == Zone::Root && others.any(after)
    };
    // What it costs to rez whatever is not, at the lower right if that can be seen.
    let roots = servers().flat_map(|server| &server.root);
    let costs = ice().map(|ice| (&ice.id, ice.rez));
    let costs = costs.chain(roots.map(|card| (&card.id, card.rez)));
    for (id, cost) in costs.filter_map(|(id, cost)| Some((id, cost?))) {
        let Some(place) = place_of(id) else { continue };
        let down = if place.zone == Zone::Ice { 0.22 } else { 0.55 };
        let across = if covered(place) { -0.26 } else { 0.32 };
        let corner = place.at + place.width * Vec2::new(across, -down);
        commands
            .spawn(pinned(at(corner.x, corner.y, place.height + 0.05)))
            .insert((plate(), OnCard(id.clone())))
            .with_children(|row| {
                row.spawn(l.text(&cost.to_string(), Size::Words, INK));
                row.spawn(l.symbol(&l.credit, 17.0, INK));
            });
    }
    for (id, on, note) in counts {
        let Some(place) = place_of(&id) else {
            continue;
        };
        // Of a scored agenda, the next one leaves only the left side to see.
        let aside = if place.zone == Zone::Scored || covered(place) {
            -0.28
        } else {
            0.12
        };
        let art = at(
            place.at.x + place.width * aside,
            place.at.y + place.width * 0.12,
            place.height + 0.05,
        );
        commands
            .spawn(pinned(art))
            .insert((plate(), OnCard(id)))
            .with_children(|row| {
                for (count, symbol, colour) in on {
                    if !count.is_empty() {
                        if let Some(symbol) = symbol {
                            row.spawn(l.symbol(symbol, 20.0, colour));
                        }
                        row.spawn(l.text(&count, Size::Strong, colour));
                        if symbol.is_none() {
                            row.spawn(l.text("power", Size::Small, colour));
                        }
                    }
                }
                if !note.is_empty() {
                    row.spawn(l.text(&note, Size::Small, SOFT));
                }
            });
    }
}

/// The words on the Corp's own ice, which go wherever that goes.
#[derive(Component)]
pub struct OnIce;

/// Writes on each piece of the Corp's own ice what it is, how strong, and what it
/// costs to rez unless it is.
fn own_ice(commands: &mut Commands, table: &Table, l: &Letters) {
    /// About how wide a small letter is.
    const LETTER: f32 = 8.6;
    /// What is kept free left and right of the words.
    const BESIDE: (f32, f32) = (10.0, 5.0);
    let scene = &table.scene;
    let servers = &scene.board.servers;
    for (server, lane) in servers.iter().zip(table.layout().lanes(servers.len())) {
        if !in_sight(table, server) {
            continue;
        }
        let run = scene.run.as_ref();
        let elsewhere = run.is_some_and(|run| run.server != server.id);
        // As dark as the ice of servers that have no part in a run.
        let ink = |colour: Color| colour.with_alpha(if elsewhere { 0.4 } else { 1.0 });
        let wide = table.layout().ice_size(lane).x;
        let ice_y = |number| table.layout().ice_y(lane, number, server.ice.len());
        // How much of each still shows where the next one lies over it.
        let seen = (ice_y(0) - ice_y(1)).abs().min(STRIP.y);
        let crowded = seen < STRIP.y;
        let (between, tall) = if crowded { (0.0, 1.0) } else { (1.0, 1.2) };
        for piece in &server.ice {
            let Some(ice) = &piece.ice else { continue };
            let art = STRIP_ART * wide / STRIP.x;
            let about = if !piece.note.is_empty() {
                piece.note.clone()
            } else {
                let whole = format!("{} \u{b7} {}", ice.kind, ice.strength);
                // A cost to rez, or that it is rezzed.
                let after = if piece.faceup { 6 } else { 3 };
                let room = (wide - art) * PIXELS - BESIDE.0 - BESIDE.1;
                // The edge tells the kind as well.
                if (whole.chars().count() + after) as f32 * LETTER > room {
                    format!("Strength {}", ice.strength)
                } else {
                    whole
                }
            };
            let words = |words: &str, size, colour| {
                (
                    l.text(words, size, ink(colour)),
                    TextLayout::no_wrap(),
                    LineHeight::RelativeToFont(tall),
                )
            };
            let line = || Node {
                width: percent(100),
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            };
            commands
                .spawn((
                    pinned(Vec3::ZERO),
                    OnCard(piece.id.clone()),
                    OnIce,
                    Visibility::Hidden,
                ))
                .insert(Node {
                    position_type: PositionType::Absolute,
                    width: px(wide * PIXELS),
                    height: px(STRIP.y * PIXELS),
                    padding: UiRect {
                        left: px(art * PIXELS + BESIDE.0),
                        right: px(BESIDE.1),
                        bottom: px((STRIP.y - seen) * PIXELS),
                        ..default()
                    },
                    border: UiRect::top(px(if crowded { 1.0 } else { 0.0 })),
                    justify_content: JustifyContent::Center,
                    overflow: Overflow::clip(),
                    ..column(AlignItems::Stretch, between)
                })
                .insert(BorderColor::all(ink(SOFT).with_alpha(0.35)))
                .with_children(|lines| {
                    lines.spawn(side_by_side(4.0, line())).with_children(|row| {
                        row.spawn(words(ice.title, Size::Label, INK));
                        row.spawn(side_by_side(3.0, Node::default()))
                            .with_children(|counters| {
                                for (count, symbol, colour) in [
                                    (piece.advancement, Some(&l.advancement), WARNING),
                                    (piece.virus, Some(&l.virus), VIRUS),
                                    (piece.power, None, POWER),
                                ] {
                                    if count > 0 {
                                        let count = count.to_string();
                                        if let Some(symbol) = symbol {
                                            counters.spawn(l.symbol(symbol, 16.0, ink(colour)));
                                        }
                                        counters.spawn(l.text(&count, Size::Label, ink(colour)));
                                    }
                                }
                            });
                    });
                    lines.spawn(side_by_side(4.0, line())).with_children(|row| {
                        row.spawn(words(&about, Size::Small, SOFT));
                        row.spawn(side_by_side(3.0, Node::default()))
                            .with_children(|end| match piece.rez {
                                Some(cost) => {
                                    end.spawn(words(&cost.to_string(), Size::Label, INK));
                                    end.spawn(l.symbol(&l.credit, 15.0, ink(INK)));
                                }
                                None if piece.faceup => {
                                    let rezzed = ink(light(TEAL));
                                    end.spawn(l.text("Rezzed", Size::Small, rezzed));
                                }
                                None => {}
                            });
                    });
                });
        }
    }
}

/// A number of counters, if there are any.
fn counted(count: u32) -> String {
    match count {
        0 => String::new(),
        count => count.to_string(),
    }
}

fn piles(commands: &mut Commands, table: &Table, l: &Letters) {
    let scene = &table.scene;
    let layout = table.layout();
    // On the side of the cards that is towards the middle of the table.
    let away = layout.inwards * (layout.pile * CARD / 2.0 + 0.18);
    for (spot, name, count) in [
        (layout.stack, "Stack", scene.deck),
        (layout.heap, "Heap", scene.heap.len()),
    ] {
        let above = at(spot.x, spot.y + away, 0.0);
        commands
            .spawn((pinned(above), plate()))
            .with_children(|row| l.pile(row, None, name, Some(count)));
    }
    if scene.you == Side::Corp {
        commands
            .spawn((pinned(at(0.0, GRIP_COUNT_Y, 0.0)), plate()))
            .with_children(|row| l.pile(row, None, "Grip", Some(scene.grip)));
    } else if Grip::of(scene) != Grip::Laid {
        let spot = layout.hand_label(scene);
        commands
            .spawn((pinned(at(spot.x, spot.y, 0.0)), plate()))
            .insert(UiTransform::from_translation(Val2::percent(-100.0, -50.0)))
            .with_children(|row| {
                l.pile(row, None, "Grip", Some(scene.hand.len()));
                hand_limit(row, scene.hand.len(), scene.maximum_hand_size, l);
            });
    }
}

/// A colour of the table, made light enough to read.
pub fn light(colour: LinearRgba) -> Color {
    colour.mix(&LinearRgba::WHITE, 0.22).into()
}

/// A node that lays what is in it side by side.
pub fn side_by_side(gap: f32, node: Node) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(gap),
            ..node
        },
        Pickable::IGNORE,
    )
}

/// The part of the console that counts core damage.
#[derive(Component)]
pub struct CoreDamage;

/// Makes it jump when more is taken.
pub fn pop(
    time: Res<Time>,
    mut happened: MessageReader<Happened>,
    mut lines: Query<&mut UiTransform, With<CoreDamage>>,
    mut left: Local<f32>,
) {
    if happened
        .read()
        .any(|Happened(beat)| beat.kind == BeatKind::Damage(DamageKind::Core))
    {
        *left = 1.0;
    }
    if *left > 0.0 {
        *left = (*left - time.delta_secs().min(0.05) * 1.6).max(0.0);
        for mut line in &mut lines {
            line.scale = Vec2::splat(1.0 + 0.9 * *left * *left);
        }
    }
}

/// Shows what the card being pointed at says, large enough to read. Cards in the
/// grip and those held up are that large themselves.
pub fn look_closer(
    mut commands: Commands,
    camera: Single<(&Camera, &GlobalTransform)>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    letters: Res<Letters>,
    table: Res<Table>,
    playback: Res<Playback>,
    refused: Res<Refused>,
    cards: Query<(&Card, &Hovered)>,
    old: Query<Entity, With<Closer>>,
    mut shown: Local<Option<(Name, Place, Option<u32>, Vec<More>)>>,
) {
    let small = |card: &Card| !matches!(card.place.zone, Zone::Hand | Zone::Show);
    let mut pointed = cards
        .iter()
        .filter(|(card, hovered)| hovered.0 && small(card));
    let reading = pointed.find_map(|(card, _)| {
        let place = &card.place;
        let mut more = if table.you() == Side::Corp && table.on == Screen::Game {
            more_about(&table, place, playback.busy())
        } else {
            Vec::new()
        };
        let piece = table.scene.board.piece(&place.key);
        let gained = piece.map(|piece| piece.gained.join(", "));
        let gained = gained.filter(|kinds| !kinds.is_empty());
        more.extend(gained.map(|kinds| More::note(format!("Now also: {kinds}"))));
        more.extend(refused.about(&place.key).map(|why| More {
            says: why.to_owned(),
            costs: Vec::new(),
            detail: String::new(),
            kind: Kind::Refusal,
        }));
        let now = table.scene.number_now(&place.key);
        Some((place.name?, place.clone(), now, more))
    });
    if reading == *shown {
        return;
    }
    shown.clone_from(&reading);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some((name, place, now, more)) = reading else {
        return;
    };
    let half = place.size() / 2.0;
    let corner = |way: Vec2| {
        let spot = place.at + half * way;
        let spot = camera
            .0
            .world_to_viewport(camera.1, at(spot.x, spot.y, 0.0));
        spot.unwrap_or_default() / scale.0
    };
    let screen = window.size() / scale.0;
    let card = (corner(Vec2::new(-1.0, 1.0)), corner(Vec2::new(1.0, -1.0)));
    say_card(
        &mut commands,
        Closer,
        name,
        now,
        card,
        screen,
        card.0.x + card.1.x > screen.x,
        &more,
        &letters,
    );
}

/// Something else there is to say about a card than what is printed on it.
#[derive(Clone, PartialEq)]
pub struct More {
    says: String,
    costs: Vec<(u32, Unit)>,
    detail: String,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Clicking the card does it.
    Offer,
    Note,
    /// Why clicking the card did nothing.
    Refusal,
}

impl More {
    /// Something to know about it.
    pub fn note(says: String) -> Self {
        Self {
            says,
            costs: Vec::new(),
            detail: String::new(),
            kind: Kind::Note,
        }
    }
}

/// What the Corp can do with one of its cards, and what the Runner knows of it.
fn more_about(table: &Table, place: &Place, busy: bool) -> Vec<More> {
    let options = table.options();
    let uses = table.about_card(&place.key).into_iter();
    let uses = uses.filter(|_| !busy).map(|number| {
        let option = &options[number];
        // The panel already begins with its name.
        let name = place.name.map_or("", title);
        let says = option.label.strip_suffix(name).unwrap_or(&option.label);
        More {
            says: says.trim_end().to_owned(),
            costs: option.costs.clone(),
            detail: option.detail.clone(),
            kind: Kind::Offer,
        }
    });
    let mut all: Vec<More> = uses.collect();
    if place.hidden {
        let root = table.scene.board.in_root(&place.key);
        let ice = table.scene.board.piece(&place.key);
        let advanced = root
            .map(|card| card.advancement)
            .or(ice.map(|piece| piece.advancement));
        let what = if ice.is_some() { "ice" } else { "a card" };
        let detail = match advanced.unwrap_or(0) {
            0 => format!("They only see that there is {what}."),
            1 => format!("They see {what} with 1 advancement counter."),
            count => format!("They see {what} with {count} advancement counters."),
        };
        all.push(More {
            says: "Hidden from the Runner".to_owned(),
            costs: Vec::new(),
            detail,
            kind: Kind::Note,
        });
    }
    all
}

/// How big a key in the corner is.
const KEY: f32 = 46.0;

/// A key in the top right corner, this far from the side, for the bars that go on
/// it.
pub fn corner_key(marker: impl Component, right: f32, back: Color) -> impl Bundle {
    (
        marker,
        kept_at(SCREEN.x - right - KEY, 18.0),
        Node {
            position_type: PositionType::Absolute,
            width: px(KEY),
            height: px(KEY),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            row_gap: px(5),
            border_radius: BorderRadius::all(px(8)),
            ..default()
        },
        BackgroundColor(back),
        GlobalZIndex(12),
    )
}

/// A bar on such a key.
pub fn key_bar(wide: f32, colour: Color) -> impl Bundle {
    (
        Node {
            width: px(wide),
            height: px(3),
            ..default()
        },
        BackgroundColor(colour),
        Pickable::IGNORE,
    )
}

/// Writes what a card says beside it, on its left or its right. `now` is its
/// [`number_now`](icebreach_play::show::Scene::number_now), if it is on the table.
/// `from` and `to` are the corners of the card on a screen of this size.
pub fn say_card(
    commands: &mut Commands,
    marker: impl Component,
    name: Name,
    now: Option<u32>,
    (from, to): (Vec2, Vec2),
    screen: Vec2,
    on_left: bool,
    more: &[More],
    l: &Letters,
) {
    let middle = (from + to) / 2.0;
    // It grows towards the middle.
    let below = middle.y < screen.y / 2.0;
    commands
        .spawn((
            marker,
            Node {
                position_type: PositionType::Absolute,
                top: if below { px(from.y.max(12.0)) } else { auto() },
                bottom: if below {
                    auto()
                } else {
                    px((screen.y - to.y).max(12.0))
                },
                left: if on_left { auto() } else { px(to.x + 18.0) },
                right: if on_left {
                    px(screen.x - from.x + 18.0)
                } else {
                    auto()
                },
                width: px(440),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(24), px(18)),
                row_gap: px(12),
                border: UiRect::left(px(4)),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(0.97)),
            BorderColor::all(light(TEAL)),
            // Over a pile that is being looked through.
            GlobalZIndex(10),
            Pickable::IGNORE,
        ))
        .with_children(|panel| {
            panel
                .spawn((column(AlignItems::Stretch, 2.0), Pickable::IGNORE))
                .with_children(|top| {
                    top.spawn(l.text(title(name), Size::Figure, INK));
                    kind_and_numbers(top, name, now, l);
                });
            for line in text_of(name) {
                let row = Node {
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    column_gap: px(6),
                    row_gap: px(3),
                    ..default()
                };
                panel.spawn((row, Pickable::IGNORE)).with_children(|row| {
                    for word in line {
                        row.spawn(side_by_side(1.0, Node::default()))
                            .with_children(|whole| {
                                for piece in word {
                                    l.piece(whole, &piece);
                                }
                            });
                    }
                });
            }
            for More {
                says,
                costs,
                detail,
                kind,
            } in more
            {
                let colour = match kind {
                    Kind::Offer => light(TEAL),
                    Kind::Note => SOFT,
                    Kind::Refusal => WARNING,
                };
                panel
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::new(px(14), px(8), px(6), px(6)),
                            border: UiRect::left(px(4)),
                            ..default()
                        },
                        BorderColor::all(colour),
                        BackgroundColor(Color::WHITE.with_alpha(0.05)),
                        Pickable::IGNORE,
                    ))
                    .with_children(|line| {
                        line.spawn(side_by_side(7.0, Node::default()))
                            .with_children(|row| {
                                row.spawn(l.text(says, Size::Words, INK));
                                l.costs(row, costs, Size::Words, LIME);
                            });
                        if !detail.is_empty() {
                            line.spawn(l.text(detail, Size::Small, SOFT));
                        }
                    });
            }
        });
}

/// The line under a card's name.
fn kind_and_numbers(panel: &mut ChildSpawnerCommands, name: Name, now: Option<u32>, l: &Letters) {
    let Some(def) = cards::find(name) else {
        return;
    };
    let line = Node {
        justify_content: JustifyContent::SpaceBetween,
        // Long ones each get a line of their own.
        flex_wrap: FlexWrap::Wrap,
        ..default()
    };
    panel.spawn(side_by_side(14.0, line)).with_children(|line| {
        line.spawn(l.text(&type_line(def), Size::Words, SOFT));
        if let Some(says) = numbers_line(def, now) {
            line.spawn(l.text(&says, Size::Words, INK));
        }
    });
}

/// The line at the top saying what just happened.
#[derive(Component)]
pub struct Caption;

/// The line saying what dropping the held card would do.
#[derive(Component)]
pub struct Saying;

/// Says what dropping the held card here would do, or where it can go.
pub fn say_landing(
    mut commands: Commands,
    dragging: Res<Dragging>,
    table: Res<Table>,
    letters: Res<Letters>,
    old: Query<Entity, With<Saying>>,
    mut captions: Query<&mut Visibility, With<Caption>>,
    mut shown: Local<Option<(String, bool)>>,
) {
    // It takes the place of the caption.
    let caption = if dragging.0.is_some() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut seen in &mut captions {
        seen.set_if_neq(caption);
    }
    // Why it can go nowhere is said at the card.
    let held = dragging.0.as_ref();
    let held = held.filter(|held| !held.landings.is_empty());
    let says = held.map(|held| {
        if let Some(landing) = held.landing() {
            return (landing.does.clone(), true);
        }
        let hint = match () {
            () if held.landings.iter().any(|to| to.on.is_some()) => {
                "Drop it on a card that is lit up"
            }
            () if held.landings.iter().any(|to| to.at.is_some()) => {
                "Drop it in a place that is lit up"
            }
            () => "Drop it on the table",
        };
        (hint.to_owned(), false)
    });
    if says == *shown {
        return;
    }
    shown.clone_from(&says);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some((says, lands)) = says else { return };
    commands
        .spawn((
            Saying,
            across(table.layout().saying + 4.0),
            GlobalZIndex(10),
        ))
        .with_children(|line| {
            line.spawn((
                Node {
                    padding: UiRect::axes(px(20), px(8)),
                    border_radius: BorderRadius::all(px(10)),
                    ..default()
                },
                BackgroundColor(PANEL.with_alpha(0.96)),
                Pickable::IGNORE,
            ))
            .with_child(letters.text(
                &says,
                Size::Strong,
                if lands { LIME } else { INK },
            ));
        });
}

/// What it would take to get into the server being pointed at.
pub fn forecast(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
    theme: Res<Theme>,
    letters: Res<Letters>,
    pads: Query<(&ServerPad, &Hovered)>,
    old: Query<Entity, With<Forecast>>,
    mut shown: Local<Option<ServerId>>,
) {
    let runs = table.you() == Side::Runner && !playback.busy();
    let open = |server| runs && table.about_server(server).is_some();
    let pointed = pads
        .iter()
        .find(|(pad, hovered)| hovered.0 && open(pad.0))
        .map(|(pad, _)| pad.0);
    if pointed == *shown && !table.is_changed() {
        return;
    }
    *shown = pointed;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let servers = &table.scene.board.servers;
    let Some(number) = servers.iter().position(|server| Some(server.id) == pointed) else {
        return;
    };
    let layout = table.layout();
    let (server, lane) = (&servers[number], layout.lane(number, servers.len()));
    let l = &*letters;
    commands
        .spawn((pinned(at(lane.x, layout.names, 0.0)), Forecast, plate()))
        .with_children(|row| {
            row.spawn(l.text(
                &format!("Run {}", text::server(server.id)),
                Size::Strong,
                INK,
            ));
            row.spawn(l.symbol(&l.click, 21.0, light(theme.runner.clicks)));
            if let Some(held) = cards_in(&table.scene.board, server.id) {
                row.spawn(l.text(&count(held, "card"), Size::Small, SOFT));
            }
        });
    let tolls = table.forecast(server.id);
    for (i, piece) in server.ice.iter().enumerate() {
        let spot = at(lane.x, layout.ice_y(lane, i, server.ice.len()), 0.0);
        let toll = tolls.iter().find(|toll| toll.id == piece.id);
        let costs = toll.and_then(|toll| toll.costs.as_ref());
        commands
            .spawn((pinned(spot), Forecast, plate()))
            .with_children(|row| match (&piece.ice, costs) {
                (None, _) => {
                    row.spawn(l.text("Unrezzed", Size::Small, SOFT));
                }
                (Some(_), None) => {
                    row.spawn(l.text("Can't break", Size::Words, PINK));
                }
                (Some(_), Some(costs)) => {
                    let with: Vec<&str> = toll
                        .iter()
                        .flat_map(|toll| &toll.with)
                        .map(|name| title(name))
                        .collect();
                    row.spawn(l.text(&with.join(", "), Size::Small, SOFT));
                    for (count, unit) in costs.iter().filter(|(count, _)| *count > 0) {
                        row.spawn(l.text(&count.to_string(), Size::Strong, LIME));
                        l.unit(row, *unit, 22.0, LIME);
                    }
                }
            });
    }
}

/// What the number being pointed at means, or what clicking it would do.
#[derive(Component)]
pub struct Explanation;

struct Explained {
    title: String,
    /// What it costs, and whether the Runner is short of it.
    costs: Vec<(u32, Unit, bool)>,
    note: String,
}

fn explained(control: Control, table: &Table) -> Explained {
    let scene = &table.scene;
    let corp = scene.you == Side::Corp;
    let credits = count(console::credits(scene, scene.you) as usize, "credit");
    let option = control.option(table).map(|number| &table.options()[number]);
    let costs = option.map(|option| {
        let costs = option.costs.iter();
        costs.map(|&(count, unit)| (count, unit, false)).collect()
    });
    let costs: Vec<_> = costs.unwrap_or_default();
    let can = option.is_some();
    let plain = |title: String, note: String| Explained {
        title,
        costs: costs.clone(),
        note,
    };
    match control {
        Control::Credits if can => plain("Gain 1 credit".to_owned(), String::new()),
        Control::Credits if !corp && scene.run_credits > 0 => plain(
            credits,
            format!("and {} more for this run only", scene.run_credits),
        ),
        Control::Credits => plain(credits, String::new()),
        Control::Clicks => {
            let deck = if corp { scene.board.deck } else { scene.deck };
            if can {
                plain(
                    "Draw a card".to_owned(),
                    format!("{} left", count(deck, "card")),
                )
            } else {
                plain(
                    format!("{} left", count(scene.clicks_left() as usize, "click")),
                    String::new(),
                )
            }
        }
        Control::EndTurn => plain(
            match (scene.yours(), scene.you) {
                (true, _) => "End turn",
                (false, Side::Runner) => "The Corp's turn",
                (false, Side::Corp) => "The Runner's turn",
            }
            .to_owned(),
            ending_note(scene, can),
        ),
        Control::Tag if can => plain("Remove 1 tag".to_owned(), String::new()),
        Control::Tag if corp => plain(
            count(scene.tags as usize, "tag"),
            "While the Runner is tagged, you can trash their resources".to_owned(),
        ),
        Control::Tag if scene.yours() && table.asking() == Some(DecisionKind::Action) => {
            Explained {
                title: "Remove 1 tag".to_owned(),
                costs: vec![(1, Unit::Click, false), (2, Unit::Credit, true)],
                note: format!("You have {}", count(scene.credits as usize, "credit")),
            }
        }
        Control::Tag => plain(
            count(scene.tags as usize, "tag"),
            "While you are tagged, the Corp can trash your resources".to_owned(),
        ),
        Control::Stack => plain(
            match (can, corp) {
                (true, _) => "Draw a card",
                (_, true) => "The Runner's stack",
                _ => "Your stack",
            }
            .to_owned(),
            format!("{} left", count(scene.deck, "card")),
        ),
        Control::Rd => plain(
            if can { "Draw a card" } else { "R&D" }.to_owned(),
            format!("{} left", count(scene.board.deck, "card")),
        ),
        Control::Points => plain(
            format!("{} agenda points", scene.points),
            if corp {
                format!("The Runner wins at {}", scene.points_to_win)
            } else {
                format!("Steal {} to win", scene.points_to_win)
            },
        ),
        Control::CorpPoints => plain(
            format!("{} agenda points", scene.board.points),
            if corp {
                format!("Score {} to win", scene.board.points_to_win)
            } else {
                format!("The Corp wins at {}", scene.board.points_to_win)
            },
        ),
        Control::Memory => plain(
            "Memory".to_owned(),
            format!(
                "{} programs use {} of {}",
                if corp { "Their" } else { "Your" },
                scene.memory.0,
                scene.memory.1
            ),
        ),
        Control::CoreDamage => plain(
            damage(DamageKind::Core, scene.core_damage),
            if corp {
                "Each lowers the Runner's max hand size by 1".to_owned()
            } else {
                format!("Your max hand size is {}", scene.maximum_hand_size)
            },
        ),
    }
}

/// What ending the turn would do, or why it can't end yet.
fn ending_note(scene: &Scene, can: bool) -> String {
    if !scene.yours() {
        return String::new();
    }
    if !can {
        return match scene.clicks_left() {
            0 => String::new(),
            clicks => format!(
                "You still have {} to spend",
                count(clicks as usize, "click")
            ),
        };
    }
    let Ok(keep) = usize::try_from(scene.maximum_hand_size) else {
        return "Your max hand size is below 0, so this will flatline you".to_owned();
    };
    match scene.hand.len().saturating_sub(keep) {
        0 => String::new(),
        over => format!(
            "You will discard {} (max hand size {keep})",
            count(over, "card")
        ),
    }
}

/// Clear of every number that belongs to a side.
fn by_console(table: &Table, side: Side) -> Vec3 {
    let (layout, scene) = (table.layout(), &table.scene);
    let console = layout.corner(side).console;
    let y = if side == table.you() {
        layout.under_numbers(scene) - 0.36
    } else if is_troubled(scene, side) {
        console.y + 0.72
    } else {
        console.y + 0.36
    };
    at(console.x + 1.0, y, 0.0)
}

/// Explains the number being pointed at.
pub fn explain(
    mut commands: Commands,
    table: Res<Table>,
    playback: Res<Playback>,
    theme: Res<Theme>,
    letters: Res<Letters>,
    controls: Query<(&Control, &Hovered)>,
    old: Query<Entity, With<Explanation>>,
    mut shown: Local<Option<Control>>,
) {
    let pointed = controls.iter().find(|(_, hovered)| hovered.0);
    let pointed = pointed.map(|(control, _)| *control);
    let pointed = pointed.filter(|_| !playback.busy());
    if pointed == *shown && !table.is_changed() {
        return;
    }
    *shown = pointed;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let Some(control) = pointed else {
        return;
    };
    let l = &*letters;
    let Explained { title, costs, note } = explained(control, &table);
    let layout = table.layout();
    let runners = by_console(&table, Side::Runner);
    let (spot, edge) = match control {
        Control::EndTurn => (at(layout.key.x - 0.75, layout.key.y - 0.72, 0.0), LIME),
        Control::Stack => {
            let away = layout.inwards * 1.15;
            (at(layout.stack.x, layout.stack.y + away, 0.0), LIME)
        }
        Control::Rd => {
            let lane = layout.lane_of(&table.scene.board, ServerId::Rd);
            let x = lane.map_or(0.0, |lane| lane.x);
            (at(x, layout.root_y + 0.95, 0.0), LIME)
        }
        Control::Credits | Control::Clicks => (by_console(&table, table.you()), LIME),
        Control::Tag => (runners, WARNING),
        Control::Memory | Control::Points => (runners, SOFT),
        Control::CorpPoints => (by_console(&table, Side::Corp), SOFT),
        Control::CoreDamage => (runners, RED),
    };
    commands
        .spawn((pinned(spot), Explanation))
        .insert((
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(16), px(10)),
                row_gap: px(4),
                border: UiRect::left(px(4)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(edge),
            GlobalZIndex(9),
        ))
        .with_children(|tip| {
            tip.spawn(side_by_side(7.0, Node::default()))
                .with_children(|row| {
                    row.spawn(l.text(&title, Size::Strong, INK));
                    for (count, unit, short) in costs {
                        let colour = match (short, unit) {
                            (true, _) => RED,
                            (false, Unit::Click) => light(theme.runner.clicks),
                            _ => INK,
                        };
                        row.spawn((
                            Node {
                                margin: UiRect::left(px(8)),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(l.text(
                            &count.to_string(),
                            Size::Strong,
                            colour,
                        ));
                        l.unit(row, unit, 22.0, colour);
                    }
                });
            if !note.is_empty() {
                tip.spawn(l.text(&note, Size::Small, SOFT));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_raised_card_hides_the_counts_that_it_looks_to_be_over() {
        let middle = at(4.0, -2.06, 2.6);
        let size = Vec2::new(1.75, 1.75 * CARD);
        let covers = |x| hides(middle, size, at(x, -1.5, 0.05));
        // Being so near to the camera, it seems to be further out than it is.
        assert!(covers(5.4) && covers(4.0));
        assert!(!covers(3.2) && !covers(6.6));
    }
}
