//! What the player can change about the game, and remembering it.

use std::path::PathBuf;

use bevy::ecs::component::Mutable;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, WindowMode};
use icebreach_engine::Side;
use icebreach_play::{Lesson, Level};

use crate::check::Check;
use crate::choices::picked_by;
use crate::game::{Go, Pick, Playback, Screen, Table};
use crate::hud::{INK, LIME, Letters, PANEL, SOFT, Size, corner_key, key_bar, light, side_by_side};
use crate::lesson::Learned;
use crate::menu::Picked;
use crate::saves::write_whole;
use crate::sound::{Loudness, Volumes};
use crate::table::TEAL;

/// Something the player can have one way or another.
pub trait Choice: Copy + PartialEq + Send + Sync + 'static {
    /// Every way, in the order they are shown.
    const ALL: &'static [Self];

    /// What it is called in the file and on the command line.
    fn word(self) -> &'static str;

    /// What the player reads.
    fn says(self) -> &'static str;

    fn named(word: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|way| way.word() == word)
    }
}

/// Which pictures lie behind the cards: a place of its own for every faction, or
/// the same skyline and rooftops for everyone.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub enum Backgrounds {
    #[default]
    Factions,
    City,
}

impl Choice for Backgrounds {
    const ALL: &'static [Self] = &[Self::Factions, Self::City];

    fn word(self) -> &'static str {
        match self {
            Self::Factions => "factions",
            Self::City => "city",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Factions => "Factions",
            Self::City => "City",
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

impl Choice for Stops {
    const ALL: &'static [Self] = &[Self::Useful, Self::Every];

    fn word(self) -> &'static str {
        match self {
            Self::Useful => "useful",
            Self::Every => "every",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Useful => "When it matters",
            Self::Every => "Every time",
        }
    }
}

/// How fast everything that happens is shown.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub enum Speed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl Speed {
    const fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.65,
            Self::Normal => 1.0,
            Self::Fast => 1.7,
        }
    }
}

impl Choice for Speed {
    const ALL: &'static [Self] = &[Self::Slow, Self::Normal, Self::Fast];

    fn word(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Normal => "normal",
            Self::Fast => "fast",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Slow => "Slow",
            Self::Normal => "Normal",
            Self::Fast => "Fast",
        }
    }
}

/// How much big moments flicker and shake.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub enum Flashing {
    #[default]
    Full,
    Less,
}

impl Choice for Flashing {
    const ALL: &'static [Self] = &[Self::Full, Self::Less];

    fn word(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Less => "less",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Less => "Less",
        }
    }
}

/// Whether the game has the whole screen.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub enum View {
    #[default]
    Window,
    Full,
}

impl View {
    pub const fn mode(self) -> WindowMode {
        match self {
            Self::Window => WindowMode::Windowed,
            Self::Full => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        }
    }

    pub const fn other(self) -> Self {
        match self {
            Self::Window => Self::Full,
            Self::Full => Self::Window,
        }
    }
}

impl Choice for View {
    const ALL: &'static [Self] = &[Self::Window, Self::Full];

    fn word(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Full => "full",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Window => "Window",
            Self::Full => "Full screen",
        }
    }
}

/// Lets time pass as fast as the player likes while something is played out.
pub fn pace(speed: Res<Speed>, playback: Res<Playback>, mut time: ResMut<Time<Virtual>>) {
    let factor = if playback.busy() { speed.factor() } else { 1.0 };
    if time.relative_speed() != factor {
        time.set_relative_speed(factor);
    }
}

