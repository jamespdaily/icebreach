//! What the game sounds like. Every sound is made by `tools/sounds.py`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use bevy::audio::{AddAudioSource, ChannelCount, Decodable, Sample, SampleRate, Source, Volume};
use bevy::prelude::*;
use icebreach_engine::{DamageKind, Side};
use icebreach_play::show::{Beat, BeatKind, Scene};

use crate::cards::Landed;
use crate::game::{Finished, Happened, Screen, Table};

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
            // It is heard again as it lands.
            BeatKind::Installed if !beat.cards.is_empty() && !beat.is_by(you) => Self::Play,
            BeatKind::CreditsGained if some => Self::Credit,
            BeatKind::Advanced => Self::Advance,
            BeatKind::Trashed | BeatKind::TrashedFromDeck | BeatKind::Discarded => Self::Trash,
            BeatKind::Rezzed if beat.ice.is_some() => Self::RezIce,
            BeatKind::Rezzed => Self::Rez,
            BeatKind::Turn if beat.is_by(you) => Self::Turn,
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
            BeatKind::Damage(DamageKind::Net) if some => Self::NetDamage,
            BeatKind::Damage(DamageKind::Meat) if some => Self::MeatDamage,
            BeatKind::Damage(DamageKind::Core) if some => Self::CoreDamage,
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

/// Every sound in the order of `Sound`, kept ready so that none comes late.
#[derive(Resource)]
struct Sounds([Handle<AudioSource>; Sound::ALL.len()]);

impl FromWorld for Sounds {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self(Sound::ALL.map(|sound| assets.load(sound.file())))
    }
}

/// The parts of the hum behind a game.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hum {
    City,
    /// The bass that runs along with the Runner.
    Run,
    /// What gets on their nerves the deeper they are.
    Deep,
}

impl Hum {
    const ALL: [Self; 3] = [Self::City, Self::Run, Self::Deep];

    const fn file(self) -> &'static str {
        match self {
            Self::City => "sounds/city.ogg",
            Self::Run => "sounds/city_run.ogg",
            Self::Deep => "sounds/city_deep.ogg",
        }
    }

    /// How much of it there is, by how deep a run is if there is one.
    fn share(self, run: Option<f32>) -> f32 {
        match (self, run) {
            (Self::City, _) => 1.0,
            (_, None) => 0.0,
            (Self::Run, Some(deep)) => 0.6 + 0.4 * deep,
            (Self::Deep, Some(deep)) => deep,
        }
    }
}

/// How much of the ice the run has behind it, from 0 to 1, if there is a run.
/// Facing a piece of ice is halfway past it. A game that ended during a run still
/// shows it, but it is over.
fn depth(scene: &Scene) -> Option<f32> {
    let run = scene.run.as_ref().filter(|_| scene.ending.is_none())?;
    let mut servers = scene.board.servers.iter();
    let server = servers.find(|server| server.name == run.server);
    let ice = server.map_or(0, |server| server.ice.len());
    let left = run.ahead as f32 + if run.at_ice { 0.5 } else { 0.0 };
    Some((1.0 - left / ice.max(1) as f32).clamp(0.0, 1.0))
}

pub fn plugin(app: &mut App) {
    app.add_audio_source::<Mix>()
        .init_resource::<Sounds>()
        .init_resource::<Wanted>()
        .add_systems(Update, (begin_hum, (sound, hum).after(crate::game::play)));
}

/// How loud each part of the hum should be, as the bits of a number. The sound
/// card's thread reads it.
#[derive(Resource, Clone, Default)]
struct Wanted(Arc<[AtomicU32; Hum::ALL.len()]>);

/// All of the hum as one sound. The parts share a beat, and as sounds of their
/// own they would drift apart: each is fitted to the sound card packet by
/// packet, and loses a little every time.
#[derive(Asset, TypePath)]
struct Mix {
    parts: [AudioSource; Hum::ALL.len()],
    wanted: Wanted,
}

impl Decodable for Mix {
    type Decoder = Mixing;

