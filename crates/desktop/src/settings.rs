//! What the player can change about the game, and remembering it.

use std::path::PathBuf;

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::{Lesson, Level};

use crate::check::Check;
use crate::choices::picked_by;
use crate::game::{Go, Pick, Screen, Table};
use crate::hud::{INK, LIME, Letters, PANEL, SOFT, Size, corner_key, key_bar, light};
use crate::lesson::Learned;
use crate::menu::Picked;
use crate::saves::write_whole;
use crate::sound::{Loudness, Volumes};
use crate::table::TEAL;

/// Which pictures lie behind the cards.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub enum Backgrounds {
    #[default]
    Factions,
    City,
}

impl Backgrounds {
    const ALL: [Self; 2] = [Self::Factions, Self::City];

    /// What it is called in the file and on the command line.
    const fn word(self) -> &'static str {
        match self {
            Self::Factions => "factions",
            Self::City => "city",
        }
    }

    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|set| set.word() == word)
    }

    const fn says(self) -> (&'static str, &'static str) {
        match self {
            Self::Factions => ("Factions", "Every faction has a place of its own"),
            Self::City => ("City", "The same skyline and rooftops for everyone"),
        }
    }
}

/// When the player is asked what to use while the other side is playing.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub enum Stops {
    #[default]
    Useful,
    Every,
}

impl Stops {
    const ALL: [Self; 2] = [Self::Useful, Self::Every];

    const fn word(self) -> &'static str {
        match self {
            Self::Useful => "useful",
            Self::Every => "every",
        }
    }

    const fn says(self) -> (&'static str, &'static str) {
        match self {
            Self::Useful => (
                "Stop when it matters",
                "Where you may well want to do something",
            ),
            Self::Every => ("Stop every time", "Wherever you could do anything at all"),
        }
    }
}

/// Tells the game when to stop. It may have just begun, or been picked up again.
pub fn heed(stops: Res<Stops>, mut table: ResMut<Table>) {
    // A lesson only stops where there is something to learn.
    let every = *stops == Stops::Every && table.lesson.is_none();
    table.bypass_change_detection().stop_at_every_window(every);
}

/// Everything about the player that is kept on this computer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Remembered {
    pub backgrounds: Backgrounds,
    pub stops: Stops,
    pub volumes: Volumes,
    pub picked: Picked,
    pub learned: Learned,
}

impl Remembered {
    /// What the player chose last time.
    pub fn last() -> Self {
        let text = folder().and_then(|folder| std::fs::read_to_string(folder.join(FILE)).ok());
        text.map_or_else(Self::default, |text| Self::read(&text))
    }

    fn read(text: &str) -> Self {
        let value = |wanted: &str| {
            let mut values = text.lines().filter_map(|line| line.split_once('='));
            let value = values.find(|(name, _)| name.trim() == wanted);
            value.map(|(_, value)| value.trim())
        };
        let usual = Self::default();
        let backgrounds = value("backgrounds").and_then(Backgrounds::named);
        let mut stops = Stops::ALL.into_iter();
        let stops = stops.find(|stops| value("stops") == Some(stops.word()));
        let loudness = |name| value(name).and_then(Loudness::named).unwrap_or_default();
        let decks = value("decks").and_then(Picked::named);
        Self {
            backgrounds: backgrounds.unwrap_or(usual.backgrounds),
            stops: stops.unwrap_or(usual.stops),
            volumes: Volumes {
                effects: loudness("effects"),
                background: loudness("background"),
            },
            picked: Picked {
                surprise: value("surprise") == Some("yes"),
                level: value("level").and_then(Level::named).unwrap_or_default(),
                you: match value("side") {
                    Some("corp") => Side::Corp,
                    _ => Side::Runner,
                },
                ..decks.unwrap_or(usual.picked)
            },
            learned: Learned::new(
                value("lessons").map_or_else(Vec::new, |words| {
                    let words = words.split(',').map(str::trim);
                    words.filter_map(Lesson::named).collect()
                }),
                value("played") == Some("yes"),
            ),
        }
    }

