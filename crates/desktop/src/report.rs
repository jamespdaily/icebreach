//! Telling the people who make Icebreach that something went wrong. What happened
//! is written to a file on this computer, and nothing leaves it by itself: the
//! player's browser shows an issue that is filled in, and they send it.

use std::backtrace::Backtrace;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;

use crate::check::Check;
use crate::game::{Carried, Go, Pick, Playback, Screen, Table};
use crate::netrunnerdb::encoded;
use crate::result::name_of;
use crate::saves::{GAME, dated, write_whole, written_down};

const ISSUES: &str = "https://github.com/jamespdaily/icebreach/issues/new";
/// This version of the game.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Longer addresses may not get to the browser whole on Windows.
const LONGEST: usize = 1900;
/// The first few things that go wrong lead to all the others.
const MOST: usize = 5;
/// What went wrong last time, until the player has seen to it.
const CRASH: &str = "crash.txt";
/// What it says if nobody knows what went wrong.
const CUT_OFF: &str = "It ended without saying why.";
/// Has something in it for as long as Icebreach runs.
const RUNNING: &str = "running.txt";
/// What comes before the game in a report. That is on a line of its own, so that
/// `--game` can take it up from there.
const THE_GAME: &str = "\nThe game:\n";
/// Comes last in the file above while the game that is played is the one that is
/// kept. Those of lessons and deck tests are not.
const KEPT: &str = "\nThis game is kept.";

/// What a report is about.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Crash,
    Problem,
}

impl Kind {
    /// What its file is called, but for when it was.
    const fn word(self) -> &'static str {
        match self {
            Self::Crash => "crash",
            Self::Problem => "problem",
        }
    }
}

/// What a report says besides what went wrong.
struct Notes {
    folder: Option<PathBuf>,
    /// The file that is held as long as this runs.
    running: Option<File>,
    graphics: String,
    /// What the player was doing.
    doing: String,
    /// The game as it was before the choice below, and whether it is also kept.
    game: Option<String>,
    kept: bool,
    /// The choice that is being carried out.
    choice: Option<Carried>,
    wrong: Vec<String>,
}

/// A crash can happen on any thread, and there is nobody to ask by then.
static NOTES: Mutex<Notes> = Mutex::new(Notes::new());

fn notes() -> MutexGuard<'static, Notes> {
    NOTES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The notes, unless somebody keeps them: that may be this very thread.
fn notes_soon() -> Option<MutexGuard<'static, Notes>> {
    for _ in 0..100 {
        match NOTES.try_lock() {
            Ok(notes) => return Some(notes),
            Err(TryLockError::Poisoned(notes)) => return Some(notes.into_inner()),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    None
}

/// What went wrong last time, if the player has not seen to that.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    None,
    Crashed,
    /// It ended without a word. The computer may only have been shut down.
    CutOff,
}

impl Trouble {
    /// What was written down in this folder.
    fn left_in(folder: &Path) -> Self {
        match std::fs::read_to_string(folder.join(CRASH)) {
            Ok(text) if text.contains(CUT_OFF) => Self::CutOff,
            Ok(_) => Self::Crashed,
            Err(_) => Self::None,
        }
    }
}

/// Which version this is.
fn version() -> String {
    let build = option_env!("ICEBREACH_BUILD").unwrap_or("built by hand");
    let (system, kind) = (std::env::consts::OS, std::env::consts::ARCH);
    format!("Icebreach {VERSION} ({build}), {system} {kind}")
}

impl Notes {
    const fn new() -> Self {
        Self {
            folder: None,
            running: None,
            graphics: String::new(),
            doing: String::new(),
            game: None,
            kept: false,
            choice: None,
            wrong: Vec::new(),
        }
    }

    /// What is running, on what, and what for.
    fn about(&self) -> String {
        let mut text = version();
        for (what, note) in [("Graphics", &self.graphics), ("Doing", &self.doing)] {
            if !note.is_empty() {
                text += &format!("\n{what}: {note}");
            }
        }
        text
    }

    fn text(&self, wrong: &str) -> String {
        let mut text = self.about();
        if let Some((number, on)) = &self.choice {
            let on = on.as_deref().unwrap_or("nothing");
            text += &format!("\nWhile carrying out option {number} on {on}");
        }
        text += &format!("\n\n{wrong}\n");
        with_game(nameless(text, home().as_deref()), self.game.as_deref())
    }

