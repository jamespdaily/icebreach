//! What the game sounds like. Every sound is made by `tools/sounds.py`.

use bevy::audio::Volume;
use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::show::{Beat, BeatKind};

use crate::game::{Happened, Screen, Table};

/// How loud something is, as the player chose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Loudness {
    Off,
    Low,
    #[default]
    Medium,
    High,
}

impl Loudness {
    pub const ALL: [Self; 4] = [Self::Off, Self::Low, Self::Medium, Self::High];

    /// What it is called in the file with the settings.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|loud| loud.word() == word)
    }

    pub const fn says(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    const fn factor(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Low => 0.25,
            Self::Medium => 0.5,
            Self::High => 0.8,
        }
    }
}

/// How loud the game is.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Volumes {
    /// What happens in the game.
    pub effects: Loudness,
    /// The hum of the city behind it.
    pub background: Loudness,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sound {
    Draw,
    Play,
    Install,
    Credit,
    Advance,
    Trash,
    Rez,
    Turn,
    Run,
    RezIce,
    Encounter,
    Broken,
    Fires,
    Passed,
    Breach,
    Access,
    JackOut,
    NetDamage,
    MeatDamage,
    CoreDamage,
    Tag,
    Steal,
    Score,
    OwnScore,
    Win,
    Lose,
}

impl Sound {
    const ALL: [Self; 26] = [
        Self::Draw,
        Self::Play,
        Self::Install,
        Self::Credit,
        Self::Advance,
        Self::Trash,
        Self::Rez,
        Self::Turn,
        Self::Run,
        Self::RezIce,
        Self::Encounter,
        Self::Broken,
        Self::Fires,
        Self::Passed,
        Self::Breach,
        Self::Access,
        Self::JackOut,
        Self::NetDamage,
        Self::MeatDamage,
        Self::CoreDamage,
        Self::Tag,
        Self::Steal,
        Self::Score,
        Self::OwnScore,
        Self::Win,
        Self::Lose,
    ];

    const fn file(self) -> &'static str {
        match self {
            Self::Draw => "sounds/draw.ogg",
            Self::Play => "sounds/play.ogg",
            Self::Install => "sounds/install.ogg",
            Self::Credit => "sounds/credit.ogg",
            Self::Advance => "sounds/advance.ogg",
            Self::Trash => "sounds/trash.ogg",
            Self::Rez => "sounds/rez.ogg",
            Self::Turn => "sounds/turn.ogg",
            Self::Run => "sounds/run.ogg",
            Self::RezIce => "sounds/rez_ice.ogg",
            Self::Encounter => "sounds/encounter.ogg",
            Self::Broken => "sounds/broken.ogg",
            Self::Fires => "sounds/fires.ogg",
            Self::Passed => "sounds/passed.ogg",
            Self::Breach => "sounds/breach.ogg",
            Self::Access => "sounds/access.ogg",
            Self::JackOut => "sounds/jack_out.ogg",
            Self::NetDamage => "sounds/net_damage.ogg",
            Self::MeatDamage => "sounds/meat_damage.ogg",
            Self::CoreDamage => "sounds/core_damage.ogg",
            Self::Tag => "sounds/tag.ogg",
            Self::Steal => "sounds/steal.ogg",
            Self::Score => "sounds/score.ogg",
            Self::OwnScore => "sounds/own_score.ogg",
            Self::Win => "sounds/win.ogg",
            Self::Lose => "sounds/lose.ogg",
        }
    }

    /// What something sounds like to this player.
    ///
    /// It must not tell a Runner more than the table does: whatever the Corp
    /// installs facedown sounds the same.
    fn of(beat: &Beat, you: Side) -> Option<Self> {
        let some = beat.amount > 0;
        Some(match beat.kind {
            BeatKind::Drew => Self::Draw,
            BeatKind::Played => Self::Play,
            BeatKind::Installed => Self::Install,
            BeatKind::CreditsGained if some => Self::Credit,
            BeatKind::Advanced => Self::Advance,
            BeatKind::Trashed | BeatKind::TrashedFromDeck | BeatKind::Discarded => Self::Trash,
            BeatKind::Rezzed if beat.ice.is_some() => Self::RezIce,
            BeatKind::Rezzed => Self::Rez,
            BeatKind::Turn if beat.runner == (you == Side::Runner) => Self::Turn,
            BeatKind::RunBegan => Self::Run,
            BeatKind::IceEncountered => Self::Encounter,
            BeatKind::SubroutineBroken => Self::Broken,
            BeatKind::SubroutineFired => Self::Fires,
            // How many of the ice was rezzed.
            BeatKind::IcePassed if some => Self::Passed,
            BeatKind::RunSucceeded => Self::Breach,
            BeatKind::Accessed => Self::Access,
            BeatKind::JackedOut => Self::JackOut,
            // How many of the runs were successful.
            BeatKind::RunEnded if !some => Self::JackOut,
            BeatKind::NetDamage if some => Self::NetDamage,
            BeatKind::MeatDamage if some => Self::MeatDamage,
            BeatKind::CoreDamage if some => Self::CoreDamage,
            BeatKind::TagsTaken if some => Self::Tag,
            BeatKind::Stolen => Self::Steal,
            BeatKind::Scored if you == Side::Corp => Self::OwnScore,
            BeatKind::Scored => Self::Score,
            _ => return None,
        })
    }

    /// Whether it says again what was just heard.
    fn repeats(self, last: Option<Self>) -> bool {
        match self {
            // Ice that was just rezzed has made its entrance.
            Self::Encounter => last == Some(Self::RezIce),
            // Jacking out ends the run as well.
            Self::JackOut => last == Some(Self::JackOut),
            _ => false,
        }
    }

    /// Whether it is heard all the time, and so should not be in the way when
    /// it is the opponent's.
    const fn common(self) -> bool {
        matches!(
            self,
            Self::Draw | Self::Play | Self::Install | Self::Credit | Self::Advance | Self::Trash
        )
    }
}

