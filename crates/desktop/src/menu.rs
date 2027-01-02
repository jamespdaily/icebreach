//! What comes before a game: home, and where the decks are picked. Both are the
//! same table with nobody playing at it yet.

use std::collections::HashMap;
use std::fmt;

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::{CardDef, CardType, Faction, Side, cards};
use icebreach_play::show::{Name, title};
use icebreach_play::text::count;
use icebreach_play::{Decklist, Level, Matchup, Players};

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::choices::{BESIDE_BACK, Cut, Face, Look, Pen, column, first_row, picked_by};
use crate::decks::Bench;
use crate::game::{Go, Pick, Playback, Screen, Table, seed_from_clock};
use crate::hud::{HEIGHT, INK, LIME, Letters, PANEL, PIXELS, Pin, Redrawn, SOFT, Size, kept_at};
use crate::layout::{CARD, LAST, SEAT, THEIR_SEAT, YOUR_SEAT};
use crate::lesson::Learned;
use crate::library::{DeckId, Library, Shelved, side_of};
use crate::report::{Trouble, VERSION};
use crate::saves::Lost;
use crate::settings::Open;
use crate::table::at;
use crate::theme::{Theme, accent};

pub fn plugin(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<Hexagon>::default())
        .init_resource::<Portraits>();
}

/// The decks for the next game.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked {
    pub corp: DeckId,
    pub runner: DeckId,
    /// The side the player plays.
    pub you: Side,
    /// The opponent is only decided when the game begins.
    pub surprise: bool,
    /// How good the opponent is.
    pub level: Level,
}

impl Default for Picked {
    fn default() -> Self {
        Matchup::ANARCH_AGAINST_WEYLAND.into()
    }
}

impl From<Matchup> for Picked {
    fn from(matchup: Matchup) -> Self {
        Self {
            corp: DeckId::BuiltIn(matchup.file(Side::Corp)),
            runner: DeckId::BuiltIn(matchup.file(Side::Runner)),
            you: Side::Runner,
            surprise: false,
            level: Level::default(),
        }
    }
}

impl fmt::Display for Picked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-against-{}", self.runner, self.corp)
    }
}

impl Picked {
    /// What to begin with, after the lessons about this side: the same decks.
    fn first(you: Side) -> Self {
        Self {
            you,
            level: Level::Easy,
            ..Matchup::STARTER.into()
        }
    }

    /// The decks that are written like this.
    pub fn named(name: &str) -> Option<Self> {
        let (runner, corp) = name.split_once("-against-")?;
        Some(Self {
            corp: DeckId::named(corp)?,
            runner: DeckId::named(runner)?,
            you: Side::Runner,
            surprise: false,
            level: Level::default(),
        })
    }

    /// The deck of a side.
    pub const fn of(self, side: Side) -> DeckId {
        match side {
            Side::Corp => self.corp,
            Side::Runner => self.runner,
        }
    }

    /// This deck on its side, or a surprise there.
    fn picking(self, side: Side, id: Option<DeckId>) -> Self {
        let theirs = side == self.you.opponent();
        Self {
            surprise: if theirs { id.is_none() } else { self.surprise },
            ..id.map_or(self, |id| self.with(side, id))
        }
    }

    /// Whether one side has this deck.
    pub fn has(self, id: DeckId) -> bool {
        self.corp == id || self.runner == id
    }

    /// This deck on its side.
    fn with(self, side: Side, id: DeckId) -> Self {
        match side {
            Side::Corp => Self { corp: id, ..self },
            Side::Runner => Self { runner: id, ..self },
        }
    }

    /// The same, but with a usual deck in place of one that is gone or no longer
    /// keeps to the rules.
    pub fn settled(self, library: &Library) -> Self {
        let mut settled = self;
        for (side, id) in [(Side::Corp, self.corp), (Side::Runner, self.runner)] {
            if library.playable(side).all(|(other, _)| other != id) {
                settled = settled.with(side, Self::default().of(side));
            }
        }
        settled
    }

    /// The decks themselves.
    pub fn players(self, library: &Library) -> Players {
        let settled = self.settled(library);
        let find = |id| library.find(id).expect("only decks there are").clone();
        Players {
            corp: find(settled.corp),
            runner: find(settled.runner),
        }
    }

    /// The two decks of a new game.
    fn decided(self, seed: u64, library: &Library) -> Players {
        let mut players = self.players(library);
        if self.surprise {
            let opponents: Vec<_> = library.playable(self.you.opponent()).collect();
            let number = seed % opponents.len() as u64;
            let number = usize::try_from(number).expect("there are few decks");
            let deck = opponents[number].1.clone();
            match self.you {
                Side::Runner => players.corp = deck,
                Side::Corp => players.runner = deck,
            }
        }
        players
    }

    /// Where these are picked, or home.
    fn table(self, on: Screen, library: &Library) -> Table {
        Table::empty(on, self.you, self.players(library), self.surprise)
    }
}

/// The game that was left to come here, just as it was.
#[derive(Resource, Default)]
pub struct Left {
    game: Option<(Table, Playback)>,
    /// Why there is one that cannot go on, if there is.
    lost: Option<Lost>,
}

