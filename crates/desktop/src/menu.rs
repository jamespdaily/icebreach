//! What comes before a game: home, and where the decks are picked. Both are the
//! same table with nobody playing at it yet.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::{Faction, Side, cards};
use icebreach_play::show::{Name, title};
use icebreach_play::text::count;
use icebreach_play::{Decklist, Matchup, all_decks};

use crate::cards::{Hovered, left_alone, pointed_at};
use crate::choices::{Cut, Face, Look, Pen, picked_by};
use crate::game::{Go, Pick, Playback, Screen, Table, seed_from_clock};
use crate::hud::{INK, LIME, Letters, PANEL, Pin, Redrawn, SOFT, Size};
use crate::layout::{CARD, CORP_SEAT, LAST, RUNNER_SEAT, SEAT};
use crate::settings::Open;
use crate::table::{VIEW, at};
use crate::theme::{Theme, accent};

pub fn plugin(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<Hexagon>::default())
        .init_resource::<Portraits>();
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
pub struct Left {
    game: Option<(Table, Playback)>,
    /// Whether there was one that this version cannot go on with.
    lost: bool,
}

impl Left {
    /// What was left when Icebreach was closed.
    pub fn since(kept: std::io::Result<Option<Table>>) -> Self {
        let lost = kept.is_err();
        if let Err(error) = &kept {
            warn!("The game that was left cannot go on: {error}");
        }
        let game = kept.ok().flatten();
        Self {
            game: game.map(|game| (game, Playback::default())),
            lost,
        }
    }

