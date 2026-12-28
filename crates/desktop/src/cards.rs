//! Cards on the table: which picture each shows, and how they move.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use icebreach_engine::{CardType, IceKind, Side, cards};
use icebreach_play::show::Name;
use icebreach_play::{Beside, Players};

use crate::drag::{Dragging, Raised, let_go, pick_up};
use crate::game::{Pick, Playback, Screen, Table};
use crate::hud::SOFT;
use crate::layout::{
    CARD, GRIP_Y, ICE, ICE_WIDEST, Place, SEAT, STRIP, STRIP_ART, THEIR_SEAT, YOUR_SEAT, Zone,
    seats,
};
use crate::log::Pointed;
use crate::mesh::Shape;
use crate::piles::{Looking, Pile};
use crate::scene::Layer;
use crate::table::{ACID, HALF_TURN, Soft, TEAL, at, flat, glow, part, picture, seen, slowing};
use crate::theme::Theme;
use crate::turn::Turn;
use crate::why_not::Refused;

/// How thick a card is for a width of 1.
const THICK: f32 = 0.004;

/// What the Corp's own ice is written on.
const STRIP_COLOUR: Color = Color::srgb(0.035, 0.05, 0.105);
const BARRIER: Color = Color::srgb(0.36, 0.68, 1.0);
const CODE_GATE: Color = Color::srgb(0.68, 0.50, 1.0);
const SENTRY: Color = Color::srgb(1.0, 0.42, 0.33);
/// That has none of those kinds, or several.
const OTHER_ICE: Color = SOFT;

/// Every picture and mesh the cards need.
#[derive(Resource)]
pub struct CardArt {
    /// The printed front of each card.
    fronts: HashMap<Name, Handle<StandardMaterial>>,
    /// What is painted on ice, for its hologram, and the colour it glows in.
    pub paintings: HashMap<Name, Handle<Image>>,
    glows: HashMap<Name, LinearRgba>,
    /// The same as they are on the Corp's own ice, unrezzed and rezzed.
    pictures: HashMap<Name, [Handle<StandardMaterial>; 2]>,
    /// What those lie on, and the edges that tell the kinds of ice apart.
    strip: Handle<StandardMaterial>,
    edges: [Handle<StandardMaterial>; 4],
    pub corp_back: Handle<StandardMaterial>,
    pub runner_back: Handle<StandardMaterial>,
    meshes: CardMeshes,
    /// A pile 1 unit tall.
    pub pile: Handle<Mesh>,
    /// Outlines what can be clicked, and what is being pointed at.
    pub ready: Handle<StandardMaterial>,
    pub pointed: Handle<StandardMaterial>,
    pub shadow_mesh: Handle<Mesh>,
    pub shadow: Handle<StandardMaterial>,
    /// Lies on cards that have no part in a run.
    shade: Handle<StandardMaterial>,
    /// Lies on cards that only the player knows: blue, with a corner folded over.
    veil: Handle<StandardMaterial>,
    /// Around each side's identity.
    runner_frame: Handle<StandardMaterial>,
    corp_frame: Handle<StandardMaterial>,
}

#[derive(Default)]
struct CardMeshes {
    face: Handle<Mesh>,
    back: Handle<Mesh>,
    outline: Handle<Mesh>,
    shade: Handle<Mesh>,
    /// Only the portrait of an identity, and what is around it.
    runner: Handle<Mesh>,
    corp: Handle<Mesh>,
    frame: Handle<Mesh>,
    /// The Corp's own ice: all of it, what goes around it, its picture and the edge
    /// beside that.
    strip: Handle<Mesh>,
    strip_outline: Handle<Mesh>,
    picture: Handle<Mesh>,
    edge: Handle<Mesh>,
    /// Around a portrait that is much larger.
    thin_frame: Handle<Mesh>,
    portrait_outline: Handle<Mesh>,
}

impl FromWorld for CardArt {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>().clone();
        let picture = |file: String| -> Handle<Image> { assets.load(format!("backs/{file}.jpg")) };
        let soft = world.resource::<Soft>().card.clone();
        let veil = world.resource_mut::<Assets<Image>>().add(folded());
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let mut printed = |image| materials.add(printed(image));
        let mut art = Self {
            fronts: HashMap::new(),
            paintings: HashMap::new(),
            glows: HashMap::new(),
            pictures: HashMap::new(),
            corp_back: printed(picture("corp".into())),
            runner_back: printed(picture("runner".into())),
            strip: materials.add(flat(STRIP_COLOUR, None)),
            edges: [BARRIER, CODE_GATE, SENTRY, OTHER_ICE].map(|it| materials.add(flat(it, None))),
            meshes: CardMeshes::default(),
            pile: Handle::default(),
            ready: Handle::default(),
            pointed: Handle::default(),
            shadow_mesh: Handle::default(),
            shadow: materials.add(flat(Color::srgba(0.0, 0.0, 0.03, 0.62), Some(soft))),
            shade: materials.add(flat(Color::srgba(0.0, 0.01, 0.04, 0.0), None)),
            veil: materials.add(StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                cull_mode: None,
                ..flat(Color::WHITE, Some(veil))
            }),
            runner_frame: materials.add(glow(LinearRgba::WHITE, 1.0)),
            corp_frame: materials.add(glow(LinearRgba::WHITE, 1.0)),
        };
        // Seen from behind around a card that is face down.
        let mut around = |colour, power| {
            materials.add(StandardMaterial {
                cull_mode: None,
                ..glow(colour, power)
            })
        };
        art.ready = around(TEAL, 1.15);
        art.pointed = around(ACID, 1.3);
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        art.meshes = CardMeshes::new(&mut meshes);
        let pile = Shape::default().sheet(Vec2::new(1.0, CARD), 0.045, 1.0);
        art.pile = meshes.add(pile.build());
        let shadow = Shape::default().sheet(Cut::Whole.size() + SHADOW, 0.0001, 0.0);
        art.shadow_mesh = meshes.add(shadow.build());
        art
    }
}

/// What lies on a card that is face down for the opponent, `x` and `y` from its
/// upper left corner.
fn folded() -> Image {
    const SIZE: Vec2 = Vec2::new(256.0, 256.0 * CARD);
    /// How far the fold reaches along each edge, as a part of the width.
    const FOLD: f32 = 0.30;
    let (wide, tall) = (SIZE.x as usize, SIZE.y as usize);
    let mut pixels = Vec::with_capacity(wide * tall * 4);
    for y in 0..tall {
        for x in 0..wide {
            // How far past the fold, in widths of the card.
            let past = (x as f32 - y as f32) / SIZE.x - (1.0 - FOLD);
            let edge = 1.6 / SIZE.x;
            let blend = |from: [f32; 4], to: [f32; 4], part: f32| {
                let part = part.clamp(0.0, 1.0);
                std::array::from_fn::<f32, 4, _>(|i| from[i] + (to[i] - from[i]) * part)
            };
            let tint = [44.0, 66.0, 168.0, 100.0];
            let light = [226.0, 232.0, 246.0, 255.0];
            let dark = [24.0, 34.0, 92.0, 255.0];
            let on = blend(tint, light, past / edge);
            let on = blend(on, dark, (past - 0.055) / edge);
            pixels.extend(on.map(|part| part as u8));
        }
    }
    picture(wide as u32, tall as u32, pixels)
}