impl Left {
    /// What was left when Icebreach was closed.
    pub fn since(kept: Result<Option<Table>, Lost>) -> Self {
        match kept {
            Ok(game) => Self {
                game: game.map(|game| (game, Playback::default())),
                lost: None,
            },
            Err(lost) => {
                warn!("The game that was left cannot go on: {lost}");
                Self {
                    game: None,
                    lost: Some(lost),
                }
            }
        }
    }

    /// Home, with whoever is in the middle of a game or was picked last.
    pub fn home(&self, picked: Picked, library: &Library) -> Table {
        match &self.game {
            Some((game, _)) => Table::empty(Screen::Home, game.you(), game.players.clone(), false),
            None => picked.table(Screen::Home, library),
        }
    }
}

/// Goes wherever the player wants to.
pub fn go(
    mut picks: MessageReader<Pick>,
    mut table: ResMut<Table>,
    mut playback: ResMut<Playback>,
    mut picked: ResMut<Picked>,
    mut library: ResMut<Library>,
    mut bench: ResMut<Bench>,
    mut left: ResMut<Left>,
    mut settings: ResMut<Open>,
    mut learned: ResMut<Learned>,
    mut exit: MessageWriter<AppExit>,
) {
    for pick in picks.read() {
        let Pick::Go(to) = *pick else { continue };
        if to == Go::Settings {
            settings.0 = !settings.0;
            continue;
        }
        settings.0 = false;
        match to {
            Go::Home | Go::Matchup | Go::Learn | Go::Credits => {
                let settled = picked.settled(&library);
                picked.set_if_neq(settled);
                let empty = picked.table(Screen::Matchup, &library);
                let before = std::mem::replace(&mut *table, empty);
                let shown = std::mem::take(&mut *playback);
                let lesson = before.taking();
                if before.unfinished() {
                    left.game = Some((before, shown));
                }
                match to {
                    Go::Home => *table = left.home(*picked, &library),
                    Go::Learn => {
                        let lesson = lesson.unwrap_or_else(|| learned.next());
                        *table = Table::learning(lesson);
                    }
                    Go::Credits => table.on = Screen::Credits,
                    _ => {}
                }
            }
            Go::Lesson(lesson) => *table = Table::learning(lesson),
            Go::Teach(lesson) => {
                *playback = Playback::default();
                *table = Table::teaching(lesson);
            }
            Go::FirstGame(you) => {
                *picked = Picked::first(you);
                *table = picked.table(Screen::Matchup, &library);
            }
            Go::Trial => *table = picked.table(Screen::Trial, &library),
            Go::Table => table.look_back(),
            Go::Result => table.sum_up(),
            Go::Chart(chart) => table.chart = chart,
            Go::Corp(deck) => {
                *picked = picked.picking(Side::Corp, deck);
                *table = picked.table(Screen::Matchup, &library);
            }
            Go::Runner(deck) => {
                *picked = picked.picking(Side::Runner, deck);
                *table = picked.table(Screen::Matchup, &library);
            }
            Go::Level(level) => {
                picked.level = level;
                *table = picked.table(Screen::Matchup, &library);
            }
            Go::SwitchSides => {
                picked.you = picked.you.opponent();
                picked.surprise = false;
                *table = picked.table(Screen::Matchup, &library);
            }
            Go::Play(deck) => {
                bench.leave(&mut library);
                let side = library.find(deck).map(|list| side_of(list));
                if let Some(side) = side {
                    *picked = picked.picking(side, Some(deck)).settled(&library);
                }
                *table = picked.table(Screen::Matchup, &library);
            }
            Go::Decks => {
                if table.on != Screen::Editor {
                    bench.look_through(table.on, *picked);
                }
                table.on = Screen::Decks;
            }
            Go::Edit(deck) => {
                bench.edit(deck, &mut library);
                table.on = Screen::Editor;
            }
            Go::Start => {
                let seed = seed_from_clock();
                *left = Left::default();
                learned.played = true;
                *playback = Playback::default();
                *table = Table::new(
                    picked.you,
                    picked.decided(seed, &library),
                    picked.level,
                    seed,
                );
            }
            Go::Continue => {
                if let Some((game, shown)) = left.game.take() {
                    (*table, *playback) = (game, shown);
                }
            }
            // The shelf and the reports see to it.
            Go::KeepGame | Go::Settings | Go::ReportCrash | Go::ForgetCrash | Go::ReportProblem => {
            }
            Go::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

/// Everyone who can lead a deck.
pub fn identities() -> impl Iterator<Item = &'static CardDef> {
    let all = cards::all().iter();
    all.filter(|def| matches!(def.card_type, CardType::Identity { .. }) && !def.back)
}

/// The portrait of every identity, small.
#[derive(Resource)]
pub struct Portraits {
    identities: HashMap<Name, Handle<Image>>,
    pub unknown: Handle<Image>,
}

impl FromWorld for Portraits {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let load = |name: &str| assets.load(format!("portraits/{name}.jpg"));
        Self {
            identities: identities().map(|def| (def.id, load(def.id))).collect(),
            unknown: load("corp_back"),
        }
    }
}

impl Portraits {
    pub fn of(&self, who: Name) -> &Handle<Image> {
        self.identities.get(who).unwrap_or(&self.unknown)
    }
}

pub fn identity(list: &Decklist) -> Name {
    let identity = cards::find(&list.deck.identity);
    identity.expect("every deck has one").id
}

#[derive(Clone, Copy, PartialEq, ShaderType)]
struct Frame {
    colour: Vec4,
    /// How far it reaches, how thick its frame is as a part of that, how strongly
    /// it glows, and how bright the picture is.
    shape: Vec4,
}

/// What a small portrait looks like.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Hexagon {
    #[uniform(0)]
    frame: Frame,
    #[texture(1)]
    #[sampler(2)]
    picture: Handle<Image>,
}

