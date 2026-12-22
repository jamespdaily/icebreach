//! The places a run goes through: a flooded avenue between towers, with
//! something standing at the far end.

use std::f32::consts::TAU;

use glam::{Vec3, Vec3Swizzles, vec3};

use crate::shape::{capsule, cuboid, ellipsoid, from_middle, mirrored, random, ring, turned};

/// How far down the avenue the landmark stands.
pub const LANDMARK_Z: f32 = 175.0;

/// What stands at the end of the avenue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landmark {
    /// A blank slab: ice nobody has turned up yet.
    Gate,
    /// Karunā, something grown.
    Lotus,
    /// Brân 1.0, a robed colossus.
    Gatekeeper,
    /// Palisade, a wall of slabs.
    Wall,
    /// Whitespace, a ring with nothing in it.
    Arch,
    /// Diviner, a ring around a lens.
    Eye,
    /// The server itself.
    Vault,
}

/// A place, and how it is lit.
#[derive(Debug)]
pub struct Place {
    pub name: &'static str,
    pub landmark: Landmark,
    pub sun: Vec3,
    pub haze_low: Vec3,
    pub haze_high: Vec3,
    pub glow: Vec3,
    pub glow_wide: f32,
    pub glow_tight: f32,
    pub sunlight: Vec3,
    pub skylight: Vec3,
    pub towers: Vec3,
    pub stone: Vec3,
    pub ground: Vec3,
    pub windows: Vec3,
    /// The share of windows that are dark.
    pub windows_dark: f32,
    pub density: f32,
    pub shafts: f32,
    /// Height of each subroutine's light, first at the top.
    pub bars: &'static [f32],
    /// Half the width of those lights, and how far forward they stand.
    pub bar_size: (f32, f32),
}

