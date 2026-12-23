//! The game being played, and playing out what each choice led to one step at a
//! time.

use std::collections::VecDeque;

use bevy::prelude::*;
use icebreach_play::show::{Beat, Name, RunShown, Scene, Shown, TollShown, agenda_points};
use icebreach_play::{Matchup, Session};

/// What is on the table right now. While a choice plays out, this is behind
/// the rules engine and catches up one beat at a time.
#[derive(Resource)]
pub struct Table {
    matchup: Matchup,
    session: Session,
    pub scene: Scene,
    /// A card held up for everyone to see.
    pub show: Option<Name>,
    /// The line saying what just happened.
    pub caption: String,
    /// The card whose several uses are being listed.
    pub menu: Option<String>,
}

/// What is still to be played out.
#[derive(Resource, Default)]
pub struct Playback {
    beats: VecDeque<Beat>,
    wait: f32,
    /// Whether the table has caught up with the rules engine.
    behind: bool,
}

/// Something has just happened on the table.
#[derive(Message, Clone)]
pub struct Happened(pub Beat);

/// The player picked one of the options, by its number.
#[derive(Message, Clone, Copy)]
pub enum Pick {
    Option(usize),
    /// Lists the ways a card can be used.
    Menu(usize),
    CloseMenu,
    Undo,
    NewGame,
    /// A new game between the other two.
    OtherDecks,
}

/// The option the player is pointing at.
#[derive(Resource, Default, PartialEq)]
pub struct Preview(pub Option<usize>);

impl Playback {
    /// Whether something is still playing out, so nothing can be picked.
    pub fn busy(&self) -> bool {
        self.behind
    }
}

impl Table {
    pub fn new(matchup: Matchup, seed: u64) -> Self {
        Self::playing(matchup, Session::between(matchup, seed))
    }

    pub fn playing(matchup: Matchup, session: Session) -> Self {
        Self {
            matchup,
            scene: session.scene(),
            session,
            show: None,
            caption: String::new(),
            menu: None,
        }
    }

    /// Plays on for some choices without showing them: it builds up a rig and
    /// otherwise takes credits.
    pub fn skip(&mut self, choices: usize) {
        for _ in 0..choices {
            let wanted = [
                "Install",
                "Play Sure",
                "Use",
                "Keep",
                "End turn",
                "Gain",
                "Don't",
            ];
            let options = self.options();
            let find = |start: &&str| options.iter().position(|o| o.label.starts_with(start));
            let pick = wanted.iter().find_map(find).unwrap_or(0);
            self.session.choose(pick);
            self.catch_up();
        }
    }

    pub fn options(&self) -> &[Shown] {
        self.scene
            .prompt
            .as_ref()
            .map_or(&[], |prompt| &prompt.options)
    }

    pub fn asking(&self) -> &str {
        self.scene.prompt.as_ref().map_or("", |prompt| &prompt.kind)
    }

    /// The numbers of the options about a card. While the player is choosing
    /// what a card goes on, that includes picking the thing it would go on.
    pub fn about_card(&self, id: &str) -> Vec<usize> {
        let onto = |option: &Shown| {
            self.menu.is_some() && option.card == self.menu && option.onto.as_deref() == Some(id)
        };
        let options = self.options().iter().enumerate();
        options
            .filter(|(_, option)| option.card.as_deref() == Some(id) || onto(option))
            .map(|(number, _)| number)
            .collect()
    }

    /// The number of the option to pick a server.
    pub fn about_server(&self, name: &str) -> Option<usize> {
        self.options()
            .iter()
            .position(|option| option.server.as_deref() == Some(name))
    }

    /// The number of the only option of its kind, such as ending the turn.
    pub fn only(&self, group: &str, label: &str) -> Option<usize> {
        let mut options = self.options().iter();
        options.position(|option| option.group == group && option.label == label)
    }