impl UiMaterial for Hexagon {
    fn fragment_shader() -> ShaderRef {
        "shaders/portrait.wesl".into()
    }
}

impl Hexagon {
    /// Only its outline.
    pub fn hollow(colour: LinearRgba, picture: Handle<Image>) -> Self {
        Self {
            frame: Frame {
                colour: colour.to_vec4(),
                shape: Vec4::new(10.0, 0.2, 0.0, 0.0),
            },
            picture,
        }
    }

    /// Someone's portrait, with a frame of this colour.
    pub fn portrait(colour: LinearRgba, reach: f32, picture: Handle<Image>) -> Self {
        Self {
            frame: Frame {
                colour: colour.to_vec4(),
                shape: Vec4::new(reach, 0.09, 0.0, 1.0),
            },
            picture,
        }
    }

    /// One that is all one colour. It needs a picture, which is not seen.
    pub fn filled(colour: LinearRgba, reach: f32, picture: Handle<Image>) -> Self {
        Self {
            frame: Frame {
                colour: colour.to_vec4(),
                shape: Vec4::new(reach, 1.0, 0.4, 1.0),
            },
            picture,
        }
    }
}

/// Someone's portrait around this place, in the colour of their faction.
pub fn portrait(
    page: &mut ChildSpawnerCommands,
    who: Name,
    (left, top): (f32, f32),
    reach: f32,
    portraits: &Portraits,
    hexagons: &mut Assets<Hexagon>,
) {
    let picture = portraits.of(who).clone();
    page.spawn((
        MaterialNode(hexagons.add(Hexagon::portrait(accent(who), reach, picture))),
        Node {
            width: px(4.0 * reach),
            height: px(4.0 * reach),
            ..spot(left - 2.0 * reach, top - 2.0 * reach)
        },
        Pickable::IGNORE,
    ));
}

/// Someone to play as or against. `None` is a surprise.
#[derive(Component, Clone, Copy)]
pub struct Choice {
    side: Side,
    who: Option<Name>,
    decks: usize,
    colour: LinearRgba,
    picked: bool,
}

/// A line that picks this deck.
#[derive(Component)]
pub struct Listed(pub DeckId);

impl Choice {
    fn frame(&self, lit: bool) -> Frame {
        let (colour, thick, glow, bright) = match (self.picked, lit) {
            (true, _) => (LinearRgba::rgb(0.95, 0.97, 1.0), 0.15, 0.55, 1.0),
            (_, true) => (LinearRgba::from(LIME), 0.12, 0.5, 1.0),
            _ => (self.colour, 0.08, 0.0, 0.82),
        };
        Frame {
            colour: colour.to_vec4(),
            shape: Vec4::new(REACH, thick, glow, bright),
        }
    }

    fn name(&self) -> &'static str {
        self.who.map_or("A surprise", title)
    }

    fn detail(&self) -> String {
        let Some(who) = self.who else {
            return match self.side {
                Side::Corp => "You find out who it is once you jack in",
                Side::Runner => "You find out who it is once the game begins",
            }
            .to_owned();
        };
        let faction = cards::find(who).and_then(|def| faction_name(def.faction));
        let faction = faction.unwrap_or("No faction");
        format!("{faction}, {}", count(self.decks, "deck"))
    }
}

/// The faction and the identity of a deck.
fn said_of(list: &Decklist) -> String {
    let name = identity(list);
    let faction = cards::find(name).map(|def| def.faction);
    match faction.and_then(faction_name) {
        // Most Corps say it in their name.
        Some(faction) if !title(name).starts_with(faction) => format!("{faction}, {}", title(name)),
        _ => title(name).to_owned(),
    }
}

pub const fn faction_name(faction: Faction) -> Option<&'static str> {
    match faction {
        Faction::Anarch => Some("Anarch"),
        Faction::Criminal => Some("Criminal"),
        Faction::Shaper => Some("Shaper"),
        Faction::HaasBioroid => Some("Haas-Bioroid"),
        Faction::Jinteki => Some("Jinteki"),
        Faction::Nbn => Some("NBN"),
        Faction::WeylandConsortium => Some("Weyland Consortium"),
        Faction::NeutralRunner | Faction::NeutralCorp => None,
    }
}

/// The name of whoever is picked or pointed at, or what there is to say about
/// them.
#[derive(Component)]
pub struct Said {
    side: Side,
    name: bool,
}

