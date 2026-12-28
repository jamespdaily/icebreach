//! What damage looks like as it is done, and the marks core damage leaves.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::DamageKind;
use icebreach_play::show::{Beat, BeatKind};

use crate::game::{Happened, Screen, Table};
use crate::hud::{INK, Letters, Size};
use crate::layout::{CARD, HAND_WIDTH, PORTRAIT, Place, burnt};
use crate::mesh::Shape;
use crate::showing::{Showing, Shows, beside, haunted, spot};
use crate::table::{at, ease, flat, glow, overhead};

/// How many seconds net and meat damage are shown, and core damage, and how long
/// each takes to go away.
const STAYS: f32 = 1.2;
const CORE_STAYS: f32 = 1.7;
const LEAVES: f32 = 0.25;
/// A single point of net damage, which some Corps do again and again.
const BRIEF: f32 = 0.85;
/// When it lands, as in the shaders.
const LANDS: f32 = 0.12;
/// How far below the middle of a screen of 1920 by 1080 the cards are, and that
/// of a single point.
const MIDDLE: f32 = -40.0;
const LOW: f32 = 130.0;
/// The part of that screen the cards have, from its middle, and how far apart
/// they are in it.
const FROM: f32 = -45.0;
const TO: f32 = 875.0;
const APART: f32 = 34.0;
/// How wide a card is if there is room for that.
const WIDE: f32 = 290.0;
/// No more cards than this are shown breaking.
const MOST: usize = 6;
/// How much room there is around a card for its pieces, by its own size.
const ROOM: Vec2 = Vec2::new(2.4, 2.0);

/// Cracks in the Runner's picture, one for each core damage, measured from its
/// middle by how far it reaches. Any more than these can't be told apart.
const SCARS: [&[(f32, f32)]; 5] = [
    &[
        (-0.75, -0.45),
        (-0.47, -0.26),
        (-0.54, -0.05),
        (-0.21, 0.07),
        (-0.28, 0.28),
        (0.07, 0.40),
        (0.02, 0.66),
        (0.22, 0.86),
    ],
    &[
        (0.74, -0.46),
        (0.45, -0.35),
        (0.52, -0.14),
        (0.26, -0.02),
        (0.35, 0.16),
        (0.16, 0.26),
    ],
    &[
        (-0.14, -0.88),
        (-0.05, -0.68),
        (-0.19, -0.52),
        (-0.02, -0.38),
    ],
    &[(0.80, 0.30), (0.56, 0.38), (0.60, 0.58), (0.38, 0.70)],
    &[
        (-0.80, 0.22),
        (-0.60, 0.32),
        (-0.55, 0.52),
        (-0.32, 0.60),
        (-0.30, 0.76),
    ],
];

pub fn plugin(app: &mut App) {
    app.add_plugins((
        UiMaterialPlugin::<Hit>::default(),
        UiMaterialPlugin::<Broken>::default(),
    ))
    .init_resource::<Marks>()
    .add_systems(Startup, get_ready)
    .add_systems(
        Update,
        (
            strike.in_set(Shows::Begin),
            (play_out, jolt).in_set(Shows::Draw),
            (scar, burn, cool).after(crate::cards::deal),
        ),
    );
}

/// What a kind of damage is lit with, the strongest colour first.
pub fn colours(kind: DamageKind) -> [LinearRgba; 3] {
    let colours = match kind {
        DamageKind::Net => ["#29dcff", "#9a5bff", "#ff2fd0"],
        DamageKind::Meat => ["#ff6a1f", "#ffc25a", "#2a0d06"],
        DamageKind::Core => ["#ff1f4d", "#ff6d86", "#ffc890"],
    };
    colours.map(|colour| Srgba::hex(colour).expect("a colour").into())
}

/// How many seconds a beat of damage is shown for.
pub fn lasts(beat: &Beat) -> f32 {
    match beat.kind {
        _ if beat.amount == 0 => 0.0,
        _ if is_brief(beat) => BRIEF + LEAVES,
        BeatKind::Damage(DamageKind::Core) => CORE_STAYS + LEAVES,
        _ => STAYS + LEAVES,
    }
}