    /// What it would take to break everything on the way into a server.
    pub fn forecast(&self, server: &str) -> Vec<TollShown> {
        self.session.forecast(server)
    }

    /// Whether options are picked on the table itself, not from a list.
    pub fn picked_in_place(&self) -> bool {
        matches!(
            self.asking(),
            "Action" | "EndTurn" | "Discard" | "Server" | "TrashFromGrip"
        )
    }

    /// Changes the table to show a beat, and returns how many seconds to leave
    /// it before the next.
    fn play(&mut self, beat: &Beat) -> f32 {
        if let Some(board) = &beat.board {
            self.scene.board = board.clone();
        }
        if let Some(rig) = &beat.rig {
            self.scene.rig.clone_from(rig);
        }
        if !beat.say.is_empty() {
            self.caption.clone_from(&beat.say);
        }
        let first = beat.cards.first().copied();
        let scene = &mut self.scene;
        match (beat.kind, beat.runner) {
            ("credits_gained", true) => {
                scene.credits += beat.amount;
                0.25
            }
            ("credits_gained", false) => {
                if beat.board.is_none() {
                    scene.board.credits += beat.amount;
                }
                if beat.say.is_empty() { 0.2 } else { 0.8 }
            }
            ("credits_spent", true) => {
                scene.credits = scene.credits.saturating_sub(beat.amount);
                0.14
            }
            ("credits_spent", false) => {
                scene.board.credits = scene.board.credits.saturating_sub(beat.amount);
                0.06
            }
            ("clicks_gained", true) => {
                scene.clicks = beat.amount;
                0.0
            }
            ("clicks_spent", true) => {
                scene.clicks = scene.clicks.saturating_sub(beat.amount);
                0.08
            }
            ("clicks_gained", false) => {
                scene.board.clicks += beat.amount;
                0.0
            }
            ("clicks_spent", false) => {
                scene.board.clicks = scene.board.clicks.saturating_sub(beat.amount);
                0.0
            }
            ("mulliganed", true) => {
                scene.hand.clear();
                0.7
            }
            ("played", runner) => {
                if runner {
                    self.leave_hand(first);
                }
                self.show = first;
                if runner { 0.95 } else { 1.7 }
            }
            ("installed", true) => {
                self.leave_hand(first);
                self.show = first;
                0.75
            }
            ("installed", false) => 1.05,
            ("advanced", _) => 0.95,
            ("drew", true) => {
                // The new cards get their real ids once the table catches up.
                let drawn = beat.cards.iter().enumerate().map(|(i, &name)| {
                    icebreach_play::show::CardShown {
                        id: format!("drawn {} {i}", scene.hand.len()),
                        name,
                        kind: "",
                        cost: 0,
                        credits: 0,
                        virus: 0,
                        host: None,
                        strength: None,
                        style: "",
                    }
                });
                let drawn: Vec<_> = drawn.collect();
                scene.deck = scene.deck.saturating_sub(drawn.len());
                scene.hand.extend(drawn);
                0.5
            }
            ("drew", false) => 0.2,
            ("discarded" | "damage" | "core_damage", true) => {
                for &name in &beat.cards {
                    self.leave_hand(Some(name));
                    self.scene.heap.push(name);
                }
                if beat.kind == "core_damage" {
                    self.scene.core_damage += beat.amount;
                    self.scene.maximum_hand_size -= beat.amount.cast_signed();
                }
                if beat.kind == "discarded" { 0.5 } else { 1.5 }
            }
            ("tags_taken", _) => {
                scene.tags += beat.amount;
                1.2
            }
            ("tags_removed", _) => {
                scene.tags = scene.tags.saturating_sub(beat.amount);
                0.4
            }
            ("discarded", false) => 0.7,
            ("run_began", _) => {
                let servers = &scene.board.servers;
                let ahead = servers
                    .iter()
                    .find(|server| server.name == beat.server)
                    .map_or(0, |server| server.ice.len());
                scene.run = Some(RunShown {
                    server: beat.server.clone(),
                    ice: None,
                    at_ice: false,
                    encountering: false,
                    broken: Vec::new(),
                    ahead,
                    successful: false,
                });
                self.show = None;
                self.caption = format!("Running {}", beat.server);
                1.0
            }
            ("ice_approached", _) => {
                if let Some(run) = &mut scene.run {
                    run.ahead = run.ahead.saturating_sub(1);
                    run.at_ice = true;
                    run.broken.clear();
                    run.ice.clone_from(&beat.ice);
                }
                0.7
            }
            ("rezzed", _) => match (&mut scene.run, &beat.ice) {
                (Some(run), Some(ice)) if run.at_ice => {
                    run.ice = Some(ice.clone());
                    1.5
                }
                _ => {
                    self.show = first;
                    1.6
                }
            },
            ("ice_encountered", _) => {
                if let Some(run) = &mut scene.run {
                    run.ice.clone_from(&beat.ice);
                    run.encountering = true;
                }
                0.0
            }
            ("strength_gained", _) => 0.2,
            ("strength_lost", _) => {
                if let Some(run) = &mut scene.run
                    && beat.ice.is_some()
                {
                    run.ice.clone_from(&beat.ice);
                }
                0.3
            }
            ("virus_placed", _) => 0.3,
            ("virus_spent", _) => 0.1,
            ("purged", _) => {
                self.show = None;
                1.3
            }
            ("found", _) => {
                self.show = first;
                1.7
            }
            ("subroutine_broken", _) => {
                if let Some(run) = &mut scene.run {
                    let broken = beat.index + 1;
                    if run.broken.len() < broken {
                        run.broken.resize(broken, false);
                    }
                    run.broken[beat.index] = true;
                }
                0.38
            }
            ("subroutine_fired", _) => 1.0,
            ("ice_passed", _) => {
                if let Some(run) = &mut scene.run {
                    run.at_ice = false;
                    run.encountering = false;
                    run.ice = None;
                }
                if beat.amount == 0 { 0.9 } else { 0.35 }
            }
            ("server_approached", _) => {
                if let Some(run) = &mut scene.run {
                    run.at_ice = false;
                    run.ahead = 0;
                }
                0.7
            }
            ("run_succeeded", _) => {
                if let Some(run) = &mut scene.run {
                    run.successful = true;
                }
                1.1
            }
            ("archives", _) => 1.1,
            ("accessed", _) => {
                self.show = first;
                1.3
            }
            ("stolen", _) => {
                scene.points += first.map_or(0, agenda_points);
                scene.stolen.extend(first);
                self.show = None;
                self.caption = "Agenda stolen".to_owned();
                1.6
            }
            ("jacked_out", _) => {
                self.caption = "You jacked out".to_owned();
                0.6
            }
            ("run_ended", _) => {
                scene.run = None;
                self.show = None;
                0.9
            }
            ("trashed", _) => {
                self.show = None;
                0.5
            }
            ("turn", yours) => {
                scene.yours = yours;
                self.show = None;
                1.0
            }
            ("scored", _) => {
                self.show = None;
                2.0
            }
            _ => 0.0,
        }
    }