/// What is printed is shown just as it is, whatever is behind it.
fn printed(image: Handle<Image>) -> StandardMaterial {
    flat(Color::srgb(0.95, 0.95, 0.95), Some(image))
}

/// How many seconds decks have to stay picked before all their cards are loaded.
const SETTLED: f32 = 0.7;

/// Loads the pictures of every card in the decks being played: at once in a game,
/// and once the player has stopped looking around while decks are picked.
pub fn fetch(
    time: Res<Time>,
    table: Res<Table>,
    assets: Res<AssetServer>,
    mut art: ResMut<CardArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut picked: Local<Option<(Players, f32)>>,
    mut loaded: Local<Option<Players>>,
) {
    if table.on.is_among_decks() {
        return;
    }
    let same = picked
        .as_mut()
        .filter(|(players, _)| *players == table.players);
    let new = same.is_none();
    let since = same.map_or(0.0, |(_, since)| {
        *since += time.delta_secs();
        *since
    });
    if new {
        *picked = Some((table.players.clone(), 0.0));
    }
    let all = table.on == Screen::Game || since > SETTLED;
    if !new && (!all || loaded.as_ref() == Some(&table.players)) {
        return;
    }
    if all {
        *loaded = Some(table.players.clone());
    }
    let mut cards = table.players.cards();
    cards.retain(|def| all || matches!(def.card_type, CardType::Identity { .. }));
    for def in cards {
        let name = def.id;
        if art.fronts.contains_key(name) {
            continue;
        }
        let front = assets.load(format!("fronts/{name}.jpg"));
        let front = printed(front);
        art.fronts.insert(name, materials.add(front));
        if def.is_ice() {
            let painting = assets.load(format!("art/{name}.jpg"));
            let shades = [Color::srgb(0.62, 0.62, 0.68), Color::srgb(0.95, 0.95, 0.95)];
            let shades = shades.map(|shade| materials.add(flat(shade, Some(painting.clone()))));
            art.pictures.insert(name, shades);
            art.paintings.insert(name, painting);
        }
    }
}

/// Finds the colour of each painting as it loads.
pub fn find_glows(
    mut loaded: MessageReader<AssetEvent<Image>>,
    images: Res<Assets<Image>>,
    mut art: ResMut<CardArt>,
) {
    for event in loaded.read() {
        let AssetEvent::Added { id } = event else {
            continue;
        };
        let mut paintings = art.paintings.iter();
        let painting = paintings.find(|(_, painting)| painting.id() == *id);
        let Some(name) = painting.map(|(name, _)| *name) else {
            continue;
        };
        let pixels = images.get(*id).and_then(|image| image.data.as_ref());
        if let Some(glow) = pixels.and_then(|pixels| main_colour(pixels)) {
            art.glows.insert(name, glow);
        }
    }
}

/// The hue there is most of in a painting, as a light. `pixels` are red, green,
/// blue and something else, over and over.
fn main_colour(pixels: &[u8]) -> Option<LinearRgba> {
    const HUES: usize = 24;
    let mut found = [0.0; HUES];
    // Every 50th or so is enough.
    for pixel in pixels.as_chunks::<4>().0.iter().step_by(53) {
        let colour = Hsva::from(Srgba::rgb_u8(pixel[0], pixel[1], pixel[2]));
        let hue = (colour.hue / 360.0 * HUES as f32) as usize % HUES;
        // Vivid colours are what stands out.
        found[hue] += colour.saturation * colour.saturation * colour.value;
    }
    // A colour rarely keeps to one part of the wheel.
    let around =
        |hue: usize| found[hue] + 0.5 * (found[(hue + 1) % HUES] + found[(hue + HUES - 1) % HUES]);
    let most = (0..HUES).max_by(|a, b| around(*a).total_cmp(&around(*b)))?;
    let hue = (most as f32 + 0.5) * 360.0 / HUES as f32;
    (found[most] > 0.001).then(|| LinearRgba::from(Hsva::new(hue, 0.88, 1.0, 1.0)))
}

impl CardMeshes {
    fn new(meshes: &mut Assets<Mesh>) -> Self {
        let size = Vec2::new(1.0, CARD);
        Self {
            face: meshes.add(Shape::default().sheet(size, 0.045, THICK).build()),
            back: meshes.add(Shape::default().underside(size, 0.045, -THICK).build()),
            outline: meshes.add(Shape::default().band(size, 0.045, 0.035).build()),
            shade: meshes.add(Shape::default().sheet(size, 0.045, 0.0).build()),
            runner: portrait(meshes, Vec2::new(0.5, 0.33), 0.27),
            corp: portrait(meshes, Vec2::new(0.5, 0.33), 0.32),
            frame: meshes.add(Shape::default().hexagon_band(0.11).build()),
            strip: meshes.add(Shape::default().sheet(STRIP, 0.045, THICK).build()),
            strip_outline: meshes.add(Shape::default().band(STRIP, 0.045, 0.03).build()),
            picture: {
                let size = Vec2::new(STRIP_ART, STRIP.y);
                let window = Shape::default().window(size, Vec2::new(0.5, 0.42), PICTURE);
                meshes.add(window.build())
            },
            edge: {
                let edge = Shape::default().sheet(Vec2::new(EDGE, STRIP.y), 0.0001, 0.0);
                meshes.add(edge.build())
            },
            thin_frame: meshes.add(Shape::default().hexagon_band(0.055).build()),
            portrait_outline: meshes.add(Shape::default().hexagon_band(0.18).build()),
        }
    }
}

/// How much of a painting is beside the name of ice, to each side of its middle.
const PICTURE: Vec2 = Vec2::new(0.44, 0.40);
/// How much larger than a card its shadow is, which is soft at its edge.
const SHADOW: f32 = 0.26;
/// How wide the edge beside it is.
const EDGE: f32 = 0.032;

/// The part of an identity's art around `middle`, in a hexagon.
fn portrait(meshes: &mut Assets<Mesh>, middle: Vec2, reach: f32) -> Handle<Mesh> {
    let shape = Shape::default().hexagon(middle, Vec2::new(reach, reach / CARD));
    meshes.add(shape.build())
}

