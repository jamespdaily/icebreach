//! Playing by itself and taking pictures, to check the game without a player.
//!
//! `--seed 3` deals the same game every time. `--size 1920x1080` sets the
//! window, and `--played 40` starts that
//! many choices into the game, made without much thought. `--punishing` gives
//! the Corp ice that tags and does core damage, and `--decks nbn` deals the
//! first two decks with that in their names. `--side corp` plays the Corp of
//! those. `--backgrounds city` shows those
//! pictures behind the cards. `--screen result` shows how a game went that the
//! practice Runner played. `--screen home` and `--screen matchup` begin there,
//! as the game does when none of these ask for anything else, and `--screen decks`
//! shows all the decks. `--folder somewhere`
//! keeps the game that is being played there: a script leaves the player's own
//! alone. `--game some.json` shows how a game went that was saved to a file.
//! `--lesson first-run` begins that lesson, and `--screen learn` lists them all.
//! `--screen credits` shows who made what.
//! `--script` takes steps separated by `;` and quits after the last:
//!
//! - `Run HQ` picks the first option that begins like that
//! - `?` lists the options
//! - `~1.5` waits that many seconds
//! - `@out.png` takes a picture
//! - `film folder` takes one of every frame from then on, 80 ms apart, until
//!   `cut`. `mouse.txt` there says where the mouse is in each of them, from 0 to 1
//!   each way, and whether it is pressed, for `tools/film.py` to draw it
//! - `pace 30` has frames be that many milliseconds apart
//! - `core 2` shows that much core damage, and `tags 1` that many tags
//! - `steal offworld_office` and `score offworld_office` show that agenda going to
//!   a score area
//! - `damage net 2` does that to the cards in the grip, without the rules
//! - `show karuna` holds that card up
//! - `publicity 1` shows that much bad publicity
//! - `grip 9` shows that many cards in the grip
//! - `>-5,1,0` points the mouse at a place on the table, and `!` clicks there. In a
//!   film it moves there as a hand would
//! - `turn corp` and `turn runner` show whose turn it is, without playing it
//! - `type gamble` types that, and `scroll -3` turns the wheel
//! - `log` opens or closes the log, and `settings` the settings
//! - `speed fast` shows everything that much faster, and `flashing less` flashes less
//! - `ctrl` holds that key down until `ctrl up`, so `ctrl;type v;ctrl up` pastes
//! - `copy deck.txt` puts what is in that file on the clipboard
//! - `crash` crashes, to see what becomes of that with `--folder`
//! - `hold` presses the button there and `release` lets go, to drag a card

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use bevy::clipboard::Clipboard;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKeyCode};
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Capturing, Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{CursorMoved, WindowEvent};

use icebreach_engine::{DamageKind, Side, cards};
use icebreach_play::show::{Beat, BeatKind};
use icebreach_play::{Lesson, Matchup};

use crate::game::{Go, Happened, Pick, Playback, Screen, Table};
use crate::menu::Picked;
use crate::settings::{self, Backgrounds, Choice, Flashing, Settings, Speed};
use crate::table::at;

#[derive(Resource)]
pub struct Check {
    pub seed: Option<u64>,
    pub size: (u32, u32),
    pub played: usize,
    pub punishing: bool,
    pub matchup: Matchup,
    /// The side the player plays.
    pub side: Side,
    pub backgrounds: Option<Backgrounds>,
    /// Where to begin.
    pub screen: Option<Screen>,
    /// A lesson to begin.
    pub lesson: Option<Lesson>,
    /// The decks were asked for.
    decks: bool,
    folder: Option<PathBuf>,
    /// A finished game to show.
    pub game: Option<PathBuf>,
    script: Option<VecDeque<String>>,
    wait: f32,
    film: Option<Film>,
    mouse: Mouse,
}

/// Every frame that is being kept.
struct Film {
    folder: PathBuf,
    taken: usize,
    /// Where the mouse was in each.
    mouse: File,
}

impl Film {
    fn new(folder: &str) -> std::io::Result<Self> {
        let folder = PathBuf::from(folder);
        std::fs::create_dir_all(&folder)?;
        let mouse = File::create(folder.join("mouse.txt"))?;
        Ok(Self {
            folder,
            taken: 0,
            mouse,
        })
    }
}

/// Where the script has the mouse.
#[derive(Default)]
struct Mouse {
    at: Vec2,
    /// Where it is moving from and to, and how much of the way is done.
    going: Option<(Vec2, Vec2, f32)>,
    pressed: bool,
}

