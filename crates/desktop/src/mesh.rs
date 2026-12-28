//! Builds the flat meshes everything is made of.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6};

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

    /// A flat picture of which only this much is there, from the top.
    pub fn upper(mut self, size: Vec2, shown: f32) -> Self {
        let [a, b, c, d] = [(0.0, 0.0), (0.0, shown), (1.0, 0.0), (1.0, shown)].map(|(x, y)| {
            let at = Vec3::new((x - 0.5) * size.x, 0.0, (y - 0.5) * size.y);
            self.point(at, Vec3::Y, Vec2::new(x, y))
        });
        self.indices.extend([a, b, c, c, b, d]);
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

    /// The same band, broken into dashes about this long, with gaps between them.
    pub fn dashes(mut self, size: Vec2, corner: f32, width: f32, long: f32) -> Self {
        let points = outline(size, corner);
        let lengths = points.windows(2).map(|pair| pair[0].0.distance(pair[1].0));
        let all: f32 = lengths.clone().sum();
        // The point this far around.
        let along = |far: f32| {
            let mut left = far;
            for (pair, length) in points.windows(2).zip(lengths.clone()) {
                if left <= length {
                    let part = left / length.max(1e-6);
                    let out = pair[0].1.lerp(pair[1].1, part).normalize_or(pair[0].1);
                    return (pair[0].0.lerp(pair[1].0, part), out);
                }
                left -= length;
            }
            points[points.len() - 1]
        };
        const PARTS: usize = 4;
        let count = (all / (long * 1.7)).round().max(1.0);
        let every = all / count;
        for dash in 0..count as usize {
            let mut row = |grow: f32| -> Vec<u32> {
                (0..=PARTS)
                    .map(|part| {
                        let far = dash as f32 * every + long * part as f32 / PARTS as f32;
                        let (at, out) = along(far);
                        let at = at + out * grow;
                        self.point(Vec3::new(at.x, 0.0, at.y), Vec3::Y, Vec2::splat(0.5))
                    })
                    .collect()
            };
            let (inner, outer) = (row(0.0), row(width));
            self.join(&outer, &inner);
        }
        self
    }

    /// A crack through these points, this wide in its middle and with sharp ends.
    pub fn crack(mut self, points: &[(f32, f32)], width: f32) -> Self {
        let points: Vec<Vec2> = points.iter().map(|&at| at.into()).collect();
        let last = points.len() - 1;
        let mut row = |side: f32| -> Vec<u32> {
            points
                .iter()
                .enumerate()
                .map(|(i, &at)| {
                    let along = points[(i + 1).min(last)] - points[i.saturating_sub(1)];
                    let sharp = if i == 0 || i == last { 0.0 } else { 0.5 };
                    let at = at + along.normalize_or_zero().perp() * side * width * sharp;
                    self.point(Vec3::new(at.x, 0.0, at.y), Vec3::Y, Vec2::splat(0.5))
                })
                .collect()
        };
        let (left, right) = (row(-1.0), row(1.0));
        self.join(&right, &left);
        self
    }

    /// A hexagon standing on a corner, 1 from its middle to each. It shows the
    /// part of a picture around `middle`, `reach` to each corner.
    pub fn hexagon(mut self, middle: Vec2, reach: Vec2) -> Self {
        let centre = self.point(Vec3::ZERO, Vec3::Y, middle);
        let ring: Vec<u32> = six_corners()
            .map(|at| self.point(Vec3::new(at.x, 0.0, at.y), Vec3::Y, middle + at * reach))
            .collect();
        for pair in ring.windows(2) {
            self.indices.extend([centre, pair[0], pair[1]]);
        }
        self
    }

    /// A flat picture of which only the part around `middle` is there.
    pub fn window(mut self, size: Vec2, middle: Vec2, reach: Vec2) -> Self {
        let [a, b, c, d] = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
            .map(Vec2::from)
            .map(|way| {
                let at = way * size / 2.0;
                self.point(Vec3::new(at.x, 0.0, at.y), Vec3::Y, middle + way * reach)
            });
        self.indices.extend([a, b, c, c, b, d]);
        self
    }

    /// A flat band around that hexagon.
    pub fn hexagon_band(mut self, width: f32) -> Self {
        let mut row = |far: f32| -> Vec<u32> {
            six_corners()
                .map(|at| {
                    let uv = Vec2::splat(0.5) + at / 2.0;
                    self.point(Vec3::new(at.x * far, 0.0, at.y * far), Vec3::Y, uv)
                })
                .collect()
        };
        let (inner, outer) = (row(1.0), row(1.0 + width));
        self.join(&outer, &inner);
        self
    }

    /// Finishes the mesh.
    pub fn build(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// The corners of a hexagon standing on one, anticlockwise from above, with the
/// first repeated at the end.
fn six_corners() -> impl Iterator<Item = Vec2> {
    (0..=6).map(|i| {
        let (sin, cos) = (FRAC_PI_6 + FRAC_PI_3 * i as f32).sin_cos();
        Vec2::new(cos, -sin)
    })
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
        assert_faces_out(Shape::default().hexagon(Vec2::splat(0.5), Vec2::splat(0.5)));
        assert_faces_out(Shape::default().hexagon_band(0.1));
    }
}
