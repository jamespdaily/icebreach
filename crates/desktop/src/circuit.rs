//! How the Runner's board reacts to the game. Traces light up around installed
//! cards, credits send waves through them, core damage burns parts out, and
//! searchlights look for a tagged Runner.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

use crate::game::{Happened, Table};
use crate::layout::{DIAL, Zone, places};
use crate::mesh::Shape;
use crate::table::{Furniture, StandIn, Unreflected, at};
use crate::theme::{CorpLook, RunnerLook, Theme};
use crate::turn::Turn;

const CARDS: usize = 24;
const WAVES: usize = 8;
const BEAMS: usize = 4;
/// Where core damage burns the board, in this order. They lie in the gaps
/// between where cards go.
const BURNS: [Vec2; 8] = [
    Vec2::new(-1.1, -1.25),
    Vec2::new(3.0, -0.6),
    Vec2::new(-3.6, -0.5),
    Vec2::new(3.1, -2.1),
    Vec2::new(-2.7, -1.6),
    Vec2::new(-0.2, -0.6),
    Vec2::new(-4.9, -2.2),
    Vec2::new(4.6, -1.9),
];
/// How far a wave travels in a second, and before it has died down.
const SPEED: f32 = 6.5;
const REACH: f32 = 12.0;

/// The numbers the shader draws from.
#[derive(Clone, Copy, Default, ShaderType)]
struct Numbers {
    accent: Vec4,
    searchlight: Vec4,
    part: Vec4,
    cards: [Vec4; CARDS],
    waves: [Vec4; WAVES],
    wave_colours: [Vec4; WAVES],
    burns: [Vec4; BURNS.len()],
    beams: [Vec4; BEAMS],
    time: Vec4,
}

/// A layer over the board that adds light and burns.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Circuit {
    #[uniform(0)]
    numbers: Numbers,
    #[texture(1)]
    #[sampler(2)]
    traces: Handle<Image>,
}

