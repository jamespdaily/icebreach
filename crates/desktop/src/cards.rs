//! Cards on the table: which picture each shows, and how they move.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use icebreach_play::Matchup;
use icebreach_play::show::Name;

use crate::drag::{Dragging, Raised, let_go, pick_up};
use crate::game::{Pick, Playback, Table};
use crate::layout::{CARD, ICE, Place, ROOT_Y, STACK, Zone, places};
use crate::mesh::Shape;
use crate::table::{ACID, HALF_TURN, TEAL, Unreflected, at, glow};

/// How thick a card is for a width of 1.
const THICK: f32 = 0.018;

/// Every picture and mesh the cards need.
#[derive(Resource)]
pub struct CardArt {
    /// The printed front of each card.
    fronts: HashMap<Name, Handle<StandardMaterial>>,
    /// What is painted on ice, for its hologram, and the colour it glows in.
    pub paintings: HashMap<Name, Handle<Image>>,
    glows: HashMap<Name, LinearRgba>,
    pub corp_back: Handle<StandardMaterial>,
    pub runner_back: Handle<StandardMaterial>,
    meshes: CardMeshes,
    /// A pile 1 unit tall.
    pub pile: Handle<Mesh>,
    /// Outlines what can be clicked, and what is being pointed at.
    pub ready: Handle<StandardMaterial>,
    pub pointed: Handle<StandardMaterial>,
}

#[derive(Default)]
struct CardMeshes {
    face: Handle<Mesh>,
    back: Handle<Mesh>,
    outline: Handle<Mesh>,
}

impl FromWorld for CardArt {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>().clone();
        let picture = |file: String| -> Handle<Image> { assets.load(format!("backs/{file}.jpg")) };
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let mut printed = |image, own_light| materials.add(printed(image, own_light));
        let mut art = Self {
            fronts: HashMap::new(),
            paintings: HashMap::new(),
            glows: HashMap::new(),
            corp_back: printed(picture("corp".into()), 0.4),
            runner_back: printed(picture("runner".into()), 0.4),
            meshes: CardMeshes::default(),
            pile: Handle::default(),
            ready: Handle::default(),
            pointed: Handle::default(),
        };
        // Seen from behind around a card that is face down.
        let mut around = |colour, power| {
            materials.add(StandardMaterial {
                cull_mode: None,
                ..glow(colour, power)
            })
        };
        art.ready = around(TEAL, 2.6);
        art.pointed = around(ACID, 5.0);
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        art.meshes = CardMeshes::new(&mut meshes);
        let pile = Shape::default().sheet(Vec2::new(1.0, CARD), 0.045, 1.0);
        art.pile = meshes.add(pile.build());
        art
    }
}

/// Cards glow a little, so that they can be read in the dark.
fn printed(image: Handle<Image>, own_light: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgb(0.86, 0.86, 0.86),
        base_color_texture: Some(image.clone()),
        emissive: LinearRgba::WHITE * own_light,
        emissive_texture: Some(image),
        perceptual_roughness: 0.5,
        reflectance: 0.35,
        ..default()
    }
}

/// Loads the pictures of every card in the decks being played.
pub fn fetch(
    table: Res<Table>,
    assets: Res<AssetServer>,
    mut art: ResMut<CardArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut playing: Local<Option<Matchup>>,
) {
    if playing.replace(table.matchup) == Some(table.matchup) {
        return;
    }
    for def in table.matchup.cards() {
        let name = def.id;
        if art.fronts.contains_key(name) {
            continue;
        }
        let front = assets.load(format!("fronts/{name}.jpg"));
        // The table's coloured light would tint what is printed on them, and
        // they have to be read, so nearly all of it is their own.
        let front = StandardMaterial {
            base_color: Color::srgb(0.42, 0.42, 0.42),
            reflectance: 0.12,
            ..printed(front, 0.66)
        };
        art.fronts.insert(name, materials.add(front));
        if def.is_ice() {
            let painting = assets.load(format!("art/{name}.jpg"));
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
        }
    }
}

impl CardArt {
    /// The colour a piece of ice glows.
    pub fn glow_of(&self, ice: Name) -> LinearRgba {
        let pale = LinearRgba::rgb(0.8, 0.85, 1.0);
        self.glows.get(ice).copied().unwrap_or(pale)
    }

    fn face(&self, place: &Place) -> Handle<StandardMaterial> {
        let face = place.name.and_then(|name| self.fronts.get(name));
        face.cloned().unwrap_or_else(|| self.back(place))
    }

    fn back(&self, place: &Place) -> Handle<StandardMaterial> {
        match place.zone {
            Zone::Hand | Zone::Rig | Zone::Hosted | Zone::Heap => self.runner_back.clone(),
            _ => self.corp_back.clone(),
        }
    }
}