pub const PLACES: [Place; 7] = [
    Place {
        name: "gate",
        landmark: Landmark::Gate,
        sun: vec3(20.0, 230.0, 430.0),
        haze_low: vec3(0.36, 0.29, 0.25),
        haze_high: vec3(0.15, 0.135, 0.145),
        glow: vec3(0.95, 0.75, 0.55),
        glow_wide: 0.32,
        glow_tight: 0.38,
        sunlight: vec3(2.4, 2.0, 1.6),
        skylight: vec3(0.48, 0.44, 0.44),
        towers: vec3(0.21, 0.19, 0.18),
        stone: vec3(0.12, 0.11, 0.11),
        ground: vec3(0.17, 0.155, 0.15),
        windows: vec3(0.7, 0.55, 0.35),
        windows_dark: 0.993,
        density: 0.0046,
        shafts: 0.27,
        bars: &[],
        bar_size: (0.0, 0.0),
    },
    Place {
        name: "lotus",
        landmark: Landmark::Lotus,
        sun: vec3(40.0, 150.0, 420.0),
        haze_low: vec3(0.20, 0.30, 0.22),
        haze_high: vec3(0.07, 0.13, 0.12),
        glow: vec3(0.95, 0.72, 0.62),
        glow_wide: 0.30,
        glow_tight: 0.42,
        sunlight: vec3(2.3, 2.0, 1.6),
        skylight: vec3(0.30, 0.46, 0.38),
        towers: vec3(0.12, 0.18, 0.14),
        stone: vec3(0.24, 0.115, 0.12),
        ground: vec3(0.10, 0.13, 0.11),
        windows: vec3(0.9, 0.75, 0.45),
        windows_dark: 0.994,
        density: 0.0050,
        shafts: 0.26,
        bars: &[43.0, 33.0],
        bar_size: (8.5, -15.2),
    },
    Place {
        name: "gatekeeper",
        landmark: Landmark::Gatekeeper,
        sun: vec3(-70.0, 250.0, 430.0),
        haze_low: vec3(0.33, 0.40, 0.44),
        haze_high: vec3(0.17, 0.23, 0.29),
        glow: vec3(0.72, 0.86, 0.95),
        glow_wide: 0.34,
        glow_tight: 0.40,
        sunlight: vec3(2.0, 2.4, 2.7),
        skylight: vec3(0.42, 0.52, 0.60),
        towers: vec3(0.30, 0.33, 0.35),
        stone: vec3(0.085, 0.10, 0.115),
        ground: vec3(0.24, 0.26, 0.27),
        windows: vec3(0.55, 0.8, 0.95),
        windows_dark: 0.9995,
        density: 0.0044,
        shafts: 0.24,
        bars: &[47.0, 38.0, 29.0],
        bar_size: (10.0, -12.0),
    },
    Place {
        name: "wall",
        landmark: Landmark::Wall,
        sun: vec3(-40.0, 210.0, 430.0),
        haze_low: vec3(0.24, 0.35, 0.31),
        haze_high: vec3(0.10, 0.17, 0.17),
        glow: vec3(0.78, 0.92, 0.80),
        glow_wide: 0.32,
        glow_tight: 0.42,
        sunlight: vec3(2.2, 2.4, 2.0),
        skylight: vec3(0.38, 0.52, 0.46),
        towers: vec3(0.18, 0.23, 0.21),
        stone: vec3(0.13, 0.15, 0.14),
        ground: vec3(0.15, 0.18, 0.17),
        windows: vec3(0.75, 0.9, 0.7),
        windows_dark: 0.993,
        density: 0.0047,
        shafts: 0.26,
        bars: &[38.0],
        bar_size: (11.0, -8.6),
    },
    Place {
        name: "arch",
        landmark: Landmark::Arch,
        sun: vec3(0.0, 190.0, 430.0),
        haze_low: vec3(0.46, 0.40, 0.42),
        haze_high: vec3(0.24, 0.21, 0.25),
        glow: vec3(1.0, 0.88, 0.88),
        glow_wide: 0.32,
        glow_tight: 0.42,
        sunlight: vec3(2.6, 2.3, 2.3),
        skylight: vec3(0.62, 0.56, 0.60),
        towers: vec3(0.33, 0.30, 0.31),
        stone: vec3(0.20, 0.18, 0.19),
        ground: vec3(0.27, 0.25, 0.26),
        windows: vec3(1.0, 0.85, 0.8),
        windows_dark: 0.996,
        density: 0.0049,
        shafts: 0.26,
        bars: &[43.0, 34.0],
        bar_size: (10.0, -7.0),
    },
    Place {
        name: "eye",
        landmark: Landmark::Eye,
        sun: vec3(30.0, 160.0, 420.0),
        haze_low: vec3(0.33, 0.17, 0.16),
        haze_high: vec3(0.11, 0.07, 0.09),
        glow: vec3(1.0, 0.60, 0.48),
        glow_wide: 0.32,
        glow_tight: 0.42,
        sunlight: vec3(2.7, 1.7, 1.3),
        skylight: vec3(0.44, 0.33, 0.34),
        towers: vec3(0.17, 0.12, 0.12),
        stone: vec3(0.10, 0.12, 0.10),
        ground: vec3(0.13, 0.10, 0.10),
        windows: vec3(1.0, 0.5, 0.4),
        windows_dark: 0.99,
        density: 0.0046,
        shafts: 0.26,
        bars: &[38.5],
        bar_size: (11.0, -9.5),
    },
    Place {
        name: "vault",
        landmark: Landmark::Vault,
        sun: vec3(0.0, 78.0, 430.0),
        haze_low: vec3(0.42, 0.23, 0.15),
        haze_high: vec3(0.14, 0.085, 0.10),
        glow: vec3(1.0, 0.62, 0.34),
        glow_wide: 0.42,
        glow_tight: 0.55,
        sunlight: vec3(2.9, 1.9, 1.15),
        skylight: vec3(0.50, 0.36, 0.34),
        towers: vec3(0.20, 0.155, 0.14),
        stone: vec3(0.11, 0.085, 0.085),
        ground: vec3(0.15, 0.12, 0.115),
        windows: vec3(1.0, 0.65, 0.3),
        windows_dark: 0.975,
        density: 0.0040,
        shafts: 0.34,
        bars: &[],
        bar_size: (0.0, 0.0),
    },
];

/// What a surface is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Water,
    Tower,
    Stone,
    Causeway,
    /// The light of this subroutine.
    Bar(usize),
    Door,
}

/// The nearest surface so far.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub distance: f32,
    pub material: Material,
}

impl Surface {
    fn add(&mut self, distance: f32, material: Material) {
        if distance < self.distance {
            *self = Self { distance, material };
        }
    }
}