/// Whether it is only a card that crumbles. Without one the Runner is flatlined,
/// and that is never brief.
fn is_brief(beat: &Beat) -> bool {
    beat.kind == BeatKind::Damage(DamageKind::Net) && beat.amount == 1 && !beat.cards.is_empty()
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
struct HitNumbers {
    first: Vec4,
    second: Vec4,
    third: Vec4,
    cards: Vec4,
    time: Vec4,
    portrait: Vec4,
}

/// All that is drawn of damage but the cards and the words.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
struct Hit {
    #[uniform(0)]
    numbers: HitNumbers,
}

impl UiMaterial for Hit {
    fn fragment_shader() -> ShaderRef {
        "shaders/damage.wesl".into()
    }
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
struct BrokenNumbers {
    first: Vec4,
    third: Vec4,
    time: Vec4,
    kind: Vec4,
}

/// A card that is being trashed by it.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
struct Broken {
    #[uniform(0)]
    numbers: BrokenNumbers,
    #[texture(1)]
    #[sampler(2)]
    front: Handle<Image>,
}

impl UiMaterial for Broken {
    fn fragment_shader() -> ShaderRef {
        "shaders/broken.wesl".into()
    }
}

/// Damage being shown.
#[derive(Component)]
struct Struck(DamageKind);

/// Has the shaders made ready by drawing a pixel of nothing with each, or the
/// first damage would begin without them.
fn get_ready(
    mut commands: Commands,
    mut hits: ResMut<Assets<Hit>>,
    mut cards: ResMut<Assets<Broken>>,
) {
    let pixel = || {
        let node = Node {
            position_type: PositionType::Absolute,
            width: px(1),
            height: px(1),
            ..default()
        };
        (node, Pickable::IGNORE)
    };
    let numbers = HitNumbers::default();
    commands.spawn((MaterialNode(hits.add(Hit { numbers })), pixel()));
    let nothing = Broken {
        numbers: BrokenNumbers::default(),
        front: Handle::default(),
    };
    commands.spawn((MaterialNode(cards.add(nothing)), pixel()));
}

/// Where the middle of each card is, from that of the screen, and how wide they
/// are.
fn row(count: usize) -> (Vec<f32>, f32) {
    let gaps = APART * (count as f32 - 1.0);
    let wide = ((TO - FROM - gaps) / count.max(1) as f32).min(WIDE);
    let all = wide * count as f32 + gaps;
    // One or two are nearer to the middle than the end of their part.
    let first = FROM.max(247.0 - all / 2.0) + wide / 2.0;
    let middles = (0..count).map(|i| first + (wide + APART) * i as f32);
    (middles.collect(), wide)
}

/// Begins to show damage.
fn strike(
    mut commands: Commands,
    mut happened: MessageReader<Happened>,
    table: Res<Table>,
    letters: Res<Letters>,
    assets: Res<AssetServer>,
    mut hits: ResMut<Assets<Hit>>,
    mut broken: ResMut<Assets<Broken>>,
    old: Query<Entity, With<Showing>>,
) {
    for Happened(beat) in happened.read() {
        let BeatKind::Damage(kind) = beat.kind else {
            continue;
        };
        if beat.amount == 0 {
            continue;
        }
        for entity in &old {
            commands.entity(entity).despawn();
        }
        let brief = is_brief(beat);
        let [first, second, third] = colours(kind);
        let shown = &beat.cards[..beat.cards.len().min(MOST)];
        let (mut middles, wide) = row(shown.len());
        if brief {
            middles = vec![0.0];
        }
        // They lie on top of the heap by now.
        let heap = table.scene.heap.len();
        let hidden = (heap.saturating_sub(beat.cards.len())..heap).map(|i| format!("heap {i}"));
        let stays = lasts(beat) - LEAVES;
        let mut all = commands.spawn((
            Struck(kind),
            Showing::new(stays, LEAVES, hidden.collect()),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(11),
            Pickable::IGNORE,
        ));
        if !brief {
            let ends = middles.first().zip(middles.last());
            let (from, to) = ends.map_or((247.0, 247.0), |(from, to)| (*from, *to));
            let numbers = HitNumbers {
                first: first.to_vec4(),
                second: second.to_vec4(),
                third: third.to_vec4(),
                cards: Vec4::new(
                    (from + to) / 2.0,
                    (to - from + wide) / 2.0,
                    number(kind),
                    0.0,
                ),
                ..default()
            };
            all.insert(MaterialNode(hits.add(Hit { numbers })));
        }
        all.with_children(|all| {
            for (i, (card, middle)) in shown.iter().zip(&middles).enumerate() {
                let room = Vec2::new(wide, wide * CARD) * ROOM;
                let down = if brief { LOW } else { MIDDLE };
                let card = Broken {
                    numbers: BrokenNumbers {
                        first: first.to_vec4(),
                        third: third.to_vec4(),
                        time: Vec4::new(0.0, 1.0, wide, 1.0),
                        kind: Vec4::new(number(kind), i as f32 + 1.0, 0.0, 0.0),
                    },
                    front: assets.load(format!("fronts/{card}.jpg")),
                };
                all.spawn((
                    MaterialNode(broken.add(card)),
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(50),
                        top: percent(50),
                        width: px(room.x),
                        height: px(room.y),
                        margin: UiRect {
                            left: px(middle - room.x / 2.0),
                            top: px(down - room.y / 2.0),
                            ..default()
                        },
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            if !brief {
                say(all, &letters, kind, beat.amount);
            }
        });
    }
}

/// How the shaders know a kind of damage.
fn number(kind: DamageKind) -> f32 {
    match kind {
        DamageKind::Net => 0.0,
        DamageKind::Meat => 1.0,
        DamageKind::Core => 2.0,
    }
}

/// How much damage it is, and of what kind, to the left of the cards.
fn say(all: &mut ChildSpawnerCommands, letters: &Letters, kind: DamageKind, amount: u32) {
    let what = match kind {
        DamageKind::Net => "NET",
        DamageKind::Meat => "MEAT",
        DamageKind::Core => "CORE",
    };
    let [first, _, third] = colours(kind).map(Color::from);
    let ghosts = (kind == DamageKind::Net).then_some([third, first]);
    let place = || beside(-1.0, 135.0, MIDDLE - 114.0);
    let line = || Node {
        align_items: AlignItems::Center,
        column_gap: px(30),
        ..default()
    };
    haunted(all, place, INK, ghosts, |words, colour| {
        words.spawn(line()).with_children(|words| {
            words.spawn(letters.text(&amount.to_string(), Size::Blow, colour));
            let lines = Node {
                flex_direction: FlexDirection::Column,
                ..default()
            };
            words.spawn(lines).with_children(|lines| {
                lines.spawn(letters.text(what, Size::Headline, colour));
                lines.spawn(letters.text("DAMAGE", Size::Headline, colour));
            });
        });
    });
}

fn play_out(
    camera: Single<(&Camera, &GlobalTransform)>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    table: Res<Table>,
    mut struck: Query<(&Struck, &mut Showing, Option<&MaterialNode<Hit>>, &Children)>,
    cards: Query<&MaterialNode<Broken>>,
    mut hits: ResMut<Assets<Hit>>,
    mut broken: ResMut<Assets<Broken>>,
) {
    for (Struck(kind), mut showing, hit, children) in &mut struck {
        let after = showing.after();
        let left = 1.0 - showing.gone();
        let pixels = scale.0 * window.scale_factor();
        if *kind == DamageKind::Net {
            showing.torn = (-after * 1.8).exp();
        }
        if let Some(mut hit) = hit.and_then(|hit| hits.get_mut(&hit.0)) {
            hit.numbers.time = Vec4::new(after, left, showing.open(), pixels);
            let middle = table.layout().runner.portrait;
            let find = |point| spot(*camera, &window, &scale, point);
            let top = middle + Vec2::Y * PORTRAIT / 2.0;
            if let Some((middle, top)) = find(middle).zip(find(top)) {
                // Its frame is around that.
                let reach = middle.distance(top) * 1.1;
                hit.numbers.portrait = middle.extend(reach).extend(0.0);
            }
        }
        for card in cards.iter_many(children).flatten() {
            if let Some(mut card) = broken.get_mut(&card.0) {
                let wide = card.numbers.time.z;
                card.numbers.time = Vec4::new(after, left, wide, pixels);
            }
        }
    }
}

/// Meat damage hits so hard that the table jumps.
fn jolt(struck: Query<(&Struck, &Showing)>, mut camera: Single<&mut Transform, With<Camera3d>>) {
    let mut to = overhead();
    for (Struck(kind), showing) in &struck {
        let since = showing.after() - LANDS;
        if *kind == DamageKind::Meat && since > 0.0 {
            to = to * jolted(since);
        }
    }
    camera.set_if_neq(to);
}

/// How far the camera is from its place, some seconds after a blow. It is nearer
/// to the table, so that the ends of the world stay out of sight.
fn jolted(since: f32) -> Transform {
    let hard = (-since * 6.5).exp();
    let aside = Vec3::new(
        (since * 71.0).cos() * 0.12,
        (since * 57.0).sin() * 0.06,
        -0.5,
    );
    let tilt = Quat::from_rotation_z((since * 47.0).cos() * 0.011 * hard);
    Transform::from_translation(aside * hard).with_rotation(tilt)
}

/// What the marks of core damage are made of.
#[derive(Resource)]
struct Marks {
    char: Handle<StandardMaterial>,
    edge: Handle<StandardMaterial>,
    inside: Handle<StandardMaterial>,
    sheet: Handle<Mesh>,
    dashes: Handle<Mesh>,
    crack: Handle<Mesh>,
}

/// How brightly the marks glow when they are not new.
const EMBER: f32 = 1.0;

fn edge(power: f32) -> LinearRgba {
    colours(DamageKind::Core)[0] * power
}

impl FromWorld for Marks {
    fn from_world(world: &mut World) -> Self {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let char = materials.add(flat(Color::srgba(0.07, 0.01, 0.04, 0.9), None));
        let edge = materials.add(glow(edge(EMBER), 1.0));
        let inside = materials.add(glow(LinearRgba::rgb(1.0, 0.55, 0.62), 1.0));
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let size = Vec2::new(HAND_WIDTH, HAND_WIDTH * CARD);
        let bolt = [(-0.08, -0.52), (0.05, -0.40), (-0.05, -0.32), (0.09, -0.16)];
        Self {
            char,
            edge,
            inside,
            sheet: meshes.add(Shape::default().sheet(size, 0.05, 0.0).build()),
            dashes: meshes.add(Shape::default().dashes(size, 0.05, 0.028, 0.1).build()),
            crack: meshes.add(Shape::default().crack(&bolt, 0.035).build()),
        }
    }
}

/// The scars in the Runner's picture.
#[derive(Component)]
struct Scar;

/// Cracks the Runner's picture once for each core damage.
fn scar(
    mut commands: Commands,
    table: Res<Table>,
    marks: Res<Marks>,
    mut meshes: ResMut<Assets<Mesh>>,
    old: Query<Entity, With<Scar>>,
    mut made: Local<(usize, Vec2)>,
) {
    let count = if table.on == Screen::Game {
        SCARS.len().min(table.scene.core_damage as usize)
    } else {
        0
    };
    let middle = table.layout().runner.portrait;
    if *made == (count, middle) {
        return;
    }
    *made = (count, middle);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    for scar in &SCARS[..count] {
        for (wide, height, material) in [
            (0.17, 0.0, &marks.char),
            (0.085, 0.004, &marks.edge),
            (0.03, 0.008, &marks.inside),
        ] {
            commands.spawn((
                Scar,
                Mesh3d(meshes.add(Shape::default().crack(scar, wide).build())),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(at(middle.x, middle.y, 0.14 + height))
                    .with_scale(Vec3::splat(PORTRAIT / 2.0)),
                Pickable::IGNORE,
            ));
        }
    }
}

/// A place in the hand that core damage burnt out.
#[derive(Component)]
struct Slot(usize);

fn lies(place: &Place) -> Transform {
    Transform::from_translation(at(place.at.x, place.at.y, place.height))
        .with_rotation(Quat::from_rotation_y(place.turn))
}

/// Shows how many fewer cards the Runner can keep.
fn burn(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    marks: Res<Marks>,
    mut slots: Query<(Entity, &Slot, &mut Transform)>,
) {
    let places = if table.on == Screen::Game {
        burnt(&table.scene)
    } else {
        Vec::new()
    };
    let part = ease(&time, 9.0);
    for (entity, slot, mut now) in &mut slots {
        match places.get(slot.0) {
            Some(place) => {
                let to = lies(place);
                now.translation = now.translation.lerp(to.translation, part);
                now.rotation = now.rotation.slerp(to.rotation, part);
            }
            None => commands.entity(entity).despawn(),
        }
    }
    let there = slots.iter().count();
    for (number, place) in places.iter().enumerate().skip(there) {
        commands
            .spawn((Slot(number), lies(place), Visibility::default()))
            .with_children(|slot| {
                for (mesh, material, height) in [
                    (&marks.sheet, &marks.char, 0.0),
                    (&marks.dashes, &marks.edge, 0.002),
                    (&marks.crack, &marks.edge, 0.002),
                ] {
                    slot.spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_xyz(0.0, height, 0.0),
                        Pickable::IGNORE,
                    ));
                }
            });
    }
}

/// New marks glow, and cool down.
fn cool(
    time: Res<Time>,
    mut happened: MessageReader<Happened>,
    marks: Res<Marks>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut heat: Local<f32>,
) {
    let core = BeatKind::Damage(DamageKind::Core);
    if happened.read().any(|Happened(beat)| beat.kind == core) {
        *heat = 1.0;
    } else if *heat <= 0.0 {
        return;
    }
    *heat = (*heat - time.delta_secs().min(0.1) / 3.5).max(0.0);
    if let Some(mut material) = materials.get_mut(&marks.edge) {
        material.emissive = edge(EMBER + 5.0 * *heat * *heat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn damage(kind: DamageKind, amount: u32, cards: usize) -> Beat {
        Beat {
            kind: BeatKind::Damage(kind),
            amount,
            cards: vec!["cleaver"; cards],
            ..Beat::default()
        }
    }

    #[test]
    fn only_a_single_net_damage_is_brief() {
        let net = DamageKind::Net;
        assert!(lasts(&damage(net, 1, 1)) < lasts(&damage(net, 2, 2)));
        assert_eq!(lasts(&damage(net, 1, 0)), lasts(&damage(net, 2, 2)));
        assert_eq!(
            lasts(&damage(DamageKind::Meat, 1, 1)),
            lasts(&damage(net, 2, 2))
        );
        assert!(lasts(&damage(DamageKind::Core, 1, 1)) > lasts(&damage(net, 2, 2)));
        assert_eq!(lasts(&damage(net, 0, 0)), 0.0);
    }

    #[test]
    fn the_cards_lie_beside_each_other_and_beside_the_words() {
        for count in 1..=MOST {
            let (middles, wide) = row(count);
            assert_eq!(middles.len(), count);
            assert!(middles[0] - wide / 2.0 >= FROM - 0.01);
            assert!(middles[count - 1] + wide / 2.0 <= TO + 0.01);
            assert!(middles.windows(2).all(|two| two[1] - two[0] > wide));
        }
        assert!(row(0).0.is_empty());
    }

    #[test]
    fn a_jolt_dies_down_and_never_shows_the_ends_of_the_world() {
        use crate::table::{CAMERA, VIEW};
        for step in 0..200 {
            let jolt = jolted(step as f32 * 0.01);
            let nearer = -jolt.translation.z;
            // What it gains at the edges by being nearer makes up for the rest.
            let gained = VIEW / 2.0 * (nearer / CAMERA);
            let tilt = 2.0 * jolt.rotation.z.abs();
            assert!(jolt.translation.x.abs() + tilt * VIEW.y / 2.0 <= gained.x + 1e-4);
            assert!(jolt.translation.y.abs() + tilt * VIEW.x / 2.0 <= gained.y + 1e-4);
        }
        assert!(jolted(1.3).translation.length() < 0.001);
    }
}
