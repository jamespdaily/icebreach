//! Telling the people who make Icebreach that something went wrong. What happened
//! is written to a file on this computer, and nothing leaves it by itself: the
//! player's browser shows an issue that is filled in, and they send it.

use std::backtrace::Backtrace;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use icebreach_engine::Side;

use crate::check::Check;
use crate::game::{Go, Pick, Screen, Table};
use crate::netrunnerdb::encoded;
use crate::saves::{GAME, write_whole, written_down};

const ISSUES: &str = "https://github.com/jamespdaily/icebreach/issues/new";
/// Longer addresses may not get to the browser whole on Windows.
const LONGEST: usize = 1900;
/// The first few things that go wrong lead to all the others.
const MOST: usize = 5;
/// What went wrong last time, until the player has seen to it.
const CRASH: &str = "crash.txt";
/// Has something in it for as long as Icebreach runs.
const RUNNING: &str = "running.txt";
/// What comes before the game in a report. That is on a line of its own, so that
/// `--game` can take it up from there.
const THE_GAME: &str = "\nThe game:\n";

/// What a report says besides what went wrong.
struct Notes {
    folder: Option<PathBuf>,
    /// The file that is held as long as this runs.
    running: Option<File>,
    graphics: String,
    /// What the player was doing.
    doing: String,
    /// The choice that is being carried out, which the kept game lacks.
    choice: Option<(usize, Option<String>)>,
    wrong: Vec<String>,
}

/// A crash can happen on any thread, and there is nobody to ask by then.
static NOTES: Mutex<Notes> = Mutex::new(Notes {
    folder: None,
    running: None,
    graphics: String::new(),
    doing: String::new(),
    choice: None,
    wrong: Vec::new(),
});

fn notes() -> MutexGuard<'static, Notes> {
    NOTES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether something went wrong last time that the player has not seen to.
#[derive(Resource)]
pub struct Trouble(pub bool);

/// Which version this is.
fn version() -> String {
    let build = option_env!("ICEBREACH_BUILD").unwrap_or("built by hand");
    let (system, kind) = (std::env::consts::OS, std::env::consts::ARCH);
    format!("Icebreach {build}, {system} {kind}")
}

impl Notes {
    fn text(&self, wrong: &str, game: Option<&str>) -> String {
        let mut text = version();
        for (what, note) in [("Graphics", &self.graphics), ("Doing", &self.doing)] {
            if !note.is_empty() {
                text += &format!("\n{what}: {note}");
            }
        }
        if let Some((number, on)) = &self.choice {
            let on = on.as_deref().unwrap_or("nothing");
            text += &format!("\nWhile carrying out option {number} on {on}");
        }
        text += &format!("\n\n{wrong}\n");
        let mut text = nameless(text, home().as_deref());
        if let Some(game) = game {
            text += &format!("{THE_GAME}{game}\n");
        }
        text
    }

