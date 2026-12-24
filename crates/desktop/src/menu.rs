//! What comes before a game: home, and where the decks are picked. Both are the
//! same table with nobody playing at it yet.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::{Faction, Side, cards};
use icebreach_play::show::{Name, title};
use icebreach_play::{Decklist, Matchup, all_decks};

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::choices::{Cut, Face, Look, Pen, picked_by};
use crate::game::{Go, Pick, Playback, Screen, Table, seed_from_clock};
use crate::hud::{INK, LIME, Letters, PANEL, Pin, Redrawn, SOFT, Size};
use crate::layout::{CARD, CORP_SEAT, LAST, RUNNER_SEAT, SEAT};
use crate::settings::{Backgrounds, Open};
use crate::table::{VIEW, at};
use crate::theme::{Theme, accent, home_of};

pub fn plugin(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<Hexagon>::default())
        .init_resource::<Portraits>()
        .init_resource::<Left>();
}

/// The decks for the next game.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked {
    pub matchup: Matchup,
    /// The Corp is only decided when the game begins.
    pub surprise: bool,
}

impl Default for Picked {
    fn default() -> Self {
        Self {
            matchup: Matchup::ANARCH_AGAINST_WEYLAND,
            surprise: false,
        }
    }
}

impl Picked {
    /// The two decks of a new game.
    fn decided(self, seed: u64) -> Matchup {
        if !self.surprise {
            return self.matchup;
        }
        let corps: Vec<_> = all_decks(Side::Corp).map(|(file, _)| file).collect();
        let number = usize::try_from(seed % corps.len() as u64).expect("there are few decks");
        self.matchup.with(Side::Corp, corps[number])
    }
}

/// The game that was left to come here, just as it was.
#[derive(Resource, Default)]
pub struct Left(Option<(Table, Playback)>);

impl Left {
    /// Home, with whoever is in the middle of a game or was picked last.
    pub fn home(&self, picked: Picked) -> Table {
        match &self.0 {
            Some((game, _)) => Table::empty(Screen::Home, game.matchup, false),
            None => Table::empty(Screen::Home, picked.matchup, picked.surprise),
        }
    }
}

/// Goes wherever the player wants to.
pub fn go(
    mut picks: MessageReader<Pick>,
    mut table: ResMut<Table>,
    mut playback: ResMut<Playback>,
    mut picked: ResMut<Picked>,
    mut left: ResMut<Left>,
    mut settings: ResMut<Open>,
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
            Go::Home | Go::Matchup => {
                let empty = Table::empty(Screen::Matchup, picked.matchup, picked.surprise);
                let before = std::mem::replace(&mut *table, empty);
                let shown = std::mem::take(&mut *playback);
                if before.unfinished() {
                    left.0 = Some((before, shown));
                }
                if to == Go::Home {
                    *table = left.home(*picked);
                }
            }
            Go::Corp(deck) => {
                picked.surprise = deck.is_none();
                if let Some(deck) = deck {
                    picked.matchup = picked.matchup.with(Side::Corp, deck);
                }
                *table = Table::empty(Screen::Matchup, picked.matchup, picked.surprise);
            }
            Go::Runner(deck) => {
                picked.matchup = picked.matchup.with(Side::Runner, deck);
                *table = Table::empty(Screen::Matchup, picked.matchup, picked.surprise);
            }
            Go::Start => {
                let seed = seed_from_clock();
                left.0 = None;
                *playback = Playback::default();
                *table = Table::new(picked.decided(seed), seed);
            }
            Go::Continue => {
                if let Some((game, shown)) = left.0.take() {
                    (*table, *playback) = (game, shown);
                }
            }
            Go::Settings => {}
            Go::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

/// The portrait of every identity that has a deck, small.
#[derive(Resource)]
pub struct Portraits {
    identities: HashMap<Name, Handle<Image>>,
    unknown: Handle<Image>,
}

impl FromWorld for Portraits {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let load = |name: &str| assets.load(format!("portraits/{name}.jpg"));
        let identities = [Side::Corp, Side::Runner].into_iter().flat_map(all_decks);
        let identities = identities.map(|(_, list)| {
            let name = identity(list);
            (name, load(name))
        });
        Self {
            identities: identities.collect(),
            unknown: load("corp_back"),
        }
    }
}

