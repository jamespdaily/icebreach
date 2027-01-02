//! What each side's faction makes the game look like. The colours that mean
//! something to the player, such as teal for "this can be clicked", are the
//! same whoever is playing.

use bevy::prelude::*;
use icebreach_engine::{Faction, Side, cards};
use icebreach_play::show::Name;

use crate::game::Table;
use crate::places::{self, Place};
use crate::settings::{Backgrounds, Settings};

const fn rgb(red: f32, green: f32, blue: f32) -> LinearRgba {
    LinearRgba::rgb(red, green, blue)
}

/// The looks of both sides in this game.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct Theme {
    /// The side the player sees the table from.
    pub you: Side,
    pub runner: &'static RunnerLook,
    pub corp: &'static CorpLook,
    /// What lies behind each side's cards.
    pub runner_place: &'static Place,
    pub corp_place: &'static Place,
}

/// The Runner's half of the screen.
#[derive(PartialEq)]
pub struct RunnerLook {
    /// Runs and the end of the turn.
    pub accent: LinearRgba,
    /// The middle of the light that travels along a run.
    pub hot: LinearRgba,
    pub clicks: LinearRgba,
    /// What bursts from an agenda they get. The last is for its points.
    sparks: [Color; 3],
    /// The place behind their cards.
    place: &'static Place,
}

/// The Corp's half of the screen.
#[derive(PartialEq)]
pub struct CorpLook {
    /// The light their servers stand in, and their numbers.
    pub accent: LinearRgba,
    /// What bursts from an agenda they get. The last is for its points.
    sparks: [Color; 3],
    /// The place behind their cards.
    place: &'static Place,
}

/// Whoever has no faction: magenta and violet.
///
/// They have no place of their own, so they are in the city.
static LONER: RunnerLook = RunnerLook {
    accent: rgb(1.0, 0.015, 0.30),
    hot: rgb(1.0, 0.45, 0.65),
    clicks: rgb(0.36, 0.08, 1.0),
    sparks: [
        Color::srgb(1.0, 0.18, 0.56),
        Color::srgb(0.64, 0.30, 1.0),
        Color::srgb(1.0, 0.80, 0.92),
    ],
    place: &places::RUNNER_CITY,
};

/// Anarchs burn things down: rooftops under a burning sky.
static ANARCH: RunnerLook = RunnerLook {
    accent: rgb(1.0, 0.13, 0.015),
    hot: rgb(1.0, 0.62, 0.25),
    clicks: rgb(1.0, 0.36, 0.03),
    sparks: [
        Color::srgb(1.0, 0.24, 0.55),
        Color::srgb(0.21, 0.89, 1.0),
        Color::srgb(1.0, 0.89, 0.24),
    ],
    place: &places::ANARCH,
};

/// Criminals come and go unseen: cold blue.
static CRIMINAL: RunnerLook = RunnerLook {
    accent: rgb(0.02, 0.30, 1.0),
    hot: rgb(0.45, 0.75, 1.0),
    clicks: rgb(0.03, 0.42, 1.0),
    sparks: [
        Color::srgb(0.18, 0.48, 1.0),
        Color::srgb(0.50, 0.36, 1.0),
        Color::srgb(0.72, 0.93, 1.0),
    ],
    place: &places::CRIMINAL,
};

/// Shapers build for the love of it: bright green light.
static SHAPER: RunnerLook = RunnerLook {
    accent: rgb(0.04, 0.80, 0.12),
    hot: rgb(0.60, 1.0, 0.55),
    clicks: rgb(0.08, 0.85, 0.16),
    sparks: [
        Color::srgb(0.16, 0.86, 0.36),
        Color::srgb(0.10, 0.80, 0.78),
        Color::srgb(0.86, 1.0, 0.40),
    ],
    place: &places::SHAPER,
};

/// A megacorp of no particular kind: cyan.
///
/// It has no place of its own, so it is in the city.
static MEGACORP: CorpLook = CorpLook {
    accent: rgb(0.05, 0.75, 1.0),
    sparks: [
        Color::srgb(0.16, 0.74, 1.0),
        Color::srgb(0.30, 0.45, 1.0),
        Color::srgb(0.90, 0.98, 1.0),
    ],
    place: &places::CORP_CITY,
};

/// Weyland builds things that last: a city, and the elevator that leaves it.
static WEYLAND: CorpLook = CorpLook {
    accent: rgb(0.10, 0.90, 0.58),
    sparks: [
        Color::srgb(0.16, 0.86, 0.62),
        Color::srgb(1.0, 0.68, 0.24),
        Color::srgb(0.88, 1.0, 0.94),
    ],
    place: &places::WEYLAND,
};

/// Haas-Bioroid makes people: violet light in a clean room.
static HAAS_BIOROID: CorpLook = CorpLook {
    accent: rgb(0.45, 0.20, 1.0),
    sparks: [
        Color::srgb(0.56, 0.45, 1.0),
        Color::srgb(0.52, 0.88, 1.0),
        Color::srgb(1.0, 1.0, 1.0),
    ],
    place: &places::HAAS_BIOROID,
};

/// Jinteki grows them: deep red.
static JINTEKI: CorpLook = CorpLook {
    accent: rgb(1.0, 0.07, 0.08),
    sparks: [
        Color::srgb(1.0, 0.20, 0.24),
        Color::srgb(1.0, 0.56, 0.66),
        Color::srgb(1.0, 0.92, 0.88),
    ],
    place: &places::JINTEKI,
};

