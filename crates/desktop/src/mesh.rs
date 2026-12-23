//! Builds the table's meshes in the one form ray tracing accepts: triangle
//! lists with a normal, a texture coordinate and a tangent for every point.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// A mesh being put together.
#[derive(Default)]
pub struct Shape {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    indices: Vec<u32>,
}

impl Shape {
    fn point(&mut self, position: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        self.positions.push(position);
        self.normals.push(normal.normalize_or(Vec3::Y));
        self.uvs.push(uv);
        self.positions.len() as u32 - 1
    }

    /// Joins two rows of points that run the same way.
    fn join(&mut self, below: &[u32], above: &[u32]) {
        for (b, a) in below.windows(2).zip(above.windows(2)) {
            self.indices.extend([b[0], b[1], a[1], b[0], a[1], a[0]]);
        }
    }

    /// A sheet facing up with rounded corners, `depth` thick, whose top is at
    /// height 0. The picture fills the top.
    pub fn sheet(mut self, size: Vec2, corner: f32, depth: f32) -> Self {
        let edge = outline(size, corner);
        let uv = |at: Vec2| Vec2::new(at.x / size.x + 0.5, at.y / size.y + 0.5);
        let bevel = (depth * 0.4).min(corner * 0.5);
        let inner = 1.0 - 2.0 * bevel / size.min_element();
        let flat = |at: Vec2, y| Vec3::new(at.x, y, at.y);
        let centre = self.point(Vec3::ZERO, Vec3::Y, uv(Vec2::ZERO));
        let top: Vec<u32> = edge
            .iter()
            .map(|&(at, _)| self.point(flat(at * inner, 0.0), Vec3::Y, uv(at * inner)))
            .collect();
        for pair in top.windows(2) {
            self.indices.extend([centre, pair[0], pair[1]]);
        }
        if depth > 0.0 {
            let mut above = top;
            for y in [-bevel, -depth] {
                let ring: Vec<u32> = edge
                    .iter()
                    .map(|&(at, out)| self.point(flat(at, y), flat(out, 0.0), uv(at)))
                    .collect();
                self.join(&ring, &above);
                above = ring;
            }
        }
        self
    }

    /// The same sheet seen from below, for the back of a card. The picture is
    /// the right way round when the card is turned over sideways.
    pub fn underside(mut self, size: Vec2, corner: f32, y: f32) -> Self {
        let uv = |at: Vec2| Vec2::new(0.5 - at.x / size.x, at.y / size.y + 0.5);
        let centre = self.point(Vec3::Y * y, Vec3::NEG_Y, Vec2::splat(0.5));
        let ring: Vec<u32> = outline(size, corner)
            .iter()
            .map(|&(at, _)| self.point(Vec3::new(at.x, y, at.y), Vec3::NEG_Y, uv(at)))
            .collect();
        for pair in ring.windows(2) {
            self.indices.extend([centre, pair[1], pair[0]]);
        }
        self
    }

    /// A flat band around a rounded rectangle.
    pub fn band(mut self, size: Vec2, corner: f32, width: f32) -> Self {
        let mut row = |grow: f32| -> Vec<u32> {
            outline(size, corner)
                .iter()
                .map(|&(at, out)| {
                    let at = at + out * grow;
                    self.point(Vec3::new(at.x, 0.0, at.y), Vec3::Y, Vec2::splat(0.5))
                })
                .collect()
        };
        let (inner, outer) = (row(0.0), row(width));
        self.join(&outer, &inner);
        self
    }

    /// Part of a flat ring facing up, between two distances from the centre.
    /// It runs clockwise from one angle to another, in radians from the far
    /// side of the table.
    pub fn arc(mut self, inner: f32, outer: f32, from: f32, to: f32) -> Self {
        const STEPS: usize = 24;
        let mut row = |radius: f32| -> Vec<u32> {
            (0..=STEPS)
                .map(|step| {
                    let turn = from + (to - from) * step as f32 / STEPS as f32;
                    let spot = Vec3::new(turn.sin() * radius, 0.0, -turn.cos() * radius);
                    self.point(spot, Vec3::Y, Vec2::splat(0.5))
                })
                .collect()
        };
        let (near, far) = (row(inner), row(outer));
        self.join(&near, &far);
        self
    }

