//! What everything on the screen is measured and made with.

use std::f32::consts::PI;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use icebreach_engine::{ServerId, Side};

use crate::counters::{Control, control_with};
use crate::game::Table;
use crate::mesh::Shape;

pub const TEAL: LinearRgba = LinearRgba::rgb(0.0, 0.80, 0.74);
pub const ACID: LinearRgba = LinearRgba::rgb(0.72, 1.0, 0.02);

/// How high the camera hangs, looking straight down.
pub const CAMERA: f32 = 13.2;
/// How much of the table shows, in table units, on a screen of 16 by 9.
pub const VIEW: Vec2 = Vec2::new(14.22, 8.0);
/// How high above the table a card is held while it is dragged.
pub const HALF_WAY_UP: f32 = 2.4;
/// Half a turn.
pub const HALF_TURN: f32 = PI;

/// Part of the scene itself, which is built again when the theme changes.
#[derive(Component)]
pub struct Furniture;

/// The pile of cards the Runner draws from, or the Corp's.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Pile {
    Stack,
    Rd,
}

/// Table units, seen from above, to a point in the scene.
pub const fn at(x: f32, y: f32, height: f32) -> Vec3 {
    Vec3::new(x, height, -y)
}

/// Where the camera is.
pub fn overhead() -> Transform {
    Transform::from_translation(at(0.0, 0.0, CAMERA)).looking_at(Vec3::ZERO, Vec3::NEG_Z)
}

/// Behind the table, but looking the same size and in the same place as if it
/// were on it. Cards that turn over need room there.
pub fn behind(x: f32, y: f32, depth: f32) -> Transform {
    let scale = (CAMERA + depth) / CAMERA;
    Transform::from_translation(at(x * scale, y * scale, -depth))
        .with_scale(Vec3::new(scale, 1.0, scale))
}

/// A material that glows without needing light.
pub fn glow(color: LinearRgba, power: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::BLACK,
        reflectance: 0.0,
        emissive: color * power,
        ..default()
    }
}

/// One that only adds light to what is behind it.
pub fn shine(color: LinearRgba, power: f32) -> StandardMaterial {
    StandardMaterial {
        alpha_mode: AlphaMode::Add,
        ..glow(color, power)
    }
}

/// A plain colour, or a picture, just as it is.
pub fn flat(color: Color, picture: Option<Handle<Image>>) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        base_color_texture: picture,
        unlit: true,
        alpha_mode: if color.alpha() < 1.0 {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        },
        ..default()
    }
}

/// White squares that fade out towards their edges, to colour as light or as
/// shadow.
#[derive(Resource)]
pub struct Soft {
    /// Solid in the middle, for around cards.
    pub card: Handle<Image>,
    /// Round.
    pub spot: Handle<Image>,
}

impl FromWorld for Soft {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        let step = |from: f32, to: f32, x: f32| {
            let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let edge = move |x: f32| step(0.0, 0.26, x.min(1.0 - x));
        Self {
            card: images.add(paint(|x, y| edge(x) * edge(y))),
            spot: images.add(paint(|x, y| {
                let far = Vec2::new(x - 0.5, y - 0.5).length() * 2.0;
                (1.0 - far).max(0.0).powi(2)
            })),
        }
    }
}

fn paint(light: impl Fn(f32, f32) -> f32) -> Image {
    const SIDE: u32 = 96;
    let part = |n: u32| (n as f32 + 0.5) / SIDE as f32;
    let data = (0..SIDE * SIDE)
        .flat_map(|n| [(light(part(n % SIDE), part(n / SIDE)) * 255.0) as u8; 4])
        .collect();
    picture(SIDE, SIDE, data)
}