/// How many decks of one identity there is room for.
const MOST_NAMES: usize = 7;
/// How far a small portrait reaches from its middle, and how far apart they are.
const REACH: f32 = 38.0;
const APART: Vec2 = Vec2::new(70.0, 61.0);

/// Everyone of one faction who has decks, and those.
type Row = Vec<(Name, Vec<Shelved>)>;

/// Everyone who can be played on one side, in a row for each faction. Those of no
/// faction come last.
fn shelves(side: Side, library: &Library) -> Vec<Row> {
    let mut rows: Vec<(Option<&str>, Row)> = Vec::new();
    for deck in library.playable(side) {
        let who = identity(&deck.1);
        let faction = cards::find(who).and_then(|def| faction_name(def.faction));
        let number = rows.iter().position(|(other, _)| *other == faction);
        let number = number.unwrap_or_else(|| {
            rows.push((faction, Vec::new()));
            rows.len() - 1
        });
        let row = &mut rows[number].1;
        match row.iter_mut().find(|(other, _)| *other == who) {
            Some((_, decks)) => decks.push(deck),
            None => row.push((who, vec![deck])),
        }
    }
    rows.sort_by_key(|(faction, _)| faction.is_none());
    rows.into_iter().map(|(_, row)| row).collect()
}

/// What sets a deck apart from others with the same identity, which its name
/// begins with. Any other is called what whoever made it called it.
pub fn short_name(id: DeckId, list: &Decklist) -> String {
    if !id.is_built_in() {
        return list.name.clone();
    }
    let name = list
        .name
        .split_once(": ")
        .map_or(&*list.name, |(_, own)| own);
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// Draws home or the decks, whenever anything about them changes.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    left: Res<Left>,
    picked: Res<Picked>,
    library: Res<Library>,
    portraits: Res<Portraits>,
    learned: Res<Learned>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    trouble: Res<Trouble>,
    mut faces: ResMut<Assets<Face>>,
    mut hexagons: ResMut<Assets<Hexagon>>,
) {
    let changed = table.is_changed() || theme.is_changed() || trouble.is_changed();
    if !changed || !matches!(table.on, Screen::Home | Screen::Matchup) {
        return;
    }
    let mut pen = Pen {
        letters: &letters,
        theme: *theme,
        faces: &mut faces,
    };
    if table.on == Screen::Home {
        home(&mut commands, &table, &left, *learned, *trouble, &mut pen);
        return;
    }
    for side in [Side::Corp, Side::Runner] {
        decks(
            &mut commands,
            side,
            *picked,
            &library,
            &portraits,
            &mut hexagons,
            &pen,
        );
    }
    commands
        .spawn(centred(at(0.0, -0.06, 0.0)))
        .with_children(|spot| {
            let warning = left.game.as_ref().map(|_| "Ends the game you left");
            let size = Vec2::new(440.0, 112.0);
            // Only Runners jack in.
            let words = match picked.you {
                Side::Runner => "Jack in",
                Side::Corp => "Start",
            };
            pen.wide_key(spot, words, warning, Look::Main, size, Pick::Go(Go::Start));
        });
    commands
        .spawn(centred(at(-3.75, -0.06, 0.0)))
        .with_children(|spot| levels(spot, picked.level, &pen));
    commands
        .spawn((Redrawn, page(Vec2::new(620.0, 104.0), 8)))
        .with_children(|page| {
            pen.way_back(page, Pick::Go(Go::Home));
            page.spawn(first_row(BESIDE_BACK)).with_children(|keys| {
                pen.key(keys, "Decks", &[], Look::Dark, Some(Pick::Go(Go::Decks)));
                let words = match picked.you {
                    Side::Runner => "Play the Corp",
                    Side::Corp => "Play the Runner",
                };
                let switch = Some(Pick::Go(Go::SwitchSides));
                pen.key(keys, words, &[], Look::Dark, switch);
            });
        });
}

/// How good the opponent can be, with the one that is picked lit up.
fn levels(spot: &mut ChildSpawnerCommands, picked: Level, pen: &Pen) {
    let sheet = Node {
        padding: UiRect::axes(px(12), px(10)),
        ..column(AlignItems::Start, 7.0)
    };
    // One for all of them, as the horizon behind it is bright.
    spot.spawn((
        sheet,
        BackgroundColor(PANEL.with_alpha(0.93)),
        Pickable::IGNORE,
    ))
    .with_children(|column| {
        let row = Node {
            column_gap: px(6),
            ..default()
        };
        column.spawn((row, Pickable::IGNORE)).with_children(|row| {
            for level in Level::ALL {
                let (name, _) = about(level);
                pen.choice(
                    row,
                    name,
                    level == picked,
                    136.0,
                    Pick::Go(Go::Level(level)),
                );
            }
        });
        let l = pen.letters;
        let (_, says) = about(picked);
        column.spawn(l.text(says, Size::Small, SOFT));
    });
}

/// What a level is called, and what to expect of it.
const fn about(level: Level) -> (&'static str, &'static str) {
    match level {
        Level::Easy => ("Easy", "Your opponent makes plenty of mistakes"),
        Level::Normal => ("Normal", "Your opponent slips up now and then"),
        Level::Hard => ("Hard", "Your opponent plays its best"),
    }
}