impl CardArt {
    pub fn front(&self, name: Name) -> Handle<StandardMaterial> {
        self.fronts.get(name).unwrap_or(&self.corp_back).clone()
    }

    /// The colour a piece of ice glows.
    pub fn glow_of(&self, ice: Name) -> LinearRgba {
        let pale = LinearRgba::rgb(0.8, 0.85, 1.0);
        self.glows.get(ice).copied().unwrap_or(pale)
    }

    fn face(&self, place: &Place) -> Handle<StandardMaterial> {
        if place.zone == Zone::Strip {
            return self.strip.clone();
        }
        let face = place.name.and_then(|name| self.fronts.get(name));
        face.cloned().unwrap_or_else(|| self.back(place))
    }

    /// What is painted on the Corp's own ice.
    fn picture(&self, place: &Place) -> Handle<StandardMaterial> {
        let shades = place.name.and_then(|name| self.pictures.get(name));
        let picture = shades.map_or(&self.strip, |shades| &shades[usize::from(!place.hidden)]);
        picture.clone()
    }

    /// The edge beside that, which tells the kind of ice.
    fn edge(&self, place: &Place) -> Handle<StandardMaterial> {
        let def = place.name.and_then(cards::find);
        let kinds = [IceKind::Barrier, IceKind::CodeGate, IceKind::Sentry];
        let mut of = (0..kinds.len()).filter(|&i| def.is_some_and(|def| def.is_kind(kinds[i])));
        let kind = match (of.next(), of.next()) {
            (Some(kind), None) => kind,
            _ => kinds.len(),
        };
        self.edges[kind].clone()
    }

    fn back(&self, place: &Place) -> Handle<StandardMaterial> {
        match place.side {
            Side::Runner => self.runner_back.clone(),
            Side::Corp => self.corp_back.clone(),
        }
    }
}

type Loaded = (AssetId<Image>, Image);

/// Makes smaller copies of pictures on a thread of its own. The threads of the
/// engine have to get the first frames ready meanwhile.
#[derive(Resource)]
pub struct Shrinking {
    plain: Sender<Loaded>,
    shrunk: Mutex<Receiver<Loaded>>,
}

impl Default for Shrinking {
    fn default() -> Self {
        let (plain, waiting) = channel::<Loaded>();
        let (done, shrunk) = channel();
        thread::spawn(move || {
            for (id, image) in waiting {
                if done.send((id, with_copies(image))).is_err() {
                    break;
                }
            }
        });
        Self {
            plain,
            shrunk: Mutex::new(shrunk),
        }
    }
}

/// Makes smaller copies of each picture as it loads. Without them, small print
/// shimmers whenever a card moves. It takes too long to do between two frames.
///
/// Only pictures from files are done. The sheets that letters are kept on look
/// just like them, but letters are added all the time, and those would be lost
/// when an older sheet came back.
pub fn shrink_copies(
    mut loaded: MessageReader<AssetEvent<Image>>,
    files: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut shrinking: ResMut<Shrinking>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut layers: ResMut<Assets<Layer>>,
) {
    for event in loaded.read() {
        let AssetEvent::Added { id } = event else {
            continue;
        };
        let from_file = files.get_path(*id).is_some();
        let plain = images.get(*id).filter(|image| has_no_copies(image));
        if let Some(image) = plain.filter(|_| from_file) {
            let sent = shrinking.plain.send((*id, image.clone()));
            sent.expect("the thread making smaller pictures stopped");
        }
    }
    let mut shrunk = false;
    let done = shrinking.shrunk.get_mut();
    for (id, image) in done.expect("only used here").try_iter() {
        // Nothing may be showing it any more.
        if let Some(mut plain) = images.get_mut(id) {
            *plain = image;
            shrunk = true;
        }
    }
    // A material goes on using the picture it first found until it is touched.
    if shrunk {
        for _ in materials.iter_mut() {}
        for _ in layers.iter_mut() {}
    }
}

/// Whether it is a large picture that can be made smaller.
fn has_no_copies(image: &Image) -> bool {
    let texture = &image.texture_descriptor;
    texture.mip_level_count == 1
        && texture.size.depth_or_array_layers == 1
        && texture.size.width > 256
        && image.asset_usage.contains(RenderAssetUsages::MAIN_WORLD)
        && image.data.as_ref().is_some_and(|data| {
            data.len() == (texture.size.width * texture.size.height * 4) as usize
        })
}

fn with_copies(mut image: Image) -> Image {
    let size = image.texture_descriptor.size;
    let (mut width, mut height) = (size.width as usize, size.height as usize);
    let mut data = image.data.take().unwrap_or_default();
    let mut last = data.clone();
    let mut levels = 1;
    while width > 1 || height > 1 {
        (last, width, height) = halved(&last, width, height);
        data.extend_from_slice(&last);
        levels += 1;
    }
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    });
    image
}

/// A picture at half its size, with its edges kept crisp. A plain average of
/// neighbours would leave small print soft.
fn halved(from: &[u8], width: usize, height: usize) -> (Vec<u8>, usize, usize) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut narrow = Vec::with_capacity(w * height * 4);
    for row in from.chunks_exact(width * 4) {
        for x in 0..w {
            let near = nearest(x, w, width);
            for channel in 0..4 {
                narrow.push(crisp(near.map(|x| row[x * 4 + channel])));
            }
        }
    }
    let mut half = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let near = nearest(y, h, height);
        for x in 0..w * 4 {
            half.push(crisp(near.map(|y| narrow[y * w * 4 + x])));
        }
    }
    (half, w, h)
}

/// The four of `many` that lie around the middle of number `one` of `few`.
fn nearest(one: usize, few: usize, many: usize) -> [usize; 4] {
    let after = (2 * one + 1) * many / (2 * few);
    [
        after.saturating_sub(2),
        after.saturating_sub(1),
        after.min(many - 1),
        (after + 1).min(many - 1),
    ]
}

/// The middle two, pushed a little away from the two outside them.
fn crisp([a, b, c, d]: [u8; 4]) -> u8 {
    let [a, b, c, d] = [a, b, c, d].map(i32::from);
    ((5 * (b + c) - a - d + 4) / 8).clamp(0, 255) as u8
}

/// A card on the table.
#[derive(Component)]
pub struct Card {
    pub place: Place,
}

/// Whether the player is pointing at something.
#[derive(Component)]
pub struct Hovered(pub bool);

pub fn pointed_at(over: On<PointerOver>, mut things: Query<&mut Hovered>) {
    if let Ok(mut thing) = things.get_mut(over.entity) {
        thing.0 = true;
    }
}

pub fn left_alone(out: On<PointerOut>, mut things: Query<&mut Hovered>) {
    if let Ok(mut thing) = things.get_mut(out.entity) {
        thing.0 = false;
    }
}

