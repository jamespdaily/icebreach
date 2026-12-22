//! Lighting, kept in parts so the page can turn each light on and off.

use std::ops::{Add, Mul};

use glam::{Vec3, vec3};

use crate::place::{LANDMARK_Z, Material, Place};
use crate::shape::{from_middle, noise, random, smoothstep};

const FAR: f32 = 900.0;

/// The light arriving along one ray.
#[derive(Clone, Copy, Debug, Default)]
pub struct Light {
    /// Sun, sky, windows and haze.
    pub base: Vec3,
    /// How much of each subroutine's light arrives.
    pub bars: Vec3,
    /// How much of the doorway's light arrives.
    pub door: f32,
    /// How much sun the air along the ray catches.
    pub shafts: f32,
    /// How far the ray went.
    pub distance: f32,
}

impl Add for Light {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self {
            base: self.base + other.base,
            bars: self.bars + other.bars,
            door: self.door + other.door,
            shafts: self.shafts + other.shafts,
            distance: self.distance.min(other.distance),
        }
    }
}

impl Mul<f32> for Light {
    type Output = Self;
    fn mul(self, by: f32) -> Self {
        Self {
            base: self.base * by,
            bars: self.bars * by,
            door: self.door * by,
            shafts: self.shafts * by,
            distance: self.distance,
        }
    }
}

impl Place {
    /// Follows a ray from the camera.
    pub fn light(&self, from: Vec3, along: Vec3) -> Light {
        let mut light = self.surface_light(from, along, true);
        self.add_bloom(&mut light, from, along);
        light
    }

    fn surface_light(&self, from: Vec3, along: Vec3, reflect: bool) -> Light {
        let haze = self.haze(along);
        let Some((distance, material)) = self.march(from, along, FAR, 240) else {
            return Light {
                base: haze,
                distance: FAR,
                ..Light::default()
            };
        };
        let p = from + along * distance;
        let mut light = match material {
            Material::Bar(index) => Light {
                bars: Vec3::AXES[index],
                ..Light::default()
            },
            Material::Door => Light {
                door: 1.0,
                ..Light::default()
            },
            _ => self.lit(p, material),
        };
        if reflect && matches!(material, Material::Water | Material::Causeway) {
            let water = material == Material::Water;
            let ripple = if water { 0.05 } else { 0.035 };
            let swell = noise(p.x * 0.5, p.z * 0.16) + 0.5 * noise(p.x * 1.7 + 3.0, p.z * 0.5);
            let cross = noise(p.x * 0.4 + 9.0, p.z * 0.3) - 0.5;
            let normal = vec3((swell - 0.75) * ripple, 1.0, cross * ripple * 1.6).normalize();
            let bounced = (along - normal * (2.0 * along.dot(normal))).normalize();
            let grazing = 0.12 + 0.88 * (1.0 + along.dot(normal)).max(0.0).powi(4);
            let wet = if water {
                0.9
            } else {
                0.35 * noise(p.x * 0.6, p.z * 0.25)
            };
            let share = grazing * wet;
            let above = p + vec3(0.0, 0.06, 0.0);
            let mirrored = self.surface_light(above, bounced, false);
            light = light * (1.0 - share) + mirrored * share;
        }
        let thinner = 1.0 - 0.35 * smoothstep(0.0, 220.0, p.y);
        let fog = 1.0 - (-(distance - 12.0).max(0.0) * self.density * thinner).exp();
        let lamp = matches!(material, Material::Bar(_) | Material::Door);
        let fog = if lamp { fog * 0.35 } else { fog };
        let mut light = light * (1.0 - fog);
        light.base += haze * fog;
        light.distance = distance;
        light
    }

    /// Light falling on a surface, from the sun, sky, subroutines and door.
    fn lit(&self, p: Vec3, material: Material) -> Light {
        let normal = self.normal(p);
        let to_sun = (self.sun - p).normalize();
        let sees_sun = self.march(p + normal * 0.2, to_sun, 400.0, 70).is_none();
        let open = |reach: f32| (self.nearest(p + normal * reach).distance / reach).clamp(0.0, 1.0);
        let open = open(3.0) * 0.6 + open(0.7) * 0.4;
        let albedo = match material {
            Material::Tower => self.towers,
            Material::Stone => self.stone,
            Material::Causeway => self.ground,
            _ => Vec3::splat(0.1),
        };
        let facing = normal.dot(to_sun);
        let direct = if sees_sun { facing.max(0.0) } else { 0.0 };
        let grime = 0.72
            + 0.5 * noise(p.x * 0.25 + p.z * 0.3, p.y * 0.06) * noise(p.x * 1.3 + p.z, p.y * 0.9);
        let mut base = albedo
            * grime
            * (self.sunlight * direct
                + self.skylight * (open * (0.55 + 0.45 * normal.y))
                + self.sunlight * (0.10 * (1.0 + facing) * open));
        if material == Material::Tower && normal.x.abs() > 0.5 {
            base += self.window(p);
        }
        // How brightly the stone answers, whatever the lamp's colour.
        let shade = albedo.element_sum() / 3.0;
        let mut bars = Vec3::ZERO;
        for (index, &y) in self.bars.iter().enumerate() {
            let v = vec3(p.x * 0.35, y - p.y, LANDMARK_Z - 15.0 - p.z);
            let facing = (normal.dot(v.normalize()) * 0.7 + 0.3).max(0.0);
            bars[index] = shade * 3.6 * facing / (v.length_squared() * 0.10 + 6.0);
        }
        let v = vec3(-p.x, 8.0 - p.y, LANDMARK_Z - 6.0 - p.z);
        let facing = (normal.dot(v.normalize()) * 0.8 + 0.2).max(0.0);
        Light {
            base,
            bars,
            door: shade * 16.0 * facing / (v.length_squared() * 0.10 + 4.0),
            ..Light::default()
        }
    }