impl Place {
    /// The nearest surface to `p`.
    pub fn nearest(&self, p: Vec3) -> Surface {
        let mut surface = Surface {
            distance: p.y + 5.0,
            material: Material::Water,
        };
        surface.add(causeway(p), Material::Causeway);
        surface.add(self.nearest_towers(p), Material::Tower);
        let q = p - vec3(0.0, 0.0, LANDMARK_Z);
        let bounds = cuboid(q - vec3(0.0, 55.0, 2.0), vec3(56.0, 72.0, 26.0), 1.0);
        if bounds > 6.0 {
            surface.add(bounds, Material::Stone);
        } else {
            self.add_landmark(q, &mut surface);
        }
        surface
    }

    fn nearest_towers(&self, p: Vec3) -> f32 {
        // No tower comes closer to the middle than this.
        let clear = 48.0 - p.x.abs();
        if clear > 6.0 {
            return clear;
        }
        let lotus = self.landmark == Landmark::Lotus;
        let steel = self.landmark == Landmark::Gatekeeper;
        let cell = (p.z / 46.0).floor();
        let side = if p.x < 0.0 { -1.0 } else { 1.0 };
        let mut nearest = f32::MAX;
        for id in [cell - 1.0, cell, cell + 1.0] {
            if id < 0.0 {
                continue;
            }
            let vary = |a: f32, b: f32| random(id * a + side * b, 0.0);
            let (r, r2, r3) = (vary(3.1, 7.3), vary(5.7, 1.9), vary(9.1, -4.4));
            let (height, width, x) = if steel {
                (210.0, 20.0, 56.0)
            } else if lotus {
                (70.0 + r * 110.0, 15.0 + r2 * 9.0, 56.0 + r3 * 16.0)
            } else {
                (90.0 + r * 190.0, 16.0 + r2 * 16.0, 52.0 + r3 * 16.0)
            };
            let (x, z) = (x + width, (id + 0.5) * 46.0);
            let q = vec3(p.x.abs() - x, p.y - height + 8.0, p.z - z);
            let tower = if steel {
                let fins = ((p.z * 1.366).sin().abs() - 0.55).max(0.0) * 1.7;
                let seam = if from_middle(p.y / 26.0) > 0.475 {
                    0.9
                } else {
                    0.0
                };
                cuboid(q, vec3(width, height, 18.0), 0.3) * 0.8 + fins + seam
            } else if lotus {
                let around = q.xz().length();
                let up = (q.y / height).clamp(-1.0, 1.0);
                let ridges = 0.7 * (q.z.atan2(q.x) * 14.0).cos();
                let radius = width * (1.02 - 0.34 * (up * 0.5 + 0.5).powi(3)) + ridges;
                (around - radius).max((q.y - height).min(q.y - height + around * 0.7)) * 0.7
            } else {
                let ribs = ((p.z * 0.35).sin().abs() - 0.72).max(0.0) * 4.0;
                let seam = if from_middle(p.y / 21.0) > 0.46 {
                    1.0
                } else {
                    0.0
                };
                cuboid(q, vec3(width, height, 17.0 + r * 5.0), 0.6) * 0.8 + ribs + seam
            };
            let behind = vec3(p.x.abs() - x - 34.0, p.y - height * 1.35, p.z - z - 9.0);
            let behind = if lotus {
                (behind.xz().length() - 17.0).max(p.y - height * 1.9)
            } else {
                cuboid(behind, vec3(18.0, height * 1.35, 14.0), 0.6)
            };
            nearest = nearest.min(tower).min(behind);
        }
        nearest
    }

    fn add_landmark(&self, q: Vec3, surface: &mut Surface) {
        let p = mirrored(q);
        let mut stone = match self.landmark {
            Landmark::Gate => gate(p),
            Landmark::Lotus => lotus(p),
            Landmark::Gatekeeper => gatekeeper(p, q),
            Landmark::Wall => wall(p, q),
            Landmark::Arch => ringed(p, q, false),
            Landmark::Eye => ringed(p, q, true),
            Landmark::Vault => vault(p, q),
        };
        let doorway = cuboid(p - vec3(0.0, 6.0, -6.0), vec3(5.5, 13.0, 24.0), 0.4);
        stone = stone.max(-doorway);
        surface.add(stone, Material::Stone);
        let door = cuboid(p - vec3(0.0, 6.0, 9.0), vec3(5.5, 13.0, 0.4), 0.1);
        surface.add(door, Material::Door);
        let (half_width, z) = self.bar_size;
        for (index, &y) in self.bars.iter().enumerate() {
            let bar = cuboid(p - vec3(0.0, y, z), vec3(half_width, 0.85, 0.6), 0.2);
            surface.add(bar, Material::Bar(index));
        }
    }
}