impl Mouse {
    /// Moves on for this long. Returns where it is now if it moved.
    fn go_on(&mut self, seconds: f32) -> Option<Vec2> {
        let (from, to, done) = self.going.as_mut()?;
        // Further takes longer, but not by as much.
        let takes = 0.25 + (from.distance(*to) / 1800.0).sqrt() * 0.5;
        *done = (*done + seconds / takes).min(1.0);
        // Slowly at first, and slower again as it gets there.
        self.at = from.lerp(*to, done.smoothstep(0.0, 1.0));
        if *done >= 1.0 {
            self.going = None;
        }
        Some(self.at)
    }
}

impl Check {
    pub fn from_args(mut args: impl Iterator<Item = String>) -> Self {
        let mut check = Self {
            seed: None,
            size: (1600, 900),
            played: 0,
            punishing: false,
            matchup: Matchup::ANARCH_AGAINST_WEYLAND,
            side: Side::Runner,
            backgrounds: None,
            screen: None,
            lesson: None,
            decks: false,
            folder: None,
            game: None,
            script: None,
            wait: 0.0,
            film: None,
            mouse: Mouse::default(),
        };
        while let Some(name) = args.next() {
            if name == "--punishing" {
                check.punishing = true;
                continue;
            }
            let Some(value) = args.next() else { break };
            match name.as_str() {
                "--decks" => {
                    let mut all = Matchup::ALL.into_iter();
                    let found = all.find(|matchup| matchup.to_string().contains(&value));
                    check.decks = found.is_some();
                    check.matchup = found.unwrap_or(check.matchup);
                }
                "--screen" => {
                    check.screen = match value.as_str() {
                        "home" => Some(Screen::Home),
                        "matchup" => Some(Screen::Matchup),
                        "decks" => Some(Screen::Decks),
                        "learn" => Some(Screen::Learn),
                        "credits" => Some(Screen::Credits),
                        "result" => Some(Screen::Result),
                        _ => Some(Screen::Game),
                    }
                }
                "--lesson" => check.lesson = Lesson::named(&value),
                "--side" if value == "corp" => check.side = Side::Corp,
                "--backgrounds" => check.backgrounds = Backgrounds::named(&value),
                "--game" => check.game = Some(value.into()),
                "--folder" => check.folder = Some(value.into()),
                "--seed" => check.seed = value.parse().ok(),
                "--played" => check.played = value.parse().unwrap_or(0),
                "--script" => check.script = Some(value.split(';').map(str::to_owned).collect()),
                "--size" => {
                    let sides = value.split_once('x');
                    let sides = sides.and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    check.size = sides.unwrap_or(check.size);
                }
                _ => {}
            }
        }
        check
    }

    /// Where to begin: at home, unless something was asked for that needs a game.
    pub fn begins(&self) -> Screen {
        let game = self.scripted() || self.seed.is_some() || self.played > 0;
        let usual = if game || self.decks || self.punishing {
            Screen::Game
        } else {
            Screen::Home
        };
        self.screen.unwrap_or(usual)
    }

    /// The decks that were asked for, or else those picked last. Nobody can ask
    /// for a level, so that stays.
    pub fn asked(&self, last: Picked) -> Picked {
        if !self.decks && !self.scripted() {
            return last;
        }
        Picked {
            you: self.side,
            level: last.level,
            ..self.matchup.into()
        }
    }

    /// Whether nobody is playing.
    pub fn scripted(&self) -> bool {
        self.script.is_some()
    }

    /// Where the game that is being played is kept.
    pub fn folder(&self) -> Option<PathBuf> {
        let usual = || (!self.scripted()).then(settings::folder).flatten();
        self.folder.clone().or_else(usual)
    }

    /// How time passes. A script gets the same steps on any computer, however
    /// slowly it draws.
    pub fn clock(&self) -> TimeUpdateStrategy {
        match self.script {
            Some(_) => every(80),
            None => TimeUpdateStrategy::Automatic,
        }
    }
}

/// Frames this many milliseconds apart.
const fn every(milliseconds: u64) -> TimeUpdateStrategy {
    TimeUpdateStrategy::ManualDuration(Duration::from_millis(milliseconds))
}

/// How long pictures and shaders may take to load.
const LOADING: Duration = Duration::from_secs(14);

/// Takes a picture of this frame, while filming.
pub fn film(mut commands: Commands, mut check: ResMut<Check>, window: Single<&Window>) {
    let check = &mut *check;
    let Some(film) = &mut check.film else {
        return;
    };
    let place = check.mouse.at / window.size();
    let pressed = u8::from(check.mouse.pressed);
    if let Err(error) = writeln!(film.mouse, "{} {} {pressed}", place.x, place.y) {
        warn!("Where the mouse is could not be written down: {error}");
    }
    let path = film.folder.join(format!("{:04}.png", film.taken));
    film.taken += 1;
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}