    fn written(self) -> String {
        format!(
            "backgrounds = {}\nstops = {}\neffects = {}\nbackground = {}\ndecks = {}\nside = {}\nsurprise = {}\nlevel = {}\nlessons = {}\nplayed = {}\n",
            self.backgrounds.word(),
            self.stops.word(),
            self.volumes.effects.word(),
            self.volumes.background.word(),
            self.picked,
            match self.picked.you {
                Side::Corp => "corp",
                Side::Runner => "runner",
            },
            if self.picked.surprise { "yes" } else { "no" },
            self.picked.level.word(),
            self.learned.words(),
            if self.learned.played { "yes" } else { "no" },
        )
    }

    fn remember(self) -> std::io::Result<()> {
        let Some(folder) = folder() else {
            return Ok(());
        };
        write_whole(&folder.join(FILE), &self.written())
    }
}

/// The file with the settings.
const FILE: &str = "settings.txt";

/// Where everything of the player's is kept on this computer.
pub fn folder() -> Option<PathBuf> {
    let folder = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let base = folder("APPDATA")
        .or_else(|| folder("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(folder("HOME")?).join(".config")))?;
    Some(base.join("icebreach"))
}

/// Whether the list of settings is open.
#[derive(Resource, Default)]
pub struct Open(pub bool);

#[derive(Component)]
pub struct Drawn;

/// The button in the corner, and the list under it.
pub fn draw(
    mut commands: Commands,
    open: Res<Open>,
    backgrounds: Res<Backgrounds>,
    stops: Res<Stops>,
    volumes: Res<Volumes>,
    table: Res<Table>,
    letters: Res<Letters>,
    old: Query<Entity, With<Drawn>>,
    mut drawn_on: Local<Option<Screen>>,
) {
    let moved = drawn_on.replace(table.on) != Some(table.on);
    let chosen = backgrounds.is_changed() || stops.is_changed() || volumes.is_changed();
    if !open.is_changed() && !chosen && !moved {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let playing = table.on == Screen::Game;
    if playing {
        button(&mut commands, if open.0 { LIME } else { INK });
    }
    if !open.0 {
        return;
    }
    let l = &*letters;
    // Under its button, or beside the line that opened it at home.
    let (left, right, top) = if playing {
        (auto(), px(18), 74)
    } else {
        (px(640), auto(), 470)
    };
    commands
        .spawn((
            Drawn,
            Node {
                position_type: PositionType::Absolute,
                left,
                right,
                top: px(top),
                width: px(440),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(22), px(18)),
                row_gap: px(8),
                border: UiRect::left(px(4)),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(0.97)),
            BorderColor::all(light(TEAL)),
            GlobalZIndex(12),
        ))
        .with_children(|panel| {
            panel.spawn(l.text("Backgrounds", Size::Figure, INK));
            for set in Backgrounds::ALL {
                choice(panel, l, set.says(), set == *backgrounds).observe(
                    move |_: On<PointerClick>, mut now: ResMut<Backgrounds>| {
                        now.set_if_neq(set);
                    },
                );
            }
            panel.spawn(l.text("On the other side\u{2019}s turn", Size::Figure, INK));
            for set in Stops::ALL {
                choice(panel, l, set.says(), set == *stops).observe(
                    move |_: On<PointerClick>, mut now: ResMut<Stops>| {
                        now.set_if_neq(set);
                    },
                );
            }
            panel.spawn(l.text("Sound", Size::Figure, INK));
            loudness(panel, l, "Effects", volumes.effects, |now| &mut now.effects);
            loudness(panel, l, "Background", volumes.background, |now| {
                &mut now.background
            });
            if playing {
                panel.spawn((
                    Node {
                        height: px(8),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                let mut home = panel.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::axes(px(14), px(9)),
                        border: UiRect::left(px(4)),
                        ..default()
                    },
                    BorderColor::all(light(TEAL)),
                ));
                home.with_children(|line| {
                    line.spawn(l.text("Home", Size::Words, INK));
                    let about = if table.lesson.is_some() {
                        "You can take this lesson again"
                    } else {
                        "This game waits for you there"
                    };
                    line.spawn(l.text(about, Size::Small, SOFT));
                });
                picked_by(&mut home, Pick::Go(Go::Home));
            }
        });
}

/// One of several things of which one is chosen.
fn choice<'a>(
    panel: &'a mut ChildSpawnerCommands,
    l: &Letters,
    (name, detail): (&str, &str),
    chosen: bool,
) -> EntityCommands<'a> {
    let colour = if chosen { LIME } else { SOFT };
    let mut line = panel.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(14), px(9)),
            border: UiRect::left(px(4)),
            ..default()
        },
        BorderColor::all(colour.with_alpha(if chosen { 1.0 } else { 0.25 })),
        BackgroundColor(Color::WHITE.with_alpha(if chosen { 0.08 } else { 0.0 })),
    ));
    line.with_children(|line| {
        line.spawn(l.text(name, Size::Words, if chosen { LIME } else { INK }));
        line.spawn(l.text(detail, Size::Small, SOFT));
    });
    line
}