    fn leave_hand(&mut self, name: Option<Name>) {
        let hand = &mut self.scene.hand;
        if let Some(at) = hand.iter().position(|card| Some(card.name) == name) {
            hand.remove(at);
        }
    }

    /// Catches up with the rules engine.
    fn catch_up(&mut self) {
        self.scene = self.session.scene();
        let looking = matches!(self.asking(), "Access" | "TrashAccessed");
        if !looking {
            self.show = None;
        }
    }
}

/// Acts on what the player picked.
pub fn pick(
    mut picks: MessageReader<Pick>,
    mut table: ResMut<Table>,
    mut playback: ResMut<Playback>,
    mut preview: ResMut<Preview>,
) {
    for &pick in picks.read() {
        if playback.busy() {
            continue;
        }
        preview.0 = None;
        match pick {
            Pick::Option(number) => {
                table.menu = None;
                playback.beats = table.session.choose(number).into();
                playback.behind = true;
                playback.wait = 0.0;
            }
            Pick::Menu(number) => table.menu = table.options()[number].card.clone(),
            Pick::CloseMenu => table.menu = None,
            Pick::Undo => {
                if table.session.undo() {
                    table.menu = None;
                    table.show = None;
                    table.caption = "Taken back".to_owned();
                    table.catch_up();
                }
            }
            Pick::NewGame => *table = Table::new(table.matchup, seed_from_clock()),
            Pick::OtherDecks => {
                let other = match table.matchup {
                    Matchup::Starter => Matchup::AnarchAgainstWeyland,
                    Matchup::AnarchAgainstWeyland => Matchup::Starter,
                };
                *table = Table::new(other, seed_from_clock());
            }
        }
    }
}