pub fn drive(
    mut commands: Commands,
    // However fast the game is shown.
    time: Res<Time<Real>>,
    mut started: Local<Option<std::time::Instant>>,
    mut check: ResMut<Check>,
    mut table: ResMut<Table>,
    playback: Res<Playback>,
    mut picks: MessageWriter<Pick>,
    taking: Query<(), With<Capturing>>,
    mut exit: MessageWriter<AppExit>,
    window: Single<Entity, With<Window>>,
    camera: Single<(&Camera, &GlobalTransform)>,
    mut mouse: MessageWriter<WindowEvent>,
    mut clipboard: ResMut<Clipboard>,
) {
    if check.script.is_none() {
        return;
    }
    let moved = |position| {
        WindowEvent::CursorMoved(CursorMoved {
            window: *window,
            position,
            delta: None,
        })
    };
    if let Some(position) = check.mouse.go_on(time.delta_secs()) {
        mouse.write(moved(position));
        return;
    }
    let started = started.get_or_insert_with(std::time::Instant::now);
    check.wait -= time.delta_secs();
    if started.elapsed() < LOADING || check.wait > 0.0 {
        return;
    }
    if check.film.is_none() && !taking.is_empty() {
        return;
    }
    let Some(step) = check.script.as_mut().and_then(VecDeque::pop_front) else {
        exit.write(AppExit::Success);
        return;
    };
    let key = |key_code, logical_key, state| KeyboardInput {
        key_code,
        logical_key,
        state,
        text: None,
        repeat: false,
        window: *window,
    };
    if let Some(folder) = step.strip_prefix("film ") {
        match Film::new(folder) {
            Ok(film) => check.film = Some(film),
            Err(error) => warn!("It could not be filmed: {error}"),
        }
    } else if let Some(pace) = step.strip_prefix("pace ") {
        commands.insert_resource(every(pace.parse().unwrap_or(80)));
    } else if step == "cut" {
        check.film = None;
    } else if let Some(path) = step.strip_prefix('@') {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(PathBuf::from(path)));
        // Until it starts being taken, nothing may change.
        check.wait = 0.2;
    } else if let Some(seconds) = step.strip_prefix('~') {
        check.wait = seconds.parse().unwrap_or(1.0);
    } else if let Some(spot) = step.strip_prefix('>') {
        let spot: Vec<f32> = spot.split(',').filter_map(|n| n.parse().ok()).collect();
        let [x, y, height] = spot[..] else { return };
        if let Ok(position) = camera.0.world_to_viewport(camera.1, at(x, y, height)) {
            if check.film.is_some() {
                check.mouse.going = Some((check.mouse.at, position, 0.0));
            } else {
                check.mouse.at = position;
                mouse.write(moved(position));
            }
        }
        check.wait = 0.2;
    } else if let Some(amount) = step.strip_prefix("core ") {
        table.scene.core_damage = amount.parse().unwrap_or(0);
    } else if let Some(card) = step.strip_prefix("show ") {
        table.show = cards::find(card).map(|def| def.id);
    } else if let Some(amount) = step.strip_prefix("tags ") {
        table.scene.tags = amount.parse().unwrap_or(0);
    } else if let Some((kind, amount)) = step
        .strip_prefix("damage ")
        .and_then(|it| it.split_once(' '))
    {
        let kind = match kind {
            "net" => DamageKind::Net,
            "meat" => DamageKind::Meat,
            _ => DamageKind::Core,
        };
        let amount: u32 = amount.parse().unwrap_or(1);
        let scene = &table.scene;
        let hit = scene.hand.iter().take(amount as usize);
        let beat = Beat {
            kind: BeatKind::Damage(kind),
            runner: true,
            amount,
            cards: hit.map(|card| card.name).collect(),
            maximum_hand_size: scene.maximum_hand_size,
            log: table.log.clone(),
            ..Beat::default()
        };
        table.play(&beat);
        commands.write_message(Happened(beat));
    } else if let Some((how, agenda)) = step.split_once(' ')
        && matches!(how, "steal" | "score")
        && let Some(agenda) = cards::find(agenda)
    {
        let points = agenda.points();
        let runner = how == "steal";
        let scene = &mut table.scene;
        let kind = if runner {
            scene.stolen.push(agenda.id);
            scene.points += points;
            BeatKind::Stolen
        } else {
            scene.board.scored.push(agenda.id);
            scene.board.points += points;
            BeatKind::Scored
        };
        commands.write_message(Happened(Beat {
            kind,
            runner,
            amount: points,
            cards: vec![agenda.id],
            ..Beat::default()
        }));
    } else if let Some(amount) = step.strip_prefix("publicity ") {
        table.scene.board.bad_publicity = amount.parse().unwrap_or(0);
    } else if let Some(count) = step.strip_prefix("grip ") {
        let hand = &mut table.scene.hand;
        let held = hand.clone();
        let count = count.parse().unwrap_or(held.len());
        let copies = held.iter().cycle().take(count).cloned();
        *hand = copies.collect();
        for (number, card) in hand.iter_mut().enumerate().skip(held.len()) {
            card.id = format!("copy {number}");
        }
    } else if let Some(side) = step.strip_prefix("turn ") {
        table.scene.runners_turn = side == "runner";
    } else if let Some(words) = step.strip_prefix("type ") {
        for letter in words.chars() {
            commands.write_message(KeyboardInput {
                key_code: KeyCode::Unidentified(NativeKeyCode::Unidentified),
                logical_key: Key::Character(letter.to_string().into()),
                state: ButtonState::Pressed,
                text: Some(letter.to_string().into()),
                repeat: false,
                window: *window,
            });
        }
        check.wait = 0.2;
    } else if step == "log" {
        let letter = Key::Character("l".into());
        for state in [ButtonState::Pressed, ButtonState::Released] {
            commands.write_message(key(KeyCode::KeyL, letter.clone(), state));
        }
        check.wait = 0.2;
    } else if step == "crash" {
        panic!("a script asked for this");
    } else if step == "settings" {
        picks.write(Pick::Go(Go::Settings));
        check.wait = 0.2;
    } else if let Some(speed) = step.strip_prefix("speed ").and_then(Speed::named) {
        commands.queue(move |world: &mut World| world.resource_mut::<Settings>().speed = speed);
    } else if let Some(flashing) = step.strip_prefix("flashing ").and_then(Flashing::named) {
        commands
            .queue(move |world: &mut World| world.resource_mut::<Settings>().flashing = flashing);
    } else if step == "ctrl" || step == "ctrl up" {
        let state = if step == "ctrl" {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        };
        commands.write_message(key(KeyCode::ControlLeft, Key::Control, state));
        check.wait = 0.2;
    } else if let Some(file) = step.strip_prefix("copy ") {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if let Err(error) = clipboard.set_text(text) {
            warn!("{file} could not be copied: {error}");
        }
    } else if let Some(turns) = step.strip_prefix("scroll ") {
        commands.write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: turns.parse().unwrap_or(0.0),
            window: *window,
            phase: TouchPhase::Moved,
        });
        check.wait = 0.2;
    } else if step == "!" || step == "hold" || step == "release" {
        check.mouse.pressed = step != "release";
        let state = if check.mouse.pressed {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        };
        let button = MouseButtonInput {
            button: MouseButton::Left,
            state,
            window: *window,
        };
        // One is for pointing, the other for whether it is held.
        mouse.write(WindowEvent::MouseButtonInput(button));
        commands.write_message(button);
        check.wait = 0.2;
        if let Some(script) = &mut check.script
            && step == "!"
        {
            script.push_front("release".to_owned());
        }
    } else if playback.busy() {
        if let Some(script) = &mut check.script {
            script.push_front(step);
        }
    } else {
        let options = table.options();
        let begins = |option: &icebreach_play::show::Shown| option.label.starts_with(&step);
        if let Some(number) = options.iter().position(begins) {
            picks.write(Pick::Option(number));
            check.wait = 0.1;
        } else {
            let labels = options.iter().map(|option| option.label.as_str());
            let labels: Vec<&str> = labels.collect();
            warn!("{step:?} is not in {:?}: {labels:?}", table.asking());
        }
    }
}

#[cfg(test)]
mod tests {
    use icebreach_play::Level;

    use super::*;

    #[test]
    fn asking_for_decks_leaves_the_opponent_as_good_as_it_was() {
        let last = Picked {
            level: Level::Easy,
            ..Picked::default()
        };
        let asked = |args: &str| Check::from_args(args.split_whitespace().map(str::to_owned));
        assert_eq!(asked("").asked(last), last);
        let decks = Matchup::ALL[5].to_string();
        let words = asked(&format!("--decks {decks}")).asked(last);
        assert_ne!(words, last);
        assert_eq!(words.level, Level::Easy);
    }
}