fn causeway(p: Vec3) -> f32 {
    let deck = cuboid(p - vec3(0.0, -1.2, 90.0), vec3(5.0, 1.2, 130.0), 0.3);
    let along = (p.z / 9.0 - (p.z / 9.0).floor() - 0.5) * 9.0;
    let post = cuboid(
        vec3(p.x.abs() - 4.7, p.y - 0.5, along),
        vec3(0.18, 0.75, 0.18),
        0.05,
    );
    deck.min(post)
}

/// A slab with a stepped edge and nothing written on it.
fn gate(p: Vec3) -> f32 {
    let slab = cuboid(p - vec3(0.0, 40.0, 2.0), vec3(27.0, 50.0, 10.0), 0.8);
    let face = cuboid(p - vec3(0.0, 36.0, -8.0), vec3(15.0, 34.0, 3.5), 0.6);
    let fin = cuboid(p - vec3(32.0, 28.0, 3.0), vec3(3.0, 42.0, 7.0), 0.5);
    let wing = cuboid(p - vec3(41.0, 14.0, 5.0), vec3(5.0, 26.0, 6.0), 0.5);
    slab.min(face).min(fin).min(wing)
}

/// Slabs driven into the water side by side, none quite level.
fn wall(p: Vec3, q: Vec3) -> f32 {
    let mut d = cuboid(p - vec3(0.0, 24.0, 3.0), vec3(46.0, 34.0, 5.0), 0.5);
    for slab in -4..=4i8 {
        let f = f32::from(slab);
        let top = 72.0 - f.abs() * 6.0 + random(f, 2.0) * 13.0;
        let forward = random(f, 8.0) * 3.4;
        let r = q - vec3(f * 10.4, top * 0.5 - 8.0, -forward);
        d = d.min(cuboid(
            r,
            vec3(4.8, top * 0.5 + 8.0, 5.0 + random(f, 5.0) * 2.0),
            0.5,
        ));
    }
    let lintel = cuboid(p - vec3(0.0, 38.0, -5.5), vec3(16.0, 6.0, 3.0), 0.5);
    d.min(lintel)
}

/// A great ring over the causeway, with or without a lens in the middle.
fn ringed(p: Vec3, q: Vec3, lens: bool) -> f32 {
    let centre = q - vec3(0.0, 40.0, 0.0);
    let around = centre.truncate().length();
    let band = |inner: f32, outer: f32, depth: f32| {
        (around - outer)
            .max(inner - around)
            .max(centre.z.abs() - depth)
    };
    let mut d = band(29.0, 37.0, 6.0).min(band(38.5, 41.0, 3.0));
    let foot = cuboid(p - vec3(30.0, 4.0, 1.0), vec3(8.0, 18.0, 8.0), 0.5);
    let sill = cuboid(p - vec3(0.0, 8.0, 1.0), vec3(27.0, 13.0, 5.0), 0.5);
    d = d.min(foot).min(sill);
    if lens {
        d = d.min(ellipsoid(centre, vec3(21.0, 13.0, 8.5)) * 0.8);
        let part = TAU / 24.0;
        let nearest = (centre.y.atan2(centre.x) / part).round() * part;
        let out = vec3(nearest.cos(), nearest.sin(), 0.0);
        d.min(capsule(centre, out * 20.0, out * 30.0, 0.5))
    } else {
        let bar = cuboid(p - vec3(0.0, 38.5, -2.0), vec3(29.0, 9.5, 3.4), 0.5);
        d.min(bar)
    }
}

/// Petals around a mouth.
fn lotus(p: Vec3) -> f32 {
    const PETALS: [(f32, f32, f32, f32); 5] = [
        (0.0, 54.0, 13.0, 6.0),
        (0.27, 51.0, 11.5, 3.0),
        (0.55, 45.0, 10.5, 0.0),
        (0.86, 38.0, 9.5, -3.0),
        (1.17, 30.0, 8.5, -6.0),
    ];
    let petal = |&(lean, height, width, z): &(f32, f32, f32, f32)| {
        let r = turned(p - vec3(0.0, 2.0, z), lean);
        let up = r.y / height;
        let rib = ((r.x * 1.5).cos() * 0.5 + 0.5).powi(4) * 0.35;
        let bow = (up - 0.9).powi(2) * 5.0;
        let width = width * (1.0 - 0.25 * (up - 1.0).clamp(-1.0, 1.0));
        ellipsoid(r - vec3(0.0, height, bow), vec3(width, height, 2.4)) * 0.6 - rib
    };
    let petals = PETALS.iter().map(petal).fold(f32::MAX, f32::min);
    let heart = ellipsoid(p - vec3(0.0, 26.0, -6.0), vec3(17.0, 34.0, 8.0)) * 0.7;
    let base = cuboid(p - vec3(0.0, 1.0, 0.0), vec3(20.0, 5.0, 12.0), 3.0);
    petals.min(heart).min(base)
}

