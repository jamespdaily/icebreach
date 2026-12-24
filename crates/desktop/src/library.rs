//! Every deck there is: those that come with the game, and the player's own,
//! each of which is a text file that NetrunnerDB could have written.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{ErrorKind, Result};
use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use icebreach_engine::{Side, cards};
use icebreach_play::{Decklist, all_decks};

use crate::saves::write_whole;

/// Which deck it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeckId {
    /// One that comes with the game, by the name of its file.
    BuiltIn(&'static str),
    /// One of the player's own.
    Own(u32),
    /// One that somebody published on NetrunnerDB, by its number there.
    Published(u128),
}

/// How the player's own are written.
const OWN: &str = "own-";

impl DeckId {
    /// The one that is written like this.
    pub fn named(name: &str) -> Option<Self> {
        if let Some(number) = name.strip_prefix(OWN) {
            return number.parse().ok().map(Self::Own);
        }
        let mut all = [Side::Corp, Side::Runner].into_iter().flat_map(all_decks);
        let found = all.find(|(file, _)| *file == name);
        found.map(|(file, _)| Self::BuiltIn(file))
    }

    pub const fn is_own(self) -> bool {
        matches!(self, Self::Own(_))
    }
}

impl fmt::Display for DeckId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BuiltIn(file) => f.write_str(file),
            Self::Own(number) => write!(f, "{OWN}{number}"),
            Self::Published(number) => write!(f, "netrunnerdb-{number:032x}"),
        }
    }
}

/// A deck and which one it is.
pub type Shelved = (DeckId, Arc<Decklist>);

/// All the decks.
#[derive(Resource)]
pub struct Library {
    /// Where the player's own are kept, if they are.
    folder: Option<PathBuf>,
    built_in: Vec<Shelved>,
    own: BTreeMap<u32, Arc<Decklist>>,
    /// The number of the next one.
    next: u32,
    /// Whether the last change could not be written down.
    pub failed: bool,
}

/// Whose deck it is.
pub fn side_of(list: &Decklist) -> Side {
    cards::find(&list.deck.identity).map_or(Side::Runner, |identity| identity.side)
}

impl Library {
    /// With the player's own out of a folder in this one.
    pub fn new(folder: Option<PathBuf>) -> Self {
        let built_in = [Side::Runner, Side::Corp].into_iter().flat_map(all_decks);
        let built_in = built_in.map(|(file, list)| (DeckId::BuiltIn(file), Arc::new(list.clone())));
        let mut library = Self {
            folder: folder.map(|folder| folder.join("decks")),
            built_in: built_in.collect(),
            own: BTreeMap::new(),
            next: 1,
            failed: false,
        };
        if let Err(error) = library.take_in() {
            warn!("Your decks could not be read: {error}");
        }
        library
    }

    /// Reads the files. One that makes no sense stays there as it is.
    fn take_in(&mut self) -> Result<()> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let files = match std::fs::read_dir(folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            files => files?,
        };
        for file in files {
            let path = file?.path();
            let name = path.file_stem().and_then(|name| name.to_str());
            let Some(number) = name.and_then(|name| name.parse::<u32>().ok()) else {
                continue;
            };
            self.next = self.next.max(number.saturating_add(1));
            if path.extension().is_none_or(|kind| kind != "txt") {
                continue;
            }
            let list = std::fs::read_to_string(&path).map(|text| Decklist::read(&text));
            match list {
                Ok(Ok(list)) => {
                    self.own.insert(number, Arc::new(list));
                }
                Ok(Err(error)) => warn!("{} is not a deck: {error}", path.display()),
                Err(error) => warn!("{} could not be read: {error}", path.display()),
            }
        }
        Ok(())
    }

    /// The deck, unless it is one of those on NetrunnerDB.
    pub fn find(&self, id: DeckId) -> Option<&Arc<Decklist>> {
        match id {
            DeckId::Published(_) => None,
            DeckId::Own(number) => self.own.get(&number),
            DeckId::BuiltIn(_) => {
                let mut decks = self.built_in.iter();
                decks.find(|(other, _)| *other == id).map(|(_, list)| list)
            }
        }
    }

    /// The player's own decks for one side, the newest first.
    pub fn own(&self, side: Side) -> impl Iterator<Item = Shelved> + '_ {
        let decks = self.own.iter().rev();
        let decks = decks.map(|(number, list)| (DeckId::Own(*number), list.clone()));
        decks.filter(move |(_, list)| side_of(list) == side)
    }

    /// Those that come with the game.
    pub fn built_in(&self, side: Side) -> impl Iterator<Item = Shelved> + '_ {
        let decks = self.built_in.iter().cloned();
        decks.filter(move |(_, list)| side_of(list) == side)
    }

    /// Every deck of one side that keeps to the rules, the player's own first.
    pub fn playable(&self, side: Side) -> impl Iterator<Item = Shelved> + '_ {
        let own = self.own(side);
        let own = own.filter(|(_, list)| list.deck.problems().is_empty());
        own.chain(self.built_in(side))
    }

    /// Puts a new deck on the shelf.
    pub fn add(&mut self, list: Decklist) -> DeckId {
        let id = DeckId::Own(self.next);
        self.next += 1;
        self.change(id, list);
        id
    }

    /// The player's own copy of a deck, as long as it is still the same.
    pub fn copy_of(&self, list: &Decklist) -> Option<DeckId> {
        let written = list.written();
        let mut own = self.own.iter().filter(|(_, own)| own.name == list.name);
        let copy = own.find(|(_, own)| own.written() == written);
        copy.map(|(number, _)| DeckId::Own(*number))
    }

    /// One of the player's own is like this from now on.
    pub fn change(&mut self, id: DeckId, list: Decklist) {
        let DeckId::Own(number) = id else { return };
        let done = self
            .file(number)
            .map_or(Ok(()), |file| write_whole(&file, &list.written()));
        self.note(done);
        self.own.insert(number, Arc::new(list));
    }

    /// Throws one of the player's own away.
    pub fn remove(&mut self, id: DeckId) {
        let DeckId::Own(number) = id else { return };
        self.own.remove(&number);
        let done = self.file(number).map_or(Ok(()), std::fs::remove_file);
        self.note(done);
    }

    /// Remembers whether a change was written down, so that the player is told.
    fn note(&mut self, done: Result<()>) {
        self.failed = done.is_err();
        if let Err(error) = done {
            warn!("Your decks could not be changed: {error}");
        }
    }

    fn file(&self, number: u32) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        Some(folder.join(format!("{number}.txt")))
    }
}

