//! Keeping the game that is being played on this computer, so that it can go on
//! after Icebreach was closed.

use std::fmt;
use std::io::{Error, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bevy::prelude::*;
use serde_json::{Value, json};

use icebreach_play::{Decklist, Level, Matchup, Players, Saved, Session};

use crate::game::{Go, Pick, Table};
use crate::hud::{HEIGHT, Letters, Redrawn, SOFT, Size};
use crate::menu::{page, spot};

/// The file with the game that is being played.
pub const GAME: &str = "game.json";

/// Why a game that was kept cannot go on.
#[derive(Debug)]
pub enum Lost {
    /// It was played with other cards or rules than there are now.
    Changed(String),
    /// Its file could not be read.
    Broken(Error),
}

impl fmt::Display for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Changed(how) => write!(f, "it is from another version: {how}"),
            Self::Broken(error) => error.fmt(f),
        }
    }
}

impl From<Error> for Lost {
    fn from(error: Error) -> Self {
        Self::Broken(error)
    }
}

/// Where the game is kept, if it is.
#[derive(Resource)]
pub struct Shelf(Option<PathBuf>);

impl Shelf {
    /// A game is kept in this folder.
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self(folder.map(|folder| folder.join(GAME)))
    }

    /// The game that was left there, if there is one.
    pub fn take_up(&self) -> Result<Option<Table>, Lost> {
        let Some(file) = &self.0 else {
            return Ok(None);
        };
        let text = match std::fs::read_to_string(file) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            text => text?,
        };
        read(&text).map(Some)
    }

    fn put(&self, players: &Players, level: Level, saved: &Saved) -> std::io::Result<()> {
        let Some(file) = &self.0 else { return Ok(()) };
        // This happens in the middle of play, which waiting for a disk would hold
        // up.
        replace(file, &written(players, level, saved), false)
    }

    fn clear(&self) -> std::io::Result<()> {
        let Some(file) = &self.0 else { return Ok(()) };
        match std::fs::remove_file(file) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Writes a file so that the old one stays whole until the new one is on the
/// disk.
pub fn write_whole(file: &Path, text: &str) -> std::io::Result<()> {
    replace(file, text, true)
}

/// Puts a new file in the place of an old one, in one go. It may wait until the
/// words are on the disk. Otherwise its name may be there before them if the
/// power fails.
fn replace(file: &Path, text: &str, wait: bool) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Two threads may write the same file.
    static WRITTEN: AtomicU32 = AtomicU32::new(0);
    let number = WRITTEN.fetch_add(1, Ordering::Relaxed);
    let new = file.with_extension(format!("{number}.new"));
    let mut writing = std::fs::File::create(&new)?;
    writing.write_all(text.as_bytes())?;
    if wait {
        writing.sync_all()?;
    }
    drop(writing);
    std::fs::rename(new, file)
}

/// What became of keeping a game.
#[derive(Component)]
pub struct Kept;

/// Writes the game that is over to a file of its own, and says where that is.
pub fn keep_game(
    mut commands: Commands,
    mut picks: MessageReader<Pick>,
    table: Res<Table>,
    shelf: Res<Shelf>,
    letters: Res<Letters>,
    old: Query<Entity, With<Kept>>,
) {
    if !picks
        .read()
        .any(|pick| matches!(pick, Pick::Go(Go::KeepGame)))
    {
        return;
    }
    let (Some(text), Some(folder)) = (
        written_down(&table),
        shelf.0.as_ref().and_then(|it| it.parent()),
    ) else {
        return;
    };
    let file = dated(&folder.join("games"), "game", "json");
    let said = match write_whole(&file, &text) {
        Ok(()) => format!("Saved to {}", file.display()),
        Err(error) => format!("It could not be saved: {error}"),
    };
    for entity in &old {
        commands.entity(entity).despawn();
    }
    commands
        .spawn((Redrawn, Kept, page(Vec2::new(1300.0, HEIGHT), 8)))
        .with_children(|page| {
            page.spawn((spot(112.0, 966.0), Pickable::IGNORE))
                .with_child(letters.text(&said, Size::Small, SOFT));
        });
}