    /// Home, with whoever is in the middle of a game or was picked last.
    pub fn home(&self, picked: Picked) -> Table {
        match &self.game {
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
                    left.game = Some((before, shown));
                }
                if to == Go::Home {
                    *table = left.home(*picked);
                }
            }
            Go::Table => table.look_back(),
            Go::Result => table.sum_up(),
            Go::Chart(chart) => table.chart = chart,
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
                *left = Left::default();
                *playback = Playback::default();
                *table = Table::new(picked.decided(seed), seed);
            }
            Go::Continue => {
                if let Some((game, shown)) = left.game.take() {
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

impl Hexagon {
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

/// Someone to play as or against. `None` is a surprise.
#[derive(Component, Clone, Copy)]
pub struct Choice {
    side: Side,
    who: Option<Name>,
    decks: usize,
    colour: LinearRgba,
    picked: bool,
}

/// A line that picks the deck in this file.
#[derive(Component)]
pub struct Listed(pub &'static str);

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
            return "You find out who it is once you jack in".to_owned();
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

/// The name of whoever is picked or pointed at, or what there is to say about
/// them.
#[derive(Component)]
pub struct Said {
    side: Side,
    name: bool,
}

/// How far a small portrait reaches from its middle, and how far apart they are.
const REACH: f32 = 38.0;
const APART: Vec2 = Vec2::new(70.0, 61.0);

/// A deck and the name of its file.
type Deck = (&'static str, &'static Decklist);
/// Everyone of one faction who has decks, and those.
type Row = Vec<(Name, Vec<Deck>)>;

/// Everyone who can be played on one side, in a row for each faction. Those of no
/// faction come last.
fn shelves(side: Side) -> Vec<Row> {
    let mut rows: Vec<(Option<&str>, Row)> = Vec::new();
    for deck in all_decks(side) {
        let who = identity(deck.1);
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
/// begins with.
fn short_name(list: &Decklist) -> String {
    let name = list
        .name
        .split_once(": ")
        .map_or(&*list.name, |(_, own)| own);
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// Draws home or the decks, whenever the table or its colours change.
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
    let changed = table.is_changed() || theme.is_changed();
    if !changed || !matches!(table.on, Screen::Home | Screen::Matchup) {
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
            let warning = left.game.as_ref().map(|_| "Ends the game you left");
            let size = Vec2::new(440.0, 112.0);
            pen.wide_key(spot, "Jack in", warning, size, Pick::Go(Go::Start));
        });
    commands
        .spawn(centred(at(-6.2, 3.55, 0.0)))
        .with_children(|spot| {
            pen.key(spot, "Back", &[], Look::Dark, Some(Pick::Go(Go::Home)));
        });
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

/// Somewhere on the screen, counted in from a corner of what it is in.
pub fn spot(left: f32, top: f32) -> Node {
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
                .with_children(|spot| match &left.game {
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
            if left.lost {
                let sorry = "The game you left can't go on in this version.";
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

/// Everyone who can be played on one side, and the decks of whoever is picked,
/// beside their card.
fn decks(
    commands: &mut Commands,
    side: Side,
    picked: Picked,
    portraits: &Portraits,
    hexagons: &mut Assets<Hexagon>,
    pen: &Pen,
) {
    const MARGIN: f32 = 36.0;
    /// Where the deck names begin, past the widest row of portraits.
    const NAMES: f32 = 590.0;
    const WIDE: f32 = 950.0;
    let corp = side == Side::Corp;
    let (seat, inwards) = if corp {
        (CORP_SEAT, -1.0)
    } else {
        (RUNNER_SEAT, 1.0)
    };
    let tall = SEAT * CARD * 135.0;
    let edge = seat + Vec2::new(inwards * SEAT / 2.0, SEAT * CARD / 2.0);
    let across = if corp { -100.0 } else { 0.0 };
    let rows = shelves(side);
    let is_picked = |(file, _): &Deck| !(corp && picked.surprise) && picked.matchup.has(file);
    let mut everyone = rows.iter().flatten();
    let now = everyone.find(|(_, decks)| decks.iter().any(is_picked));
    let choice = |of: Option<&(Name, Vec<Deck>)>| Choice {
        side,
        who: of.map(|(who, _)| *who),
        decks: of.map_or(0, |(_, decks)| decks.len()),
        colour: of.map_or(LinearRgba::rgb(0.3, 0.36, 0.6), |(who, _)| accent(who)),
        picked: of.map(|(who, _)| who) == now.map(|(who, _)| who),
    };
    let go = |file| {
        if corp {
            Go::Corp(file)
        } else {
            Go::Runner(file.unwrap_or_default())
        }
    };
    // Counted from the card, which is at the right of the Corp's.
    let from_card = |distance: f32, wide: f32| {
        if corp {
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
            drawer(corp),
            GlobalZIndex(7),
            Pickable::IGNORE,
        ))
        .with_children(|band| {
            let l = pen.letters;
            let heading = Node {
                position_type: PositionType::Absolute,
                top: px(16),
                left: if corp { auto() } else { px(MARGIN) },
                right: if corp { px(MARGIN) } else { auto() },
                flex_direction: FlexDirection::Column,
                align_items: if corp {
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
                let surprise = corp && number == rows.len() - 1;
                let all = row.iter().map(Some).chain(surprise.then_some(None));
                let count = row.len() + usize::from(surprise);
                for (column, someone) in all.enumerate() {
                    // Both sides read from left to right.
                    let column = if corp { count - 1 - column } else { column };
                    // Every other row stands between the portraits of the last.
                    let aside = if number % 2 == 1 { 0.5 } else { 0.0 };
                    let distance = MARGIN - 3.0 + (column as f32 + aside) * APART.x;
                    let place = spot(from_card(distance, APART.x), 98.0 + number as f32 * APART.y);
                    let choice = choice(someone);
                    let picture = choice.who.and_then(|who| portraits.identities.get(who));
                    let picture = picture.unwrap_or(&portraits.unknown).clone();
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
                    picked_by(&mut cell, Pick::Go(go(deck.map(|(file, _)| *file))));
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
                for deck in decks {
                    let (file, list) = *deck;
                    let pick = Pick::Go(go(Some(file)));
                    let line = pen.choice(names, &short_name(list), is_picked(deck), wide, pick);
                    if !corp {
                        names.commands_mut().entity(line).insert(Listed(file));
                    }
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

    use super::*;

    #[test]
    fn every_deck_has_a_place_and_everyone_a_portrait() {
        let portraits = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/portraits");
        assert!(portraits.join("corp_back.jpg").exists());
        for side in [Side::Corp, Side::Runner] {
            let rows = shelves(side);
            assert!(rows.len() <= 5 && rows.iter().all(|row| row.len() <= 7));
            let everyone = || rows.iter().flatten();
            let decks: usize = everyone().map(|(_, decks)| decks.len()).sum();
            assert_eq!(decks, all_decks(side).count());
            for (who, decks) in everyone() {
                assert!(portraits.join(format!("{who}.jpg")).exists(), "{who}");
                // More would not fit beside the portraits.
                assert!(decks.len() <= 7, "{who}");
                let names: HashSet<_> = decks.iter().map(|(_, list)| short_name(list)).collect();
                assert_eq!(names.len(), decks.len(), "{who} has two decks of one name");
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
}
