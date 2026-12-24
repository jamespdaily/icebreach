//! The places a game can be played in: one for each faction, and the cities
//! that stand for whoever has none.

use bevy::prelude::*;

/// Somewhere painted in four layers, from the farthest.
#[derive(PartialEq)]
pub struct Place {
    /// Where its pictures are, without their numbers.
    pub pictures: &'static str,
    /// How far each layer moves away from the pointer, in table units.
    pub slides: [Vec2; 4],
    /// How much the lights in each layer flicker.
    pub flicker: [f32; 4],
    pub weather: Weather,
}

/// What moves in the air there. The numbers are known to `air.wesl`.
#[derive(Clone, Copy, PartialEq)]
pub enum Weather {
    /// Lights in the sky, behind the buildings.
    Traffic = 0,
    Embers = 1,
    /// Embers, and smoke from the fires in the Anarchs' slums.
    Smoke = 2,
    Petals = 3,
    Rain = 4,
}

impl Place {
    /// Its pictures, from the farthest layer.
    pub fn files(&self) -> [String; 4] {
        std::array::from_fn(|number| {
            let kind = if number == 0 { "jpg" } else { "png" };
            format!("scene/{}-{number}.{kind}", self.pictures)
        })
    }
}

const fn sideways(by: [f32; 4]) -> [Vec2; 4] {
    let [a, b, c, d] = by;
    [
        Vec2::new(a, 0.0),
        Vec2::new(b, 0.0),
        Vec2::new(c, 0.0),
        Vec2::new(d, 0.0),
    ]
}

const DEEP: [Vec2; 4] = sideways([0.0, 0.04, 0.09, 0.16]);
/// Only the windows of the city in the distance flicker. Signs and glass would
/// look broken.
const FAR_WINDOWS: [f32; 4] = [0.0, 0.6, 0.0, 0.0];

pub static CORP_CITY: Place = Place {
    pictures: "city/weyland",
    slides: DEEP,
    flicker: [1.0; 4],
    weather: Weather::Traffic,
};

pub static RUNNER_CITY: Place = Place {
    pictures: "city/anarch",
    slides: DEEP,
    flicker: [1.0; 4],
    weather: Weather::Embers,
};

pub static WEYLAND: Place = Place {
    pictures: "factions/weyland",
    slides: DEEP,
    flicker: FAR_WINDOWS,
    weather: Weather::Traffic,
};

pub static HAAS_BIOROID: Place = Place {
    pictures: "factions/hb",
    slides: DEEP,
    flicker: [0.0; 4],
    weather: Weather::Traffic,
};

pub static JINTEKI: Place = Place {
    pictures: "factions/jinteki",
    slides: DEEP,
    flicker: [0.0; 4],
    weather: Weather::Petals,
};

pub static NBN: Place = Place {
    pictures: "factions/nbn",
    // The second layer is an eye, behind the windows of the towers in the third.
    // It follows the pointer.
    slides: [
        Vec2::ZERO,
        Vec2::new(-0.15, -0.045),
        Vec2::new(0.04, 0.0),
        Vec2::new(0.10, 0.0),
    ],
    flicker: [0.0; 4],
    weather: Weather::Traffic,
};

pub static ANARCH: Place = Place {
    pictures: "factions/anarch",
    slides: DEEP,
    flicker: FAR_WINDOWS,
    weather: Weather::Smoke,
};

pub static CRIMINAL: Place = Place {
    pictures: "factions/criminal",
    // Every layer brings its reflection along, so none can go far.
    slides: sideways([0.0, 0.02, 0.05, 0.05]),
    flicker: [0.0; 4],
    weather: Weather::Rain,
};

pub static SHAPER: Place = Place {
    pictures: "factions/shaper",
    slides: DEEP,
    flicker: FAR_WINDOWS,
    weather: Weather::Embers,
};