fn identity(list: &Decklist) -> Name {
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

/// A deck that can be picked. `None` is a surprise.
#[derive(Component, Clone, Copy)]
pub struct Choice {
    side: Side,
    deck: Option<&'static Decklist>,
    colour: LinearRgba,
    picked: bool,
}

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
        self.deck.map_or("A surprise", |list| &list.name)
    }

    fn detail(&self) -> String {
        match self.deck {
            Some(list) => said_of(list),
            None => "You find out who it is once you jack in".to_owned(),
        }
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

const fn faction_name(faction: Faction) -> Option<&'static str> {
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

/// The name of the deck that is picked or pointed at, or what there is to say
/// about it.
#[derive(Component)]
pub struct Said {
    side: Side,
    name: bool,
}

/// How far a small portrait reaches from its middle, and how far apart they are.
const REACH: f32 = 41.0;
const APART: Vec2 = Vec2::new(76.0, 66.0);

/// The decks of one side in rows, one for each faction, and those of no faction.
fn shelves(side: Side) -> (Vec<Vec<Deck>>, Vec<Deck>) {
    let mut factions: Vec<(Faction, Vec<Deck>)> = Vec::new();
    let mut others = Vec::new();
    for (file, list) in all_decks(side) {
        let faction = cards::find(identity(list)).map(|def| def.faction);
        match faction.filter(|faction| faction_name(*faction).is_some()) {
            None => others.push((file, list)),
            Some(faction) => match factions.iter_mut().find(|(other, _)| *other == faction) {
                Some((_, row)) => row.push((file, list)),
                None => factions.push((faction, vec![(file, list)])),
            },
        }
    }
    (factions.into_iter().map(|(_, row)| row).collect(), others)
}

/// A deck and the name of its file.
type Deck = (&'static str, &'static Decklist);

/// Draws home or the decks, whenever the table changes to them.
pub fn draw(
    mut commands: Commands,
    table: Res<Table>,
    left: Res<Left>,
    picked: Res<Picked>,
    portraits: Res<Portraits>,
    letters: Res<Letters>,
    theme: Res<Theme>,
    mut faces: ResMut<Assets<Face>>,
    mut hexagons: ResMut<Assets<Hexagon>>,
) {
    if !table.is_changed() || table.on == Screen::Game {
        return;
    }
    let mut pen = Pen {
        letters: &letters,
        theme: *theme,
        faces: &mut faces,
    };
    if table.on == Screen::Home {
        home(&mut commands, &table, &left, &mut pen);
        return;
    }
    for side in [Side::Corp, Side::Runner] {
        decks(
            &mut commands,
            side,
            *picked,
            &portraits,
            &mut hexagons,
            &pen,
        );
    }
    commands
        .spawn(centred(at(0.0, -0.06, 0.0)))
        .with_children(|spot| {
            let warning = left.0.as_ref().map(|_| "Ends the game you left");
            let size = Vec2::new(440.0, 112.0);
            pen.wide_key(spot, "Jack in", warning, size, Pick::Go(Go::Start));
        });
    commands
        .spawn(centred(at(6.17, -3.5, 0.0)))
        .with_children(|spot| {
            pen.key(spot, "Back", &[], Look::Dark, Some(Pick::Go(Go::Home)));
        });
}

/// Keeps the pictures of every place at hand while decks are picked, so that the
/// table never goes dark while it changes.
pub fn keep_places(
    table: Res<Table>,
    backgrounds: Res<Backgrounds>,
    assets: Res<AssetServer>,
    mut kept: Local<Vec<Handle<Image>>>,
) {
    if table.on != Screen::Matchup || *backgrounds != Backgrounds::Factions {
        kept.clear();
    } else if kept.is_empty() {
        let decks = [Side::Corp, Side::Runner].into_iter().flat_map(all_decks);
        let files: HashSet<_> = decks
            .flat_map(|(_, list)| home_of(identity(list)).files())
            .collect();
        kept.extend(files.into_iter().map(|file| assets.load(file)));
    }
}

/// Something whose middle is on a point of the table.
fn centred(spot: Vec3) -> impl Bundle {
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

/// Somewhere on the screen, counted in from a corner of what it is in.
fn spot(left: f32, top: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(left),
        top: px(top),
        ..default()
    }
}

fn home(commands: &mut Commands, table: &Table, left: &Left, pen: &mut Pen) {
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
        .spawn((
            Redrawn,
            Pin(at(-VIEW.x / 2.0, VIEW.y / 2.0, 0.0)),
            Node {
                width: px(960),
                height: px(1080),
                ..spot(0.0, 0.0)
            },
            GlobalZIndex(8),
            Pickable::IGNORE,
        ))
        .with_children(|page| {
            page.spawn((spot(108.0, 78.0), Pickable::IGNORE))
                .with_child(l.text("ICEBREACH", Size::Name, INK));
            page.spawn((spot(116.0, 212.0), Pickable::IGNORE))
                .with_child(l.text("Break in. Steal the agendas. Get out.", Size::Figure, SOFT));
            let size = Vec2::new(480.0, 108.0);
            page.spawn((spot(112.0, 336.0), Pickable::IGNORE))
                .with_children(|spot| match &left.0 {
                    Some((game, _)) => {
                        let stands = standing(game);
                        pen.wide_key(
                            spot,
                            "Continue",
                            Some(&stands),
                            size,
                            Pick::Go(Go::Continue),
                        );
                    }
                    None => {
                        let about = Some("Pick a Runner and a Corp");
                        pen.wide_key(spot, "Play", about, size, Pick::Go(Go::Matchup));
                    }
                });
            page.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(14),
                    ..spot(112.0, 490.0)
                },
                Pickable::IGNORE,
            ))
            .with_children(|rows| {
                if left.0.is_some() {
                    pen.row(rows, "Play", "Pick a Runner and a Corp", Go::Matchup);
                }
                pen.row(rows, "Settings", "", Go::Settings);
                pen.row(rows, "Quit", "", Go::Quit);
            });
            page.spawn((spot(112.0, 1026.0), Pickable::IGNORE))
                .with_child(l.text(
                    "Unofficial and free. Cards and art by Null Signal Games and its artists.",
                    Size::Small,
                    SOFT,
                ));
        });
    // Whose deck is on the table.
    let deck = table.matchup.runner();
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
    let corp = title(scene.board.identity);
    let corp = corp.split_once(':').map_or(corp, |(short, _)| short);
    let (yours, theirs) = (scene.points, scene.board.points);
    format!("Against {corp}, {yours} points to {theirs}")
}

