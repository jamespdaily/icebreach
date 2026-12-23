//! What each side's faction makes the table look like. The colours that mean
//! something to the player, such as teal for "this can be clicked", are the
//! same whoever is playing.

use bevy::prelude::*;
use icebreach_engine::{Faction, cards};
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
    pub board: &'static str,
    pub board_glow: &'static str,
    /// The painted steel in front.
    pub front: &'static str,
    pub front_tint: Color,
    /// Their mark, painted on the board.
    pub mark: Option<&'static str>,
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

/// Whoever has no faction: magenta and violet.
const LONER: RunnerLook = RunnerLook {
    accent: rgb(1.0, 0.015, 0.30),
    hot: rgb(1.0, 0.45, 0.65),
    clicks: rgb(0.36, 0.08, 1.0),
    light: rgb(1.0, 0.02, 0.30),
    board: "pcb.jpg",
    board_glow: "pcb-glow.jpg",
    front: "steel.jpg",
    front_tint: Color::srgb(0.62, 0.62, 0.72),
    mark: None,
};

/// Anarchs burn things down: scorched boards, spray paint and embers.
static ANARCH: RunnerLook = RunnerLook {
    accent: rgb(0.80, 0.085, 0.004),
    hot: rgb(1.0, 0.62, 0.25),
    clicks: rgb(1.0, 0.22, 0.012),
    light: rgb(1.0, 0.11, 0.01),
    board: "pcb-anarch.jpg",
    board_glow: "pcb-anarch-glow.jpg",
    front: "steel-anarch.jpg",
    front_tint: Color::srgb(0.85, 0.82, 0.82),
    mark: Some("stencil-anarch.png"),
};

/// Criminals come and go unseen: cold blue on dark steel.
static CRIMINAL: RunnerLook = RunnerLook {
    accent: rgb(0.02, 0.30, 1.0),
    hot: rgb(0.45, 0.75, 1.0),
    clicks: rgb(0.03, 0.42, 1.0),
    light: rgb(0.02, 0.22, 1.0),
    front_tint: Color::srgb(0.52, 0.60, 0.78),
    ..LONER
};

/// Shapers build for the love of it: bright green light.
static SHAPER: RunnerLook = RunnerLook {
    accent: rgb(0.04, 0.80, 0.12),
    hot: rgb(0.60, 1.0, 0.55),
    clicks: rgb(0.08, 0.85, 0.16),
    light: rgb(0.03, 0.70, 0.12),
    front_tint: Color::srgb(0.58, 0.72, 0.60),
    ..LONER
};

/// A megacorp of no particular kind: black glass and cyan.
const MEGACORP: CorpLook = CorpLook {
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

/// Haas-Bioroid makes people: violet light in a clean room.
static HAAS_BIOROID: CorpLook = CorpLook {
    accent: rgb(0.45, 0.20, 1.0),
    light: rgb(0.30, 0.10, 1.0),
    glass: rgb(0.008, 0.005, 0.014),
    etching_glow: rgb(0.25, 0.12, 0.60),
    emblem_glow: rgb(0.045, 0.020, 0.110),
    ..MEGACORP
};

/// Jinteki grows them: deep red.
static JINTEKI: CorpLook = CorpLook {
    accent: rgb(1.0, 0.07, 0.08),
    light: rgb(1.0, 0.04, 0.05),
    glass: rgb(0.013, 0.004, 0.005),
    etching_glow: rgb(0.55, 0.045, 0.05),
    emblem_glow: rgb(0.105, 0.012, 0.014),
    ..MEGACORP
};

/// NBN is always on the air: amber screens.
static NBN: CorpLook = CorpLook {
    accent: rgb(1.0, 0.55, 0.04),
    light: rgb(1.0, 0.42, 0.03),
    glass: rgb(0.012, 0.009, 0.004),
    etching_glow: rgb(0.52, 0.29, 0.02),
    emblem_glow: rgb(0.100, 0.056, 0.005),
    ..MEGACORP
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
    match faction(identity) {
        Some(Faction::Anarch) => &ANARCH,
        Some(Faction::Criminal) => &CRIMINAL,
        Some(Faction::Shaper) => &SHAPER,
        _ => &LONER,
    }
}

fn corp(identity: Name) -> &'static CorpLook {
    match faction(identity) {
        Some(Faction::HaasBioroid) => &HAAS_BIOROID,
        Some(Faction::Jinteki) => &JINTEKI,
        Some(Faction::Nbn) => &NBN,
        Some(Faction::WeylandConsortium) => &WEYLAND,
        _ => &MEGACORP,
    }
}

fn faction(card: Name) -> Option<Faction> {
    cards::find(card).map(|def| def.faction)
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
        let anarch = Theme::new(&Table::new(Matchup::ANARCH_AGAINST_WEYLAND, 1));
        assert!(anarch.runner == &ANARCH && anarch.corp == &WEYLAND);
        let starter = Theme::new(&Table::new(Matchup::STARTER, 1));
        assert!(starter.runner == &LONER && starter.corp == &MEGACORP);
        let tables = Matchup::ALL.map(|matchup| Table::new(matchup, 1));
        let all = tables.each_ref().map(|table| {
            let faction = faction(table.scene.board.identity);
            (faction, Theme::new(table))
        });
        for (one, a) in &all {
            for (other, b) in &all {
                let alike = a.corp.accent == b.corp.accent;
                assert_eq!(alike, one == other, "{one:?} and {other:?}");
            }
        }
        for (_, Theme { runner, corp }) in all {
            let surfaces = [runner.board, runner.board_glow, runner.front];
            for picture in surfaces
                .into_iter()
                .chain([corp.etching, corp.emblem])
                .chain(runner.mark)
            {
                let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/table");
                assert!(folder.join(picture).is_file(), "{picture}");
            }
        }
    }
}