/// Where something is heading, and where it would be without its hop.
#[derive(Component)]
pub struct Glide {
    to: Transform,
    now: Transform,
    flight: Option<Flight>,
    /// Whether it was only lifted off the table, and will be put back gently.
    lifted: bool,
    /// How hard it came down last, and how many seconds ago.
    landed: Option<(f32, f32)>,
    /// Where it is being knocked by another card, and for how many seconds. Less
    /// than none, if that has yet to reach it.
    knock: Option<(Vec3, f32)>,
}

impl Glide {
    fn new(from: Transform, to: Transform) -> Self {
        Self {
            to,
            now: from,
            flight: None,
            lifted: false,
            landed: None,
            knock: None,
        }
    }

    /// Whether it has yet to come down where it goes.
    pub fn is_flying(&self) -> bool {
        self.flight.is_some()
    }

    /// Sends it off, if going from one place to the other deserves more than to
    /// slide there.
    fn fly(&mut self, old: &Place, new: &Place) {
        let turned = old.is_unseen() && !new.is_unseen();
        let (was, is) = (old.zone.is_installed(), new.zone.is_installed());
        let way = if new.zone == Zone::Show {
            self.lifted = was && !turned;
            Way::Rise
        } else if is && (turned || !was) {
            let force = if std::mem::take(&mut self.lifted) {
                0.0
            } else if new.is_unseen() {
                0.6
            } else if new.zone.is_ice() {
                1.0
            } else {
                0.75
            };
            let high = if turned { 1.5 } else { 0.9 };
            Way::Drop { high, force }
        } else {
            return;
        };
        self.flight = Some(Flight {
            from: self.now,
            way,
            after: 0.0,
        });
    }

    /// Moves it on by some seconds along its flight, if it is on one. Returns how
    /// hard it came down, if it just did.
    fn go_on(&mut self, step: f32) -> Option<f32> {
        let flight = self.flight.as_mut()?;
        flight.after += step;
        self.now = flight.pose(&self.to);
        if flight.after < flight.way.takes() {
            return None;
        }
        let force = match flight.way {
            Way::Rise => 0.0,
            Way::Drop { force, .. } => force,
        };
        self.flight = None;
        self.landed = (force > 0.0).then_some((force, 0.0));
        self.landed.map(|(force, _)| force)
    }

    /// How it looks for having come down, or for another card that did.
    fn shaken(&mut self, step: f32, mut place: Transform) -> Transform {
        if let Some((force, since)) = &mut self.landed {
            *since += step;
            place.scale *= 1.0 - 0.07 * *force * (-*since * 11.0).exp() * (*since * 26.0).cos();
            if *since > 0.5 {
                self.landed = None;
            }
        }
        if let Some((way, since)) = &mut self.knock {
            *since += step;
            let part = (*since / KNOCKED).clamp(0.0, 1.0);
            place.translation += *way * (part * PI).sin();
            if part >= 1.0 {
                self.knock = None;
            }
        }
        place
    }
}

/// How many seconds a card is out of its place when another comes down near it.
const KNOCKED: f32 = 0.24;

/// A card's way through the air.
struct Flight {
    from: Transform,
    way: Way,
    after: f32,
}

#[derive(Clone, Copy)]
enum Way {
    /// Up to the player, to be looked at.
    Rise,
    /// Over its place and then down onto it: from how high, and how hard.
    Drop { high: f32, force: f32 },
}

impl Way {
    fn takes(self) -> f32 {
        match self {
            Self::Rise => 0.28,
            Self::Drop { high, .. } => 0.26 + 0.1 * high,
        }
    }
}

impl Flight {
    /// The part of a drop that is over once it falls.
    const FALLS: f32 = 0.64;

    fn pose(&self, to: &Transform) -> Transform {
        let from = &self.from;
        let part = (self.after / self.way.takes()).min(1.0);
        match self.way {
            Way::Rise => {
                // A little too far, and back.
                let back = part - 1.0;
                let far = 1.0 + back * back * (2.4 * back + 1.4);
                Transform {
                    translation: from.translation.lerp(to.translation, far),
                    rotation: from.rotation.slerp(to.rotation, slowing(part)),
                    scale: from.scale.lerp(to.scale, far),
                }
            }
            Way::Drop { high, .. } => {
                let there = slowing((part / Self::FALLS).min(1.0));
                let falling = ((part - Self::FALLS) / (1.0 - Self::FALLS)).max(0.0);
                let mut place = Transform {
                    translation: from.translation.lerp(to.translation, there),
                    rotation: from.rotation.slerp(to.rotation, there),
                    scale: from.scale.lerp(to.scale, there),
                };
                let up = there * (1.0 - falling.powi(3));
                place.translation.y += high * up;
                // Seen from above, height alone hardly shows.
                place.scale *= 1.0 + 0.22 * high * up;
                place
            }
        }
    }
}

/// A card has just come down on the table.
#[derive(Message, Clone, Copy)]
pub struct Landed {
    /// Where it lies, with its face or its back up.
    pub at: Transform,
    /// How large it is before that is applied.
    pub size: Vec2,
    pub side: Side,
    /// How hard, up to 1.
    pub force: f32,
}

/// The parts of a card that change.
#[derive(Component)]
pub struct Parts {
    face: Entity,
    back: Entity,
    outline: Entity,
    shadow: Entity,
    shade: Entity,
    veil: Entity,
    /// What is painted on the Corp's own ice.
    picture: Option<Entity>,
}

/// What a card is cut to. One that is cut to something else is another thing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    Whole,
    Portrait,
    Strip,
}

impl Cut {
    fn of(place: &Place) -> Self {
        match place.zone {
            Zone::Identity => Self::Portrait,
            Zone::Strip => Self::Strip,
            _ => Self::Whole,
        }
    }

    /// How large it is, at a scale of 1.
    const fn size(self) -> Vec2 {
        match self {
            Self::Strip => STRIP,
            Self::Whole | Self::Portrait => Vec2::new(1.0, CARD),
        }
    }
}

/// How the veil lies on a card, so that the fold is at its upper right corner on
/// the screen, whichever way the card lies.
fn veiled(place: &Place) -> (Visibility, Transform) {
    let across = if place.zone == Zone::Ice { -1.0 } else { 1.0 };
    let lies = Transform::from_xyz(0.0, 0.002, 0.0).with_scale(Vec3::new(across, 1.0, 1.0));
    (
        seen(place.hidden && place.name.is_some() && place.zone != Zone::Strip),
        lies,
    )
}