    /// Writes down what went wrong so far, with the game it happened in.
    fn crashed(&self) -> std::io::Result<()> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let text = self.text(&self.wrong.join("\n\n"));
        write_whole(&folder.join(CRASH), &text)
    }

    /// Says what is running to the next start, in case there is no time to later.
    fn say_running(&mut self) {
        let kept = if self.kept { KEPT } else { "" };
        let text = self.about() + kept;
        if let Some(file) = &mut self.running
            && let Err(error) = say_running(file, &text)
        {
            warn!("A crash would say less than it could: {error}");
        }
    }

    /// Takes down what the player is doing.
    fn see(&mut self, table: &Table, game: Option<String>) {
        // There is none to see while a choice is being carried out.
        if game.is_some() {
            self.game = game;
        }
        let mut doing = format!("{:?}", table.on);
        let playing = table.on == Screen::Game;
        if playing {
            doing += &format!(" as the {}, {}", name_of(table.you()), table.level.word());
            if let Some(lesson) = table.lesson {
                doing += &format!(", lesson {}", lesson.word());
            }
        }
        let kept = playing && table.lesson.is_none() && !table.tried_out;
        if (&doing, kept) != (&self.doing, self.kept) {
            (self.doing, self.kept) = (doing, kept);
            self.say_running();
        }
    }
}

/// This report with the game it is about.
fn with_game(text: String, game: Option<&str>) -> String {
    match game {
        Some(game) => format!("{text}{THE_GAME}{game}\n"),
        None => text,
    }
}

fn home() -> Option<String> {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME"));
    home.ok().filter(|home| home.len() > 3)
}

/// The same without the player's name, which is in the path of all their files.
fn nameless(text: String, home: Option<&str>) -> String {
    let Some(home) = home else { return text };
    // An error can have every backslash twice.
    let twice = home.replace('\\', r"\\");
    text.replace(&twice, "~").replace(home, "~")
}

/// Writes a report if this ever crashes, and finds out whether it did last time.
pub fn begin(folder: Option<PathBuf>) -> Trouble {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        usual(info);
        wrong(info);
    }));
    let Some(folder) = folder else {
        return Trouble::None;
    };
    let mut notes = notes();
    match hold(&folder) {
        Ok(running) => notes.running = running,
        Err(error) => eprintln!("A crash could go unnoticed: {error}"),
    }
    let trouble = Trouble::left_in(&folder);
    notes.folder = Some(folder);
    trouble
}

/// Holds the file that says this is running, unless another copy does. If the last
/// one never got to say that it ended, that is written down as a crash.
fn hold(folder: &Path) -> std::io::Result<Option<File>> {
    std::fs::create_dir_all(folder)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    let mut file = options.open(folder.join(RUNNING))?;
    if file.try_lock().is_err() {
        return Ok(None);
    }
    let mut last = String::new();
    file.read_to_string(&mut last)?;
    let crash = folder.join(CRASH);
    if !last.is_empty() && !crash.exists() {
        let (about, game) = match last.strip_suffix(KEPT) {
            Some(about) => (about, std::fs::read_to_string(folder.join(GAME)).ok()),
            None => (&*last, None),
        };
        let text = format!("{about}\n\n{CUT_OFF}\n");
        write_whole(&crash, &with_game(text, game.as_deref()))?;
    }
    say_running(&mut file, &version())?;
    Ok(Some(file))
}

fn say_running(file: &mut File, text: &str) -> std::io::Result<()> {
    file.set_len(0)?;
    file.rewind()?;
    file.write_all(text.as_bytes())?;
    file.flush()
}

/// Icebreach was closed the way it should be.
pub fn end() {
    if let Some(file) = &mut notes().running
        && let Err(error) = say_running(file, "")
    {
        eprintln!("This will look like a crash next time: {error}");
    }
}

/// Something panicked. Others may do so as well because of that.
fn wrong(info: &PanicHookInfo<'_>) {
    let Some(mut notes) = notes_soon() else {
        eprintln!("The crash could not be written down: its notes are in use");
        return;
    };
    let what = info.payload_as_str().unwrap_or("It panicked");
    let place = info.location().map(ToString::to_string).unwrap_or_default();
    if notes.wrong.len() == MOST {
        return;
    }
    let trace = Backtrace::force_capture();
    notes.wrong.push(format!("{what}\nat {place}\n\n{trace}"));
    if let Err(error) = notes.crashed() {
        eprintln!("The crash could not be written down: {error}");
    }
}

/// The player's choice is about to be carried out.
pub fn carrying_out(choice: Carried) {
    notes().choice = Some(choice);
}

/// Notes what this is drawn with.
pub fn note_graphics(graphics: Option<Res<RenderAdapterInfo>>) {
    let Some(graphics) = graphics else { return };
    let about = format!(
        "{}, {:?}, {} {}",
        graphics.name, graphics.backend, graphics.driver, graphics.driver_info
    );
    let mut notes = notes();
    notes.graphics = about;
    notes.say_running();
}