#[cfg(test)]
mod tests {
    use icebreach_play::Matchup;

    use super::*;
    use crate::saves::tests::Folder;

    #[test]
    fn decks_are_there_again_the_next_time() {
        let folder = Folder::new("library");
        let open = || Library::new(Some(folder.0.clone()));
        let mut library = open();
        assert_eq!(library.own(Side::Runner).count(), 0);
        let mut list = Matchup::STARTER.runner().clone();
        list.name = "Mine: 100% “best”".to_owned();
        let first = library.add(list.clone());
        let second = library.add(Matchup::STARTER.corp().clone());
        assert_eq!(
            open().find(first).map(|list| &*list.name),
            Some(&*list.name)
        );
        assert_eq!(
            open().own(Side::Corp).map(|(id, _)| id).collect::<Vec<_>>(),
            [second]
        );

        // An unfinished one is kept, but can't be played.
        list.set_copies("sure_gamble", 0);
        library.change(first, list);
        let library = open();
        let kept = library.find(first).expect("it is there");
        assert_eq!(kept.copies_of("sure_gamble"), 0);
        assert!(library.playable(Side::Runner).all(|(id, _)| id != first));

        let mut library = open();
        library.remove(second);
        assert!(open().find(second).is_none());
        // No other deck is ever taken for one that is gone.
        assert_eq!(open().add(Matchup::STARTER.corp().clone()), second);
        assert_ne!(library.add(Matchup::STARTER.corp().clone()), second);
    }

    #[test]
    fn a_file_that_is_not_a_deck_is_left_alone() {
        let folder = Folder::new("not-a-deck");
        let decks = folder.0.join("decks");
        std::fs::create_dir_all(&decks).expect("a folder");
        std::fs::write(decks.join("4.txt"), "3x Black Lotus").expect("a file");
        let mut library = Library::new(Some(folder.0.clone()));
        assert_eq!(library.own(Side::Runner).count(), 0);
        assert_eq!(
            library.add(Matchup::STARTER.runner().clone()),
            DeckId::Own(5)
        );
        let text = std::fs::read_to_string(decks.join("4.txt"));
        assert_eq!(text.expect("it is still there"), "3x Black Lotus");
    }

    #[test]
    fn every_deck_can_be_named() {
        let library = Library::new(None);
        for side in [Side::Corp, Side::Runner] {
            for (id, list) in library.playable(side) {
                assert_eq!(DeckId::named(&id.to_string()), Some(id));
                assert_eq!(side_of(&list), side);
            }
        }
        assert_eq!(DeckId::named("own-12"), Some(DeckId::Own(12)));
        for name in ["", "own-", "own-x", "nobody"] {
            assert_eq!(DeckId::named(name), None);
        }
    }

    #[test]
    fn it_is_known_when_a_deck_could_not_be_written() {
        let folder = Folder::new("full");
        std::fs::create_dir_all(&folder.0).expect("a folder");
        let mut library = Library::new(Some(folder.0.clone()));
        // Nothing can be put in a file as if it were a folder.
        std::fs::write(folder.0.join("decks"), "").expect("a file");
        let id = library.add(Matchup::STARTER.runner().clone());
        assert!(library.failed && library.find(id).is_some());
        std::fs::remove_file(folder.0.join("decks")).expect("it is there");
        library.change(id, Matchup::STARTER.runner().clone());
        assert!(!library.failed);
    }
}
