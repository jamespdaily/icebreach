//! What each side's faction makes the table look like. The colours that mean
//! something to the player, such as teal for "this can be clicked", are the
//! same whoever is playing.

use bevy::prelude::*;
use icebreach_play::show::Name;

use crate::game::Table;

const fn rgb(red: f32, green: f32, blue: f32) -> LinearRgba {
    LinearRgba::rgb(red, green, blue)
}

/// The looks of both sides in this game.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct Theme {
    pub runner: &'static RunnerLook,
    pub corp: &'static CorpLook,
}

/// The Runner's half of the table and the desk around it.
#[derive(PartialEq)]
pub struct RunnerLook {
    /// Runs, cables and the end of the turn.
    pub accent: LinearRgba,
    /// The middle of the light that travels along a run.
    pub hot: LinearRgba,
    pub clicks: LinearRgba,
    /// The light from their side of the room.
    pub light: LinearRgba,
    pub cable: LinearRgba,
    pub mug: LinearRgba,
    pub board: &'static str,
    pub board_glow: &'static str,
    /// The painted steel in front.
    pub front: &'static str,
    pub front_tint: Color,
    /// What is stuck on it.
    pub stickers: &'static [Sticker],
}

/// The Corp's half of the table.
#[derive(PartialEq)]
pub struct CorpLook {
    /// The edge of the glass, and their numbers.
    pub accent: LinearRgba,
    /// The light from their side of the room.
    pub light: LinearRgba,
    pub glass: LinearRgba,
    /// What is etched into the glass, and how it glows.
    pub etching: &'static str,
    pub etching_glow: LinearRgba,
    pub emblem: &'static str,
    pub emblem_glow: LinearRgba,
    /// The metal around the glass.
    pub trim: LinearRgba,
}

/// A picture stuck to the table.
#[derive(PartialEq)]
pub struct Sticker {
    pub picture: &'static str,
    pub at: Vec2,
    pub size: Vec2,
    pub turn: f32,
    /// How bright it is. What lies under the cards has to stay behind them.
    pub tint: f32,
}

const fn sticker(picture: &'static str, at: (f32, f32), size: (f32, f32), turn: f32) -> Sticker {
    Sticker {
        picture,
        at: Vec2::new(at.0, at.1),
        size: Vec2::new(size.0, size.1),
        turn,
        tint: 1.0,
    }
}

/// Paint sprayed straight onto the board.
const fn stencil(picture: &'static str, at: (f32, f32), size: f32) -> Sticker {
    Sticker {
        tint: 0.16,
        ..sticker(picture, at, (size, size), 0.0)
    }
}

/// Whoever has no faction: magenta and violet.
static LONER: RunnerLook = RunnerLook {
    accent: rgb(1.0, 0.015, 0.30),
    hot: rgb(1.0, 0.45, 0.65),
    clicks: rgb(0.36, 0.08, 1.0),
    light: rgb(1.0, 0.02, 0.30),
    cable: rgb(0.02, 0.35, 0.45),
    mug: rgb(0.62, 0.78, 0.02),
    board: "pcb.jpg",
    board_glow: "pcb-glow.jpg",
    front: "steel.jpg",
    front_tint: Color::srgb(0.62, 0.62, 0.72),
    stickers: &[
        sticker("s1.png", (-4.35, -2.98), (1.1, 0.352), -0.05),
        sticker("s5.png", (-5.5, -2.95), (0.46, 0.46), 0.2),
        sticker("s6.png", (-3.1, -2.78), (0.8, 0.224), 0.03),
    ],
};

/// Anarchs burn things down: scorched boards, spray paint and embers.
static ANARCH: RunnerLook = RunnerLook {
    accent: rgb(0.80, 0.085, 0.004),
    hot: rgb(1.0, 0.62, 0.25),
    clicks: rgb(1.0, 0.22, 0.012),
    light: rgb(1.0, 0.11, 0.01),
    cable: rgb(0.55, 0.05, 0.01),
    mug: rgb(0.05, 0.045, 0.045),
    board: "pcb-anarch.jpg",
    board_glow: "pcb-anarch-glow.jpg",
    front: "steel-anarch.jpg",
    front_tint: Color::srgb(0.85, 0.82, 0.82),
    stickers: &[
        stencil("stencil-anarch.png", (1.3, -1.32), 2.1),
        sticker("a1.png", (-4.55, -2.98), (1.15, 0.38), -0.06),
        sticker("a2.png", (-5.62, -2.93), (0.46, 0.46), 0.25),
        sticker("a3.png", (-3.35, -2.80), (0.78, 0.236), 0.05),
    ],
};

/// A megacorp of no particular kind: black glass and cyan.
static MEGACORP: CorpLook = CorpLook {
    accent: rgb(0.05, 0.75, 1.0),
    light: rgb(0.02, 0.45, 1.0),
    glass: rgb(0.004, 0.006, 0.012),
    etching: "hex.jpg",
    etching_glow: rgb(0.028, 0.41, 0.55),
    emblem: "emblem.jpg",
    emblem_glow: rgb(0.0032, 0.067, 0.099),
    trim: rgb(0.10, 0.11, 0.14),
};

/// Weyland builds things that last: launch rails, survey lines and brass.
static WEYLAND: CorpLook = CorpLook {
    accent: rgb(0.28, 0.72, 0.42),
    light: rgb(0.13, 0.50, 0.30),
    glass: rgb(0.010, 0.014, 0.013),
    etching: "rails.jpg",
    etching_glow: rgb(0.16, 0.30, 0.21),
    emblem: "emblem-weyland.jpg",
    emblem_glow: rgb(0.26, 0.26, 0.26),
    trim: rgb(0.30, 0.20, 0.07),
};

impl Theme {
    pub fn new(table: &Table) -> Self {
        Self {
            runner: runner(table.scene.identity),
            corp: corp(table.scene.board.identity),
        }
    }
}

fn runner(identity: Name) -> &'static RunnerLook {
    match identity {
        "rene_loup_arcemont_party_animal" => &ANARCH,
        _ => &LONER,
    }
}

fn corp(identity: Name) -> &'static CorpLook {
    match identity {
        "weyland_consortium_built_to_last" => &WEYLAND,
        _ => &MEGACORP,
    }
}

/// Changes the look when other people sit down to play.
pub fn choose(table: Res<Table>, mut theme: ResMut<Theme>) {
    theme.set_if_neq(Theme::new(&table));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use icebreach_play::Matchup;

    use super::*;

    #[test]
    fn the_look_follows_who_is_playing_and_its_pictures_exist() {
        let faction = Theme::new(&Table::new(Matchup::AnarchAgainstWeyland, 1));
        assert!(faction.runner == &ANARCH && faction.corp == &WEYLAND);
        let starter = Theme::new(&Table::new(Matchup::Starter, 1));
        assert!(starter.runner == &LONER && starter.corp == &MEGACORP);
        for Theme { runner, corp } in [faction, starter] {
            let stickers = runner.stickers.iter().map(|sticker| sticker.picture);
            let surfaces = [runner.board, runner.board_glow, runner.front];
            for picture in surfaces
                .into_iter()
                .chain([corp.etching, corp.emblem])
                .chain(stickers)
            {
                let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/table");
                assert!(folder.join(picture).is_file(), "{picture}");
            }
        }
    }
}