fn resting(place: &Place) -> Transform {
    if place.zone == Zone::Strip {
        // It only gets shorter where there is less room.
        return Transform::from_translation(at(place.at.x, place.at.y, place.height + THICK))
            .with_scale(Vec3::new(place.width / STRIP.x, 1.0, 1.0));
    }
    let mut turn = Quat::from_rotation_y(place.turn);
    let mut width = place.width;
    if place.zone == Zone::Ice {
        // Sideways, with what is painted on it the right way up.
        turn = Quat::from_rotation_y(-FRAC_PI_2) * turn;
        width *= ICE;
    }
    match place.zone {
        // An identity's hexagon is measured from its middle.
        Zone::Identity => width /= 2.0,
        _ if place.name.is_none() => turn *= Quat::from_rotation_z(HALF_TURN),
        _ => {}
    }
    let lift = if place.name.is_none() {
        0.0
    } else {
        THICK * width
    };
    Transform::from_translation(at(place.at.x, place.at.y, place.height + lift))
        .with_rotation(turn)
        .with_scale(Vec3::splat(width))
}

/// Where a card that has just turned up comes from.
fn origin(place: &Place, table: &Table) -> Transform {
    let layout = table.layout();
    let lane = |name: &str| {
        let lane = layout.lane_of(&table.scene.board, name);
        lane.map_or(0.0, |lane| lane.x)
    };
    let (x, y) = match place.zone {
        Zone::Hand | Zone::Grip if place.side == Side::Runner => (layout.stack.x, layout.stack.y),
        Zone::Hand => (lane("R&D"), layout.root_y),
        Zone::Ice | Zone::Strip | Zone::Root => (lane("HQ"), layout.root_y),
        Zone::Hq if place.name.is_none() => (lane("R&D"), layout.root_y),
        Zone::Show => match &table.scene.run {
            Some(run) => (lane(&run.server), layout.root_y),
            // Out of the grip on the other side of the table.
            None if place.side == Side::Runner && table.you() == Side::Corp => (0.0, GRIP_Y),
            None => (lane("HQ"), layout.root_y),
        },
        // From where they sat while decks were picked.
        Zone::Identity if table.on == Screen::Game => {
            let yours = place.side == table.you();
            return resting(&Place {
                at: if yours { YOUR_SEAT } else { THEIR_SEAT },
                width: SEAT,
                ..place.clone()
            });
        }
        _ => return resting(place),
    };
    let hidden = Place {
        name: None,
        at: Vec2::new(x, y),
        height: 0.4,
        width: 0.7,
        zone: Zone::Root,
        ..place.clone()
    };
    resting(&hidden)
}

/// Puts every card where the layout says. A card that goes from one place to
/// another keeps moving as the same card, so it is matched by its name.
pub fn deal(
    mut commands: Commands,
    table: Res<Table>,
    art: Res<CardArt>,
    mut cards: Query<(Entity, &mut Card, &mut Glide, &Parts)>,
    mut materials: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut veils: Query<(&mut Visibility, &mut Transform), Without<Card>>,
) {
    if !table.is_changed() {
        return;
    }
    let mut wanted = if table.on == Screen::Game {
        table.places()
    } else {
        let who = |side| Some(table.identity(side)).filter(|name| !name.is_empty());
        seats(table.on, table.you(), who, table.won())
    };
    let mut left: Vec<(Entity, Place)> = Vec::new();
    let mut moves: Vec<(Entity, Place)> = Vec::new();
    for (entity, card, ..) in &cards {
        let same =
            |place: &Place| place.key == card.place.key && Cut::of(place) == Cut::of(&card.place);
        match wanted.iter().position(same) {
            Some(number) => moves.push((entity, wanted.swap_remove(number))),
            None => left.push((entity, card.place.clone())),
        }
    }
    wanted.retain(|place| {
        let fits =
            |(_, old): &(Entity, Place)| old.name == place.name && Cut::of(old) == Cut::of(place);
        let Some(number) = left.iter().position(fits).filter(|_| place.name.is_some()) else {
            return true;
        };
        moves.push((left.swap_remove(number).0, place.clone()));
        false
    });
    for (entity, _) in &left {
        commands.entity(*entity).despawn();
    }
    for (entity, place) in moves {
        let Ok((_, mut card, mut glide, parts)) = cards.get_mut(entity) else {
            continue;
        };
        if card.place == place {
            continue;
        }
        glide.to = resting(&place);
        glide.fly(&card.place, &place);
        // A card keeps showing its face while it is being turned face down.
        if place.name.is_some()
            && let Ok(mut face) = materials.get_mut(parts.face)
        {
            face.0 = art.face(&place);
        }
        if let Ok(mut back) = materials.get_mut(parts.back) {
            back.0 = art.back(&place);
        }
        if let Some(Ok(mut picture)) = parts.picture.map(|it| materials.get_mut(it)) {
            picture.0 = art.picture(&place);
        }
        if let Ok((mut visible, mut lies)) = veils.get_mut(parts.veil) {
            (*visible, *lies) = veiled(&place);
        }
        card.place = place;
    }
    // All at once, as when a game is taken up again, they only slide there.
    let few = wanted.len() <= 3;
    for place in wanted {
        let meshes = &art.meshes;
        // The same card may just have been cut to something else.
        let was = left.iter().find(|(_, old)| {
            old.key == place.key || place.name.is_some() && old.name == place.name
        });
        let from = match was {
            Some((_, old)) => Transform {
                translation: resting(old).translation,
                ..resting(&place)
            },
            None => origin(&place, &table),
        };
        let cut = Cut::of(&place);
        let identity = cut == Cut::Portrait;
        let runner = place.side == Side::Runner;
        let (face, outline, over) = match cut {
            Cut::Portrait if runner => (&meshes.runner, &meshes.portrait_outline, &meshes.runner),
            Cut::Portrait => (&meshes.corp, &meshes.portrait_outline, &meshes.corp),
            Cut::Strip => (&meshes.strip, &meshes.strip_outline, &meshes.strip),
            Cut::Whole => (&meshes.face, &meshes.outline, &meshes.shade),
        };
        let face = commands
            .spawn((
                Mesh3d(face.clone()),
                MeshMaterial3d(art.face(&place)),
                Pickable::default(),
            ))
            .id();
        let back = commands
            .spawn((
                Mesh3d(meshes.back.clone()),
                MeshMaterial3d(art.back(&place)),
                Pickable::default(),
                // Nothing else is ever turned over.
                seen(cut == Cut::Whole),
            ))
            .id();
        let outline = commands
            .spawn((
                Mesh3d(outline.clone()),
                MeshMaterial3d(art.ready.clone()),
                Transform::from_xyz(0.0, -THICK, 0.0),
                Visibility::Hidden,
            ))
            .id();
        let shadow = commands
            .spawn((
                Mesh3d(art.shadow_mesh.clone()),
                MeshMaterial3d(art.shadow.clone()),
                Transform::default(),
            ))
            .id();
        let shade = commands
            .spawn((
                Mesh3d(over.clone()),
                MeshMaterial3d(art.shade.clone()),
                Transform::from_xyz(0.0, 0.003, 0.0),
                Visibility::Hidden,
            ))
            .id();
        let veil = commands
            .spawn((
                Mesh3d(meshes.shade.clone()),
                MeshMaterial3d(art.veil.clone()),
                veiled(&place),
            ))
            .id();
        let mut parts = vec![face, back, outline, shadow, shade, veil];
        if identity {
            let frame = if runner {
                &art.runner_frame
            } else {
                &art.corp_frame
            };
            let around = if place.width > SEAT {
                &meshes.thin_frame
            } else {
                &meshes.frame
            };
            let frame = commands.spawn((
                Mesh3d(around.clone()),
                MeshMaterial3d(frame.clone()),
                Transform::from_xyz(0.0, 0.002, 0.0),
            ));
            parts.push(frame.id());
        }
        let mut picture = None;
        if cut == Cut::Strip {
            let left = -STRIP.x / 2.0;
            let mut part = |mesh: &Handle<Mesh>, material, x| {
                let lies = Transform::from_xyz(x, 0.0015, 0.0);
                let part = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material), lies));
                parts.push(part.id());
                part.id()
            };
            let painting = art.picture(&place);
            picture = Some(part(&meshes.picture, painting, left + STRIP_ART / 2.0));
            let beside = left + STRIP_ART + EDGE / 2.0;
            part(&meshes.edge, art.edge(&place), beside);
        }
        let mut glide = Glide::new(from, resting(&place));
        if few && table.on == Screen::Game {
            let away = Place {
                zone: Zone::Hq,
                ..place.clone()
            };
            glide.fly(&away, &place);
        }
        commands
            .spawn((
                glide,
                Card { place },
                Parts {
                    face,
                    back,
                    outline,
                    shadow,
                    shade,
                    veil,
                    picture,
                },
                Hovered(false),
                from,
                Visibility::default(),
            ))
            .add_children(&parts)
            .observe(pointed_at)
            .observe(left_alone)
            .observe(use_card)
            .observe(pick_up)
            .observe(let_go);
    }
}

