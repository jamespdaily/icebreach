//! What the player can change about the game, and remembering it.

use std::path::PathBuf;

use bevy::prelude::*;

use crate::check::Check;
use crate::hud::{INK, LIME, Letters, PANEL, SOFT, Size, light};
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

    /// What the player chose last time.
    pub fn remembered() -> Self {
        let text = file().and_then(|file| std::fs::read_to_string(file).ok());
        text.map_or_else(Self::default, |text| Self::read(&text))
    }

    fn read(text: &str) -> Self {
        let mut values = text.lines().filter_map(|line| line.split_once('='));
        let value = values.find(|(name, _)| name.trim() == "backgrounds");
        value
            .and_then(|(_, word)| Self::named(word.trim()))
            .unwrap_or_default()
    }

    fn written(self) -> String {
        format!("backgrounds = {}\n", self.word())
    }

    fn remember(self) -> std::io::Result<()> {
        let Some(file) = file() else { return Ok(()) };
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(file, self.written())
    }
}

/// Where settings are kept on this computer.
fn file() -> Option<PathBuf> {
    let folder = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let base = folder("APPDATA")
        .or_else(|| folder("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(folder("HOME")?).join(".config")))?;
    Some(base.join("icebreach/settings.txt"))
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
    letters: Res<Letters>,
    old: Query<Entity, With<Drawn>>,
) {
    if !open.is_changed() && !backgrounds.is_changed() {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let colour = if open.0 { LIME } else { INK };
    commands
        .spawn((
            Drawn,
            Node {
                position_type: PositionType::Absolute,
                left: px(18),
                top: px(18),
                width: px(46),
                height: px(46),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(5),
                border_radius: BorderRadius::all(px(8)),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(0.62)),
            GlobalZIndex(12),
        ))
        .with_children(|button| {
            for _ in 0..3 {
                button.spawn((
                    Node {
                        width: px(22),
                        height: px(3),
                        ..default()
                    },
                    BackgroundColor(colour),
                    Pickable::IGNORE,
                ));
            }
        })
        .observe(|_: On<PointerClick>, mut open: ResMut<Open>| open.0 = !open.0);
    if !open.0 {
        return;
    }
    let l = &*letters;
    commands
        .spawn((
            Drawn,
            Node {
                position_type: PositionType::Absolute,
                left: px(18),
                top: px(74),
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
                let chosen = set == *backgrounds;
                let (name, detail) = set.says();
                let colour = if chosen { LIME } else { SOFT };
                panel
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::axes(px(14), px(9)),
                            border: UiRect::left(px(4)),
                            ..default()
                        },
                        BorderColor::all(colour.with_alpha(if chosen { 1.0 } else { 0.25 })),
                        BackgroundColor(Color::WHITE.with_alpha(if chosen { 0.08 } else { 0.0 })),
                    ))
                    .with_children(|line| {
                        line.spawn(l.text(name, Size::Words, if chosen { LIME } else { INK }));
                        line.spawn(l.text(detail, Size::Small, SOFT));
                    })
                    .observe(move |_: On<PointerClick>, mut now: ResMut<Backgrounds>| {
                        now.set_if_neq(set);
                    });
            }
        });
}

/// Writes the choice down. A script leaves the player's own alone.
pub fn keep(backgrounds: Res<Backgrounds>, check: Res<Check>) {
    if !backgrounds.is_changed() || backgrounds.is_added() || check.scripted() {
        return;
    }
    if let Err(error) = backgrounds.remember() {
        warn!("The settings could not be saved: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_is_read_back_as_it_was_written() {
        for set in Backgrounds::ALL {
            assert_eq!(Backgrounds::read(&set.written()), set);
        }
    }

    #[test]
    fn a_file_that_makes_no_sense_leaves_the_usual_backgrounds() {
        for text in ["", "backgrounds", "backgrounds = beach", "sound = city"] {
            assert_eq!(Backgrounds::read(text), Backgrounds::Factions, "{text:?}");
        }
    }
}