/// Every deck of one side, beside the identity of the one that is picked.
fn decks(
    commands: &mut Commands,
    side: Side,
    picked: Picked,
    portraits: &Portraits,
    hexagons: &mut Assets<Hexagon>,
    pen: &Pen,
) {
    let corp = side == Side::Corp;
    let (seat, inwards) = if corp {
        (CORP_SEAT, -1.0)
    } else {
        (RUNNER_SEAT, 1.0)
    };
    let tall = SEAT * CARD * 135.0;
    let edge = seat + Vec2::new(inwards * SEAT / 2.0, SEAT * CARD / 2.0);
    let (rows, others) = shelves(side);
    let wide = 980.0;
    let across = if corp { -100.0 } else { 0.0 };
    let deck = if corp {
        (!picked.surprise).then(|| picked.matchup.corp())
    } else {
        Some(picked.matchup.runner())
    };
    commands
        .spawn((
            Redrawn,
            Pin(at(edge.x, edge.y, 0.0)),
            Node {
                position_type: PositionType::Absolute,
                width: px(wide),
                height: px(tall),
                ..default()
            },
            UiTransform::from_translation(Val2::percent(across, 0.0)),
            drawer(corp),
            GlobalZIndex(7),
            Pickable::IGNORE,
        ))
        .with_children(|band| {
            let margin = 44.0;
            let heading = Node {
                position_type: PositionType::Absolute,
                top: px(26),
                left: if corp { auto() } else { px(margin) },
                right: if corp { px(margin) } else { auto() },
                flex_direction: FlexDirection::Column,
                align_items: if corp {
                    AlignItems::End
                } else {
                    AlignItems::Start
                },
                row_gap: px(5),
                ..default()
            };
            let now = Choice {
                side,
                deck,
                colour: LinearRgba::WHITE,
                picked: true,
            };
            band.spawn((heading, Pickable::IGNORE))
                .with_children(|words| {
                    let l = pen.letters;
                    let said = |name| Said { side, name };
                    words.spawn((said(true), l.text(now.name(), Size::Title, INK)));
                    words.spawn((said(false), l.text(&now.detail(), Size::Words, SOFT)));
                });
            let mut hang = |column: f32, row: usize, deck: Option<Deck>| {
                let list = deck.map(|(_, list)| list);
                let name = list.map(identity);
                let choice = Choice {
                    side,
                    deck: list,
                    colour: name.map_or(LinearRgba::rgb(0.3, 0.36, 0.6), accent),
                    picked: match deck {
                        Some((file, _)) => !(corp && picked.surprise) && picked.matchup.has(file),
                        None => picked.surprise,
                    },
                };
                let file = deck.map(|(file, _)| file);
                let to = match (corp, file) {
                    (false, Some(file)) => Go::Runner(file),
                    (_, file) => Go::Corp(file),
                };
                // Every other row stands between the portraits of the last.
                let aside = if row % 2 == 1 { 0.5 } else { 0.0 };
                let from_edge = margin - 4.0 + (column + aside) * APART.x;
                let left = if corp {
                    wide - from_edge - APART.x
                } else {
                    from_edge
                };
                let mut cell = band.spawn((
                    choice,
                    Hovered(false),
                    Node {
                        width: px(APART.x),
                        height: px(APART.y),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..spot(left, 118.0 + row as f32 * APART.y)
                    },
                    ZIndex(i32::from(choice.picked)),
                ));
                let picture = name.and_then(|name| portraits.identities.get(name));
                cell.with_child((
                    MaterialNode(hexagons.add(Hexagon {
                        frame: choice.frame(false),
                        picture: picture.unwrap_or(&portraits.unknown).clone(),
                    })),
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(4.0 * REACH),
                        height: px(4.0 * REACH),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                if deck.is_none() {
                    cell.with_child(pen.letters.text("?", Size::Purse, Color::WHITE));
                }
                cell.observe(pointed_at).observe(left_alone);
                picked_by(&mut cell, Pick::Go(to));
            };
            for (number, row) in rows.iter().enumerate() {
                for (column, deck) in row.iter().enumerate() {
                    // Both sides read from left to right.
                    let column = if corp { row.len() - 1 - column } else { column };
                    hang(column as f32, number, Some(*deck));
                }
            }
            // Those of no faction stand at the end.
            let end = rows.iter().map(Vec::len).max().unwrap_or(0) as f32 + 0.35;
            let surprise = corp.then_some(None);
            let others = surprise.into_iter().chain(others.into_iter().map(Some));
            for (row, deck) in others.enumerate() {
                hang(end, row, deck);
            }
        });
}

/// Dark behind the decks, as if they were pulled out from behind the card.
fn drawer(to_the_left: bool) -> BackgroundGradient {
    let stops = [(0.93, 0.0), (0.88, 62.0), (0.0, 100.0)];
    let stops = stops.map(|(dark, along)| ColorStop::percent(PANEL.with_alpha(dark), along));
    BackgroundGradient::from(if to_the_left {
        LinearGradient::to_left(stops.into())
    } else {
        LinearGradient::to_right(stops.into())
    })
}

/// Lights the deck being pointed at, and says what it is.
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
    use std::path::Path;

    use super::*;

    #[test]
    fn every_deck_has_a_place_and_a_portrait() {
        let portraits = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/portraits");
        assert!(portraits.join("corp_back.jpg").exists());
        for side in [Side::Corp, Side::Runner] {
            let (rows, others) = shelves(side);
            assert!(rows.iter().all(|row| row.len() <= 10));
            assert!(rows.len() <= 4 && others.len() < 4);
            let shown = rows.iter().flatten().chain(&others);
            assert_eq!(shown.clone().count(), all_decks(side).count());
            for (file, list) in shown {
                let portrait = portraits.join(format!("{}.jpg", identity(list)));
                assert!(portrait.exists(), "{file} has no portrait");
            }
        }
    }

    #[test]
    fn a_surprise_is_any_corp_and_leaves_the_runner_alone() {
        let mut picked = Picked::default();
        assert_eq!(picked.decided(7), picked.matchup);
        picked.surprise = true;
        let corps = all_decks(Side::Corp).count();
        let decided: Vec<_> = (0..corps as u64).map(|seed| picked.decided(seed)).collect();
        for (_, list) in all_decks(Side::Corp) {
            assert!(decided.iter().any(|matchup| matchup.corp() == list));
        }
        let runner = picked.matchup.runner();
        assert!(decided.iter().all(|matchup| matchup.runner() == runner));
    }

    #[test]
    fn a_game_that_is_left_goes_on_where_it_was() {
        let mut app = App::new();
        let picked = Picked::default();
        let mut table = Table::new(picked.matchup, 5);
        table.skip(6);
        let credits = table.scene.credits;
        app.insert_resource(table)
            .insert_resource(picked)
            .init_resource::<Playback>()
            .init_resource::<Left>()
            .init_resource::<Open>()
            .add_message::<Pick>()
            .add_systems(Update, go);
        let mut to = |to| {
            app.world_mut().write_message(Pick::Go(to));
            app.update();
            let table = app.world().resource::<Table>();
            let kept = app.world().resource::<Left>().0.is_some();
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
}