/// An image out of its pixels, 4 bytes each.
pub fn picture(width: u32, height: u32, data: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Moves a glow part of the way to another. It leaves the material alone once
/// it is there, because every change is sent to the graphics card.
pub fn fade(
    materials: &mut Assets<StandardMaterial>,
    handle: &Handle<StandardMaterial>,
    to: LinearRgba,
    ease: f32,
) {
    let Some(now) = materials.get(handle).map(|material| material.emissive) else {
        return;
    };
    let next = now + (to - now) * ease;
    let moved = (next.to_vec3() - now.to_vec3()).abs().element_sum();
    if moved > 0.0005
        && let Some(mut material) = materials.get_mut(handle)
    {
        material.emissive = next;
    }
}

/// How much of the way to go in this time.
pub fn ease(time: &Time, speed: f32) -> f32 {
    part(time.delta_secs().min(0.05), speed)
}

/// The same, for a step of this many seconds.
pub fn part(step: f32, speed: f32) -> f32 {
    1.0 - (-step * speed).exp()
}

/// How far something is that starts fast and slows down, by the part of its time
/// that is over.
pub fn slowing(part: f32) -> f32 {
    1.0 - (1.0 - part).powi(3)
}

pub fn seen(yes: bool) -> Visibility {
    if yes {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Puts meshes in the scene.
pub struct Builder<'a, 'w, 's> {
    pub commands: Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<StandardMaterial>,
}

impl Builder<'_, '_, '_> {
    pub fn put(
        &mut self,
        shape: Shape,
        material: &Handle<StandardMaterial>,
        place: Transform,
    ) -> Entity {
        let mesh = Mesh3d(self.meshes.add(shape.build()));
        self.commands
            .spawn((Furniture, mesh, MeshMaterial3d(material.clone()), place))
            .id()
    }
}

/// Clears away what belongs to the last theme.
pub fn clear(mut commands: Commands, old: Query<Entity, With<Furniture>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
}

/// How tall a pile of this many cards is.
pub fn pile_height(cards: usize) -> f32 {
    0.004 * cards as f32
}

/// Keeps each pile as tall as the number of cards in it.
pub fn draw_piles(
    mut commands: Commands,
    table: Res<Table>,
    assets: Res<crate::cards::CardArt>,
    mut piles: Query<(Entity, &Pile, &mut Transform, &mut Visibility)>,
    new: Query<(), Added<Pile>>,
    mut made_for: Local<Option<Side>>,
) {
    if !table.is_changed() && new.is_empty() {
        return;
    }
    if made_for.replace(table.you()) != Some(table.you()) {
        for (entity, ..) in &piles {
            commands.entity(entity).despawn();
        }
        for pile in [Pile::Stack, Pile::Rd] {
            let back = match pile {
                Pile::Stack => &assets.runner_back,
                Pile::Rd => &assets.corp_back,
            };
            let entity = commands
                .spawn((
                    pile,
                    Mesh3d(assets.pile.clone()),
                    MeshMaterial3d(back.clone()),
                    Transform::default(),
                ))
                .with_child((
                    Mesh3d(assets.shadow_mesh.clone()),
                    MeshMaterial3d(assets.shadow.clone()),
                    Transform::from_xyz(0.03, -1.0, 0.06),
                ))
                .id();
            // The Runner runs on R&D instead of drawing from it.
            match (pile, table.you()) {
                (Pile::Stack, _) => control_with(&mut commands, entity, Control::Stack),
                (Pile::Rd, Side::Corp) => control_with(&mut commands, entity, Control::Rd),
                (Pile::Rd, Side::Runner) => {}
            }
        }
        return;
    }
    let board = &table.scene.board;
    let layout = table.layout();
    let rd = layout
        .lane_of(board, ServerId::Rd)
        .map_or(0.0, |lane| lane.x);
    for (_, pile, mut place, mut visible) in &mut piles {
        let (count, spot, width) = match pile {
            Pile::Stack => (table.scene.deck, layout.stack, layout.pile),
            Pile::Rd => (board.deck, Vec2::new(rd, layout.root_y), layout.root),
        };
        let tall = pile_height(count);
        *place = Transform::from_translation(at(spot.x, spot.y, tall)).with_scale(Vec3::new(
            width,
            tall.max(0.001),
            width,
        ));
        *visible = seen(count > 0);
    }
}