/// NBN is always on the air: amber screens.
static NBN: CorpLook = CorpLook {
    accent: rgb(1.0, 0.55, 0.04),
    sparks: [
        Color::srgb(1.0, 0.66, 0.10),
        Color::srgb(1.0, 0.36, 0.60),
        Color::srgb(1.0, 0.96, 0.72),
    ],
    place: &places::NBN,
};

impl Theme {
    pub fn new(table: &Table, backgrounds: Backgrounds) -> Self {
        let runner = runner(table.scene.identity);
        let corp = corp(table.scene.board.identity);
        let (runner_place, corp_place) = match backgrounds {
            Backgrounds::Factions => (runner.place, corp.place),
            Backgrounds::City => (&places::RUNNER_CITY, &places::CORP_CITY),
        };
        Self {
            you: table.you(),
            runner,
            corp,
            runner_place,
            corp_place,
        }
    }

    /// The colour of the player's keys.
    pub fn accent(&self) -> LinearRgba {
        self.accent_of(self.you)
    }

    pub fn accent_of(&self, side: Side) -> LinearRgba {
        match side {
            Side::Runner => self.runner.accent,
            Side::Corp => self.corp.accent,
        }
    }

    /// The colours that burst from an agenda this side gets.
    pub fn sparks_of(&self, side: Side) -> [Color; 3] {
        match side {
            Side::Runner => self.runner.sparks,
            Side::Corp => self.corp.sparks,
        }
    }

    /// The colour of the player's clicks, and of what they can pick.
    pub fn clicks(&self) -> LinearRgba {
        match self.you {
            Side::Runner => self.runner.clicks,
            Side::Corp => self.corp.accent,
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

/// The colour of an identity's faction.
pub fn accent(identity: Name) -> LinearRgba {
    match cards::find(identity).map(|def| def.side) {
        Some(Side::Runner) => runner(identity).accent,
        _ => corp(identity).accent,
    }
}

fn faction(card: Name) -> Option<Faction> {
    cards::find(card).map(|def| def.faction)
}

/// The colour of a faction, or of cards that belong to none.
pub fn colour_of(faction: Faction) -> LinearRgba {
    match faction {
        Faction::Anarch => ANARCH.accent,
        Faction::Criminal => CRIMINAL.accent,
        Faction::Shaper => SHAPER.accent,
        Faction::HaasBioroid => HAAS_BIOROID.accent,
        Faction::Jinteki => JINTEKI.accent,
        Faction::Nbn => NBN.accent,
        Faction::WeylandConsortium => WEYLAND.accent,
        Faction::NeutralRunner | Faction::NeutralCorp => rgb(0.58, 0.66, 0.79),
    }
}

/// Changes the look when other people sit down to play, or when the player asks
/// for other backgrounds. The last places stay until the next have loaded, so
/// that nothing goes dark in between.
pub fn choose(
    table: Res<Table>,
    settings: Res<Settings>,
    assets: Res<AssetServer>,
    mut theme: ResMut<Theme>,
    mut coming: Local<Vec<Handle<Image>>>,
) {
    let next = Theme::new(&table, settings.backgrounds);
    if next == *theme {
        coming.clear();
        return;
    }
    let files = [next.corp_place, next.runner_place].map(Place::files);
    *coming = files
        .into_iter()
        .flatten()
        .map(|file| assets.load(file))
        .collect();
    let waiting = |picture: &Handle<Image>| {
        let state = assets.load_state(picture);
        !state.is_loaded() && !state.is_failed()
    };
    if !coming.iter().any(waiting) {
        *theme = next;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use icebreach_play::{Level, Matchup};

    use super::*;

    #[test]
    fn the_look_follows_who_is_playing_and_its_pictures_exist() {
        let theme = |table: &Table| Theme::new(table, Backgrounds::Factions);
        let anarch = theme(&Table::new(
            Side::Runner,
            Matchup::ANARCH_AGAINST_WEYLAND.players(),
            Level::Hard,
            1,
        ));
        assert!(anarch.runner == &ANARCH && anarch.corp == &WEYLAND);
        let starter = theme(&Table::new(
            Side::Runner,
            Matchup::STARTER.players(),
            Level::Hard,
            1,
        ));
        assert!(starter.runner == &LONER && starter.corp == &MEGACORP);
        let tables =
            Matchup::ALL.map(|matchup| Table::new(Side::Runner, matchup.players(), Level::Hard, 1));
        let all = tables.each_ref().map(|table| {
            let faction = faction(table.scene.board.identity);
            (faction, theme(table))
        });
        for (one, a) in &all {
            for (other, b) in &all {
                let alike = a.corp.accent == b.corp.accent;
                assert_eq!(a.corp_place == b.corp_place, alike);
                assert_eq!(alike, one == other, "{one:?} and {other:?}");
            }
        }
        for (_, theme) in all {
            for place in [theme.runner_place, theme.corp_place] {
                for file in place.files() {
                    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
                    assert!(folder.join(&file).is_file(), "{file}");
                }
            }
        }
    }

    #[test]
    fn the_city_is_the_same_whoever_is_playing() {
        for matchup in Matchup::ALL {
            let theme = Theme::new(
                &Table::new(Side::Runner, matchup.players(), Level::Hard, 1),
                Backgrounds::City,
            );
            assert!(theme.runner_place == &places::RUNNER_CITY);
            assert!(theme.corp_place == &places::CORP_CITY);
        }
    }
}