impl Material for Circuit {
    fn fragment_shader() -> ShaderRef {
        "shaders/circuit.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Lights the cards a searchlight passes over.
#[derive(Component)]
pub struct Searchlight(usize);

/// Lays the layer over the board.
pub fn lay(
    mut commands: Commands,
    theme: Res<Theme>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut circuits: ResMut<Assets<Circuit>>,
) {
    let Theme { runner, corp } = *theme;
    commands.spawn((
        Furniture,
        Unreflected,
        Mesh3d(
            meshes.add(
                Shape::default()
                    .sheet(Vec2::new(12.4, 2.5), 0.06, 0.0)
                    .build(),
            ),
        ),
        MeshMaterial3d(circuits.add(Circuit {
            numbers: still(runner, corp),
            traces: assets.load(format!("table/{}", runner.board_glow)),
        })),
        Transform::from_translation(at(0.0, -1.34, -0.045)),
    ));
    for number in 0..BEAMS {
        commands.spawn((
            Furniture,
            Searchlight(number),
            StandIn,
            SpotLight {
                color: Color::srgb(0.80, 0.90, 1.0),
                intensity: 0.0,
                range: 20.0,
                outer_angle: 0.075,
                inner_angle: 0.055,
                ..default()
            },
            Transform::from_translation(at(0.0, 4.0, 9.0)),
        ));
    }
}

/// The board with nothing going on.
fn still(runner: &RunnerLook, corp: &CorpLook) -> Numbers {
    Numbers {
        accent: runner.accent.to_vec4(),
        searchlight: LinearRgba::rgb(0.75, 0.9, 1.0)
            .mix(&corp.light, 0.25)
            .to_vec4(),
        // The same part of the picture as the board itself shows.
        part: Vec4::new(1.0, 0.56, 0.0, 0.40),
        ..default()
    }
}

/// An installed card, powering what is around it.
struct Powered {
    key: String,
    at: Vec2,
    power: f32,
    to: f32,
}

/// Light running through the traces.
struct Wave {
    from: Vec2,
    colour: LinearRgba,
    strength: f32,
    age: f32,
    /// Runs back to where it would have come from.
    inwards: bool,
}

/// What is happening on the board now.
#[derive(Default)]
pub struct Reactions {
    begun: bool,
    cards: Vec<Powered>,
    waves: Vec<Wave>,
    /// How far each part has burnt, and how much it still glows.
    burns: [(f32, f32); BURNS.len()],
    beams: [Vec3; BEAMS],
}

impl Reactions {
    /// Follows the cards in the rig. A new one sends out a wave.
    fn follow(&mut self, table: &Table, theme: &Theme) {
        for card in &mut self.cards {
            card.to = 0.0;
        }
        let rig = places(&table.scene, None)
            .into_iter()
            .filter(|place| place.zone == Zone::Rig);
        for place in rig {
            if let Some(card) = self.cards.iter_mut().find(|card| card.key == place.key) {
                card.at = place.at;
                card.to = 1.0;
                continue;
            }
            if self.begun {
                self.waves.push(Wave {
                    from: place.at,
                    colour: theme.runner.accent,
                    strength: 2.2,
                    age: 0.0,
                    inwards: false,
                });
            }
            self.cards.push(Powered {
                key: place.key,
                at: place.at,
                power: 0.0,
                to: 1.0,
            });
        }
        self.begun = true;
    }

    /// Sends a wave for what just happened, if it calls for one.
    fn answer(&mut self, kind: &str, amount: u32, theme: &Theme) {
        let (from, colour, strength, inwards) = match kind {
            "credits_spent" => (DIAL, theme.runner.accent, 0.8 + 0.15 * amount as f32, false),
            "turn" => (DIAL, theme.runner.accent, 2.4, false),
            "credits_gained" => (DIAL, theme.runner.accent, 0.8 + 0.15 * amount as f32, true),
            "damage" | "core_damage" => (
                Vec2::new(0.0, -3.4),
                LinearRgba::rgb(1.0, 0.0, 0.03),
                2.4,
                false,
            ),
            "purged" => (
                Vec2::new(0.0, 0.0),
                LinearRgba::rgb(0.7, 0.9, 1.0),
                2.4,
                false,
            ),
            _ => return,
        };
        if amount > 0 {
            self.waves.push(Wave {
                from,
                colour,
                strength: strength.min(2.4),
                age: 0.0,
                inwards,
            });
        }
    }

    /// Moves everything on by a moment.
    fn pass(&mut self, table: &Table, now: f32, step: f32) {
        let ease = |speed: f32| 1.0 - (-step * speed).exp();
        for card in &mut self.cards {
            card.power += (card.to - card.power) * ease(2.5);
        }
        self.cards.retain(|card| card.to > 0.0 || card.power > 0.01);
        for wave in &mut self.waves {
            wave.age += step;
        }
        self.waves.retain(|wave| wave.age * SPEED < REACH);
        let excess = self.waves.len().saturating_sub(WAVES);
        self.waves.drain(..excess);

        for (number, (size, heat)) in self.burns.iter_mut().enumerate() {
            let burnt = number < table.scene.core_damage as usize;
            if burnt && *size == 0.0 {
                *heat = 1.0;
            }
            let to = if burnt { 0.62 } else { 0.0 };
            *size += (to - *size) * ease(1.8);
            if !burnt && *size < 0.01 {
                *size = 0.0;
            }
            *heat *= (-step * 0.7).exp();
        }

        for (number, beam) in self.beams.iter_mut().enumerate() {
            let lit = number < table.scene.tags as usize;
            let to = if table.scene.yours {
                sweep(number, now)
            } else {
                // On its own turn the Corp knows where a tagged Runner is.
                let around = number as f32 * 1.7;
                RUNNER + Vec2::new(around.sin(), around.cos()) * 0.12 * number as f32
            };
            let spot = beam.truncate();
            let spot = spot + (to - spot) * ease(2.0);
            let power = beam.z + (f32::from(u8::from(lit)) - beam.z) * ease(3.0);
            *beam = spot.extend(power);
        }
    }

    fn numbers(&self, theme: &Theme, now: f32, turn: f32) -> Numbers {
        let mut numbers = still(theme.runner, theme.corp);
        numbers.time = Vec4::new(now, turn, 0.0, 0.0);
        for (to, card) in numbers.cards.iter_mut().zip(&self.cards) {
            *to = card.at.extend(card.power).extend(0.0);
        }
        let waves = numbers.waves.iter_mut().zip(&mut numbers.wave_colours);
        for ((to, colour), wave) in waves.zip(&self.waves) {
            let gone = wave.age * SPEED;
            let (radius, left) = if wave.inwards {
                (REACH - gone, (gone / 3.0).min(1.0))
            } else {
                (gone, 1.0 - gone / REACH)
            };
            *to = wave.from.extend(radius).extend(wave.strength * left);
            *colour = wave.colour.to_vec4();
        }
        for ((to, spot), &(size, heat)) in numbers.burns.iter_mut().zip(BURNS).zip(&self.burns) {
            *to = spot.extend(size).extend(heat);
        }
        for (to, beam) in numbers.beams.iter_mut().zip(self.beams) {
            *to = beam.extend(0.0);
        }
        numbers
    }
}

/// Where the Runner's identity lies.
const RUNNER: Vec2 = Vec2::new(5.35, -0.92);

/// Where a searchlight that has found nothing yet looks.
fn sweep(number: usize, now: f32) -> Vec2 {
    let own = number as f32 * 2.1;
    Vec2::new(
        5.0 * (now * 0.31 + own).sin(),
        -1.35 + 0.75 * (now * 0.47 + own * 1.7).cos(),
    )
}

/// Shows on the board what is going on in the game.
pub fn react(
    time: Res<Time>,
    table: Res<Table>,
    theme: Res<Theme>,
    turn: Res<Turn>,
    mut happened: MessageReader<Happened>,
    layer: Single<&MeshMaterial3d<Circuit>>,
    mut lights: Query<(&Searchlight, &mut SpotLight, &mut Transform)>,
    mut circuits: ResMut<Assets<Circuit>>,
    mut reactions: Local<Reactions>,
) {
    if table.is_changed() {
        reactions.follow(&table, &theme);
    }
    for Happened(beat) in happened.read() {
        let hurts = matches!(beat.kind, "damage" | "core_damage");
        if beat.runner || hurts {
            // The board starts up along with the turn, which has no amount.
            let amount = beat.amount.max(u32::from(beat.kind == "turn"));
            reactions.answer(beat.kind, amount, &theme);
        }
    }
    let now = time.elapsed_secs();
    reactions.pass(&table, now, time.delta_secs());
    if let Some(mut circuit) = circuits.get_mut(&layer.0) {
        circuit.numbers = reactions.numbers(&theme, now, turn.runner);
    }
    for (light, mut lamp, mut place) in &mut lights {
        let beam = reactions.beams[light.0];
        lamp.intensity = 1_400_000.0 * beam.z;
        *place = Transform::from_translation(at(beam.x * 0.6, 4.0, 9.0))
            .looking_at(at(beam.x, beam.y, 0.0), Vec3::Y);
    }
}

#[cfg(test)]
mod tests {
    use icebreach_play::Matchup;

    use super::*;

    fn after(table: &Table, seconds: f32) -> Reactions {
        let mut reactions = Reactions::default();
        for _ in 0..(seconds * 60.0) as usize {
            reactions.pass(table, 0.0, 1.0 / 60.0);
        }
        reactions
    }

    #[test]
    fn each_core_damage_burns_one_part_and_each_tag_lights_one_beam() {
        let mut table = Table::new(Matchup::ANARCH_AGAINST_WEYLAND, 1);
        table.scene.core_damage = 2;
        table.scene.tags = 1;
        let reactions = after(&table, 5.0);
        let burnt = reactions.burns.iter().filter(|burn| burn.0 > 0.5).count();
        let lit = reactions.beams.iter().filter(|beam| beam.z > 0.5).count();
        assert_eq!((burnt, lit), (2, 1));
    }

    #[test]
    fn waves_start_with_credits_and_die_down() {
        let table = Table::new(Matchup::ANARCH_AGAINST_WEYLAND, 1);
        let theme = Theme::new(&table);
        let mut reactions = Reactions::default();
        reactions.answer("credits_spent", 3, &theme);
        reactions.answer("drew", 1, &theme);
        assert_eq!(reactions.waves.len(), 1);
        for _ in 0..180 {
            reactions.pass(&table, 0.0, 1.0 / 60.0);
        }
        assert!(reactions.waves.is_empty());
    }
}