    fn decoder(&self) -> Mixing {
        let round = |part: &AudioSource| -> Round { Box::new(part.decoder().repeat_infinite()) };
        Mixing {
            parts: self.parts.each_ref().map(round),
            wanted: self.wanted.clone(),
            loud: [0.0; Hum::ALL.len()],
            right: false,
        }
    }
}

type Round = Box<dyn Source<Item = Sample> + Send>;

/// The hum while it plays.
struct Mixing {
    parts: [Round; Hum::ALL.len()],
    wanted: Wanted,
    /// How loud each part is now.
    loud: [f32; Hum::ALL.len()],
    /// Whether the next sample is for the right ear.
    right: bool,
}

impl Mixing {
    const RATE: u32 = 48_000;
    /// How much louder or quieter a part can get with each sample.
    const STEP: f32 = 1.0 / (1.5 * Self::RATE as f32);
}

impl Iterator for Mixing {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        if !self.right {
            for (loud, wanted) in self.loud.iter_mut().zip(&*self.wanted.0) {
                let wanted = f32::from_bits(wanted.load(Ordering::Relaxed));
                *loud += (wanted - *loud).clamp(-Self::STEP, Self::STEP);
            }
        }
        self.right = !self.right;
        // It waits where it is until it is heard again.
        if self.loud == [0.0; Hum::ALL.len()] {
            return Some(0.0);
        }
        let parts = self.parts.iter_mut().zip(self.loud);
        Some(
            parts
                .map(|(part, loud)| part.next().unwrap_or(0.0) * loud)
                .sum(),
        )
    }
}

impl Source for Mixing {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).expect("two ears")
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(Self::RATE).expect("not zero")
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// Plays the hum once all its parts are there. It is silent at first.
fn begin_hum(
    mut commands: Commands,
    assets: Res<AssetServer>,
    sources: Res<Assets<AudioSource>>,
    wanted: Res<Wanted>,
    mut mixes: ResMut<Assets<Mix>>,
    mut coming: Local<Option<[Handle<AudioSource>; Hum::ALL.len()]>>,
) {
    if !mixes.is_empty() {
        return;
    }
    let coming = coming.get_or_insert_with(|| Hum::ALL.map(|part| assets.load(part.file())));
    let [Some(city), Some(run), Some(deep)] = coming.each_ref().map(|part| sources.get(part))
    else {
        return;
    };
    let mix = mixes.add(Mix {
        parts: [city, run, deep].map(Clone::clone),
        wanted: wanted.clone(),
    });
    commands.spawn(AudioPlayer(mix));
}