/// Around a Runner who is tagged.
const WARNED: LinearRgba = LinearRgba::rgb(1.0, 0.30, 0.0);

/// Colours the frames around the identities. A Runner who is tagged has a warning
/// around them.
pub fn frame(
    theme: Res<Theme>,
    table: Res<Table>,
    art: Res<CardArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let softened = |colour: LinearRgba| colour.mix(&LinearRgba::WHITE, 0.12);
    let lost = |side| table.on == Screen::Result && table.won() != (side == table.you());
    const LOST: LinearRgba = LinearRgba::rgb(0.11, 0.13, 0.22);
    let runner = if lost(Side::Runner) {
        LOST
    } else if table.scene.tags > 0 {
        WARNED
    } else {
        softened(theme.runner.accent)
    };
    for (frame, colour) in [
        (&art.runner_frame, runner),
        (
            &art.corp_frame,
            if lost(Side::Corp) {
                LOST
            } else {
                softened(theme.corp.accent)
            },
        ),
    ] {
        if let Some(mut frame) = materials.get_mut(frame) {
            frame.emissive = colour;
        }
    }
}

fn use_card(
    click: On<PointerClick>,
    cards: Query<&Card>,
    table: Res<Table>,
    dragging: Res<Dragging>,
    playback: Res<Playback>,
    mut picks: MessageWriter<Pick>,
    mut refused: ResMut<Refused>,
    mut looking: ResMut<Looking>,
) {
    // Letting go of a card where it was picked up is no click.
    if click.button != PointerButton::Primary || dragging.0.is_some() {
        return;
    }
    let Ok(card) = cards.get(click.entity) else {
        return;
    };
    match table.about_card(&card.place.key)[..] {
        [] => {
            if let Some(number) = table.breaks_with(&card.place.key) {
                picks.write(Pick::Option(number));
            } else if let Some(pile) = Pile::at(card.place.zone) {
                // The pile covers the middle of its server.
                let asked = pile == Pile::Archives && table.asks_for_a_server();
                match table.about_server("Archives").filter(|_| asked) {
                    Some(number) => {
                        picks.write(Pick::Option(number));
                    }
                    None => looking.0 = Some(pile),
                }
            } else if !playback.busy() {
                refused.card(&table, &card.place.key);
            }
        }
        [only] => {
            picks.write(Pick::Option(only));
        }
        [first, ..] => {
            picks.write(Pick::Menu(first));
        }
    }
}

