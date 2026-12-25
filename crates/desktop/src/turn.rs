//! Whose turn it is, told by the scene itself: the active side's place comes
//! alive, and the other side's goes quiet.

use bevy::prelude::*;
use icebreach_engine::Side;

use crate::game::{Screen, Table};
use crate::table::ease;

/// How awake each side is and how dark a run makes it, from 0 to 1. A side that
/// has lost goes down to -1.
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

    /// Moves on towards which sides are awake, and into or out of a run.
    fn towards(self, runner: f32, corp: f32, dark: f32, ease: f32) -> Self {
        let near = |now: f32, to: f32| {
            let next = now + (to - now) * ease;
            if (to - next).abs() < 0.002 { to } else { next }
        };
        Self {
            runner: near(self.runner, runner),
            corp: near(self.corp, corp),
            dark: near(self.dark, dark),
        }
    }
}

/// Follows the turn. It is only touched while it changes.
pub fn pass(time: Res<Time>, table: Res<Table>, mut turn: ResMut<Turn>) {
    let running = f32::from(u8::from(table.scene.run.is_some()));
    let runner_won = table.won() == (table.you() == Side::Runner);
    let (runner, corp) = match (table.on, runner_won) {
        (Screen::Game, _) if table.scene.runners_turn => (1.0, 0.0),
        (Screen::Game, _) => (0.0, 1.0),
        (Screen::Result, true) => (1.0, -1.0),
        (Screen::Result, false) => (-1.0, 1.0),
        // Before a game, neither waits for the other.
        _ => (1.0, 1.0),
    };
    let next = turn.towards(runner, corp, running, ease(&time, 3.2));
    turn.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_side_whose_turn_it_is_stays_awake() {
        let after = |turn: Turn, yours| {
            let (runner, corp) = if yours { (1.0, 0.0) } else { (0.0, 1.0) };
            (0..300).fold(turn, |turn, _| turn.towards(runner, corp, 0.0, 0.05))
        };
        let yours = after(Turn::default(), true);
        assert_eq!((yours.runner, yours.corp), (1.0, 0.0));
        let theirs = after(yours, false);
        assert_eq!((theirs.runner, theirs.corp), (0.0, 1.0));
    }
}