/// A file of its own in this folder, named after what it is and when it was.
pub fn dated(folder: &Path, what: &str, ending: &str) -> PathBuf {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = now.map_or(0, |now| now.as_secs());
    folder.join(format!("{what}-{now}.{ending}"))
}

/// The game in such a file, or in a report, which ends with one.
pub fn open_game(file: &Path) -> Result<Table, Lost> {
    let text = std::fs::read_to_string(file)?;
    let mut lines = text.lines().rev();
    read(lines.find(|line| line.starts_with('{')).unwrap_or(&text))
}

/// The game on this table, as it is kept.
pub fn written_down(table: &Table) -> Option<String> {
    let session = table.session()?;
    Some(written(&table.players, table.level, &session.save()))
}

fn written(players: &Players, level: Level, saved: &Saved) -> String {
    let decks = [&players.runner, &players.corp].map(|list| list.written());
    json!({ "decks": decks, "level": level.word(), "game": saved }).to_string()
}

/// The decks of a game that was kept.
fn decks(kept: &Value) -> Option<Players> {
    // Only their names were kept once, when all of them came with the game.
    if let Some(name) = kept.as_str() {
        return Matchup::named(name).map(Matchup::players);
    }
    let list = |number: usize| Some(Arc::new(Decklist::read(kept[number].as_str()?).ok()?));
    Some(Players {
        runner: list(0)?,
        corp: list(1)?,
    })
}

fn read(text: &str) -> Result<Table, Lost> {
    let mut kept: Value = serde_json::from_str(text).map_err(Error::from)?;
    let game = kept["game"].take();
    if !game.is_object() {
        return Err(Error::other("there is no game in it").into());
    }
    // The file is whole, so whatever does not fit from here on did once.
    let lost = |error: &dyn fmt::Display| Lost::Changed(error.to_string());
    let saved: Saved = serde_json::from_value(game).map_err(|error| lost(&error))?;
    let players = decks(&kept["decks"]).ok_or_else(|| lost(&"its decks are gone"))?;
    // There was only one once.
    let level = kept["level"].as_str().and_then(Level::named);
    let level = level.unwrap_or_default();
    let session = Session::restore(saved, level.effort());
    let session = session.map_err(|error| lost(&error))?;
    Ok(Table::playing(players, level, session))
}