/// A seed nobody chose.
pub fn seed_from_clock() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |now| now.as_micros() as u64)
}

/// Plays out the next beats once the last has been seen.
pub fn play(
    time: Res<Time>,
    mut table: ResMut<Table>,
    mut playback: ResMut<Playback>,
    mut happened: MessageWriter<Happened>,
) {
    if !playback.behind {
        return;
    }
    playback.wait -= time.delta_secs();
    while playback.wait <= 0.0 {
        let Some(beat) = playback.beats.pop_front() else {
            playback.behind = false;
            table.catch_up();
            return;
        };
        playback.wait = table.play(&beat);
        happened.write(Happened(beat));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(scene: &Scene) -> Vec<Name> {
        let mut names: Vec<Name> = scene.hand.iter().map(|card| card.name).collect();
        names.sort_unstable();
        names
    }

    /// What the player sees change one beat at a time has to end up where the
    /// rules engine already is, or numbers would jump at the end.
    #[test]
    fn playing_out_every_beat_ends_where_the_rules_engine_is() {
        for seed in 0..60 {
            let matchup = if seed % 4 < 2 {
                Matchup::Starter
            } else {
                Matchup::AnarchAgainstWeyland
            };
            let mut table = if seed % 2 == 0 {
                Table::new(matchup, seed)
            } else {
                Table::playing(matchup, Session::punishing(matchup, seed))
            };
            for turn in 0..160 {
                let count = table.options().len();
                if count == 0 {
                    break;
                }
                let pick = (turn * 31 + seed as usize * 17) % count;
                let label = table.options()[pick].label.clone();
                for beat in table.session.choose(pick) {
                    assert!(table.play(&beat) >= 0.0);
                }
                let (shown, real) = (&table.scene, table.session.scene());
                let about = format!("seed {seed}, choice {turn}: {label}");
                assert_eq!(shown.credits, real.credits, "credits, {about}");
                assert_eq!(
                    shown.board.credits, real.board.credits,
                    "Corp credits, {about}"
                );
                assert_eq!(shown.clicks, real.clicks, "clicks, {about}");
                assert_eq!(
                    shown.board.clicks, real.board.clicks,
                    "Corp clicks, {about}"
                );
                let harm = |scene: &Scene| (scene.tags, scene.core_damage, scene.maximum_hand_size);
                assert_eq!(harm(shown), harm(&real), "harm, {about}");
                assert_eq!(shown.points, real.points, "points, {about}");
                assert_eq!(names(shown), names(&real), "grip, {about}");
                if !label.starts_with("Install") {
                    let rig = |scene: &Scene| -> Vec<_> {
                        let cards = scene.rig.iter();
                        cards.map(|card| (card.id.clone(), card.virus)).collect()
                    };
                    assert_eq!(rig(shown), rig(&real), "rig, {about}");
                }
                table.catch_up();
            }
        }
    }
}