/// Something whose middle is on a point of the table.
pub fn centred(spot: Vec3) -> impl Bundle {
    (
        Redrawn,
        Pin(spot),
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
        UiTransform::from_translation(Val2::percent(-50.0, -50.0)),
        GlobalZIndex(8),
        Pickable::IGNORE,
    )
}

/// A part of the window this big, from its top left corner.
pub fn page(size: Vec2, over: i32) -> impl Bundle {
    (
        kept_at(0.0, 0.0),
        Node {
            width: px(size.x),
            height: px(size.y),
            ..spot(0.0, 0.0)
        },
        GlobalZIndex(over),
        Pickable::IGNORE,
    )
}

/// Darkens the place behind a page, which is only a backdrop there.
pub fn backdrop(dark: f32) -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: percent(100),
            ..spot(0.0, 0.0)
        },
        BackgroundColor(PANEL.with_alpha(dark)),
        GlobalZIndex(5),
        Pickable::IGNORE,
    )
}

/// Somewhere on the screen, counted in from a corner of what it is in.
pub fn spot(left: f32, top: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(left),
        top: px(top),
        ..default()
    }
}

/// The same from the right.
pub fn spot_right(right: f32, top: f32) -> Node {
    Node {
        left: auto(),
        right: px(right),
        ..spot(0.0, top)
    }
}

/// What there is to learn from.
const LESSONS: &str = "Seven short lessons";

fn home(
    commands: &mut Commands,
    table: &Table,
    left: &Left,
    learned: Learned,
    trouble: Trouble,
    pen: &mut Pen,
) {
    let l = pen.letters;
    commands.spawn((
        Redrawn,
        Node {
            position_type: PositionType::Absolute,
            width: percent(56),
            height: percent(100),
            ..default()
        },
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::percent(PANEL.with_alpha(0.92), 0.0),
            ColorStop::percent(PANEL.with_alpha(0.0), 100.0),
        ])),
        Pickable::IGNORE,
    ));
    commands
        .spawn((Redrawn, page(Vec2::new(1120.0, HEIGHT), 8)))
        .with_children(|page| {
            page.spawn((spot(108.0, 78.0), Pickable::IGNORE))
                .with_child(l.text("ICEBREACH", Size::Name, INK));
            let about = match table.you() {
                Side::Runner => "Break in. Steal the agendas. Get out.",
                Side::Corp => "Build servers. Score agendas. Keep them out.",
            };
            page.spawn((spot(116.0, 212.0), Pickable::IGNORE))
                .with_child(l.text(about, Size::Figure, SOFT));
            let size = Vec2::new(480.0, 108.0);
            page.spawn((spot(112.0, 336.0), Pickable::IGNORE))
                .with_children(|spot| match &left.game {
                    Some((game, _)) => {
                        let stands = standing(game);
                        pen.wide_key(
                            spot,
                            "Continue",
                            Some(&stands),
                            Look::Main,
                            size,
                            Pick::Go(Go::Continue),
                        );
                    }
                    None => {
                        let about = Some("Pick a Runner and a Corp");
                        let to = Pick::Go(Go::Matchup);
                        pen.wide_key(spot, "Play", about, Look::Main, size, to);
                    }
                });
            // Those who have played before find it further down.
            let new = left.game.is_none() && learned.is_new();
            if new {
                page.spawn((spot(620.0, 336.0), Pickable::IGNORE))
                    .with_children(|spot| {
                        let to = Pick::Go(Go::Learn);
                        let about = Some(LESSONS);
                        pen.wide_key(spot, "Learn to play", about, Look::Other, size, to);
                    });
            }
            if let Some(lost) = &left.lost {
                let sorry = match lost {
                    Lost::Changed(_) => {
                        "The game you left can't go on. The cards or rules have changed since."
                    }
                    Lost::Broken(_) => "The game you left can't go on. Its file can't be read.",
                };
                page.spawn((spot(116.0, 455.0), Pickable::IGNORE))
                    .with_child(l.text(sorry, Size::Words, INK));
            }
            page.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(14),
                    ..spot(112.0, 490.0)
                },
                Pickable::IGNORE,
            ))
            .with_children(|rows| {
                if left.game.is_some() {
                    pen.row(rows, "Play", "Pick a Runner and a Corp", Go::Matchup);
                }
                let about = "Build your own, or look through the others";
                pen.row(rows, "Decks", about, Go::Decks);
                if !new {
                    pen.row(rows, "Learn to play", LESSONS, Go::Learn);
                }
                pen.row(rows, "Settings", "", Go::Settings);
                pen.row(rows, "Credits", "Every card and its artist", Go::Credits);
                pen.row(rows, "Quit", "", Go::Quit);
            });
            // What there is to say about it, and why it may be nothing.
            let sorry = match trouble {
                Trouble::None => None,
                Trouble::Crashed => Some(("Icebreach crashed last time.", "")),
                Trouble::CutOff => Some((
                    "Icebreach was cut off last time.",
                    "If the computer was shut down",
                )),
            };
            if let Some((sorry, unless)) = sorry {
                page.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(14),
                        width: px(450),
                        padding: UiRect::axes(px(22), px(18)),
                        border: UiRect::left(px(4)),
                        ..spot(640.0, 490.0)
                    },
                    BackgroundColor(PANEL.with_alpha(0.9)),
                    BorderColor::all(LIME),
                    Pickable::IGNORE,
                ))
                .with_children(|rows| {
                    rows.spawn(l.text(sorry, Size::Words, INK));
                    let about = "Opens a page on GitHub to fill in";
                    pen.row(rows, "Report it", about, Go::ReportCrash);
                    pen.row(rows, "Dismiss", unless, Go::ForgetCrash);
                });
            }
            page.spawn((spot(112.0, 1026.0), Pickable::IGNORE))
                .with_child(l.text(
                &format!(
                    "Version {VERSION}. Unofficial and free. Cards and art by Null Signal Games \
                         and its artists."
                ),
                Size::Small,
                SOFT,
            ));
        });
    // Whose deck is on the table.
    let deck = match table.you() {
        Side::Runner => &*table.players.runner,
        Side::Corp => &*table.players.corp,
    };
    commands
        .spawn(centred(at(LAST.x, LAST.y - 2.42, 0.0)))
        .with_children(|spot| {
            let size = Vec2::new(620.0, 84.0);
            pen.shape(spot, None, Look::Dark, Cut::Pointed, size, |inside, l| {
                inside
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: px(3),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|words| {
                        words.spawn(l.text(&deck.name, Size::Figure, INK));
                        words.spawn(l.text(&said_of(deck), Size::Small, SOFT));
                    });
            });
        });
}