    /// Writes down what went wrong so far, with the game it happened in.
    fn crashed(&self) -> std::io::Result<()> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let game = std::fs::read_to_string(folder.join(GAME)).ok();
        let text = self.text(&self.wrong.join("\n\n"), game.as_deref());
        write_whole(&folder.join(CRASH), &text)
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
        return Trouble(false);
    };
    let mut notes = notes();
    match hold(&folder) {
        Ok(running) => notes.running = running,
        Err(error) => eprintln!("A crash could go unnoticed: {error}"),
    }
    let trouble = Trouble(folder.join(CRASH).exists());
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
        let game = std::fs::read_to_string(folder.join(GAME)).ok();
        let game = game.map_or_else(String::new, |game| format!("{THE_GAME}{game}\n"));
        let text = format!("{last}\n\nIt ended without saying why.\n{game}");
        write_whole(&crash, &text)?;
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
    let mut notes = match NOTES.try_lock() {
        Ok(notes) => notes,
        Err(TryLockError::Poisoned(notes)) => notes.into_inner(),
        // Whoever has them may be this very thread.
        Err(TryLockError::WouldBlock) => return,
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

/// The player's choice is being carried out, or has been.
pub fn carrying_out(choice: Option<(usize, Option<String>)>) {
    notes().choice = choice;
}

/// Notes what this is drawn with.
pub fn note_graphics(graphics: Option<Res<RenderAdapterInfo>>) {
    let Some(graphics) = graphics else { return };
    let about = format!(
        "{}, {:?}, {} {}",
        graphics.name, graphics.backend, graphics.driver, graphics.driver_info
    );
    let mut notes = notes();
    if let Some(file) = &mut notes.running
        && let Err(error) = say_running(file, &format!("{}\nGraphics: {about}", version()))
    {
        warn!("A crash would say less than it could: {error}");
    }
    notes.graphics = about;
}

/// Notes what the player is doing.
pub fn note_doing(table: Res<Table>) {
    if !table.is_changed() {
        return;
    }
    let mut doing = format!("{:?}", table.on);
    if table.on == Screen::Game {
        let side = match table.you() {
            Side::Runner => "Runner",
            Side::Corp => "Corp",
        };
        doing += &format!(" as the {side}, {}", table.level.word());
        if let Some(lesson) = table.lesson {
            doing += &format!(", lesson {}", lesson.word());
        }
    }
    notes().doing = doing;
}

/// Shows the player an issue to send, or puts the last crash away.
pub fn act(
    mut picks: MessageReader<Pick>,
    mut table: ResMut<Table>,
    mut trouble: ResMut<Trouble>,
    check: Res<Check>,
) {
    for pick in picks.read() {
        let Pick::Go(to) = *pick else { continue };
        if !matches!(to, Go::ReportCrash | Go::ForgetCrash | Go::ReportProblem) {
            continue;
        }
        let folder = notes().folder.clone();
        let file = match (&folder, to) {
            (None, _) => Ok(None),
            (Some(folder), Go::ReportProblem) => problem(folder, &table).map(Some),
            (Some(folder), _) => put_away(folder).map(Some),
        };
        let file = file.unwrap_or_else(|error| {
            warn!("The report could not be written: {error}");
            None
        });
        if to != Go::ReportProblem {
            trouble.0 = false;
            // Home is drawn again without it.
            table.set_changed();
        }
        if to != Go::ForgetCrash {
            show(file.as_deref(), check.scripted());
        }
    }
}

/// A file of its own among the reports.
fn among_reports(folder: &Path, kind: &str) -> PathBuf {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let name = format!("{kind}-{}.txt", now.map_or(0, |now| now.as_secs()));
    folder.join("reports").join(name)
}

fn put_away(folder: &Path) -> std::io::Result<PathBuf> {
    let file = among_reports(folder, "crash");
    std::fs::create_dir_all(folder.join("reports"))?;
    std::fs::rename(folder.join(CRASH), &file)?;
    Ok(file)
}

fn problem(folder: &Path, table: &Table) -> std::io::Result<PathBuf> {
    let file = among_reports(folder, "problem");
    let text = notes().text(
        "The player reports a problem.",
        written_down(table).as_deref(),
    );
    write_whole(&file, &text)?;
    Ok(file)
}

/// Opens the folder with the file, and over it the browser with the issue.
fn show(file: Option<&Path>, scripted: bool) {
    let text = file.and_then(|file| std::fs::read_to_string(file).ok());
    let name = file
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy());
    let address = issue(&text.unwrap_or_else(version), name.as_deref());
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
fn issue(text: &str, file: Option<&str>) -> String {
    let about = text.split(THE_GAME).next().unwrap_or(text);
    let (_, wrong) = about.split_once("\n\n").unwrap_or_default();
    let crash = !file.is_some_and(|file| file.starts_with("problem")) && !wrong.is_empty();
    let title = if crash {
        let first = wrong.lines().next().unwrap_or_default();
        format!("Crash: {}", first.chars().take(80).collect::<String>())
    } else {
        "Problem: ".to_owned()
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
    use icebreach_play::{Level, Matchup, Session};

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
        assert!(crash.exists());
    }

    #[test]
    fn the_game_in_a_report_can_be_taken_up() {
        let folder = Folder::new("report");
        let matchup = Matchup::STARTER;
        let mut session = Session::simple(matchup.setup(3), Side::Corp);
        session.choose(0);
        let table = Table::playing(matchup.players(), Level::Easy, session);
        let file = problem(&folder.0, &table).expect("a folder");
        let again = open_game(&file).expect("there is a game in it");
        assert_eq!(again.you(), Side::Corp);
        assert_eq!(again.level, Level::Easy);
        assert_eq!(written_down(&again), written_down(&table));
    }

    #[test]
    fn an_address_is_never_too_long_and_leaves_the_game_out() {
        let text = format!(
            "Icebreach\nGraphics: x\n\nnone & \"none\"\n{}\n",
            "at <a>\n".repeat(900)
        );
        let text = format!("{text}{THE_GAME}{{\"decks\"}}");
        let address = issue(&text, Some("crash-1.txt"));
        assert!(address.len() <= LONGEST);
        assert!(address.contains("title=Crash%3A%20none%20%26%20%22none%22&body="));
        assert!(address.contains("crash-1.txt") && !address.contains("decks"));
        assert!(!address.contains(['<', ' ', '\n', '"']));
        assert!(issue(&text, Some("problem-1.txt")).contains("title=Problem%3A%20&"));
        assert!(issue(&"é".repeat(4000), None).len() <= LONGEST);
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