/// How loud one of the two is, on a line of its own.
fn loudness(
    panel: &mut ChildSpawnerCommands,
    l: &Letters,
    name: &str,
    chosen: Loudness,
    which: fn(&mut Volumes) -> &mut Loudness,
) {
    let line = Node {
        align_items: AlignItems::Center,
        padding: UiRect::left(px(18)),
        ..default()
    };
    panel.spawn(line).with_children(|line| {
        line.spawn((
            Node {
                flex_grow: 1.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child(l.text(name, Size::Words, INK));
        for loud in Loudness::ALL {
            let on = loud == chosen;
            line.spawn((
                Node {
                    padding: UiRect::axes(px(9), px(7)),
                    border: UiRect::bottom(px(3)),
                    ..default()
                },
                BorderColor::all(if on { LIME } else { SOFT.with_alpha(0.25) }),
                BackgroundColor(Color::WHITE.with_alpha(if on { 0.08 } else { 0.0 })),
            ))
            .with_child(l.text(loud.says(), Size::Small, if on { LIME } else { SOFT }))
            .observe(move |_: On<PointerClick>, mut now: ResMut<Volumes>| {
                if *which(now.bypass_change_detection()) != loud {
                    *which(&mut now) = loud;
                }
            });
        }
    });
}

/// Opens and closes the settings during a game.
fn button(commands: &mut Commands, colour: Color) {
    commands
        .spawn(corner_key(Drawn, 18.0, PANEL.with_alpha(0.62)))
        .with_children(|button| {
            for _ in 0..3 {
                button.spawn(key_bar(22.0, colour));
            }
        })
        .observe(|_: On<PointerClick>, mut open: ResMut<Open>| open.0 = !open.0);
}

/// Writes down what the player chose. A script leaves their own choices alone.
pub fn keep(
    backgrounds: Res<Backgrounds>,
    stops: Res<Stops>,
    volumes: Res<Volumes>,
    picked: Res<Picked>,
    learned: Res<Learned>,
    check: Res<Check>,
) {
    let new = backgrounds.is_changed() || stops.is_changed() || volumes.is_changed();
    let new = new || picked.is_changed() || learned.is_changed();
    if !new || backgrounds.is_added() || check.scripted() {
        return;
    }
    let chosen = Remembered {
        backgrounds: *backgrounds,
        stops: *stops,
        volumes: *volumes,
        picked: *picked,
        learned: *learned,
    };
    if let Err(error) = chosen.remember() {
        warn!("The settings could not be saved: {error}");
    }
}

#[cfg(test)]
mod tests {
    use icebreach_play::Matchup;

    use super::*;
    use crate::library::DeckId;

    #[test]
    fn choices_are_read_back_as_they_were_written() {
        for (backgrounds, stops) in Backgrounds::ALL.into_iter().zip(Stops::ALL) {
            let own = Picked {
                corp: DeckId::Own(12),
                runner: DeckId::Own(3),
                you: Side::Corp,
                surprise: true,
                level: Level::Easy,
            };
            for picked in [Matchup::STARTER.into(), Matchup::ALL[5].into(), own] {
                let chosen = Remembered {
                    backgrounds,
                    stops,
                    volumes: Volumes {
                        effects: Loudness::Off,
                        background: Loudness::High,
                    },
                    picked,
                    learned: Learned::new(vec![Lesson::FirstRun, Lesson::Danger], true),
                };
                assert_eq!(Remembered::read(&chosen.written()), chosen);
            }
        }
    }

    #[test]
    fn a_file_that_makes_no_sense_leaves_everything_as_usual() {
        for text in [
            "",
            "backgrounds",
            "backgrounds = beach",
            "decks = loup",
            "sound = city",
        ] {
            assert_eq!(Remembered::read(text), Remembered::default(), "{text:?}");
        }
    }
}