/// The opponent's common sounds are this much quieter.
const THEIRS: f32 = 0.6;

/// The same sound twice within this many seconds is heard once.
const TOGETHER: f32 = 0.06;

/// Every sound, kept ready so that none comes late.
#[derive(Resource)]
struct Sounds(Vec<(Sound, Handle<AudioSource>)>);

impl FromWorld for Sounds {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let ready = Sound::ALL.map(|sound| (sound, assets.load(sound.file())));
        Self(ready.into())
    }
}

/// The hum of the city.
#[derive(Component)]
struct City;

pub fn plugin(app: &mut App) {
    app.init_resource::<Sounds>()
        .add_systems(Startup, begin_city)
        .add_systems(Update, (sound.after(crate::game::play), hum));
}

fn begin_city(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn((
        City,
        AudioPlayer::new(assets.load("sounds/city.ogg")),
        PlaybackSettings::LOOP.with_volume(Volume::SILENT).paused(),
    ));
}

/// Brings the city in when a game begins, and takes it away after.
fn hum(
    time: Res<Time>,
    table: Res<Table>,
    volumes: Res<Volumes>,
    // There is none on a computer that can't play sounds.
    city: Option<Single<&mut AudioSink, With<City>>>,
) {
    let Some(mut city) = city else {
        return;
    };
    let wanted = if table.on == Screen::Game {
        volumes.background.factor()
    } else {
        0.0
    };
    let now = city.volume().to_linear();
    if now != wanted {
        let step = time.delta_secs() / 1.5;
        city.set_volume(Volume::Linear(now + (wanted - now).clamp(-step, step)));
    }
    if now == 0.0 && wanted == 0.0 {
        city.pause();
    } else {
        city.play();
    }
}

