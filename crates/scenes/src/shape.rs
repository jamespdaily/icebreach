//! Signed distances: how far a point is from the surface of a shape.

use glam::{Vec2, Vec3, vec2, vec3};

pub fn cuboid(p: Vec3, half: Vec3, rounding: f32) -> f32 {
    let q = p.abs() - half + rounding;
    q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - rounding
}

pub fn capsule(p: Vec3, a: Vec3, b: Vec3, radius: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let along = (pa.dot(ba) / ba.length_squared()).clamp(0.0, 1.0);
    (pa - ba * along).length() - radius
}

/// Close enough to an ellipsoid for marching if scaled down a little.
pub fn ellipsoid(p: Vec3, radii: Vec3) -> f32 {
    let scaled = p / radii;
    let k = scaled.length();
    k * (k - 1.0) / (scaled / radii).length().max(1e-4)
}

/// A ring facing the viewer.
pub fn ring(p: Vec3, radius: f32, thickness: f32) -> f32 {
    vec2(p.truncate().length() - radius, p.z).length() - thickness
}

/// Turns `p` about the z axis.
pub fn turned(p: Vec3, angle: f32) -> Vec3 {
    Vec2::from_angle(angle).rotate(p.truncate()).extend(p.z)
}

/// The same shape on both sides of the middle.
pub fn mirrored(p: Vec3) -> Vec3 {
    vec3(p.x.abs(), p.y, p.z)
}

pub fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far `x` is from the middle of its unit cell, from 0 to 0.5.
pub fn from_middle(x: f32) -> f32 {
    ((x - x.floor()) - 0.5).abs()
}

pub fn random(x: f32, y: f32) -> f32 {
    let s = (x * 127.1 + y * 311.7 + 11.7).sin() * 43_758.547;
    s - s.floor()
}

pub fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - i), ease(y - j));
    let row = |j: f32| random(i, j) * (1.0 - u) + random(i + 1.0, j) * u;
    row(j) * (1.0 - v) + row(j + 1.0) * v
}