pub fn fill_screen(view: Res<View>, mut window: Single<&mut Window>) {
    if view.is_changed() && window.mode != view.mode() {
        window.mode = view.mode();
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
    pub speed: Speed,
    pub flashing: Flashing,
    pub view: View,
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
        fn choice<T: Choice + Default>(word: Option<&str>) -> T {
            word.and_then(T::named).unwrap_or_default()
        }
        let decks = value("decks").and_then(Picked::named);
        Self {
            backgrounds: choice(value("backgrounds")),
            stops: choice(value("stops")),
            speed: choice(value("speed")),
            flashing: choice(value("flashing")),
            view: choice(value("view")),
            volumes: Volumes {
                effects: choice(value("effects")),
                background: choice(value("background")),
            },
            picked: Picked {
                surprise: value("surprise") == Some("yes"),
                level: value("level").and_then(Level::named).unwrap_or_default(),
                you: match value("side") {
                    Some("corp") => Side::Corp,
                    _ => Side::Runner,
                },
                ..decks.unwrap_or_default()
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
            "backgrounds = {}\nstops = {}\nspeed = {}\nflashing = {}\nview = {}\neffects = {}\nbackground = {}\ndecks = {}\nside = {}\nsurprise = {}\nlevel = {}\nlessons = {}\nplayed = {}\n",
            self.backgrounds.word(),
            self.stops.word(),
            self.speed.word(),
            self.flashing.word(),
            self.view.word(),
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

impl Plugin for Remembered {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.backgrounds)
            .insert_resource(self.stops)
            .insert_resource(self.speed)
            .insert_resource(self.flashing)
            .insert_resource(self.view)
            .insert_resource(self.volumes)
            .insert_resource(self.picked)
            .insert_resource(self.learned);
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

/// Everything the player can change in the list of settings.
#[derive(SystemParam)]
pub struct Chosen<'w> {
    backgrounds: Res<'w, Backgrounds>,
    stops: Res<'w, Stops>,
    speed: Res<'w, Speed>,
    flashing: Res<'w, Flashing>,
    view: Res<'w, View>,
    volumes: Res<'w, Volumes>,
}

impl Chosen<'_> {
    fn is_changed(&self) -> bool {
        self.backgrounds.is_changed()
            || self.stops.is_changed()
            || self.speed.is_changed()
            || self.flashing.is_changed()
            || self.view.is_changed()
            || self.volumes.is_changed()
    }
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
    chosen: Chosen,
    table: Res<Table>,
    letters: Res<Letters>,
    old: Query<Entity, With<Drawn>>,
    mut drawn_on: Local<Option<Screen>>,
) {
    let moved = drawn_on.replace(table.on) != Some(table.on);
    if !open.is_changed() && !chosen.is_changed() && !moved {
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
                width: px(560),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(22), px(18)),
                row_gap: px(8),
                border: UiRect::left(px(4)),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(1.0)),
            BorderColor::all(light(TEAL)),
            GlobalZIndex(12),
        ))
        .with_children(|panel| {
            one_of(panel, l, "Backgrounds", *chosen.backgrounds);
            one_of(panel, l, "Stop on their turn", *chosen.stops);
            one_of(panel, l, "Game speed", *chosen.speed);
            one_of(panel, l, "Flashing", *chosen.flashing);
            one_of(panel, l, "View", *chosen.view);
            let volumes = *chosen.volumes;
            loudness(panel, l, "Sound effects", volumes.effects, |now| {
                &mut now.effects
            });
            loudness(panel, l, "Background sound", volumes.background, |now| {
                &mut now.background
            });
            panel.spawn((
                Node {
                    height: px(8),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            let about = "Opens a page on GitHub to fill in";
            leads_to(panel, l, "Report a problem", about, Go::ReportProblem);
            if playing {
                let about = if table.lesson.is_some() {
                    "You can take this lesson again"
                } else {
                    "This game waits for you there"
                };
                leads_to(panel, l, "Home", about, Go::Home);
            }
        });
}

/// A line that does something else than to change a setting.
fn leads_to(panel: &mut ChildSpawnerCommands, l: &Letters, name: &str, about: &str, to: Go) {
    let mut line = panel.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(14), px(9)),
            border: UiRect::left(px(4)),
            ..default()
        },
        BorderColor::all(light(TEAL)),
    ));
    line.with_children(|line| {
        line.spawn(l.text(name, Size::Words, INK));
        line.spawn(l.text(about, Size::Small, SOFT));
    });
    picked_by(&mut line, Pick::Go(to));
}

/// A setting on a line of its own, with every way it can be.
fn one_of<T: Choice + Resource<Mutability = Mutable>>(
    panel: &mut ChildSpawnerCommands,
    l: &Letters,
    name: &str,
    chosen: T,
) {
    ways(panel, l, name, chosen, |key, way| {
        key.observe(move |_: On<PointerClick>, mut now: ResMut<T>| {
            now.set_if_neq(way);
        });
    });
}

/// How loud one of the two is.
fn loudness(
    panel: &mut ChildSpawnerCommands,
    l: &Letters,
    name: &str,
    chosen: Loudness,
    which: fn(&mut Volumes) -> &mut Loudness,
) {
    ways(panel, l, name, chosen, |key, loud| {
        key.observe(move |_: On<PointerClick>, now: ResMut<Volumes>| {
            now.map_unchanged(which).set_if_neq(loud);
        });
    });
}

fn ways<T: Choice>(
    panel: &mut ChildSpawnerCommands,
    l: &Letters,
    name: &str,
    chosen: T,
    pick: impl Fn(&mut EntityCommands, T),
) {
    panel
        .spawn(side_by_side(0.0, Node::default()))
        .with_children(|line| {
            line.spawn((
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child(l.text(name, Size::Words, INK));
            for &way in T::ALL {
                let on = way == chosen;
                let mut key = line.spawn((
                    Node {
                        padding: UiRect::axes(px(9), px(7)),
                        border: UiRect::bottom(px(3)),
                        ..default()
                    },
                    BorderColor::all(if on { LIME } else { SOFT.with_alpha(0.25) }),
                    BackgroundColor(Color::WHITE.with_alpha(if on { 0.08 } else { 0.0 })),
                ));
                key.with_child(l.text(way.says(), Size::Small, if on { LIME } else { SOFT }));
                pick(&mut key, way);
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
pub fn keep(chosen: Chosen, picked: Res<Picked>, learned: Res<Learned>, check: Res<Check>) {
    let new = chosen.is_changed() || picked.is_changed() || learned.is_changed();
    if !new || chosen.view.is_added() || check.scripted() {
        return;
    }
    let chosen = Remembered {
        backgrounds: *chosen.backgrounds,
        stops: *chosen.stops,
        speed: *chosen.speed,
        flashing: *chosen.flashing,
        view: *chosen.view,
        volumes: *chosen.volumes,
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

    fn way<T: Choice>(number: usize) -> T {
        T::ALL[number % T::ALL.len()]
    }

    #[test]
    fn choices_are_read_back_as_they_were_written() {
        for number in 0..Speed::ALL.len() {
            let own = Picked {
                corp: DeckId::Own(12),
                runner: DeckId::Own(3),
                you: Side::Corp,
                surprise: true,
                level: Level::Easy,
            };
            for picked in [Matchup::STARTER.into(), Matchup::ALL[5].into(), own] {
                let chosen = Remembered {
                    backgrounds: way(number),
                    stops: way(number),
                    speed: way(number),
                    flashing: way(number),
                    view: way(number),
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
            "speed = full",
        ] {
            assert_eq!(Remembered::read(text), Remembered::default(), "{text:?}");
        }
    }
}