/// Where a game was left.
fn standing(game: &Table) -> String {
    let scene = &game.scene;
    let they = title(game.identity(scene.you.opponent()));
    let they = icebreach_play::show::short(they);
    let (yours, theirs) = match scene.you {
        Side::Runner => (scene.points, scene.board.points),
        Side::Corp => (scene.board.points, scene.points),
    };
    format!("Against {they}, {yours} points to {theirs}")
}

/// Everyone who can be played on one side, and the decks of whoever is picked,
/// beside their card.
fn decks(
    commands: &mut Commands,
    side: Side,
    picked: Picked,
    library: &Library,
    portraits: &Portraits,
    hexagons: &mut Assets<Hexagon>,
    pen: &Pen,
) {
    const MARGIN: f32 = 36.0;
    /// Where the deck names begin, past the widest row of portraits.
    const NAMES: f32 = 590.0;
    const WIDE: f32 = 950.0;
    // The opponent's are at the right, and run from there to the left.
    let theirs = side != picked.you;
    let (seat, inwards) = if theirs {
        (THEIR_SEAT, -1.0)
    } else {
        (YOUR_SEAT, 1.0)
    };
    let tall = SEAT * CARD * PIXELS;
    let edge = seat + Vec2::new(inwards * SEAT / 2.0, SEAT * CARD / 2.0);
    let across = if theirs { -100.0 } else { 0.0 };
    let rows = shelves(side, library);
    let is_picked = |(id, _): &Shelved| !(theirs && picked.surprise) && picked.has(*id);
    let mut everyone = rows.iter().flatten();
    let now = everyone.find(|(_, decks)| decks.iter().any(is_picked));
    let choice = |of: Option<&(Name, Vec<Shelved>)>| Choice {
        side,
        who: of.map(|(who, _)| *who),
        decks: of.map_or(0, |(_, decks)| decks.len()),
        colour: of.map_or(LinearRgba::rgb(0.3, 0.36, 0.6), |(who, _)| accent(who)),
        picked: of.map(|(who, _)| who) == now.map(|(who, _)| who),
    };
    let go = |id| match side {
        Side::Runner => Go::Runner(id),
        Side::Corp => Go::Corp(id),
    };
    // Counted from the card, which is at the right of the opponent's.
    let from_card = |distance: f32, wide: f32| {
        if theirs {
            WIDE - distance - wide
        } else {
            distance
        }
    };
    commands
        .spawn((
            Redrawn,
            Pin(at(edge.x, edge.y, 0.0)),
            Node {
                position_type: PositionType::Absolute,
                width: px(WIDE),
                height: px(tall),
                ..default()
            },
            UiTransform::from_translation(Val2::percent(across, 0.0)),
            drawer(theirs),
            GlobalZIndex(7),
            Pickable::IGNORE,
        ))
        .with_children(|band| {
            let l = pen.letters;
            let heading = Node {
                position_type: PositionType::Absolute,
                top: px(16),
                left: if theirs { auto() } else { px(MARGIN) },
                right: if theirs { px(MARGIN) } else { auto() },
                flex_direction: FlexDirection::Column,
                align_items: if theirs {
                    AlignItems::End
                } else {
                    AlignItems::Start
                },
                row_gap: px(3),
                ..default()
            };
            band.spawn((heading, Pickable::IGNORE))
                .with_children(|words| {
                    let now = choice(now);
                    let said = |name| Said { side, name };
                    words.spawn((said(true), l.text(now.name(), Size::Title, INK)));
                    words.spawn((said(false), l.text(&now.detail(), Size::Words, SOFT)));
                });
            for (number, row) in rows.iter().enumerate() {
                // The surprise is in the last row.
                let surprise = theirs && number == rows.len() - 1;
                let all = row.iter().map(Some).chain(surprise.then_some(None));
                let count = row.len() + usize::from(surprise);
                for (column, someone) in all.enumerate() {
                    // Both sides read from left to right.
                    let column = if theirs { count - 1 - column } else { column };
                    // Every other row stands between the portraits of the last.
                    let aside = if number % 2 == 1 { 0.5 } else { 0.0 };
                    let distance = MARGIN - 3.0 + (column as f32 + aside) * APART.x;
                    let place = spot(from_card(distance, APART.x), 98.0 + number as f32 * APART.y);
                    let choice = choice(someone);
                    let picture = choice
                        .who
                        .map_or(&portraits.unknown, |who| portraits.of(who));
                    let picture = picture.clone();
                    // Picking someone again keeps the deck they have.
                    let decks = someone.map(|(_, decks)| decks.iter());
                    let deck = decks.and_then(|mut decks| {
                        decks.clone().find(|deck| is_picked(deck)).or(decks.next())
                    });
                    let mut cell = band.spawn((
                        choice,
                        Hovered(false),
                        Node {
                            width: px(APART.x),
                            height: px(APART.y),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..place
                        },
                        ZIndex(i32::from(choice.picked)),
                    ));
                    cell.with_child((
                        MaterialNode(hexagons.add(Hexagon {
                            frame: choice.frame(false),
                            picture,
                        })),
                        Node {
                            position_type: PositionType::Absolute,
                            width: px(4.0 * REACH),
                            height: px(4.0 * REACH),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    if someone.is_none() {
                        cell.with_child(l.text("?", Size::Purse, Color::WHITE));
                    }
                    cell.observe(pointed_at).observe(left_alone);
                    picked_by(&mut cell, Pick::Go(go(deck.map(|(id, _)| *id))));
                }
            }
            let Some((_, decks)) = now else { return };
            let wide = WIDE - NAMES;
            band.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..spot(from_card(NAMES, wide), 98.0)
                },
                Pickable::IGNORE,
            ))
            .with_children(|names| {
                let most = if decks.len() > MOST_NAMES {
                    MOST_NAMES - 1
                } else {
                    MOST_NAMES
                };
                // The one that is picked is always among them.
                let further = decks.iter().skip(most).find(|deck| is_picked(deck));
                let first = decks.iter().take(most - usize::from(further.is_some()));
                for deck in first.chain(further) {
                    let pick = Pick::Go(go(Some(deck.0)));
                    let line = pen.choice(
                        names,
                        &short_name(deck.0, &deck.1),
                        is_picked(deck),
                        wide,
                        pick,
                    );
                    if !theirs {
                        names.commands_mut().entity(line).insert(Listed(deck.0));
                    }
                }
                if decks.len() > most {
                    let more = format!("{} more", decks.len() - most);
                    pen.choice(names, &more, false, wide, Pick::Go(Go::Decks));
                }
            });
        });
}