/// Makes smaller copies of each picture as it loads. Without them, small print
/// shimmers whenever a card moves.
pub fn shrink_copies(
    mut loaded: MessageReader<AssetEvent<Image>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut shrunk = false;
    for event in loaded.read() {
        let AssetEvent::Added { id } = event else {
            continue;
        };
        let plain = images.get(*id).is_some_and(|image| {
            let texture = &image.texture_descriptor;
            texture.mip_level_count == 1
                && texture.size.depth_or_array_layers == 1
                && texture.size.width > 256
                && image.asset_usage.contains(RenderAssetUsages::MAIN_WORLD)
                && image.data.as_ref().is_some_and(|data| {
                    data.len() == (texture.size.width * texture.size.height * 4) as usize
                })
        });
        if !plain {
            continue;
        }
        let Some(mut image) = images.get_mut(*id) else {
            continue;
        };
        let size = image.texture_descriptor.size;
        let (mut width, mut height) = (size.width as usize, size.height as usize);
        let mut data = image.data.take().unwrap_or_default();
        let mut from = 0;
        let mut levels = 1;
        while width > 1 || height > 1 {
            let (w, h) = ((width / 2).max(1), (height / 2).max(1));
            let to = data.len();
            for y in 0..h {
                for x in 0..w {
                    let (left, top) = ((x * 2).min(width - 1), (y * 2).min(height - 1));
                    let (right, bottom) = ((left + 1).min(width - 1), (top + 1).min(height - 1));
                    for channel in 0..4 {
                        let of = |x: usize, y: usize| {
                            u16::from(data[from + (y * width + x) * 4 + channel])
                        };
                        let sum =
                            of(left, top) + of(right, top) + of(left, bottom) + of(right, bottom);
                        data.push(((sum + 2) / 4) as u8);
                    }
                }
            }
            (width, height, from) = (w, h, to);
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
        shrunk = true;
    }
    // A material goes on using the picture it first found until it is touched.
    if shrunk {
        for _ in materials.iter_mut() {}
    }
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
}

/// The parts of a card that change.
#[derive(Component)]
pub struct Parts {
    face: Entity,
    back: Entity,
    outline: Entity,
}

fn resting(place: &Place) -> Transform {
    let mut turn = Quat::from_rotation_y(place.turn);
    let mut width = place.width;
    if place.zone == Zone::Ice {
        // Sideways, with what is painted on it the right way up.
        turn = Quat::from_rotation_y(-FRAC_PI_2) * turn;
        width *= ICE;
    }
    match place.zone {
        // Tipped up towards the player.
        Zone::Hand => turn = Quat::from_rotation_x(0.32) * turn,
        Zone::Show => turn = Quat::from_rotation_x(0.31) * turn,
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
    let servers = &table.scene.board.servers;
    let strips = crate::layout::lanes(servers.len());
    let lane = |name: &str| {
        let number = servers.iter().position(|server| server.name == name);
        number.map_or(0.0, |number| strips[number].x)
    };
    let (x, y) = match place.zone {
        Zone::Hand => (STACK.x, STACK.y),
        Zone::Ice | Zone::Root => (lane("HQ"), ROOT_Y),
        Zone::Show => match &table.scene.run {
            Some(run) => (lane(&run.server), ROOT_Y),
            None => (lane("HQ"), ROOT_Y),
        },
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
) {
    if !table.is_changed() {
        return;
    }
    let mut wanted = places(&table.scene, table.show);
    let mut left: Vec<(Entity, Place)> = Vec::new();
    let mut moves: Vec<(Entity, Place)> = Vec::new();
    for (entity, card, ..) in &cards {
        let same = |place: &Place| place.key == card.place.key;
        match wanted.iter().position(same) {
            Some(number) => moves.push((entity, wanted.swap_remove(number))),
            None => left.push((entity, card.place.clone())),
        }
    }
    wanted.retain(|place| {
        let fits = |(_, old): &(Entity, Place)| old.name == place.name;
        let Some(number) = left.iter().position(fits).filter(|_| place.name.is_some()) else {
            return true;
        };
        moves.push((left.swap_remove(number).0, place.clone()));
        false
    });
    for (entity, _) in left {
        commands.entity(entity).despawn();
    }
    for (entity, place) in moves {
        let Ok((_, mut card, mut glide, parts)) = cards.get_mut(entity) else {
            continue;
        };
        if card.place == place {
            continue;
        }
        glide.to = resting(&place);
        // A card keeps showing its face while it is being turned face down.
        if place.name.is_some()
            && let Ok(mut face) = materials.get_mut(parts.face)
        {
            face.0 = art.face(&place);
        }
        if let Ok(mut back) = materials.get_mut(parts.back) {
            back.0 = art.back(&place);
        }
        card.place = place;
    }
    for place in wanted {
        let meshes = &art.meshes;
        let from = origin(&place, &table);
        let face = commands
            .spawn((
                Mesh3d(meshes.face.clone()),
                MeshMaterial3d(art.face(&place)),
                Pickable::default(),
            ))
            .id();
        let back = commands
            .spawn((
                Mesh3d(meshes.back.clone()),
                MeshMaterial3d(art.back(&place)),
                Pickable::default(),
            ))
            .id();
        let outline = commands
            .spawn((
                Unreflected,
                Mesh3d(meshes.outline.clone()),
                MeshMaterial3d(art.ready.clone()),
                Transform::from_xyz(0.0, -THICK, 0.0),
                Visibility::Hidden,
            ))
            .id();
        commands
            .spawn((
                Glide {
                    to: resting(&place),
                    now: from,
                },
                Card { place },
                Parts {
                    face,
                    back,
                    outline,
                },
                Hovered(false),
                from,
                Visibility::default(),
            ))
            .add_children(&[face, back, outline])
            .observe(pointed_at)
            .observe(left_alone)
            .observe(use_card)
            .observe(pick_up)
            .observe(let_go);
    }
}

fn use_card(
    click: On<PointerClick>,
    cards: Query<&Card>,
    table: Res<Table>,
    dragging: Res<Dragging>,
    mut picks: MessageWriter<Pick>,
) {
    // Letting go of a card where it was picked up is no click.
    if dragging.0.is_some() {
        return;
    }
    let Ok(card) = cards.get(click.entity) else {
        return;
    };
    match table.about_card(&card.place.key)[..] {
        [] => {}
        [only] => {
            picks.write(Pick::Option(only));
        }
        [first, ..] => {
            picks.write(Pick::Menu(first));
        }
    }
}

/// How much of the way to go in this time.
fn fast(step: f32, speed: f32) -> f32 {
    1.0 - (-step * speed).exp()
}

/// Moves cards towards their places, hopping over what is between.
pub fn glide(
    time: Res<Time>,
    table: Res<Table>,
    playback: Res<Playback>,
    raised: Res<Raised>,
    dragging: Res<Dragging>,
    mut cards: Query<(&Card, &Hovered, &mut Glide, &mut Transform)>,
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
            // Smaller over what it would go on, so as not to hide it, and
            // leaning the way it is being moved.
            let on = held.landing().is_some_and(|landing| landing.on.is_some());
            let size = if on { 0.5 } else { 0.95 };
            let lean = (held.at - glide.now.translation) * 0.45;
            let lean = lean.clamp(Vec3::splat(-0.35), Vec3::splat(0.35));
            glide.now.translation = glide.now.translation.lerp(held.at, fast(step, 34.0));
            to = Transform::from_translation(glide.now.translation)
                .with_rotation(Quat::from_euler(EulerRot::XYZ, 0.2 + lean.z, 0.0, -lean.x))
                .with_scale(Vec3::splat(size));
            speed = 20.0;
        } else if in_hand && raised.0.as_ref() == Some(&card.place.key) {
            // Up out of the fan, straight, and large enough to read. It still
            // reaches the bottom of the screen, so that it can't slip out from
            // under the pointer and drop back.
            to.translation = at(card.place.at.x, -2.52, 2.6);
            to.rotation = Quat::from_rotation_x(0.31);
            to.scale = Vec3::splat(1.75);
            speed = 26.0;
        } else if let Some(x) = spread.filter(|_| in_hand) {
            // Its neighbours make room.
            to.translation.x += 0.2 * (card.place.at.x - x).signum();
            speed = 20.0;
        } else if in_hand && glide.now.translation.distance(to.translation) < 2.0 {
            speed = 18.0;
        } else if hovered.0 && !playback.busy() && !table.about_card(&card.place.key).is_empty() {
            to.translation.y += 0.14;
        }
        let ease = fast(step, speed);
        glide.now.translation = glide.now.translation.lerp(to.translation, ease);
        glide.now.rotation = glide.now.rotation.slerp(to.rotation, ease);
        glide.now.scale = glide.now.scale.lerp(to.scale, ease);
        let across = (to.translation - glide.now.translation).xz().length();
        let mut next = glide.now;
        // A card within the grip only slides.
        if speed < 10.0 {
            next.translation.y += (across * 0.35).min(1.3);
        }
        if next.translation.distance_squared(shown.translation) > 1e-9
            || next.rotation.angle_between(shown.rotation) > 1e-4
            || next.scale.distance_squared(shown.scale) > 1e-9
        {
            *shown = next;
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
    cards: Query<(&Card, &Hovered, &Parts)>,
    mut outlines: Query<(&mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    for (card, hovered, parts) in &cards {
        let Ok((mut seen, mut material)) = outlines.get_mut(parts.outline) else {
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
                let usable = !playback.busy() && !table.about_card(key).is_empty();
                (usable, pointed)
            }
        };
        let show = if usable {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        seen.set_if_neq(show);
        let colour = if pointed { &art.pointed } else { &art.ready };
        if material.0 != *colour {
            material.0 = colour.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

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

    /// Cards in the grip are tipped up, so one that lies lower on the table can
    /// cut through its neighbour.
    #[test]
    fn each_card_of_a_fan_lies_on_the_one_before() {
        for count in 2..=16 {
            let cards: Vec<Transform> = crate::layout::fan(count, -3.2)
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
