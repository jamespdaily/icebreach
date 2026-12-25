//! Keeping the game that is being played on this computer, so that it can go on
//! after Icebreach was closed.

use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::prelude::*;
use serde_json::{Value, json};

use icebreach_play::{Decklist, Level, Matchup, Players, Saved, Session};

use crate::game::Table;

/// Where the game is kept, if it is.
#[derive(Resource)]
pub struct Shelf(Option<PathBuf>);

impl Shelf {
    /// A game is kept in this folder.
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self(folder.map(|folder| folder.join("game.json")))
    }

    /// The game that was left there, if there is one.
    pub fn take_up(&self) -> Result<Option<Table>> {
        let Some(file) = &self.0 else {
            return Ok(None);
        };
        let text = match std::fs::read_to_string(file) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            text => text?,
        };
        read(&text).map(Some)
    }

    fn put(&self, players: &Players, level: Level, saved: &Saved) -> Result<()> {
        let Some(file) = &self.0 else { return Ok(()) };
        let decks = [&players.runner, &players.corp].map(|list| list.written());
        write_whole(
            file,
            &json!({ "decks": decks, "level": level.word(), "game": saved }).to_string(),
        )
    }

    fn clear(&self) -> Result<()> {
        let Some(file) = &self.0 else { return Ok(()) };
        match std::fs::remove_file(file) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Writes a file so that the old one stays whole until the new one is.
pub fn write_whole(file: &Path, text: &str) -> Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(new, file)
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

fn read(text: &str) -> Result<Table> {
    let mut kept: Value = serde_json::from_str(text)?;
    let saved: Saved = serde_json::from_value(kept["game"].take())?;
    let players = decks(&kept["decks"]).ok_or_else(|| Error::other("its decks are gone"))?;
    // There was only one once.
    let level = kept["level"].as_str().and_then(Level::named);
    let level = level.unwrap_or_default();
    let session = Session::restore(saved, level.effort()).map_err(Error::other)?;
    let mut table = Table::playing(players, session);
    table.level = level;
    Ok(table)
}

/// Writes the game down whenever it has moved on, until its end has been seen.
pub fn keep(table: Res<Table>, shelf: Res<Shelf>, mut last: Local<Option<Saved>>) {
    if !table.is_changed() || shelf.0.is_none() {
        return;
    }
    let Some(session) = table.session() else {
        return;
    };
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
        let mut table = Table::playing(players.clone(), session);
        table.level = Level::Easy;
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
        app.insert_resource(Table::played_out(Matchup::STARTER.players(), 1));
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
            assert!(folder.shelf().take_up().is_err(), "{text:?}");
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