/// Dark behind the decks, as if they were pulled out from behind the card.
fn drawer(to_the_left: bool) -> BackgroundGradient {
    let stops = [(0.93, 0.0), (0.86, 88.0), (0.0, 100.0)];
    let stops = stops.map(|(dark, along)| ColorStop::percent(PANEL.with_alpha(dark), along));
    BackgroundGradient::from(if to_the_left {
        LinearGradient::to_left(stops.into())
    } else {
        LinearGradient::to_right(stops.into())
    })
}

/// Lights whoever is being pointed at, and says who they are.
pub fn point_out(
    choices: Query<(Ref<Hovered>, &Choice, &Children)>,
    hexagons: Query<&MaterialNode<Hexagon>>,
    mut materials: ResMut<Assets<Hexagon>>,
    mut said: Query<(&Said, &mut Text, &mut TextColor)>,
) {
    if choices.iter().all(|(hovered, ..)| !hovered.is_changed()) {
        return;
    }
    for (hovered, choice, children) in &choices {
        let frame = choice.frame(hovered.0);
        for hexagon in hexagons.iter_many(children).flatten() {
            let changed = materials
                .get(&hexagon.0)
                .is_some_and(|now| now.frame != frame);
            if changed && let Some(mut material) = materials.get_mut(&hexagon.0) {
                material.frame = frame;
            }
        }
    }
    for (said, mut text, mut colour) in &mut said {
        let ours = || {
            choices
                .iter()
                .filter(|(_, choice, _)| choice.side == said.side)
        };
        let pointed = ours().find(|(hovered, choice, _)| hovered.0 && !choice.picked);
        let now = pointed.or_else(|| ours().find(|(_, choice, _)| choice.picked));
        let Some((_, choice, _)) = now else { continue };
        let lit = pointed.is_some() && said.name;
        let words = if said.name {
            choice.name().to_owned()
        } else {
            choice.detail()
        };
        text.set_if_neq(Text(words));
        let usual = if said.name { INK } else { SOFT };
        colour.set_if_neq(TextColor(if lit { LIME } else { usual }));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::Path;

    use icebreach_play::Lesson;

    use super::*;

    #[test]
    fn every_deck_has_a_place_and_everyone_a_portrait() {
        let portraits = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/portraits");
        assert!(portraits.join("corp_back.jpg").exists());
        for side in [Side::Corp, Side::Runner] {
            let library = Library::new(None);
            let rows = shelves(side, &library);
            assert!(rows.len() <= 5 && rows.iter().all(|row| row.len() <= 7));
            // Anyone may lead a deck that the player makes.
            for who in identities().filter(|def| def.side == side) {
                let who = who.id;
                assert!(portraits.join(format!("{who}.jpg")).exists(), "{who}");
            }
            let everyone = || rows.iter().flatten();
            let decks: usize = everyone().map(|(_, decks)| decks.len()).sum();
            assert_eq!(decks, library.built_in(side).count());
            for (who, decks) in everyone() {
                // More would not fit beside the portraits.
                assert!(decks.len() <= MOST_NAMES, "{who}");
                let names: HashSet<_> = decks
                    .iter()
                    .map(|(id, list)| short_name(*id, list))
                    .collect();
                assert_eq!(names.len(), decks.len(), "{who} has two decks of one name");
            }
        }
    }

    #[test]
    fn a_surprise_is_any_corp_and_leaves_the_runner_alone() {
        let mut picked = Picked::default();
        let library = Library::new(None);
        assert_eq!(picked.decided(7, &library), picked.players(&library));
        picked.surprise = true;
        let corps = library.built_in(Side::Corp).count();
        let decided = (0..corps as u64).map(|seed| picked.decided(seed, &library));
        let decided: Vec<_> = decided.collect();
        for (_, list) in library.built_in(Side::Corp) {
            assert!(decided.iter().any(|players| players.corp == list));
        }
        let runner = picked.players(&library).runner;
        assert!(decided.iter().all(|players| players.runner == runner));
    }

    /// The screens, with a game just begun.
    fn playing() -> App {
        let picked = Picked::default();
        let library = Library::new(None);
        let players = picked.players(&library);
        let mut app = App::new();
        app.insert_resource(Table::new(Side::Runner, players, Level::Hard, 5))
            .insert_resource(picked)
            .insert_resource(library)
            .init_resource::<Bench>()
            .init_resource::<Playback>()
            .init_resource::<Left>()
            .init_resource::<Open>()
            .init_resource::<Learned>()
            .add_message::<Pick>()
            .add_systems(Update, (go, crate::lesson::note).chain());
        app
    }

    #[test]
    fn a_game_that_is_left_goes_on_where_it_was() {
        let mut app = playing();
        let mut table = app.world_mut().resource_mut::<Table>();
        table.skip(6);
        let credits = table.scene.credits;
        let mut to = |to| {
            app.world_mut().write_message(Pick::Go(to));
            app.update();
            let table = app.world().resource::<Table>();
            let kept = app.world().resource::<Left>().game.is_some();
            (table.on, table.scene.credits, kept)
        };
        assert_eq!(to(Go::Home), (Screen::Home, 0, true));
        assert_eq!(to(Go::Matchup), (Screen::Matchup, 0, true));
        assert_eq!(to(Go::Corp(None)), (Screen::Matchup, 0, true));
        assert_eq!(to(Go::Home), (Screen::Home, 0, true));
        assert_eq!(to(Go::Continue), (Screen::Game, credits, false));
        assert_eq!(to(Go::Matchup), (Screen::Matchup, 0, true));
        let (on, _, kept) = to(Go::Start);
        assert_eq!((on, kept), (Screen::Game, false));
    }

    #[test]
    fn a_lesson_leaves_the_game_that_was_left_alone() {
        let mut app = playing();
        let mut to = |to| {
            app.world_mut().write_message(Pick::Go(to));
            app.update();
            let table = app.world().resource::<Table>();
            let kept = app.world().resource::<Left>().game.is_some();
            (table.on, table.lesson, kept)
        };
        let first = Some(Lesson::FirstRun);
        to(Go::Home);
        assert_eq!(to(Go::Learn), (Screen::Learn, first, true));
        let danger = (Screen::Learn, Some(Lesson::Danger), true);
        assert_eq!(to(Go::Lesson(Lesson::Danger)), danger);
        assert_eq!(to(Go::Teach(Lesson::FirstRun)), (Screen::Game, first, true));
        assert_eq!(to(Go::Learn), (Screen::Learn, first, true));
        to(Go::Teach(Lesson::FirstRun));
        assert_eq!(to(Go::Home), (Screen::Home, None, true));
        to(Go::Teach(Lesson::BluffAndDefend));
        let first = to(Go::FirstGame(Side::Corp));
        assert_eq!(first, (Screen::Matchup, None, true));
        assert_eq!(to(Go::Continue), (Screen::Game, None, false));
        let picked = app.world().resource::<Picked>();
        assert_eq!((picked.you, picked.level), (Side::Corp, Level::Easy));
    }
}