/// Notes what the player is doing.
pub fn note_doing(table: Res<Table>, playback: Res<Playback>) {
    let changed = table.is_changed();
    // This takes a while, and a crash has to wait for the notes.
    let game = changed.then(|| written_down(&table)).flatten();
    let mut notes = notes();
    // The game a choice was for may have been left since.
    if notes.choice.as_ref() != playback.carried() {
        notes.choice = playback.carried().cloned();
    }
    if changed {
        notes.see(&table, game);
    }
}

/// Shows the player an issue to send, or puts the last crash away.
pub fn act(mut picks: MessageReader<Pick>, mut trouble: ResMut<Trouble>, check: Res<Check>) {
    for pick in picks.read() {
        let (kind, shown) = match pick {
            Pick::Go(Go::ReportCrash) => (Kind::Crash, true),
            Pick::Go(Go::ForgetCrash) => (Kind::Crash, false),
            Pick::Go(Go::ReportProblem) => (Kind::Problem, true),
            _ => continue,
        };
        let file = check.folder().map(|folder| match kind {
            Kind::Crash => put_away(&folder),
            Kind::Problem => problem(&folder, &notes()),
        });
        let file = file.transpose().unwrap_or_else(|error| {
            warn!("The report could not be written: {error}");
            None
        });
        if kind == Kind::Crash {
            *trouble = Trouble::None;
        }
        if shown {
            show(kind, file.as_deref(), check.scripted());
        }
    }
}

/// A file of its own among the reports.
fn among_reports(folder: &Path, kind: Kind) -> PathBuf {
    dated(&folder.join("reports"), kind.word(), "txt")
}

fn put_away(folder: &Path) -> std::io::Result<PathBuf> {
    let file = among_reports(folder, Kind::Crash);
    file.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    std::fs::rename(folder.join(CRASH), &file)?;
    Ok(file)
}

fn problem(folder: &Path, notes: &Notes) -> std::io::Result<PathBuf> {
    let file = among_reports(folder, Kind::Problem);
    write_whole(&file, &notes.text("The player reports a problem."))?;
    Ok(file)
}

/// Opens the folder with the file, and over it the browser with the issue.
fn show(kind: Kind, file: Option<&Path>, scripted: bool) {
    let text = file.and_then(|file| std::fs::read_to_string(file).ok());
    let name = file
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy());
    let address = issue(kind, &text.unwrap_or_else(version), name.as_deref());
    if scripted {
        info!("{address}");
        return;
    }
    let folder = file.and_then(Path::parent).map(open::that_detached);
    for opened in folder.into_iter().chain([open::that_detached(address)]) {
        if let Err(error) = opened {
            warn!("The report could not be shown: {error}");
        }
    }
}

/// The address of a new issue that says as much of this report as fits.
fn issue(kind: Kind, text: &str, file: Option<&str>) -> String {
    let about = text.split(THE_GAME).next().unwrap_or(text);
    let (_, wrong) = about.split_once("\n\n").unwrap_or_default();
    let title = match kind {
        Kind::Crash => {
            let first = wrong.lines().next().unwrap_or_default();
            format!("Crash: {}", first.chars().take(80).collect::<String>())
        }
        Kind::Problem => "Problem: ".to_owned(),
    };
    let mut body = "What happened? Pictures can be pasted here.\n\n\n\n".to_owned();
    if let Some(file) = file {
        body += &format!(
            "Please drag {file} here from the folder that opened behind this page. \
             It has the game in it, so that it can be played again up to there.\n\n"
        );
    }
    // The rest is shown as it is. Nothing comes after it, so that it can be cut
    // off anywhere.
    body += "```\n";
    let mut address = format!("{ISSUES}?title={}&body={}", encoded(&title), encoded(&body));
    for line in about.lines().filter(|line| tells_something(line)) {
        let line: String = line.chars().take(120).collect();
        let line = encoded(&format!("{line}\n"));
        if address.len() + line.len() > LONGEST {
            break;
        }
        address += &line;
    }
    address
}

/// Whether there is room for this line of a report in an address. Of the calls
/// that led to a crash, only those in the game itself are.
fn tells_something(line: &str) -> bool {
    match line.trim_start().split_once(": ") {
        Some((number, name)) if number.parse::<u32>().is_ok() => {
            // Those of a type begin like `<icebreach::`.
            name.trim_start_matches('<').starts_with("icebreach")
                && !name.contains(" as ")
                && !name.contains("report::")
        }
        // What is further in says where such a call is.
        _ => !line.is_empty() && !line.starts_with(' '),
    }
}

#[cfg(test)]
mod tests {
    use icebreach_engine::Side;
    use icebreach_play::{Lesson, Level, Matchup, Session};

    use super::*;
    use crate::saves::open_game;
    use crate::saves::tests::Folder;

