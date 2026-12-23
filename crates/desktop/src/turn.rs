//! Whose turn it is, told by the table itself: the active side's half comes
//! alive, and the other side's goes quiet.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use icebreach_engine::Side;

use crate::depths::fade;
use crate::game::Table;
use crate::theme::Theme;

/// How awake each side of the table is, from 0 to 1.
#[derive(Resource, Clone, Copy, Default, PartialEq)]
pub struct Turn {
    pub runner: f32,
    pub corp: f32,
}

impl Turn {
    pub fn of(self, side: Side) -> f32 {
        match side {
            Side::Runner => self.runner,
            Side::Corp => self.corp,
        }
    }

    /// Moves on towards whoever's turn it is.
    fn towards(self, yours: bool, ease: f32) -> Self {
        let near = |now: f32, active: bool| {
            let to = f32::from(u8::from(active));
            let next = now + (to - now) * ease;
            if (to - next).abs() < 0.002 { to } else { next }
        };
        Self {
            runner: near(self.runner, yours),
            corp: near(self.corp, !yours),
        }
    }
}

/// Something of one side's that glows, and glows more on their turn.
#[derive(Component)]
pub struct Lit {
    pub side: Side,
    /// How it glows on the other side's turn, and on their own.
    pub rest: LinearRgba,
    pub awake: LinearRgba,
}

/// The part of the numbers both shaders here share.
#[derive(Clone, Copy, Default, ShaderType)]
pub struct Sides {
    runner: Vec4,
    corp: Vec4,
    /// How awake the Runner and the Corp are, and how dark a run makes it.
    power: Vec4,
}

/// Light that runs along what is etched into the Corp's glass.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Etched {
    #[uniform(0)]
    pub sides: Sides,
    /// The part of the etching this piece of glass shows: scale and offset.
    #[uniform(3)]
    pub part: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub etching: Handle<Image>,
}

impl Material for Etched {
    fn fragment_shader() -> ShaderRef {
        "shaders/etched.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// The city far below the table.
#[derive(Asset, AsBindGroup, Clone, Default, TypePath)]
pub struct City {
    #[uniform(0)]
    pub sides: Sides,
}

impl Material for City {
    fn fragment_shader() -> ShaderRef {
        "shaders/city.wesl".into()
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Follows the turn. It is only touched while it changes.
pub fn pass(time: Res<Time>, table: Res<Table>, mut turn: ResMut<Turn>) {
    let ease = 1.0 - (-time.delta_secs() * 3.2).exp();
    let next = turn.towards(table.scene.yours, ease);
    turn.set_if_neq(next);
}

/// Lights both halves of the table by whose turn it is.
pub fn wake(
    time: Res<Time>,
    turn: Res<Turn>,
    table: Res<Table>,
    theme: Res<Theme>,
    lit: Query<(&Lit, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut glass: ResMut<Assets<Etched>>,
    mut city: ResMut<Assets<City>>,
    mut dark: Local<f32>,
) {
    let ease = 1.0 - (-time.delta_secs() * 10.0).exp();
    for (lit, material) in &lit {
        let to = lit.rest + (lit.awake - lit.rest) * turn.of(lit.side);
        fade(&mut materials, material, to, ease);
    }
    let run = f32::from(u8::from(table.scene.run.is_some()));
    *dark += (run - *dark) * (1.0 - (-time.delta_secs() * 3.0).exp());
    let sides = Sides {
        runner: theme.runner.light.to_vec4(),
        corp: theme.corp.accent.to_vec4(),
        power: Vec4::new(turn.runner, turn.corp, *dark, 0.0),
    };
    for (_, glass) in glass.iter_mut() {
        glass.sides = sides;
    }
    for (_, city) in city.iter_mut() {
        city.sides = sides;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_side_whose_turn_it_is_stays_awake() {
        let after = |turn: Turn, yours| (0..300).fold(turn, |turn, _| turn.towards(yours, 0.05));
        let yours = after(Turn::default(), true);
        assert_eq!((yours.runner, yours.corp), (1.0, 0.0));
        let theirs = after(yours, false);
        assert_eq!((theirs.runner, theirs.corp), (0.0, 1.0));
    }
}