/// A robed figure with a helm like an axe head.
fn gatekeeper(p: Vec3, q: Vec3) -> f32 {
    let up = (p.y / 62.0).clamp(0.0, 1.0);
    let step = if from_middle(p.y / 7.0) > 0.44 {
        -0.9
    } else {
        0.0
    };
    let robe = vec3(25.0 - 11.0 * up + step, 34.0, 11.0 - 3.0 * up);
    let pleats = ((p.x * 0.62).sin() * 0.5).max(0.0) * (1.0 - up) * 0.5;
    let mut d = cuboid(p - vec3(0.0, 28.0, 2.0), robe, 1.2) * 0.75 + pleats;
    d = d.min(cuboid(
        p - vec3(0.0, 38.0, -9.0),
        vec3(13.5, 17.0, 3.0),
        1.0,
    ));
    for plate in 0..5u8 {
        let f = f32::from(plate);
        let r = p - vec3(17.0 + f * 4.3, 64.0 - f * 4.2, 1.0 + f * 1.3);
        let r = turned(r, 0.13 + f * 0.05) - vec3(0.0, -17.0 - f * 2.5, 0.0);
        d = d.min(cuboid(r, vec3(3.1, 19.0 + f * 2.5, 5.5), 0.8) * 0.9);
    }
    d = d.min(cuboid(p - vec3(0.0, 63.0, 0.0), vec3(21.0, 3.2, 7.0), 1.5));
    d = d.min(cuboid(p - vec3(0.0, 68.0, 0.0), vec3(4.0, 6.0, 4.0), 1.0));
    let from_eyes = q.y - 81.0;
    let taper = from_eyes.max(0.0) * 0.30 + (-from_eyes - 1.0).max(0.0) * 0.42;
    let helm = vec3(
        (6.4 - taper).max(0.5),
        16.0,
        (6.5 - from_eyes.abs() * 0.16).max(1.0),
    );
    let face = vec3(p.x, p.y - 81.0, p.z + 1.0 - p.x * 0.55);
    d = d.min(cuboid(face, helm, 0.5) * 0.72);
    let cheek = turned(p - vec3(6.8, 82.0, 1.0), 0.30) - vec3(0.0, 4.0, 0.0);
    d = d.min(cuboid(cheek, vec3(0.9, 15.0, 3.2), 0.3) * 0.8);
    let blade = turned(p - vec3(10.4, 79.0, 3.0), 0.30) - vec3(0.0, 2.0, 0.0);
    d.min(cuboid(blade, vec3(0.7, 11.0, 3.4), 0.3) * 0.8)
}

/// A tall split monolith inside a broken ring.
fn vault(p: Vec3, q: Vec3) -> f32 {
    let slab = cuboid(p - vec3(9.6, 42.0, 0.0), vec3(8.6, 52.0, 8.0), 0.6);
    let shoulder = cuboid(p - vec3(23.0, 26.0, 3.0), vec3(4.6, 34.0, 8.0), 0.5);
    let step = cuboid(p - vec3(0.0, 0.0, -2.0), vec3(24.0, 6.0, 12.0), 0.5);
    let lintel = cuboid(p - vec3(0.0, 24.0, -5.0), vec3(12.0, 4.5, 5.0), 0.5);
    let centre = q - vec3(0.0, 62.0, 13.0);
    let halo = ring(centre, 37.0, 1.1).min(ring(centre, 42.5, 0.5));
    let part = TAU / 36.0;
    let nearest = (centre.y.atan2(centre.x) / part).round() * part;
    let out = vec3(nearest.cos(), nearest.sin(), 0.0);
    let tick = capsule(centre, out * 37.0, out * 42.5, 0.35);
    let mast = capsule(p, vec3(9.6, 92.0, 0.0), vec3(9.6, 112.0, 0.0), 0.4);
    [slab, shoulder, step, lintel, halo, tick, mast]
        .into_iter()
        .fold(f32::MAX, f32::min)
}