/// Moves cards towards their places, hopping over what is between.
pub fn glide(
    time: Res<Time>,
    table: Res<Table>,
    playback: Res<Playback>,
    raised: Res<Raised>,
    dragging: Res<Dragging>,
    refused: Res<Refused>,
    mut cards: Query<(&Card, &Hovered, &mut Glide, &mut Transform)>,
    mut landed: MessageWriter<Landed>,
) {
    // A slow frame must not make a card jump.
    let step = time.delta_secs().min(0.05);
    let spread = cards.iter().find_map(|(card, ..)| {
        let up = raised.0.as_ref() == Some(&card.place.key);
        up.then_some(card.place.at.x)
    });
    for (card, hovered, mut glide, mut shown) in &mut cards {
        let mut to = glide.to;
        let in_hand = card.place.zone == Zone::Hand;
        let mut speed = 9.0;
        if let Some(held) = dragging
            .0
            .as_ref()
            .filter(|held| held.key == card.place.key)
        {
            // Smaller over what it would go on, so as not to hide it, just as it
            // will lie where there is a place for it, and leaning the way it is
            // being moved.
            glide.flight = None;
            let on = held.landing().is_some_and(|landing| landing.on.is_some());
            let (size, turn) = match held.slot() {
                // No larger than ice is where it is a card.
                Some(slot) if slot.size.x > slot.size.y => {
                    (slot.size.x.min(ICE_WIDEST) * ICE, -FRAC_PI_2)
                }
                Some(slot) => (slot.size.x, 0.0),
                None if on => (0.5, 0.0),
                None => (0.95, 0.0),
            };
            let lean = (held.at - glide.now.translation) * 0.45;
            let lean = lean.clamp(Vec3::splat(-0.35), Vec3::splat(0.35));
            glide.now.translation = glide.now.translation.lerp(held.at, part(step, 34.0));
            to = Transform::from_translation(glide.now.translation)
                .with_rotation(
                    Quat::from_euler(EulerRot::XYZ, lean.z, 0.0, -lean.x)
                        * Quat::from_rotation_y(turn),
                )
                .with_scale(Vec3::splat(size));
            speed = 20.0;
        } else if in_hand && raised.0.as_ref() == Some(&card.place.key) {
            // Up out of the fan, straight, and large enough to read. It still
            // reaches the bottom of the screen, so that it can't slip out from
            // under the pointer and drop back.
            to.translation = at(card.place.at.x, -2.06, 2.6);
            to.rotation = Quat::IDENTITY;
            to.scale = Vec3::splat(1.75);
            speed = 26.0;
        } else if let Some(x) = spread.filter(|_| in_hand) {
            // Its neighbours make room.
            to.translation.x += 0.2 * (card.place.at.x - x).signum();
            speed = 20.0;
        } else if in_hand && glide.now.translation.distance(to.translation) < 2.0 {
            speed = 18.0;
        } else if let Some(y) = dragging.aside(&card.place.key) {
            to.translation.z = -y;
        } else if hovered.0 && !playback.busy() && table.usable(&card.place.key) {
            to.translation.y += 0.14;
        }
        if let Some(aside) = refused.shake(&card.place.key) {
            to.translation.x += aside;
            speed = 34.0;
        }
        if glide.flight.is_some() {
            if let Some(force) = glide.go_on(step) {
                let mut at = glide.to;
                if card.place.name.is_none() {
                    at.rotation *= Quat::from_rotation_z(-HALF_TURN);
                }
                landed.write(Landed {
                    at,
                    size: Cut::of(&card.place).size(),
                    side: card.place.side,
                    force,
                });
            }
            *shown = glide.now;
            continue;
        }
        let ease = part(step, speed);
        glide.now.translation = glide.now.translation.lerp(to.translation, ease);
        glide.now.rotation = glide.now.rotation.slerp(to.rotation, ease);
        glide.now.scale = glide.now.scale.lerp(to.scale, ease);
        let across = (to.translation - glide.now.translation).xz().length();
        let mut next = glide.now;
        // A card within the grip only slides.
        if speed < 10.0 {
            next.translation.y += (across * 0.35).min(1.3);
        }
        next = glide.shaken(step, next);
        if next.translation.distance_squared(shown.translation) > 1e-9
            || next.rotation.angle_between(shown.rotation) > 1e-4
            || next.scale.distance_squared(shown.scale) > 1e-9
        {
            *shown = next;
        }
    }
}

/// Has the cards around one that comes down hop.
pub fn knock(mut landed: MessageReader<Landed>, mut cards: Query<(&Card, &mut Glide)>) {
    const REACH: f32 = 2.8;
    for landed in landed.read() {
        for (card, mut glide) in &mut cards {
            let away = (glide.to.translation - landed.at.translation).with_y(0.0);
            let far = away.length();
            let lies = card.place.zone.is_installed() || card.place.zone == Zone::Scored;
            if !lies || glide.flight.is_some() || !(0.05..REACH).contains(&far) {
                continue;
            }
            let hard = landed.force * (1.0 - far / REACH);
            let way = (away / far * 0.10 + Vec3::Y * 0.25) * hard;
            glide.knock = Some((way, -far / 12.0));
        }
    }
}

/// Keeps each card's shadow under it. It falls further away the higher the card
/// is held.
pub fn cast(
    cards: Query<(&Card, &Transform, &Parts), Changed<Transform>>,
    mut shadows: Query<&mut Transform, Without<Card>>,
) {
    for (card, place, parts) in &cards {
        let Ok(mut shadow) = shadows.get_mut(parts.shadow) else {
            continue;
        };
        let height = place.translation.y.max(0.0);
        let far = match card.place.zone {
            // The grip lies on itself.
            Zone::Hand | Zone::Grip if height < 1.0 => 0.04,
            _ => 0.03 + 0.05 * height,
        };
        let way = Vec3::new(far * 0.6, -0.008, far);
        // Standing on edge, it hardly has one.
        let flat = place.up().y;
        let turned = place.compute_affine().inverse();
        let size = match card.place.zone {
            Zone::Identity => Vec3::new(1.95, 1.0, 1.5),
            Zone::Strip => {
                let size = (Cut::Strip.size() + SHADOW) / (Cut::Whole.size() + SHADOW);
                Vec3::new(size.x, 1.0, size.y)
            }
            _ => Vec3::new(flat.abs().max(0.05), 1.0, 1.0),
        };
        *shadow = Transform {
            translation: turned.transform_vector3(way),
            rotation: if flat < 0.0 {
                Quat::from_rotation_z(HALF_TURN)
            } else {
                Quat::IDENTITY
            },
            scale: size,
        };
    }
}