/// Brings the hum in when a game begins, tightens it during a run, and takes it
/// away after.
fn hum(table: Res<Table>, volumes: Res<Volumes>, wanted: Res<Wanted>) {
    let loud = if table.on == Screen::Game {
        volumes.background.factor()
    } else {
        0.0
    };
    let run = depth(&table.scene);
    for (part, wanted) in Hum::ALL.into_iter().zip(&*wanted.0) {
        wanted.store((loud * part.share(run)).to_bits(), Ordering::Relaxed);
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
    mut landed: MessageReader<Landed>,
    mut finished: MessageReader<Finished>,
    mut last: Local<Option<(Sound, f32)>>,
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
        let quiet = sound.common() && !beat.is_by(you);
        heard.push((sound, if quiet { THEIRS } else { 1.0 }));
    }
    if let Some(landed) = landed.read().max_by(|a, b| a.force.total_cmp(&b.force)) {
        let sound = Sound::Install;
        let quiet = sound.common() && landed.side != you;
        heard.push((sound, if quiet { THEIRS } else { 1.0 }));
    }
    for &Finished { won } in finished.read() {
        heard.push((if won { Sound::Win } else { Sound::Lose }, 1.0));
    }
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
        commands.spawn((
            AudioPlayer(sounds.0[sound as usize].clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(loud * how)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use icebreach_play::{Level, Matchup, Session};

    use super::*;

    const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");

    fn read(file: &str) -> AudioSource {
        let bytes = std::fs::read(Path::new(ASSETS).join(file)).expect("the sound is there");
        AudioSource {
            bytes: bytes.into(),
        }
    }

    /// How many samples there are for both ears.
    fn length(file: &str) -> usize {
        read(file).decoder().count() / 2
    }

    #[test]
    fn the_hum_is_silent_until_it_is_wanted_and_then_goes_round() {
        let mix = Mix {
            parts: Hum::ALL.map(|part| read(part.file())),
            wanted: Wanted::default(),
        };
        let mut playing = mix.decoder();
        assert!(playing.by_ref().take(1000).all(|sample| sample == 0.0));
        for wanted in &*mix.wanted.0 {
            wanted.store(0.5_f32.to_bits(), Ordering::Relaxed);
        }
        let round = 2 * 16 * 48_000;
        let first: Vec<_> = playing.by_ref().take(round).collect();
        let second: Vec<_> = playing.by_ref().take(round).collect();
        // It has come in by then.
        let after = round / 8;
        assert!(first[after..] == second[after..]);
        assert!(second.iter().any(|sample| sample.abs() > 0.05));
        assert!(second.iter().all(|sample| sample.abs() < 0.5));
    }

    #[test]
    fn every_sound_is_there_and_can_be_played() {
        let mut files: BTreeSet<_> = Hum::ALL.map(|part| part.file().to_owned()).into();
        for (place, sound) in Sound::ALL.into_iter().enumerate() {
            assert_eq!(sound as usize, place);
            assert!(length(sound.file()) > 0, "{sound:?}");
            files.insert(sound.file().to_owned());
        }
        assert_eq!(files.len(), Sound::ALL.len() + Hum::ALL.len());
        let folder = std::fs::read_dir(Path::new(ASSETS).join("sounds")).expect("a folder");
        let there = folder.map(|file| {
            let name = file.expect("a file").file_name();
            format!("sounds/{}", name.to_string_lossy())
        });
        assert_eq!(there.collect::<BTreeSet<_>>(), files);
    }

    #[test]
    fn the_hum_goes_round_together_and_without_a_gap() {
        for part in Hum::ALL {
            assert_eq!(length(part.file()), 16 * 48_000, "{part:?}");
        }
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
                // All there is to hear is that it lands, which says no more.
                assert_eq!(Sound::of(&beat, Side::Runner), None);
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

    #[test]
    fn the_hum_tightens_on_the_way_to_the_server() {
        let mut steps = BTreeSet::new();
        for (seed, matchup) in Matchup::ALL.into_iter().enumerate() {
            let mut session = Session::between(matchup, seed as u64);
            for turn in 0..160 {
                let scene = session.scene();
                let Some(prompt) = &scene.prompt else {
                    break;
                };
                session.choose((turn * 31 + seed * 17) % prompt.options.len());
                let deep = depth(&scene);
                assert_eq!(deep.is_some(), scene.run.is_some());
                let (Some(run), Some(deep)) = (&scene.run, deep) else {
                    continue;
                };
                assert!((0.0..=1.0).contains(&deep));
                assert!(deep == 1.0 || !run.successful, "nothing is left to pass");
                assert!(deep < 1.0 || !run.at_ice, "there is ice in the way");
                steps.insert((deep * 100.0) as u32);
            }
        }
        assert!(steps.len() > 3, "{steps:?}");
        for part in [Hum::Run, Hum::Deep] {
            assert_eq!(part.share(None), 0.0);
            assert!(part.share(Some(0.2)) < part.share(Some(0.8)));
        }
        assert_eq!(Hum::City.share(None), Hum::City.share(Some(1.0)));
    }

    #[test]
    fn a_game_that_ends_during_a_run_lets_the_hum_relax() {
        let mut during = 0;
        for (seed, matchup) in Matchup::ALL.into_iter().enumerate() {
            let mut table = Table::played_out(matchup.players(), Level::Hard, seed as u64);
            table.look_back();
            assert!(table.scene.ending.is_some());
            during += u32::from(table.scene.run.is_some());
            assert_eq!(depth(&table.scene), None);
        }
        assert!(during > 0);
    }
}