/// Writes the game down whenever it has moved on, until its end has been seen.
pub fn keep(table: Res<Table>, shelf: Res<Shelf>, mut last: Local<Option<Saved>>) {
    // The end of a game that a deck was tried out in is not that of the player's.
    if !table.is_changed() || shelf.0.is_none() || table.tried_out {
        return;
    }
    // Lessons are short enough to begin again.
    let session = table.session().filter(|_| table.lesson.is_none());
    let Some(session) = session else { return };
    let done = if session.is_over() {
        if table.story.is_none() || last.take().is_none() {
            return;
        }
        shelf.clear()
    } else {
        let saved = session.save();
        if last.as_ref() == Some(&saved) {
            return;
        }
        shelf.put(&table.players, table.level, last.insert(saved))
    };
    if let Err(error) = done {
        warn!("The game could not be saved: {error}");
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use icebreach_engine::Side;

    use crate::game::Screen;

    /// A folder of its own that goes away with it.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let name = format!("icebreach-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }

        fn shelf(&self) -> Shelf {
            Shelf::new(Some(self.0.clone()))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            drop(std::fs::remove_dir_all(&self.0));
        }
    }

    fn playing(shelf: Shelf, table: Table) -> App {
        let mut app = App::new();
        app.insert_resource(shelf)
            .insert_resource(table)
            .add_systems(Update, keep);
        app.update();
        app
    }

    #[test]
    fn a_game_is_there_again_until_its_end_was_seen() {
        let folder = Folder::new("kept");
        assert!(
            folder
                .shelf()
                .take_up()
                .expect("nothing is wrong")
                .is_none()
        );
        let players = Matchup::ALL[3].players();
        let session = Session::between(Matchup::ALL[3], 5);
        let mut table = Table::playing(players.clone(), Level::Easy, session);
        table.skip(9);
        let credits = table.scene.credits;
        let mut app = playing(folder.shelf(), table);
        let kept = folder.shelf().take_up().expect("nothing is wrong");
        let kept = kept.expect("it was put there");
        assert_eq!(kept.on, Screen::Game);
        // Writing a deck down puts its cards in order.
        assert_eq!(kept.players.corp.written(), players.corp.written());
        assert_eq!(kept.players.runner.written(), players.runner.written());
        assert_eq!(kept.scene.credits, credits);
        assert_eq!(kept.level, Level::Easy);
        // Being somewhere else does not lose it.
        app.insert_resource(Table::empty(
            Screen::Home,
            Side::Runner,
            Matchup::STARTER.players(),
            false,
        ));
        app.update();
        assert!(
            folder
                .shelf()
                .take_up()
                .expect("nothing is wrong")
                .is_some()
        );
        // Nor does the end of one that the computer played.
        let mut ended = Table::played_out(Matchup::STARTER.players(), Level::Hard, 1);
        ended.tried_out = true;
        app.insert_resource(ended);
        app.update();
        assert!(
            folder
                .shelf()
                .take_up()
                .expect("nothing is wrong")
                .is_some()
        );
        app.insert_resource(Table::played_out(
            Matchup::STARTER.players(),
            Level::Hard,
            1,
        ));
        app.update();
        assert!(
            folder
                .shelf()
                .take_up()
                .expect("nothing is wrong")
                .is_none()
        );
    }

    #[test]
    fn a_file_that_makes_no_sense_is_refused_and_left_alone() {
        let folder = Folder::new("broken");
        std::fs::create_dir_all(&folder.0).expect("a folder");
        for text in ["", "{}", "{\"decks\": \"loup\", \"game\": 3}"] {
            std::fs::write(folder.0.join("game.json"), text).expect("a file");
            let lost = folder.shelf().take_up().err();
            assert!(matches!(lost, Some(Lost::Broken(_))), "{text:?}");
            assert!(folder.0.join("game.json").exists());
        }
    }

    #[test]
    fn a_game_from_before_decks_could_be_made_goes_on() {
        let saved = Session::between(Matchup::STARTER, 1).save();
        let kept = json!({ "decks": Matchup::STARTER.to_string(), "game": saved });
        let table = read(&kept.to_string()).expect("it is sound");
        assert_eq!(table.players, Matchup::STARTER.players());
        assert_eq!(table.level, Level::Hard);
    }

    #[test]
    fn a_game_from_another_version_says_so_if_it_cannot_go_on() {
        let saved = Session::between(Matchup::STARTER, 1).save();
        let text = written(&Matchup::STARTER.players(), Level::Easy, &saved);
        assert!(read(&text).is_ok());
        let rules = icebreach_engine::RULES_VERSION;
        for (now, then) in [(rules, "20.01"), ("\"choices\"", "\"picks\"")] {
            let gone = text.replace(now, then);
            assert_ne!(gone, text);
            assert!(matches!(read(&gone), Err(Lost::Changed(_))), "{then}");
        }
    }

    #[test]
    fn nothing_is_kept_without_a_folder() {
        let shelf = Shelf::new(None);
        let saved = Session::between(Matchup::STARTER, 1).save();
        assert!(
            shelf
                .put(&Matchup::STARTER.players(), Level::Easy, &saved)
                .is_ok()
        );
        assert!(shelf.take_up().expect("nothing is wrong").is_none());
    }
}