    /// A round tube along a path.
    pub fn tube(mut self, path: &[Vec3], radius: f32) -> Self {
        const SIDES: usize = 10;
        let mut before: Option<Vec<u32>> = None;
        for (i, &at) in path.iter().enumerate() {
            let next = path[(i + 1).min(path.len() - 1)];
            let along = (next - path[i.saturating_sub(1)]).normalize_or(Vec3::X);
            let side = along.cross(Vec3::Y).normalize_or(Vec3::Z);
            let up = side.cross(along);
            let ring: Vec<u32> = (0..=SIDES)
                .map(|s| {
                    let turn = s as f32 / SIDES as f32;
                    let out = side * (turn * TAU).cos() + up * (turn * TAU).sin();
                    self.point(at + out * radius, out, Vec2::new(i as f32, turn))
                })
                .collect();
            if let Some(before) = &before {
                self.join(&ring, before);
            }
            before = Some(ring);
        }
        self
    }

    /// A shape turned on a lathe, from pairs of radius and height going up the
    /// outside.
    pub fn turned(mut self, profile: &[Vec2]) -> Self {
        const SIDES: usize = 48;
        let mut before: Option<Vec<u32>> = None;
        for (i, &at) in profile.iter().enumerate() {
            let along = profile[(i + 1).min(profile.len() - 1)] - profile[i.saturating_sub(1)];
            let ring: Vec<u32> = (0..=SIDES)
                .map(|s| {
                    let (sin, cos) = (s as f32 / SIDES as f32 * TAU).sin_cos();
                    let round = |r: f32, y: f32| Vec3::new(r * cos, y, -r * sin);
                    self.point(
                        round(at.x, at.y),
                        round(along.y, -along.x),
                        Vec2::splat(0.5),
                    )
                })
                .collect();
            if let Some(before) = &before {
                self.join(before, &ring);
            }
            before = Some(ring);
        }
        self
    }

    /// Finishes the mesh.
    pub fn build(self) -> Mesh {
        // Nothing here uses a normal map, so any tangent that lies in the
        // surface will do.
        let tangents: Vec<[f32; 4]> = self
            .normals
            .iter()
            .map(|normal| normal.any_orthonormal_vector().extend(1.0).to_array())
            .collect();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// The points around a rounded rectangle, anticlockwise from above, each with
/// the way out from there. The first point is repeated at the end.
fn outline(size: Vec2, corner: f32) -> Vec<(Vec2, Vec2)> {
    const STEPS: usize = 6;
    let half = size / 2.0 - corner;
    let corners = [
        Vec2::new(half.x, -half.y),
        Vec2::new(-half.x, -half.y),
        Vec2::new(-half.x, half.y),
        Vec2::new(half.x, half.y),
    ];
    let mut points: Vec<(Vec2, Vec2)> = corners
        .iter()
        .enumerate()
        .flat_map(|(i, &centre)| {
            (0..=STEPS).map(move |step| {
                let turn = (i as f32 + step as f32 / STEPS as f32) * FRAC_PI_2;
                let out = Vec2::new(turn.cos(), -turn.sin());
                (centre + out * corner, out)
            })
        })
        .collect();
    points.push(points[0]);
    points
}

/// A smooth path through some points.
pub fn curve(through: &[Vec3]) -> Vec<Vec3> {
    const STEPS: usize = 14;
    let at = |i: isize| through[i.clamp(0, through.len() as isize - 1) as usize];
    let mut path: Vec<Vec3> = (0..through.len() as isize - 1)
        .flat_map(|i| {
            let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
            (0..STEPS).map(move |step| {
                let t = step as f32 / STEPS as f32;
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            })
        })
        .collect();
    path.extend(through.last());
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle must face the way its normals point, or it is invisible
    /// from the side meant to be seen.
    fn assert_faces_out(shape: Shape) {
        for corners in shape.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| shape.positions[corners[i] as usize]);
            let normal: Vec3 = corners.iter().map(|&i| shape.normals[i as usize]).sum();
            let facing = (b - a).cross(c - a);
            assert!(facing.length() < 1e-7 || facing.dot(normal) > 0.0);
        }
    }

    #[test]
    fn shapes_face_out() {
        let size = Vec2::new(1.0, 1.4);
        assert_faces_out(Shape::default().sheet(size, 0.05, 0.02));
        assert_faces_out(Shape::default().underside(size, 0.05, -0.02));
        assert_faces_out(Shape::default().band(size, 0.05, 0.03));
        assert_faces_out(Shape::default().arc(0.5, 1.0, -1.0, 2.0));
        assert_faces_out(
            Shape::default().tube(&curve(&[Vec3::ZERO, Vec3::X, Vec3::new(2., 1., 1.)]), 0.1),
        );
        assert_faces_out(Shape::default().turned(&[
            Vec2::new(1., 0.),
            Vec2::new(1., 1.),
            Vec2::new(0.8, 1.),
            Vec2::new(0.8, 0.2),
        ]));
    }
}