    #[test]
    fn it_notices_that_it_ended_without_a_word() {
        let folder = Folder::new("ended");
        let crash = folder.0.join(CRASH);
        let mut first = hold(&folder.0).expect("a folder").expect("nobody has it");
        assert!(!crash.exists());
        // Another copy that is started meanwhile is no reason to worry.
        assert!(hold(&folder.0).expect("a folder").is_none());
        assert!(!crash.exists());
        say_running(&mut first, "").expect("it is open");
        drop(first);
        drop(hold(&folder.0).expect("a folder").expect("nobody has it"));
        assert!(!crash.exists(), "the first was closed as it should be");
        drop(hold(&folder.0));
        assert_eq!(Trouble::left_in(&folder.0), Trouble::CutOff);
    }

    #[test]
    fn a_crash_waits_for_the_notes() {
        let kept = notes();
        let soon = std::thread::spawn(|| notes_soon().is_some());
        std::thread::sleep(Duration::from_millis(50));
        drop(kept);
        assert!(soon.join().expect("it only waits"));
    }

    #[test]
    fn the_game_in_a_report_can_be_taken_up() {
        let folder = Folder::new("report");
        let matchup = Matchup::STARTER;
        let mut session = Session::simple(matchup.setup(3), Side::Corp);
        session.choose(0);
        let table = Table::playing(matchup.players(), Level::Easy, session);
        let mut notes = Notes::new();
        notes.see(&table, written_down(&table));
        // A table without one, as while a choice is carried out, changes nothing.
        let home = Table::empty(Screen::Home, Side::Corp, matchup.players(), false);
        notes.see(&home, written_down(&home));
        let file = problem(&folder.0, &notes).expect("a folder");
        let again = open_game(&file).expect("there is a game in it");
        assert_eq!(again.you(), Side::Corp);
        assert_eq!(again.level, Level::Easy);
        assert_eq!(written_down(&again), written_down(&table));
    }

    #[test]
    fn an_end_without_a_word_only_comes_with_the_game_that_was_played() {
        for (table, comes) in [
            (
                Table::new(Side::Corp, Matchup::STARTER.players(), Level::Easy, 3),
                true,
            ),
            (Table::teaching(Lesson::FirstRun), false),
        ] {
            let folder = Folder::new(if comes { "kept" } else { "lesson" });
            let mut notes = Notes::new();
            notes.running = hold(&folder.0).expect("a folder");
            write_whole(&folder.0.join(GAME), "{}").expect("a folder");
            notes.see(&table, written_down(&table));
            drop(notes);
            drop(hold(&folder.0));
            let text = std::fs::read_to_string(folder.0.join(CRASH)).expect("it ended");
            assert!(text.contains("Doing: Game as the") && !text.contains(KEPT));
            assert_eq!(text.ends_with("{}\n"), comes, "{text}");
        }
    }

    #[test]
    fn an_address_is_never_too_long_and_leaves_the_game_out() {
        let text = format!(
            "Icebreach\nGraphics: x\n\nnone & \"none\"\n{}\n",
            "at <a>\n".repeat(900)
        );
        let text = format!("{text}{THE_GAME}{{\"decks\"}}");
        let address = issue(Kind::Crash, &text, Some("crash-1.txt"));
        assert!(address.len() <= LONGEST);
        assert!(address.contains("title=Crash%3A%20none%20%26%20%22none%22&body="));
        assert!(address.contains("crash-1.txt") && !address.contains("decks"));
        assert!(!address.contains(['<', ' ', '\n', '"']));
        assert!(
            issue(Kind::Problem, &text, Some("problem-1.txt")).contains("title=Problem%3A%20&")
        );
        assert!(issue(Kind::Crash, &"é".repeat(4000), None).len() <= LONGEST);
    }

    #[test]
    fn an_issue_only_has_the_calls_in_the_game() {
        let lines = [
            ("Graphics: x", true),
            ("at crates/desktop/src/game.rs:3:4", true),
            ("  3: icebreach::game::play", true),
            ("  4: <icebreach::game::Table>::play", true),
            (
                "  5: <icebreach::game::play as core::ops::FnMut>::call",
                false,
            ),
            ("  1: icebreach::report::wrong", false),
            ("  2: core::panicking::panic_fmt", false),
            (
                "             at /rustc/20ddd/library/core/src/lib.rs:1:5",
                false,
            ),
            ("", false),
        ];
        for (line, tells) in lines {
            assert_eq!(tells_something(line), tells, "{line:?}");
        }
    }

    #[test]
    fn a_report_does_not_say_who_the_player_is() {
        let text = r"no C:\Users\ada\AppData\Roaming\icebreach\game.json".to_owned();
        let nameless = nameless(text, Some(r"C:\Users\ada"));
        assert_eq!(nameless, r"no ~\AppData\Roaming\icebreach\game.json");
        let nameless = super::nameless(
            r#"at "C:\\Users\\ada\\x""#.to_owned(),
            Some(r"C:\Users\ada"),
        );
        assert_eq!(nameless, r#"at "~\\x""#);
    }
}
