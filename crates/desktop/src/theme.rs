//! What each side's faction makes the game look like. The colours that mean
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

/// The Runner's half of the screen.
#[derive(PartialEq)]
pub struct RunnerLook {
    /// Runs and the end of the turn.
    pub accent: LinearRgba,
    /// The middle of the light that travels along a run.
    pub hot: LinearRgba,
    pub clicks: LinearRgba,
    /// The place behind their cards.
    pub scene: &'static str,
}

/// The Corp's half of the screen.
#[derive(PartialEq)]
pub struct CorpLook {
    /// The light their servers stand in, and their numbers.
    pub accent: LinearRgba,
    /// The place behind their cards.
    pub scene: &'static str,
}

/// Whoever has no faction: magenta and violet.
///
/// Only the Anarchs' rooftops are painted so far, so every Runner is there.
const LONER: RunnerLook = RunnerLook {
    accent: rgb(1.0, 0.015, 0.30),
    hot: rgb(1.0, 0.45, 0.65),
    clicks: rgb(0.36, 0.08, 1.0),
    scene: "anarch",
};

/// Anarchs burn things down: rooftops under a burning sky.
static ANARCH: RunnerLook = RunnerLook {
    accent: rgb(1.0, 0.13, 0.015),
    hot: rgb(1.0, 0.62, 0.25),
    clicks: rgb(1.0, 0.36, 0.03),
    scene: "anarch",
};

/// Criminals come and go unseen: cold blue.
static CRIMINAL: RunnerLook = RunnerLook {
    accent: rgb(0.02, 0.30, 1.0),
    hot: rgb(0.45, 0.75, 1.0),
    clicks: rgb(0.03, 0.42, 1.0),
    ..LONER
};

/// Shapers build for the love of it: bright green light.
static SHAPER: RunnerLook = RunnerLook {
    accent: rgb(0.04, 0.80, 0.12),
    hot: rgb(0.60, 1.0, 0.55),
    clicks: rgb(0.08, 0.85, 0.16),
    ..LONER
};

/// A megacorp of no particular kind: cyan.
///
/// Only Weyland's city is painted so far, so every Corp is there.
const MEGACORP: CorpLook = CorpLook {
    accent: rgb(0.05, 0.75, 1.0),
    scene: "weyland",
};

/// Weyland builds things that last: a city, and the elevator that leaves it.
static WEYLAND: CorpLook = CorpLook {
    accent: rgb(0.10, 0.90, 0.58),
    scene: "weyland",
};

/// Haas-Bioroid makes people: violet light in a clean room.
static HAAS_BIOROID: CorpLook = CorpLook {
    accent: rgb(0.45, 0.20, 1.0),
    ..MEGACORP
};

/// Jinteki grows them: deep red.
static JINTEKI: CorpLook = CorpLook {
    accent: rgb(1.0, 0.07, 0.08),
    ..MEGACORP
};

/// NBN is always on the air: amber screens.
static NBN: CorpLook = CorpLook {
    accent: rgb(1.0, 0.55, 0.04),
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
            for scene in [runner.scene, corp.scene] {
                for file in crate::scene::files(scene) {
                    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
                    assert!(folder.join(&file).is_file(), "{file}");
                }
            }
        }
    }
}
