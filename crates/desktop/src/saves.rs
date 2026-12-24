//! Keeping the game that is being played on this computer, so that it can go on
//! after Icebreach was closed.

use std::io::{Error, ErrorKind, Result};
use std::path::PathBuf;

use bevy::prelude::*;
use serde_json::{Value, json};

use icebreach_play::{Effort, Matchup, Saved, Session};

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

    fn put(&self, matchup: Matchup, saved: &Saved) -> Result<()> {
        let Some(file) = &self.0 else { return Ok(()) };
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // The old one stays whole until the new one is.
        let new = file.with_extension("new");
        let game = json!({ "decks": matchup.to_string(), "game": saved });
        std::fs::write(&new, game.to_string())?;
        std::fs::rename(new, file)
    }

    fn clear(&self) -> Result<()> {
        let Some(file) = &self.0 else { return Ok(()) };
        match std::fs::remove_file(file) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

fn read(text: &str) -> Result<Table> {
    let mut kept: Value = serde_json::from_str(text)?;
    let saved: Saved = serde_json::from_value(kept["game"].take())?;
    let matchup = kept["decks"].as_str().and_then(Matchup::named);
    let matchup = matchup.ok_or_else(|| Error::other("its decks are gone"))?;
    let session = Session::restore(saved, Effort::at_the_table()).map_err(Error::other)?;
    Ok(Table::playing(matchup, session))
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
        shelf.put(table.matchup, last.insert(saved))
    };
    if let Err(error) = done {
        warn!("The game could not be saved: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Screen;

    /// A folder of its own that goes away with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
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
        let mut table = Table::playing(Matchup::ALL[3], Session::between(Matchup::ALL[3], 5));
        table.skip(9);
        let credits = table.scene.credits;
        let mut app = playing(folder.shelf(), table);
        let kept = folder.shelf().take_up().expect("nothing is wrong");
        let kept = kept.expect("it was put there");
        assert_eq!((kept.on, kept.matchup), (Screen::Game, Matchup::ALL[3]));
        assert_eq!(kept.scene.credits, credits);
        // Being somewhere else does not lose it.
        app.insert_resource(Table::empty(Screen::Home, Matchup::STARTER, false));
        app.update();
        assert!(
            folder
                .shelf()
                .take_up()
                .expect("nothing is wrong")
                .is_some()
        );
        app.insert_resource(Table::played_out(Matchup::STARTER, 1));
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
    fn nothing_is_kept_without_a_folder() {
        let shelf = Shelf::new(None);
        let saved = Session::between(Matchup::STARTER, 1).save();
        assert!(shelf.put(Matchup::STARTER, &saved).is_ok());
        assert!(shelf.take_up().expect("nothing is wrong").is_none());
    }
}