    fn window(&self, p: Vec3) -> Vec3 {
        let (across, up) = (p.z * 0.55, p.y * 0.42);
        let lit = random(across.floor() + 7.0 * p.x.signum(), up.floor()) > self.windows_dark;
        let inside = from_middle(across).max(from_middle(up)) < 0.24;
        let far_enough = smoothstep(95.0, 170.0, p.z) > 0.4;
        if lit && inside && far_enough {
            self.windows
        } else {
            Vec3::ZERO
        }
    }

    /// Air too thick to see through, looking this way.
    fn haze(&self, along: Vec3) -> Vec3 {
        let toward_sun = self.toward_sun(along);
        let up = (along.y.max(0.0) * 1.6).clamp(0.0, 1.0);
        self.haze_low.lerp(self.haze_high, up)
            + self.glow
                * (self.glow_wide * toward_sun.powi(18) + self.glow_tight * toward_sun.powi(90))
    }

    fn toward_sun(&self, along: Vec3) -> f32 {
        along
            .dot((self.sun - vec3(0.0, 6.0, 0.0)).normalize())
            .max(0.0)
    }

    /// Adds the sun the air catches along the ray.
    pub fn add_shafts(&self, light: &mut Light, from: Vec3, along: Vec3, jitter: f32) {
        const STEPS: u8 = 26;
        let reach = light.distance.min(420.0);
        let lit = (0..STEPS)
            .filter(|&step| {
                let t = (f32::from(step) + jitter) / f32::from(STEPS) * reach;
                let p = from + along * t;
                self.march(p, (self.sun - p).normalize(), 380.0, 34)
                    .is_none()
            })
            .count();
        let lit = f32::from(u8::try_from(lit).unwrap_or(STEPS)) / f32::from(STEPS);
        let lit = lit * (1.0 - (-reach * 0.006).exp());
        light.base *= 0.80 + 0.25 * lit;
        light.shafts = lit * (0.03 + self.shafts * self.toward_sun(along).powi(6));
    }

    /// Glare around the lamps, wherever they are not hidden.
    fn add_bloom(&self, light: &mut Light, from: Vec3, along: Vec3) {
        if along.z <= 0.0 {
            return;
        }
        let glare = |y: f32, z: f32, half_width: f32| {
            let t = (LANDMARK_Z + z - from.z) / along.z;
            let p = from + along * t;
            let across = (p.x.abs() - half_width).max(0.0);
            let square = across * across + (p.y - y).powi(2);
            if t < light.distance + 20.0 {
                0.030 / (1.0 + square * 0.05)
            } else {
                0.0
            }
        };
        let door = 3.0 * glare(8.0, -8.0, 3.0);
        let mut bars = Vec3::ZERO;
        for (index, &y) in self.bars.iter().enumerate() {
            bars[index] = glare(y, self.bar_size.1 - 1.0, self.bar_size.0 - 0.5);
        }
        light.door += door;
        light.bars += bars;
    }

    fn march(&self, from: Vec3, along: Vec3, far: f32, steps: u16) -> Option<(f32, Material)> {
        let mut t = 0.05;
        for _ in 0..steps {
            let surface = self.nearest(from + along * t);
            if surface.distance < 0.0008 * t + 0.002 {
                return Some((t, surface.material));
            }
            t += surface.distance * 0.9;
            if t > far {
                break;
            }
        }
        None
    }

    fn normal(&self, p: Vec3) -> Vec3 {
        let slope = |axis: Vec3| {
            self.nearest(p + axis * 0.03).distance - self.nearest(p - axis * 0.03).distance
        };
        vec3(slope(Vec3::X), slope(Vec3::Y), slope(Vec3::Z)).normalize()
    }
}