/// Darkens the cards that have no part in a run while it is on.
pub fn dim(
    turn: Res<Turn>,
    table: Res<Table>,
    art: Res<CardArt>,
    cards: Query<(&Card, &Parts)>,
    mut shades: Query<(&mut Visibility, &mut Transform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let over = table.on == Screen::Result;
    let dark = if over { 1.2 } else { turn.dark };
    if (turn.is_changed() || table.is_changed())
        && let Some(mut shade) = materials.get_mut(&art.shade)
    {
        shade.base_color.set_alpha(0.52 * dark);
    }
    let layout = table.layout();
    let running = table.scene.run.as_ref();
    let running = running.and_then(|run| layout.lane_of(&table.scene.board, &run.server));
    for (card, parts) in &cards {
        let place = &card.place;
        let aside = match place.zone {
            // Whoever lost.
            Zone::Identity => over && table.won() != (place.side == table.you()),
            Zone::Hand | Zone::Show => false,
            Zone::Rig | Zone::Hosted if layout.is_the_runners(place.at) => {
                !table.usable(&place.key) && table.breaker() != Some(place.key.as_str())
            }
            _ => running.is_none_or(|lane| (place.at.x - lane.x).abs() > lane.width / 2.0),
        };
        let Ok((mut visible, mut on)) = shades.get_mut(parts.shade) else {
            continue;
        };
        visible.set_if_neq(seen(aside && dark > 0.0));
        // Over whichever side of it is up.
        let up = if place.name.is_some() { 0.003 } else { -0.007 };
        if on.translation.y != up {
            on.translation.y = up;
            on.rotation = if up > 0.0 {
                Quat::IDENTITY
            } else {
                Quat::from_rotation_z(HALF_TURN)
            };
        }
    }
}

/// Outlines the cards that can be used now.
pub fn outline(
    table: Res<Table>,
    playback: Res<Playback>,
    art: Res<CardArt>,
    raised: Res<Raised>,
    dragging: Res<Dragging>,
    logged: Res<Pointed>,
    cards: Query<(&Card, &Hovered, &Parts)>,
    mut outlines: Query<(&mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let told = table.told();
    for (card, hovered, parts) in &cards {
        let Ok((mut visible, mut material)) = outlines.get_mut(parts.outline) else {
            continue;
        };
        let key = &card.place.key;
        let (usable, pointed) = match dragging.onto(key) {
            Some((can, will)) if !dragging.holds(key) => (can, will),
            Some(_) => {
                let landing = dragging.0.as_ref().and_then(|held| held.landing());
                (landing.is_some(), true)
            }
            None => {
                let pointed = match card.place.zone {
                    Zone::Hand if raised.0.is_some() => raised.0.as_ref() == Some(key),
                    _ => hovered.0,
                };
                let meant = match &told {
                    Some(Beside::Card(card)) => card == key,
                    Some(_) => false,
                    None => true,
                };
                let usable = (pointed || meant) && !playback.busy() && table.usable(key);
                (usable, pointed)
            }
        };
        let named = card.place.name.is_some_and(|name| logged.names(name));
        visible.set_if_neq(seen(usable || named));
        let colour = if pointed || named {
            &art.pointed
        } else {
            &art.ready
        };
        if material.0 != *colour {
            material.0 = colour.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use icebreach_play::Matchup;

    use super::*;

    #[test]
    fn a_card_comes_down_once_and_right_on_its_place() {
        let lies = |zone, name| Place {
            key: "card".to_owned(),
            name,
            hidden: false,
            side: Side::Corp,
            zone,
            at: Vec2::new(1.0, 2.0),
            height: 0.0,
            width: 1.0,
            turn: 0.0,
        };
        let known = Some("palisade");
        let shown = lies(Zone::Show, known);
        // From where, to where, and whether it hits the table there.
        for (from, to, hits) in [
            (lies(Zone::Hand, known), lies(Zone::Ice, known), true),
            (lies(Zone::Ice, None), lies(Zone::Ice, known), true),
            (lies(Zone::Ice, None), shown.clone(), false),
        ] {
            let mut glide = Glide::new(resting(&from), resting(&to));
            glide.fly(&from, &to);
            let landed = (0..100).filter_map(|_| glide.go_on(0.01)).count();
            assert_eq!(landed, usize::from(hits));
            assert!(!glide.is_flying());
            assert!(glide.now.translation.distance(glide.to.translation) < 1e-3);
            assert!(glide.now.scale.distance(glide.to.scale) < 1e-3);
        }
        // Only lifted to be looked at, it is put back gently.
        let on_table = lies(Zone::Rig, known);
        let mut glide = Glide::new(resting(&on_table), resting(&shown));
        glide.fly(&on_table, &shown);
        while glide.is_flying() {
            assert_eq!(glide.go_on(0.01), None);
        }
        glide.fly(&shown, &on_table);
        assert!(glide.is_flying());
        assert!((0..100).all(|_| glide.go_on(0.01).is_none()));
    }

    #[test]
    fn every_card_in_a_deck_has_its_pictures() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for def in Matchup::ALL.into_iter().flat_map(Matchup::cards) {
            let name = def.id;
            let mut files = vec![format!("fronts/{name}.jpg")];
            if def.is_ice() {
                files.push(format!("art/{name}.jpg"));
            }
            for file in files {
                assert!(assets.join(&file).is_file(), "{file} is missing");
            }
        }
    }

    /// Letters went missing when a sheet of them was shrunk like a picture.
    #[test]
    fn what_is_added_to_a_sheet_of_letters_stays_there() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Layer>()
            .init_resource::<Shrinking>()
            .add_systems(Update, shrink_copies);
        let size = bevy::render::render_resource::Extent3d {
            width: 512,
            height: 512,
            ..default()
        };
        let sheet = Image::new_fill(
            size,
            bevy::render::render_resource::TextureDimension::D2,
            &[0; 4],
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::all(),
        );
        assert!(has_no_copies(&sheet));
        let sheet = app.world_mut().resource_mut::<Assets<Image>>().add(sheet);
        app.update();
        app.update();
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let mut letters = images.get_mut(&sheet).expect("it is there");
        letters.data.as_mut().expect("it is kept")[0] = 255;
        drop(letters);
        for _ in 0..20 {
            thread::sleep(std::time::Duration::from_millis(10));
            app.update();
        }
        let images = app.world().resource::<Assets<Image>>();
        let sheet = images.get(&sheet).expect("it is there");
        assert_eq!(sheet.data.as_ref().expect("it is kept")[0], 255);
        assert_eq!(sheet.texture_descriptor.mip_level_count, 1);
    }

    #[test]
    fn a_smaller_copy_stays_in_place_and_keeps_its_edges() {
        // Dark on the left, light on the right, seven wide and two high.
        let row = [0, 0, 0, 0, 200, 200, 200].map(|shade| [shade; 4]);
        let (half, width, height) = halved(&[row, row].concat().concat(), 7, 2);
        assert_eq!((width, height), (3, 1));
        let shades: Vec<u8> = half.chunks(4).map(|texel| texel[0]).collect();
        assert_eq!(shades[0], 0);
        assert!(shades[2] >= 200, "{shades:?}");

        let plain = vec![90; 5 * 3 * 4];
        assert!(halved(&plain, 5, 3).0.iter().all(|&shade| shade == 90));
        assert_eq!(halved(&[7; 4], 1, 1), (vec![7; 4], 1, 1));
    }

    #[test]
    fn each_card_of_a_fan_lies_on_the_one_before() {
        for count in 2..=16 {
            let layout = crate::layout::Layout::of(Side::Runner);
            let cards: Vec<Transform> = layout
                .fan(count, layout.hand_y)
                .into_iter()
                .map(|place| {
                    resting(&Place {
                        name: Some("cleaver"),
                        ..place
                    })
                })
                .collect();
            for (i, pair) in cards.windows(2).enumerate() {
                let under = pair[0].compute_affine().inverse();
                for spot in 0..121 {
                    let (x, y) = ((spot % 11) as f32 / 10.0, (spot / 11) as f32 / 10.0);
                    let corner = Vec3::new(x - 0.5, 0.0, (y - 0.5) * CARD);
                    let seen = under.transform_point3(pair[1].transform_point(corner));
                    if seen.x.abs() <= 0.5 && seen.z.abs() <= CARD / 2.0 {
                        assert!(seen.y > 0.0, "card {i} of {count} shows through the next");
                    }
                }
            }
        }
    }

    #[test]
    fn ice_glows_in_the_colour_there_is_most_of() {
        let grey = [90, 90, 90, 255].repeat(400);
        assert_eq!(main_colour(&grey), None);
        let red = [200, 20, 20, 255].repeat(300);
        let glow = main_colour(&[grey, red].concat()).expect("some of it has a colour");
        assert!(glow.red > 3.0 * glow.green && glow.red > 3.0 * glow.blue);
    }
}