/// Lets the player hear what happens on the table.
fn sound(
    mut commands: Commands,
    time: Res<Time>,
    table: Res<Table>,
    volumes: Res<Volumes>,
    sounds: Res<Sounds>,
    mut happened: MessageReader<Happened>,
    mut last: Local<Option<(Sound, f32)>>,
    mut over: Local<bool>,
    mut chosen: Local<Option<Loudness>>,
) {
    let you = table.scene.you;
    let now = time.elapsed_secs();
    let mut heard: Vec<(Sound, f32)> = Vec::new();
    for Happened(beat) in happened.read() {
        let Some(sound) = Sound::of(beat, you) else {
            continue;
        };
        let before = last.replace((sound, now));
        let together = before.is_some_and(|(it, when)| it == sound && now - when < TOGETHER);
        if together || sound.repeats(before.map(|(it, _)| it)) {
            continue;
        }
        let mine = beat.runner == (you == Side::Runner);
        let quiet = sound.common() && !mine;
        heard.push((sound, if quiet { THEIRS } else { 1.0 }));
    }
    let ended = table.on == Screen::Game && table.scene.ending.is_some();
    if ended && !*over {
        heard.push((if table.won() { Sound::Win } else { Sound::Lose }, 1.0));
    }
    *over = ended;
    // Whoever changes how loud it is wants to know how loud that is.
    let before = chosen.replace(volumes.effects);
    if before.is_some_and(|before| before != volumes.effects) {
        heard.push((Sound::Credit, 1.0));
    }
    let loud = volumes.effects.factor();
    if loud == 0.0 {
        return;
    }
    for (sound, how) in heard {
        if let Some((_, source)) = sounds.0.iter().find(|(it, _)| *it == sound) {
            commands.spawn((
                AudioPlayer(source.clone()),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(loud * how)),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use bevy::audio::Decodable;

    use super::*;

    const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");

    /// How many samples there are for both ears.
    fn length(file: &str) -> usize {
        let bytes = std::fs::read(Path::new(ASSETS).join(file)).expect("the sound is there");
        let source = AudioSource {
            bytes: bytes.into(),
        };
        source.decoder().count() / 2
    }

    #[test]
    fn every_sound_is_there_and_can_be_played() {
        let mut files = BTreeSet::from(["sounds/city.ogg".to_owned()]);
        for sound in Sound::ALL {
            assert!(length(sound.file()) > 0, "{sound:?}");
            files.insert(sound.file().to_owned());
        }
        assert_eq!(files.len(), Sound::ALL.len() + 1);
        let folder = std::fs::read_dir(Path::new(ASSETS).join("sounds")).expect("a folder");
        let there = folder.map(|file| {
            let name = file.expect("a file").file_name();
            format!("sounds/{}", name.to_string_lossy())
        });
        assert_eq!(there.collect::<BTreeSet<_>>(), files);
    }

    #[test]
    fn the_city_goes_round_without_a_gap() {
        assert_eq!(length("sounds/city.ogg"), 16 * 48_000);
    }

    #[test]
    fn a_runner_does_not_hear_what_was_installed_facedown() {
        // Ice has its place in the row, and anything else has none.
        for index in 0..3 {
            for server in ["HQ", "Server 1"] {
                let beat = Beat {
                    kind: BeatKind::Installed,
                    index,
                    server: server.to_owned(),
                    ..Beat::default()
                };
                assert_eq!(Sound::of(&beat, Side::Runner), Some(Sound::Install));
            }
        }
    }

    #[test]
    fn only_your_own_turn_and_your_own_agendas_are_good_news() {
        let beat = |kind, runner| Beat {
            kind,
            runner,
            ..Beat::default()
        };
        let turn = |runner, you| Sound::of(&beat(BeatKind::Turn, runner), you);
        assert_eq!(turn(true, Side::Runner), Some(Sound::Turn));
        assert_eq!(turn(false, Side::Runner), None);
        assert_eq!(turn(false, Side::Corp), Some(Sound::Turn));
        let scored = |you| Sound::of(&beat(BeatKind::Scored, false), you);
        assert_eq!(scored(Side::Corp), Some(Sound::OwnScore));
        assert_eq!(scored(Side::Runner), Some(Sound::Score));
    }

    #[test]
    fn nothing_is_said_twice() {
        assert!(Sound::Encounter.repeats(Some(Sound::RezIce)));
        assert!(!Sound::Encounter.repeats(Some(Sound::Run)));
        assert!(Sound::JackOut.repeats(Some(Sound::JackOut)));
        assert!(!Sound::Broken.repeats(Some(Sound::Broken)));
    }
}
