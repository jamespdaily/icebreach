//! Whose turn it is, told by the scene itself: the active side's place comes
//! alive, and the other side's goes quiet.

use bevy::prelude::*;
use icebreach_engine::Side;

use crate::game::Table;
use crate::table::ease;

/// How awake each side is and how dark a run makes it, from 0 to 1.
#[derive(Resource, Clone, Copy, Default, PartialEq)]
pub struct Turn {
    pub runner: f32,
    pub corp: f32,
    pub dark: f32,
}

impl Turn {
    pub fn of(self, side: Side) -> f32 {
        match side {
            Side::Runner => self.runner,
            Side::Corp => self.corp,
        }
    }

    /// Moves on towards whoever's turn it is, and into or out of a run.
    fn towards(self, yours: bool, running: bool, ease: f32) -> Self {
        let near = |now: f32, active: bool| {
            let to = f32::from(u8::from(active));
            let next = now + (to - now) * ease;
            if (to - next).abs() < 0.002 { to } else { next }
        };
        Self {
            runner: near(self.runner, yours),
            corp: near(self.corp, !yours),
            dark: near(self.dark, running),
        }
    }
}

/// Follows the turn. It is only touched while it changes.
pub fn pass(time: Res<Time>, table: Res<Table>, mut turn: ResMut<Turn>) {
    let running = table.scene.run.is_some();
    let next = turn.towards(table.scene.yours, running, ease(&time, 3.2));
    turn.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_side_whose_turn_it_is_stays_awake() {
        let after =
            |turn: Turn, yours| (0..300).fold(turn, |turn, _| turn.towards(yours, false, 0.05));
        let yours = after(Turn::default(), true);
        assert_eq!((yours.runner, yours.corp), (1.0, 0.0));
        let theirs = after(yours, false);
        assert_eq!((theirs.runner, theirs.corp), (0.0, 1.0));
    }
}
