//! What the screen draws, as plain data. It holds only what the player may see,
//! whichever side they play, and is laid out by side: what is on the table is
//! the Runner's or the Corp's, wherever the player sits.

#![expect(
    missing_docs,
    reason = "the names say it; what they don't say is written down"
)]

use icebreach_engine::ability::Constant;
use icebreach_engine::{
    Ability, Card, CardDef, Cards, Counter, DamageKind, DecisionKind, Effect, Event, IceKind,
    InstalledView, ObjectId, OpponentView, Origin, Pile, SeenCard, ServerId, ServerView, Side,
    View,
};
use serde::Serialize;

use crate::log::Log;
use crate::reading;
use crate::text;

/// Cards are named by their id in the card list. The table holds their fronts and
/// printed text.
pub type Name = &'static str;

#[derive(Clone, Debug, Serialize)]
pub struct Scene {
    /// The side the player plays.
    pub you: Side,
    /// Whether it is the Runner's turn.
    pub runners_turn: bool,
    /// Who the Runner is.
    pub identity: Name,
    /// The id of that card, which keeps it when it is turned over.
    pub identity_id: String,
    pub credits: u32,
    pub clicks: u32,
    pub deck: usize,
    pub heap: Vec<Name>,
    pub points: u32,
    pub stolen: Vec<Name>,
    /// Agenda counters on each of those.
    pub on_stolen: Vec<u32>,
    pub points_to_win: u32,
    pub memory: (u32, u32),
    /// Tags on the Runner.
    pub tags: u32,
    /// Core damage the Runner has taken.
    pub core_damage: u32,
    /// How many cards the player may keep at the end of a turn. A Runner who may
    /// keep fewer than 0 is flatlined then.
    pub maximum_hand_size: i32,
    /// The player's own hand: the grip, or the cards in HQ.
    pub hand: Vec<CardShown>,
    /// How many cards are in the grip.
    pub grip: usize,
    pub rig: Vec<CardShown>,
    /// Credits for the current run only: on a card being played, or because of
    /// bad publicity.
    pub run_credits: u32,
    pub board: Board,
    pub run: Option<RunShown>,
    pub prompt: Option<Prompt>,
    pub can_undo: bool,
    pub ending: Option<Ending>,
}

impl Scene {
    /// How strong the ice or icebreaker with this id is now, or how many
    /// advancements the agenda needs, if the player can see it on the table.
    #[must_use]
    pub fn number_now(&self, id: &str) -> Option<u32> {
        if let Some(piece) = self.board.piece(id) {
            return piece.ice.as_ref().map(|ice| ice.strength);
        }
        if let Some(card) = self.board.in_root(id) {
            return card.requirement;
        }
        self.rig.iter().find(|card| card.id == id)?.strength
    }

    /// Whether it is the player's turn.
    #[must_use]
    pub fn yours(&self) -> bool {
        self.runners_turn == (self.you == Side::Runner)
    }

    /// How many clicks whoever's turn it is has left.
    #[must_use]
    pub fn clicks_left(&self) -> u32 {
        if self.runners_turn {
            self.clicks
        } else {
            self.board.clicks
        }
    }

    /// A table with nothing on it but the two identities. Either can be one that
    /// nobody knows yet.
    #[must_use]
    pub fn empty(you: Side, runner: Option<Name>, corp: Option<Name>) -> Self {
        Self {
            you,
            runners_turn: you == Side::Runner,
            identity: runner.unwrap_or_default(),
            identity_id: String::new(),
            credits: 0,
            clicks: 0,
            deck: 0,
            heap: Vec::new(),
            points: 0,
            stolen: Vec::new(),
            on_stolen: Vec::new(),
            points_to_win: 0,
            memory: (0, 0),
            tags: 0,
            core_damage: 0,
            maximum_hand_size: 0,
            hand: Vec::new(),
            grip: 0,
            rig: Vec::new(),
            run_credits: 0,
            board: Board {
                identity: corp.unwrap_or_default(),
                on_identity: 0,
                credits: 0,
                clicks: 0,
                bad_publicity: 0,
                hand: 0,
                deck: 0,
                archives: (Vec::new(), 0),
                facedown: Vec::new(),
                points: 0,
                scored: Vec::new(),
                on_scored: Vec::new(),
                points_to_win: 0,
                mark: None,
                servers: Vec::new(),
                lasting: Vec::new(),
            },
            run: None,
            prompt: None,
            can_undo: false,
            ending: None,
        }
    }
}

/// The Corp's side of the table.
#[derive(Clone, Debug, Serialize)]
pub struct Board {
    /// Who the Corp is.
    pub identity: Name,
    /// Power counters on that card.
    pub on_identity: u32,
    pub credits: u32,
    pub clicks: u32,
    pub bad_publicity: u32,
    pub hand: usize,
    pub deck: usize,
    /// Cards in Archives, face up and face down.
    pub archives: (Vec<Name>, usize),
    /// What those that lie face down are, for the Corp.
    pub facedown: Vec<Name>,
    pub points: u32,
    pub scored: Vec<Name>,
    /// Agenda counters on each of those.
    pub on_scored: Vec<u32>,
    pub points_to_win: u32,
    /// The server that is the Runner's mark, by its name.
    pub mark: Option<String>,
    pub servers: Vec<ServerShown>,
    /// Operations that stay in play for a while.
    pub lasting: Vec<Name>,
}

impl Board {
    /// The place in front of a server that has this id.
    #[must_use]
    pub fn piece(&self, id: &str) -> Option<&PieceShown> {
        let mut ice = self.servers.iter().flat_map(|server| &server.ice);
        ice.find(|piece| piece.id == id)
    }

    /// The card in the root of a server that has this id.
    #[must_use]
    pub fn in_root(&self, id: &str) -> Option<&RootShown> {
        let mut root = self.servers.iter().flat_map(|server| &server.root);
        root.find(|card| card.id == id)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CardShown {
    pub id: String,
    pub name: Name,
    pub kind: &'static str,
    pub credits: u32,
    /// Virus counters on it.
    pub virus: u32,
    /// Power counters on it.
    pub power: u32,
    /// The ice or icebreaker it is installed on.
    pub host: Option<String>,
    /// Cards on it that are not installed, the Corp's or the Runner's own.
    pub hosted: Vec<Self>,
    pub strength: Option<u32>,
    /// Anything unusual about it, in a word or two.
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ServerShown {
    pub name: String,
    pub remote: bool,
    /// Innermost first.
    pub ice: Vec<PieceShown>,
    pub root: Vec<RootShown>,
}

/// A place in front of a server, and what stands there if the player knows.
#[derive(Clone, Debug, Serialize)]
pub struct PieceShown {
    pub id: String,
    pub ice: Option<IceShown>,
    /// The kinds of ice it is now beyond what is printed on it.
    pub gained: Vec<&'static str>,
    /// Whether it is rezzed.
    pub faceup: bool,
    /// What it costs to rez, for the Corp while it is not.
    pub rez: Option<u32>,
    pub advancement: u32,
    /// Virus counters on it.
    pub virus: u32,
    /// Power counters on it.
    pub power: u32,
    /// Anything unusual about it, in a word or two.
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct RootShown {
    pub id: String,
    pub name: Option<Name>,
    /// Whether both players can see it.
    pub faceup: bool,
    /// What it costs to rez, for the Corp while it is not.
    pub rez: Option<u32>,
    /// How many advancement counters it takes to score, if it is an agenda that
    /// the player knows.
    pub requirement: Option<u32>,
    pub credits: u32,
    pub power: u32,
    pub virus: u32,
    pub advancement: u32,
    pub bad_publicity: u32,
}

/// What it would take to break all of a piece of ice.
/// What a price is counted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Unit {
    Credit,
    Click,
    Virus,
    Power,
}

impl Unit {
    /// What one of them is called.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Credit => "credit",
            Self::Click => "click",
            Self::Virus => "virus counter",
            Self::Power => "power counter",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct TollShown {
    pub id: String,
    /// `None` if it cannot be done.
    pub costs: Option<Vec<(u32, Unit)>>,
    pub with: Vec<Name>,
}

#[derive(Clone, Debug, Serialize)]
pub struct IceShown {
    pub name: Name,
    pub title: &'static str,
    pub kind: &'static str,
    pub strength: u32,
    pub subroutines: Vec<(String, String)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RunShown {
    pub server: String,
    /// The ice in front of the Runner, if the player knows it.
    pub ice: Option<IceShown>,
    /// Whether it is rezzed.
    pub faceup: bool,
    pub at_ice: bool,
    pub encountering: bool,
    pub broken: Vec<bool>,
    pub ahead: usize,
    /// Whether the Runner is past all the ice and in.
    pub successful: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Prompt {
    pub kind: DecisionKind,
    pub title: String,
    pub detail: String,
    pub options: Vec<Shown>,
}

impl Prompt {
    /// The ways to break some of the ice, by their numbers, best first.
    pub fn ways(&self) -> impl Iterator<Item = (usize, &[bool])> {
        let ways = self.options.iter().enumerate();
        let ways = ways.filter(|(_, option)| !option.goes_on);
        ways.filter_map(|(number, option)| Some((number, option.breaks.as_deref()?)))
    }

    /// The way most like this one that breaks a subroutine it leaves, or leaves
    /// one it breaks. Without a way nothing is broken, and that is also what is
    /// left when nothing else leaves it. `None` if it cannot be broken.
    #[must_use]
    pub fn way_changing(&self, way: Option<usize>, subroutine: usize) -> Option<Option<usize>> {
        let from = way.map(|way| &self.options[way]);
        let breaks = from.and_then(|from| from.breaks.as_deref());
        let broken = |number: usize| breaks.is_some_and(|breaks| breaks[number]);
        let others = self
            .ways()
            .filter(|(_, other)| other[subroutine] != broken(subroutine));
        let nearest = others
            .min_by_key(|(number, other)| {
                let changed = other.iter().enumerate();
                let changed = changed.filter(|(n, breaks)| **breaks != broken(*n)).count();
                let with = &self.options[*number].with;
                (
                    changed,
                    from.is_some_and(|from| from.with != *with),
                    *number,
                )
            })
            .map(|(number, _)| number);
        (nearest.is_some() || broken(subroutine)).then_some(nearest)
    }
}

/// Where a card can be put at a server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Spot {
    /// The server, or `None` for a new one.
    pub server: Option<String>,
    /// Whether it goes in front of it, as ice, and not in its root.
    pub ice: bool,
}

/// Something a player can do most turns, which has a place of its own on the
/// table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Standing {
    GainCredit,
    Draw,
    RemoveTag,
    /// Purging virus counters, while there are any.
    Purge,
    EndTurn,
}

/// One thing the player can pick.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Shown {
    pub label: String,
    pub detail: String,
    /// What it costs, and the unit.
    pub costs: Vec<(u32, Unit)>,
    /// What it is, if the table has a place of its own for it.
    pub standing: Option<Standing>,
    /// The card it is about, if the table shows that card.
    pub card: Option<String>,
    /// The piece of ice that card would go on.
    pub onto: Option<String>,
    /// The server it is about.
    pub server: Option<String>,
    /// Where it would install a card, if that is at a server.
    pub at: Option<Spot>,
    /// Whether it goes on, stops or declines, rather than being one of several
    /// things to pick from.
    pub goes_on: bool,
    /// The cards in the rig it would break subroutines with.
    pub with: Vec<String>,
    /// What each subroutine would do if this were picked: `true` if broken.
    pub breaks: Option<Vec<bool>>,
}

impl Shown {
    /// Whether this would do something with a card, or to it.
    #[must_use]
    pub fn is_about(&self, card: &str) -> bool {
        let shown = [&self.card, &self.onto];
        shown.iter().any(|it| it.as_deref() == Some(card))
            || self.with.iter().any(|with| with == card)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Ending {
    pub won: bool,
    pub title: &'static str,
    pub detail: String,
}

/// The agendas the Runner has.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ScoreArea {
    pub points: u32,
    pub agendas: Vec<Name>,
    /// The agenda counters on each of them.
    pub counters: Vec<u32>,
}

/// Whose view this is.
pub fn reader(view: &View) -> Side {
    view.own.identity.def.side
}

/// What both players can see of one of them.
pub fn seat(view: &View, side: Side) -> OpponentView {
    if side != reader(view) {
        return view.opponent.clone();
    }
    let own = &view.own;
    let faceup = |card: &&Card| !own.facedown.contains(&card.id);
    OpponentView {
        identity: own.identity,
        credits: own.credits,
        clicks: own.clicks,
        hand_size: own.hand.len(),
        deck_size: own.deck_size,
        discard: own.discard.iter().filter(faceup).copied().collect(),
        facedown_discards: own.facedown.len(),
        removed: own.removed.clone(),
        score_area: own.score_area.clone(),
        points: own.points,
        points_to_win: own.points_to_win,
    }
}

pub fn score_area(view: &View) -> ScoreArea {
    let runner = seat(view, Side::Runner);
    let area = &runner.score_area;
    ScoreArea {
        points: runner.points,
        agendas: names(area),
        counters: area
            .iter()
            .map(|agenda| counters_on(view, agenda.id, Counter::Agenda))
            .collect(),
    }
}

/// What a beat shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum BeatKind {
    CreditsGained,
    ClicksGained,
    Used,
    Mulliganed,
    Archives,
    CreditsSpent,
    ClicksSpent,
    Turn,
    Drew,
    Played,
    Installed,
    Rezzed,
    Derezzed,
    Advanced,
    Scored,
    RunBegan,
    IceApproached,
    IceEncountered,
    StrengthGained,
    StrengthLost,
    VirusPlaced,
    VirusSpent,
    CountersPlaced,
    CountersSpent,
    Purged,
    Found,
    SubroutineBroken,
    SubroutineFired,
    IcePassed,
    JackedOut,
    ServerApproached,
    RunSucceeded,
    Accessed,
    Stolen,
    Trashed,
    Forfeited,
    Loaded,
    Attached,
    Flipped,
    TrashedFromDeck,
    PutOnBottom,
    Arranged,
    Bids,
    Trace,
    Traced,
    TakenBack,
    MadeAgenda,
    BadPublicityTaken,
    BadPublicityRemoved,
    LookedAtRd,
    SubroutineGained,
    PutOnTop,
    ShuffledIn,
    Removed,
    Revealed,
    Named,
    Marked,
    ServerChosen,
    CardChosen,
    HostedTurned,
    #[default]
    Moved,
    SwappedIn,
    Hosted,
    RunMoved,
    Discarded,
    TagsTaken,
    TagsRemoved,
    RunEnded,
    Recovered,
    LookedUp,
    Damage(DamageKind),
}

/// Something that happened, for the table to animate.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Beat {
    pub kind: BeatKind,
    pub runner: bool,
    pub amount: u32,
    pub index: usize,
    /// The cards it is about.
    pub cards: Vec<Name>,
    /// Which card on the table did this, if one was used.
    pub used: Option<String>,
    pub ice: Option<IceShown>,
    pub server: String,
    /// A line to show the player, if it needs saying.
    pub say: String,
    /// How the Corp's side stood just after, when this changed it.
    pub board: Option<Board>,
    /// How the Runner's rig stood just after, when this changed it.
    pub rig: Option<Vec<CardShown>>,
    /// The Runner's score area just after, when this changed it.
    pub score_area: Option<ScoreArea>,
    /// The cards the players hold and have used up, just after. A Runner sees
    /// each card of their own come and go, so only the last of a few beats has it.
    pub cards_held: Option<CardsHeld>,
    /// Whether a card the player played or installed came from their hand.
    pub from_hand: bool,
    /// The player's maximum hand size, which cards and core damage change.
    pub maximum_hand_size: i32,
    /// Everything that had happened by then.
    #[serde(skip)]
    pub log: Log,
}

impl Beat {
    /// Whether this side did it.
    pub fn is_by(&self, side: Side) -> bool {
        self.runner == (side == Side::Runner)
    }
}

/// What the Corp sees of its own hand, and of the Runner's cards that are not
/// installed.
#[derive(Clone, Debug, Serialize)]
pub struct CardsHeld {
    pub hand: Vec<CardShown>,
    pub grip: usize,
    pub deck: usize,
    pub heap: Vec<Name>,
}

pub fn cards_held(view: &View) -> CardsHeld {
    let runner = seat(view, Side::Runner);
    CardsHeld {
        hand: hand(view),
        grip: runner.hand_size,
        deck: runner.deck_size,
        heap: names(&runner.discard),
    }
}

/// A card's title, as printed.
pub fn title(name: &str) -> &'static str {
    icebreach_engine::cards::find(name).map_or("", |def| def.title)
}

/// A title without what follows a colon, as those of identities have.
pub fn short(title: &str) -> &str {
    title.split_once(':').map_or(title, |(short, _)| short)
}

/// Whether a card is ice, which lies sideways.
pub fn is_ice(name: &str) -> bool {
    icebreach_engine::cards::find(name).is_some_and(|def| def.is_ice())
}

/// The name a card on the table goes by, for as long as it is there.
pub fn id(id: ObjectId) -> String {
    serde_json::to_string(&id).unwrap_or_default()
}

/// The player's hand, with a card waiting for them to make room for it.
pub fn hand(view: &View) -> Vec<CardShown> {
    let waiting = view.installing.filter(|card| card.side == reader(view));
    let waiting = waiting.and_then(|installing| installing.card.known);
    let hand = view.own.hand.iter().copied();
    hand.chain(waiting).map(card).collect()
}

pub fn card(card: Card) -> CardShown {
    CardShown {
        id: id(card.id),
        name: card.def.id,
        kind: text::kind(card.def),
        credits: 0,
        virus: 0,
        power: 0,
        host: None,
        hosted: Vec::new(),
        strength: card.def.strength(),
        note: String::new(),
    }
}

pub fn installed(installed: &InstalledView) -> Option<CardShown> {
    let shown = card(installed.card.known?);
    Some(CardShown {
        credits: installed.counters[Counter::Credit],
        virus: installed.counters[Counter::Virus],
        power: installed.counters[Counter::Power],
        host: installed.host.map(id),
        strength: installed.strength,
        ..shown
    })
}

/// The Runner's installed cards.
pub fn rig(view: &View) -> Vec<CardShown> {
    let on = |host: ObjectId| {
        let hosted = view.hosted.iter().filter(move |hosted| hosted.on == host);
        let shown = hosted.filter_map(|hosted| {
            let note = if hosted.turned_down { "facedown" } else { "" };
            Some(CardShown {
                note: note.to_owned(),
                ..card(hosted.card.known?)
            })
        });
        shown.collect()
    };
    let note = |on_table: &InstalledView| {
        let mut chosen = view.chosen_servers.iter();
        let chosen = chosen.find(|(card, _)| *card == on_table.card.id);
        match chosen {
            _ if on_table.blank => "silenced".to_owned(),
            Some((_, server)) => text::server(*server),
            None => String::new(),
        }
    };
    let cards = view.rig.iter().filter_map(|on_table| {
        Some(CardShown {
            hosted: on(on_table.card.id),
            note: note(on_table),
            ..installed(on_table)?
        })
    });
    cards.collect()
}

/// Ice, if it is face up or the player's own.
pub fn ice(view: &View, installed: &InstalledView) -> Option<IceShown> {
    let yours = reader(view) == Side::Corp;
    let card = installed.card.known.filter(|_| installed.faceup || yours)?;
    Some(known_ice(view, card, installed.strength))
}

/// The kinds of ice this is now beyond what is printed on it, if the player
/// knows what it is.
fn gained(view: &View, installed: &InstalledView) -> Vec<&'static str> {
    let Some(card) = installed.card.known else {
        return Vec::new();
    };
    [IceKind::Barrier, IceKind::CodeGate, IceKind::Sentry]
        .into_iter()
        .filter(|kind| !card.def.is_kind(*kind) && reading::is_kind(view, installed, *kind))
        .map(text::ice_kind)
        .collect()
}

/// What a card of the player's costs to rez now, if it is not rezzed.
fn rez_cost(view: &View, installed: &InstalledView) -> Option<u32> {
    let yours = reader(view) == Side::Corp;
    installed.rez_cost.filter(|_| yours)
}

/// The subroutines on ice, with any it has gained for the encounter.
pub(crate) fn subroutines(view: &View, ice: Card) -> Vec<&'static [Effect]> {
    let run = view.run.as_ref().filter(|run| run.ice == Some(ice.id));
    let encounter = run.and_then(|run| run.encounter.as_ref());
    let now = encounter.map(|encounter| encounter.subroutines.clone());
    now.unwrap_or_else(|| {
        let mut installed = view.servers.iter().flat_map(|server| &server.ice);
        let installed = installed.find(|installed| installed.card.id == ice.id);
        let (before, after) = installed.map_or((0, 0), |ice| ice.extra_subroutines);
        let gained = |wanted: bool, times: usize| {
            let effects = ice.def.abilities.iter().find_map(|ability| match ability {
                Ability::Always(Constant::SubroutineForEach { first, effects, .. })
                    if *first == wanted =>
                {
                    Some(&effects[..])
                }
                Ability::Always(Constant::SubroutineWhile(_, effects)) if !wanted => {
                    Some(&effects[..])
                }
                _ => None,
            });
            effects
                .into_iter()
                .flat_map(move |it| std::iter::repeat_n(it, times))
        };
        let printed = ice.def.subroutines();
        gained(true, before)
            .chain(printed)
            .chain(gained(false, after))
            .collect()
    })
}

fn known_ice(view: &View, card: Card, strength: Option<u32>) -> IceShown {
    IceShown {
        name: card.def.id,
        title: card.def.title,
        kind: text::kind(card.def),
        strength: strength.or(card.def.strength()).unwrap_or(0),
        subroutines: told(reader(view), subroutines(view, card)),
    }
}

/// The subroutines printed on ice that is not in play, for this reader.
pub fn printed(reader: Side, def: &CardDef) -> Vec<(String, String)> {
    told(reader, def.subroutines())
}

/// What subroutines do, in words for this reader.
fn told<'a>(
    reader: Side,
    subroutines: impl IntoIterator<Item = &'a [Effect]>,
) -> Vec<(String, String)> {
    let subroutines = subroutines.into_iter();
    subroutines
        .map(|effects| subroutine(reader, effects))
        .collect()
}

/// What one subroutine does, and more about it, in words for this reader.
pub(crate) fn subroutine(reader: Side, effects: &[Effect]) -> (String, String) {
    let (main, more) = text::subroutine(effects);
    (text::told_to(reader, &main), text::told_to(reader, &more))
}

/// What to call an installed card that may not be named.
pub(crate) fn unnamed(view: &View, card: ObjectId) -> Option<String> {
    let place = holding(view, card)?;
    let mut ices = view.servers.iter().flat_map(|server| &server.ice);
    let what = if ices.any(|ice| ice.card.id == card) {
        "the ice protecting"
    } else {
        "the card in"
    };
    Some(format!("{what} {place}"))
}

/// The Corp's side, as the player sees it.
pub fn board(view: &View) -> Board {
    let server = |server: &icebreach_engine::ServerView| ServerShown {
        name: text::server(server.id),
        remote: server.id.is_remote(),
        ice: server
            .ice
            .iter()
            .map(|installed| PieceShown {
                id: id(installed.card.id),
                ice: ice(view, installed),
                gained: gained(view, installed),
                faceup: installed.faceup,
                rez: rez_cost(view, installed),
                advancement: installed.counters[Counter::Advancement],
                virus: installed.counters[Counter::Virus],
                power: installed.counters[Counter::Power],
                note: if installed.blank && installed.faceup {
                    "silenced".to_owned()
                } else {
                    String::new()
                },
            })
            .collect(),
        root: server
            .root
            .iter()
            .map(|installed| RootShown {
                id: id(installed.card.id),
                name: installed.card.known.map(|card| card.def.id),
                faceup: installed.faceup,
                rez: rez_cost(view, installed),
                requirement: installed.requirement,
                credits: installed.counters[Counter::Credit],
                power: installed.counters[Counter::Power],
                virus: installed.counters[Counter::Virus],
                advancement: installed.counters[Counter::Advancement],
                bad_publicity: installed.counters[Counter::BadPublicity],
            })
            .collect(),
    };
    let corp = seat(view, Side::Corp);
    let facedown = view.own.discard.iter();
    let facedown = facedown.filter(|card| view.own.facedown.contains(&card.id));
    Board {
        identity: corp.identity.def.id,
        on_identity: counters_on(view, corp.identity.id, Counter::Power),
        credits: corp.credits,
        clicks: corp.clicks,
        bad_publicity: view.bad_publicity,
        hand: corp.hand_size,
        deck: corp.deck_size,
        archives: (names(&corp.discard), corp.facedown_discards),
        facedown: facedown.map(|card| card.def.id).collect(),
        points: corp.points,
        points_to_win: corp.points_to_win,
        mark: view.mark.map(text::server),
        scored: names(&corp.score_area),
        on_scored: corp
            .score_area
            .iter()
            .map(|agenda| counters_on(view, agenda.id, Counter::Agenda))
            .collect(),
        servers: in_order(&view.servers).into_iter().map(server).collect(),
        lasting: lasting(view),
    }
}

/// The Corp's operations that are not trashed until its next turn.
fn lasting(view: &View) -> Vec<Name> {
    let stays = |def: &CardDef| def.constants().any(|c| *c == Constant::StaysUntilNextTurn);
    let played = view.play_area.iter().map(|played| played.card.def);
    played.filter(|def| stays(def)).map(|def| def.id).collect()
}

/// Counters of this kind on a card that is not installed.
pub fn counters_on(view: &View, card: ObjectId, counter: Counter) -> u32 {
    let mut counters = view.on_others.iter();
    let on = counters.find(|(id, _)| *id == card);
    on.map_or(0, |(_, counters)| counters[counter])
}

pub fn run(view: &View) -> Option<RunShown> {
    let run = view.run.as_ref()?;
    let here = view.ice_here();
    Some(RunShown {
        server: text::server(run.server),
        ice: here.and_then(|here| ice(view, here)),
        faceup: here.is_some_and(|here| here.faceup),
        at_ice: here.is_some(),
        encountering: run.encounter.is_some(),
        broken: run
            .encounter
            .as_ref()
            .map(|encounter| encounter.broken.clone())
            .unwrap_or_default(),
        ahead: run.ice_ahead,
        successful: run.successful,
    })
}

/// Whether this changes the Corp's side in a way worth seeing at once.
pub const fn changes_board(event: &Event) -> bool {
    matches!(
        event,
        Event::Installed { .. }
            | Event::Rezzed { .. }
            | Event::Advanced { .. }
            | Event::Derezzed { .. }
            | Event::Returned { .. }
            | Event::Removed { .. }
            | Event::Swapped { .. }
            | Event::SwappedIn { .. }
            | Event::Moved { .. }
            | Event::PutOnTop { .. }
            | Event::PutOnBottom { .. }
            | Event::TakenBack { .. }
            | Event::MadeAgenda { .. }
            | Event::BadPublicityTaken { .. }
            | Event::BadPublicityRemoved { .. }
            | Event::Flipped { .. }
            | Event::Marked { .. }
            | Event::CountersPlaced {
                counter: Counter::Advancement,
                ..
            }
            | Event::Scored { .. }
            | Event::Stolen { .. }
            | Event::Trashed { .. }
            | Event::Drew { .. }
            | Event::Played { .. }
            | Event::Discarded { .. }
            | Event::CreditsTaken { .. }
            | Event::Found { .. }
            | Event::Forfeited { .. }
            | Event::Hosted { .. }
            | Event::TrashedFromHand { .. }
            | Event::TrashedFromDeck { .. }
            | Event::CountersPlaced {
                counter: Counter::Agenda | Counter::Power | Counter::BadPublicity,
                ..
            }
            | Event::CountersSpent {
                counter: Counter::Agenda | Counter::Power | Counter::BadPublicity,
                ..
            }
    )
}

/// Servers from left to right as they lie on the table: Archives, R&D and HQ,
/// and then the remotes.
fn in_order(servers: &[ServerView]) -> Vec<&ServerView> {
    let mut servers: Vec<_> = servers.iter().collect();
    servers.sort_by_key(|server| match server.id {
        ServerId::Archives => 0,
        ServerId::Rd => 1,
        ServerId::Hq => 2,
        ServerId::Remote(_) => 3,
    });
    servers
}

/// Whether this changes the Runner's rig in a way worth seeing at once.
pub const fn changes_rig(event: &Event) -> bool {
    matches!(
        event,
        Event::CountersPlaced {
            counter: Counter::Virus | Counter::Power,
            ..
        } | Event::CountersSpent {
            counter: Counter::Virus | Counter::Power,
            ..
        } | Event::Purged { .. }
            | Event::Installed { .. }
            | Event::Hosted { .. }
            | Event::Attached { .. }
            | Event::ServerChosen { .. }
            | Event::CardChosen { .. }
            | Event::HostedTurned { .. }
            | Event::Removed { .. }
            | Event::Trashed {
                side: Side::Runner,
                ..
            }
            | Event::TakenBack {
                side: Side::Runner,
                ..
            }
            | Event::MadeAgenda { .. }
    )
}

/// Whether this changes the Runner's score area. The Corp can take agendas
/// back out of it by installing them, or shuffling them into R&D.
pub const fn changes_score_area(event: &Event) -> bool {
    matches!(
        event,
        Event::Stolen { .. }
            | Event::Forfeited { .. }
            | Event::MadeAgenda { .. }
            | Event::Returned {
                side: Side::Corp,
                ..
            }
            | Event::Installed {
                side: Side::Corp,
                ..
            }
            | Event::CountersPlaced {
                counter: Counter::Agenda,
                ..
            }
            | Event::CountersSpent {
                counter: Counter::Agenda,
                ..
            }
    )
}

/// The view behind these beats was taken after the last of them. This takes the
/// credits and clicks the Corp gains and spends later back out of each earlier
/// board, so that none are counted twice.
pub fn count_back(beats: &mut [Beat]) {
    let (mut gained, mut spent) = (0, 0);
    let (mut more_clicks, mut fewer_clicks) = (0, 0);
    for beat in beats.iter_mut().rev() {
        if let Some(board) = &mut beat.board {
            board.credits = (board.credits + spent).saturating_sub(gained);
            board.clicks = (board.clicks + fewer_clicks).saturating_sub(more_clicks);
        }
        match beat.kind {
            BeatKind::CreditsGained if !beat.runner => gained += beat.amount,
            BeatKind::CreditsSpent if !beat.runner => spent += beat.amount,
            BeatKind::ClicksGained if !beat.runner => more_clicks += beat.amount,
            BeatKind::ClicksSpent if !beat.runner => fewer_clicks += beat.amount,
            _ => {}
        }
    }
}

/// Turns an event the player may see into something to animate. `view` is how
/// things stood just after it.
///
/// Nothing is said of what the player did themselves, if it can be seen anyway.
pub fn beat(event: &Event, view: &View) -> Option<Beat> {
    let reader = reader(view);
    // What the other player did, and nothing if it was this one.
    let of_other = |side: Side, did: String| match side {
        side if side == reader => String::new(),
        Side::Corp => format!("The Corp {did}"),
        Side::Runner => format!("You {did}"),
    };
    let who = |side: Side| {
        if side == Side::Runner {
            "You"
        } else {
            "The Corp"
        }
    };
    let amount_of = |cards: &Cards| match cards {
        Cards::Known(cards) => cards.len(),
        Cards::Hidden(count) => *count,
    };
    let names_of = |cards: &Cards| match cards {
        Cards::Known(cards) => names(cards),
        Cards::Hidden(_) => Vec::new(),
    };
    let name = |card: &SeenCard| card.known.map(|card| card.def.id);
    let named = |server: ServerId| text::server(server);
    let plain = |kind, side: Side, amount| Beat {
        kind,
        runner: side == Side::Runner,
        amount,
        ..Beat::default()
    };
    let beat = match event {
        Event::CreditsGained { side, amount, .. } => Beat {
            say: of_other(
                *side,
                format!("gained {}", text::count(*amount as usize, "credit")),
            ),
            ..plain(BeatKind::CreditsGained, *side, *amount)
        },
        Event::CreditsTaken { side, card, amount } => Beat {
            cards: vec![card.def.id],
            say: {
                let credits = text::count(*amount as usize, "credit");
                of_other(*side, format!("took {credits} from {}", card.def.title))
            },
            ..plain(BeatKind::CreditsGained, *side, *amount)
        },
        Event::ClicksGained { side, amount } => plain(BeatKind::ClicksGained, *side, *amount),
        Event::AbilityUsed {
            side: Side::Corp,
            card,
        } => Beat {
            cards: vec![card.def.id],
            used: Some(id(card.id)),
            say: format!("The Corp used {}", card.def.title),
            ..plain(BeatKind::Used, Side::Corp, 0)
        },
        Event::Mulliganed { side, .. } => Beat {
            say: format!("{} took a mulligan", who(*side)),
            ..plain(BeatKind::Mulliganed, *side, 0)
        },
        Event::ArchivesTurnedUp { cards } if !cards.is_empty() => Beat {
            cards: names(cards),
            say: format!("You accessed {} in Archives", list(&titles(cards))),
            ..plain(BeatKind::Archives, Side::Runner, 0)
        },
        Event::CreditsSpent { side, amount, .. } => plain(BeatKind::CreditsSpent, *side, *amount),
        Event::CreditsLost { side, amount } => plain(BeatKind::CreditsSpent, *side, *amount),
        Event::ClicksSpent { side, amount } => plain(BeatKind::ClicksSpent, *side, *amount),
        Event::ClicksLost { side, amount } => Beat {
            say: of_other(
                *side,
                format!("lost {}", text::count(*amount as usize, "click")),
            ),
            ..plain(BeatKind::ClicksSpent, *side, *amount)
        },
        Event::TurnBegan { side, .. } => Beat {
            say: if *side == Side::Corp {
                "The Corp's turn".to_owned()
            } else {
                "Your turn".to_owned()
            },
            ..plain(BeatKind::Turn, *side, 0)
        },
        Event::Drew { side, cards } => Beat {
            cards: names_of(cards),
            say: of_other(
                *side,
                format!("drew {}", text::count(amount_of(cards), "card")),
            ),
            ..plain(BeatKind::Drew, *side, u32::try_from(amount_of(cards)).ok()?)
        },
        Event::Played { side, card } => Beat {
            cards: vec![card.def.id],
            say: format!("{} played {}", who(*side), card.def.title),
            ..plain(BeatKind::Played, *side, 0)
        },
        Event::Installed {
            side,
            card,
            server,
            ice,
            faceup,
        } => {
            let place = server.map(named).unwrap_or_default();
            Beat {
                cards: name(card).into_iter().collect(),
                say: match (card.known, ice) {
                    (Some(card), _) if *faceup && *side == Side::Corp => {
                        format!("The Corp installed {} faceup in {place}", card.def.title)
                    }
                    (Some(card), _) => format!("{} installed {}", who(*side), card.def.title),
                    (None, true) => format!("The Corp installed ice protecting {place}"),
                    (None, false) => format!("The Corp installed a card in {place}"),
                },
                server: place,
                ..plain(BeatKind::Installed, *side, u32::from(*ice))
            }
        }
        Event::Rezzed { card } => Beat {
            ice: card
                .def
                .is_ice()
                .then(|| known_ice(view, *card, strength(view, *card))),
            cards: vec![card.def.id],
            say: format!("The Corp rezzed {}", card.def.title),
            server: holding(view, card.id).unwrap_or_default(),
            ..plain(BeatKind::Rezzed, Side::Corp, 0)
        },
        Event::Derezzed { card } => Beat {
            cards: vec![card.def.id],
            say: format!("{} was derezzed", card.def.title),
            server: holding(view, card.id).unwrap_or_default(),
            ..plain(BeatKind::Derezzed, Side::Corp, 0)
        },
        Event::Advanced { card }
        | Event::CountersPlaced {
            card,
            counter: Counter::Advancement,
            ..
        } => {
            let what = unnamed(view, *card).unwrap_or_default();
            Beat {
                say: format!("The Corp advanced {what}"),
                server: holding(view, *card).unwrap_or_default(),
                ..plain(BeatKind::Advanced, Side::Corp, 1)
            }
        }
        Event::Scored { card, points } => Beat {
            cards: vec![card.def.id],
            say: format!("The Corp scored {}", card.def.title),
            ..plain(
                BeatKind::Scored,
                Side::Corp,
                u32::try_from(*points).unwrap_or(0),
            )
        },
        Event::RunBegan { server, .. } => Beat {
            server: named(*server),
            say: match reader {
                Side::Corp => format!("You run on {}", named(*server)),
                Side::Runner => format!("Running {}", named(*server)),
            },
            ..plain(BeatKind::RunBegan, Side::Runner, 0)
        },
        Event::IceApproached { card } => Beat {
            ice: view
                .in_servers()
                .find(|installed| installed.card.id == *card)
                .and_then(|installed| ice(view, installed)),
            ..plain(BeatKind::IceApproached, Side::Runner, 0)
        },
        Event::IceEncountered { card } => Beat {
            ice: Some(known_ice(view, *card, strength(view, *card))),
            ..plain(BeatKind::IceEncountered, Side::Runner, 0)
        },
        Event::StrengthGained { card, amount } => Beat {
            cards: in_rig(view, *card),
            ..plain(BeatKind::StrengthGained, Side::Runner, *amount)
        },
        Event::StrengthLost { card, amount } => Beat {
            ice: view
                .in_servers()
                .find(|installed| installed.card.id == *card)
                .and_then(|installed| ice(view, installed)),
            ..plain(BeatKind::StrengthLost, Side::Runner, *amount)
        },
        Event::CountersPlaced {
            card,
            counter: Counter::Virus,
            amount,
        } => Beat {
            cards: in_rig(view, *card),
            ..plain(BeatKind::VirusPlaced, Side::Runner, *amount)
        },
        Event::CountersSpent {
            card,
            counter: Counter::Virus,
            amount,
        } => Beat {
            cards: in_rig(view, *card),
            ..plain(BeatKind::VirusSpent, Side::Runner, *amount)
        },
        // These only change the numbers on the table.
        Event::CountersPlaced {
            counter: Counter::Agenda | Counter::Power | Counter::BadPublicity,
            amount,
            ..
        } => plain(BeatKind::CountersPlaced, Side::Corp, *amount),
        Event::CountersSpent {
            counter: Counter::Agenda | Counter::Power | Counter::BadPublicity | Counter::Advancement,
            amount,
            ..
        } => plain(BeatKind::CountersSpent, Side::Corp, *amount),
        Event::Purged { amount } => Beat {
            say: match amount {
                0 => "The Corp purged, but there were no virus counters".to_owned(),
                1 => "The Corp purged your virus counter".to_owned(),
                _ => format!("The Corp purged your {amount} virus counters"),
            },
            ..plain(BeatKind::Purged, Side::Corp, *amount)
        },
        Event::Found { side, card } => Beat {
            cards: vec![card.def.id],
            say: match side {
                Side::Corp => format!(
                    "The Corp found {} in R&D and added it to HQ",
                    card.def.title
                ),
                Side::Runner => format!(
                    "You found {} in your stack and added it to your grip",
                    card.def.title
                ),
            },
            ..plain(BeatKind::Found, *side, 0)
        },
        Event::SubroutineBroken { index, .. } => Beat {
            index: *index,
            ..plain(BeatKind::SubroutineBroken, Side::Runner, 0)
        },
        Event::SubroutineResolved { index, effects, .. } => Beat {
            index: *index,
            say: text::subroutine(effects).0,
            ..plain(BeatKind::SubroutineFired, Side::Corp, 0)
        },
        Event::IcePassed { rezzed } => Beat {
            say: if *rezzed || reader == Side::Corp {
                String::new()
            } else {
                "The Corp didn't rez it".to_owned()
            },
            ..plain(BeatKind::IcePassed, Side::Runner, u32::from(*rezzed))
        },
        Event::JackedOut => Beat {
            say: "You jacked out".to_owned(),
            ..plain(BeatKind::JackedOut, Side::Runner, 0)
        },
        Event::ServerApproached { server } => Beat {
            server: named(*server),
            ..plain(BeatKind::ServerApproached, Side::Runner, 0)
        },
        Event::RunSucceeded { server } => Beat {
            server: named(*server),
            say: "Run successful".to_owned(),
            ..plain(BeatKind::RunSucceeded, Side::Runner, 0)
        },
        Event::Accessed { card, .. } => Beat {
            cards: name(card).into_iter().collect(),
            say: card.known.map_or_else(String::new, |card| {
                of_other(Side::Runner, format!("accessed {}", card.def.title))
            }),
            ..plain(BeatKind::Accessed, Side::Runner, 0)
        },
        Event::Stolen { card, points } => Beat {
            cards: vec![card.def.id],
            say: format!("You stole {}", card.def.title),
            ..plain(
                BeatKind::Stolen,
                Side::Runner,
                u32::try_from(*points).unwrap_or(0),
            )
        },
        Event::Trashed { side, card, .. } => Beat {
            cards: name(card).into_iter().collect(),
            say: match card.known {
                Some(card) if *side == Side::Runner => format!("{} was trashed", card.def.title),
                _ => String::new(),
            },
            ..plain(BeatKind::Trashed, *side, 0)
        },
        Event::Forfeited { side, card } => Beat {
            cards: vec![card.def.id],
            say: format!("{} forfeited {}", who(*side), card.def.title),
            ..plain(BeatKind::Forfeited, *side, 0)
        },
        Event::Hosted {
            side: Side::Runner,
            card,
            on,
            from,
            ..
        } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (card.known, &in_rig(view, *on)[..]) {
                (Some(card), [host]) => format!("{} went onto {}", card.def.title, title(host)),
                _ => String::new(),
            },
            from_hand: *from == Origin::Hand && reader == Side::Runner,
            ..plain(BeatKind::Loaded, Side::Runner, 0)
        },
        Event::Attached { card, on } => Beat {
            cards: in_rig(view, *card),
            say: match (&in_rig(view, *card)[..], &in_rig(view, *on)[..]) {
                ([card], [host]) => format!("{} is on {}", title(card), title(host)),
                _ => String::new(),
            },
            ..plain(BeatKind::Attached, Side::Runner, 0)
        },
        Event::Flipped { side, card } => Beat {
            cards: vec![card.def.id],
            say: match card.def.title.split_once(": ") {
                Some((name, epithet)) => format!("{name} is now {epithet}"),
                None => format!("{} flipped", card.def.title),
            },
            ..plain(BeatKind::Flipped, *side, 0)
        },
        Event::TrashedFromDeck { side, cards } => {
            let count = u32::try_from(amount_of(cards)).ok()?;
            Beat {
                cards: names_of(cards),
                say: format!(
                    "{} trashed {} from the top of {}",
                    who(*side),
                    text::count(count as usize, "card"),
                    if *side == Side::Corp {
                        "R&D"
                    } else {
                        "your stack"
                    },
                ),
                ..plain(BeatKind::TrashedFromDeck, *side, count)
            }
        }
        Event::PutOnBottom { side, card, .. } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (side, card.known) {
                (Side::Corp, Some(card)) => {
                    format!("The Corp put {} on the bottom of R&D", card.def.title)
                }
                (Side::Corp, None) => "The Corp put a card on the bottom of R&D".to_owned(),
                (Side::Runner, Some(card)) => {
                    format!("{} went to the bottom of your stack", card.def.title)
                }
                (Side::Runner, None) => String::new(),
            },
            ..plain(BeatKind::PutOnBottom, *side, 0)
        },
        Event::Arranged { side, deck, cards } => Beat {
            say: format!(
                "{} arranged the top {} of {}",
                who(*side),
                text::count(*cards, "card"),
                text::deck_of(*deck)
            ),
            ..plain(BeatKind::Arranged, *side, u32::try_from(*cards).ok()?)
        },
        Event::BidsRevealed { corp, runner } => Beat {
            say: format!("The Corp bid {corp} and you bid {runner}"),
            ..plain(BeatKind::Bids, Side::Corp, *corp)
        },
        Event::TraceSet { strength } => Beat {
            say: format!("The trace strength is {strength}"),
            ..plain(BeatKind::Trace, Side::Corp, *strength)
        },
        Event::Traced { strength, link } => Beat {
            say: if strength > link {
                format!("The trace succeeded, {strength} to your link of {link}")
            } else {
                format!("You beat the trace with a link of {link}")
            },
            ..plain(BeatKind::Traced, Side::Runner, *link)
        },
        Event::TakenBack { side, card, to, .. } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (card.known, side, to) {
                (Some(card), Side::Runner, Pile::Hand) => {
                    format!("{} went back to your grip", card.def.title)
                }
                (Some(card), Side::Runner, Pile::Deck) => {
                    format!("{} went back to your stack", card.def.title)
                }
                (Some(card), Side::Corp, _) => {
                    format!("The Corp took {} back", card.def.title)
                }
                (None, ..) => String::new(),
            },
            ..plain(BeatKind::TakenBack, *side, u32::from(*to == Pile::Deck))
        },
        Event::MadeAgenda {
            side, card, points, ..
        } => Beat {
            cards: vec![card.def.id],
            say: format!(
                "{} is now in {} score area, worth {points}",
                card.def.title,
                if *side == Side::Corp {
                    "the Corp's"
                } else {
                    "your"
                },
            ),
            ..plain(BeatKind::MadeAgenda, *side, 0)
        },
        Event::BadPublicityTaken { amount } => Beat {
            say: format!("The Corp took {amount} bad publicity"),
            ..plain(BeatKind::BadPublicityTaken, Side::Corp, *amount)
        },
        Event::BadPublicityRemoved { amount } => Beat {
            say: format!("The Corp removed {amount} bad publicity"),
            ..plain(BeatKind::BadPublicityRemoved, Side::Corp, *amount)
        },
        Event::LookedAt {
            side: Side::Runner,
            deck: Side::Corp,
            cards: Cards::Known(cards),
        } if !cards.is_empty() => Beat {
            cards: names(cards),
            say: format!("You looked at {} on top of R&D", list(&titles(cards))),
            ..plain(BeatKind::LookedAtRd, Side::Runner, 0)
        },
        Event::SubroutineGained { card, effects, .. } => Beat {
            ice: Some(known_ice(view, *card, strength(view, *card))),
            say: format!(
                "{} gained a subroutine: {}",
                card.def.title,
                text::subroutine(effects).0
            ),
            ..plain(BeatKind::SubroutineGained, Side::Corp, 0)
        },
        Event::PutOnTop { side, card } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (side, card.known) {
                (Side::Corp, Some(card)) => {
                    format!("The Corp put {} on top of R&D", card.def.title)
                }
                (Side::Corp, None) => "The Corp put a card from HQ on top of R&D".to_owned(),
                (Side::Runner, Some(card)) => {
                    format!("{} went on top of your stack", card.def.title)
                }
                (Side::Runner, None) => String::new(),
            },
            ..plain(BeatKind::PutOnTop, *side, 0)
        },
        Event::Returned {
            side: Side::Runner,
            card,
            to_deck: true,
            ..
        } => Beat {
            cards: name(card).into_iter().collect(),
            say: card.known.map_or_else(String::new, |card| {
                format!("{} was shuffled into your stack", card.def.title)
            }),
            ..plain(BeatKind::ShuffledIn, Side::Runner, 0)
        },
        // Only a card from the stack was unseen where it was.
        Event::Returned {
            side: Side::Runner,
            card,
            faceup,
            to_deck: false,
        } => {
            let kind = if *faceup {
                BeatKind::Recovered
            } else {
                BeatKind::LookedUp
            };
            Beat {
                cards: name(card).into_iter().collect(),
                say: card.known.map_or_else(String::new, |card| {
                    format!("{} was added to your grip", card.def.title)
                }),
                ..plain(kind, Side::Runner, 0)
            }
        }
        Event::Removed { side, card } => Beat {
            cards: vec![card.def.id],
            say: format!("{} was removed from the game", card.def.title),
            ..plain(BeatKind::Removed, *side, 0)
        },
        Event::Returned {
            side: Side::Corp,
            card,
            to_deck,
            ..
        } => {
            let what = card.known.map_or("A card", |card| card.def.title);
            let (kind, went) = if *to_deck {
                (BeatKind::ShuffledIn, "shuffled into R&D")
            } else {
                (BeatKind::TakenBack, "added to HQ")
            };
            Beat {
                cards: name(card).into_iter().collect(),
                say: format!("{what} was {went}"),
                ..plain(kind, Side::Corp, 0)
            }
        }
        Event::Revealed { side, cards } if !cards.is_empty() => Beat {
            cards: names(cards),
            say: format!(
                "{} {} revealed",
                list(&titles(cards)),
                if cards.len() == 1 { "was" } else { "were" }
            ),
            ..plain(BeatKind::Revealed, *side, u32::try_from(cards.len()).ok()?)
        },
        Event::Named { side, name } => {
            let named = icebreach_engine::cards::find(name.id())?;
            Beat {
                cards: vec![named.id],
                say: format!("{} named {}", who(*side), named.title),
                ..plain(BeatKind::Named, *side, 0)
            }
        }
        Event::Marked { server } => Beat {
            say: format!("Your mark is {}", named(*server)),
            server: named(*server),
            ..plain(BeatKind::Marked, Side::Runner, 0)
        },
        Event::ServerChosen { card, server } => Beat {
            cards: vec![card.def.id],
            say: format!("You chose {} for {}", named(*server), card.def.title),
            server: named(*server),
            ..plain(BeatKind::ServerChosen, Side::Runner, 0)
        },
        Event::CardChosen { by, card } => {
            let installed = view
                .servers
                .iter()
                .flat_map(|it| it.root.iter().chain(&it.ice));
            let titled = |id: ObjectId| {
                let card = installed.clone().find(|card| card.card.id == id)?;
                Some(card.card.known?.def)
            };
            let (by, card) = (titled(*by)?, titled(*card)?);
            Beat {
                cards: vec![card.id],
                say: format!("{} protects {}", by.title, card.title),
                ..plain(BeatKind::CardChosen, Side::Corp, 0)
            }
        }
        Event::HostedTurned { down, .. } => Beat {
            say: if *down {
                ""
            } else {
                "Your copies are ready again"
            }
            .to_owned(),
            ..plain(BeatKind::HostedTurned, Side::Runner, 0)
        },
        Event::Moved { card, server } => Beat {
            cards: vec![card.def.id],
            say: format!("{} moved to {}", card.def.title, named(*server)),
            server: named(*server),
            ..plain(BeatKind::Moved, Side::Corp, 0)
        },
        Event::Swapped { ice } => {
            let known = ice.map(|ice| {
                let mut installed = view.in_servers();
                let installed = installed.find(|installed| installed.card.id == ice);
                installed.and_then(|installed| installed.card.known)
            });
            let [one, other] = known.map(|card| card.map_or("unrezzed ice", |card| card.def.title));
            Beat {
                cards: known
                    .into_iter()
                    .flatten()
                    .map(|card| card.def.id)
                    .collect(),
                say: match known {
                    [None, None] => "Two pieces of unrezzed ice changed places".to_owned(),
                    _ => text::sentence(&format!("{one} and {other} changed places")),
                },
                ..plain(BeatKind::SwappedIn, Side::Corp, 0)
            }
        }
        Event::SwappedIn {
            card, to_archives, ..
        } => {
            let from = if *to_archives { "Archives" } else { "HQ" };
            Beat {
                cards: name(card).into_iter().collect(),
                say: match card.known {
                    Some(card) => {
                        format!("The Corp swapped in {} from {from}", card.def.title)
                    }
                    None => format!("The Corp swapped in a card from {from}"),
                },
                ..plain(BeatKind::SwappedIn, Side::Corp, 0)
            }
        }
        Event::Hosted {
            side,
            card,
            on,
            from,
            ..
        } => Beat {
            cards: name(card).into_iter().collect(),
            say: match (card.known, &in_rig(view, *on)[..]) {
                (Some(card), [host]) => {
                    let from = match from {
                        Origin::Hand => format!(" from {}", text::hand_of(*side)),
                        Origin::Deck => format!(" from {}", text::deck_of(*side)),
                        Origin::Discard => format!(" from {}", text::discard_of(*side)),
                        Origin::Play(_) => String::new(),
                    };
                    format!("{} went{from} onto {}", card.def.title, title(host))
                }
                _ => String::new(),
            },
            ..plain(BeatKind::Hosted, Side::Runner, 0)
        },
        Event::IceBypassed { .. } => Beat {
            say: "You bypassed the ice".to_owned(),
            ..plain(BeatKind::IcePassed, Side::Runner, 1)
        },
        Event::RunMoved { server } => Beat {
            server: named(*server),
            say: format!("Now you are running {}", named(*server)),
            ..plain(BeatKind::RunMoved, Side::Runner, 0)
        },
        Event::TrashedFromHand { side, cards, .. } => Beat {
            cards: names_of(cards),
            say: match cards {
                Cards::Known(cards) => format!("{} trashed {}", who(*side), list(&titles(cards))),
                Cards::Hidden(cards) => {
                    let cards = text::count(*cards, "card");
                    format!("{} trashed {cards} from HQ", who(*side))
                }
            },
            ..plain(
                BeatKind::Discarded,
                *side,
                u32::try_from(amount_of(cards)).ok()?,
            )
        },
        Event::Damaged {
            kind,
            amount,
            cards,
        } => {
            let word = match kind {
                DamageKind::Net => "net",
                DamageKind::Meat => "meat",
                DamageKind::Core => "core",
            };
            Beat {
                cards: names(cards),
                say: format!("{amount} {word} damage trashed {}", list(&titles(cards))),
                ..plain(BeatKind::Damage(*kind), Side::Runner, *amount)
            }
        }
        Event::TagsTaken { amount } => Beat {
            say: format!("You took {}", text::count(*amount as usize, "tag")),
            ..plain(BeatKind::TagsTaken, Side::Runner, *amount)
        },
        Event::TagsRemoved { amount } => plain(BeatKind::TagsRemoved, Side::Runner, *amount),
        Event::Discarded { side, cards } => Beat {
            cards: names_of(cards),
            say: format!("{} discarded down to hand size", who(*side)),
            ..plain(
                BeatKind::Discarded,
                *side,
                u32::try_from(amount_of(cards)).ok()?,
            )
        },
        Event::RunEnded { successful, .. } => Beat {
            say: if *successful {
                String::new()
            } else {
                "Run unsuccessful".to_owned()
            },
            ..plain(BeatKind::RunEnded, Side::Runner, u32::from(*successful))
        },
        // Nobody saw a card.
        Event::ArchivesTurnedUp { .. } | Event::Revealed { .. } | Event::LookedAt { .. } => {
            return None;
        }
        // The table shows these, or what comes next does.
        Event::AbilityUsed {
            side: Side::Runner, ..
        }
        | Event::CountersPlaced {
            counter: Counter::Credit,
            ..
        }
        | Event::CountersSpent {
            counter: Counter::Credit,
            ..
        }
        | Event::Shuffled { .. }
        | Event::TurnEnded { .. }
        | Event::ServerCreated { .. }
        | Event::ServerRemoved { .. }
        | Event::ArchivesTurnedDown
        | Event::OtherSideSet { .. }
        | Event::HostedCreditsSpent { .. }
        | Event::Breached { .. }
        | Event::GameEnded(_) => return None,
    };
    Some(Beat {
        say: text::told_to(reader, &beat.say),
        ..beat
    })
}

/// The name of a card in the rig, if it is there.
fn in_rig(view: &View, card: ObjectId) -> Vec<Name> {
    let rig = view.rig.iter().map(|installed| installed.card);
    rig.filter(|seen| seen.id == card)
        .filter_map(|seen| seen.known)
        .map(|card| card.def.id)
        .collect()
}

/// The server a card is installed in or in front of.
pub fn holding(view: &View, card: ObjectId) -> Option<String> {
    let mut servers = view.servers.iter();
    let server = servers.find(|server| server.holds(card));
    server.map(|server| text::server(server.id))
}

fn strength(view: &View, card: Card) -> Option<u32> {
    view.in_servers()
        .find(|installed| installed.card.id == card.id)?
        .strength
}

pub fn names(cards: &[Card]) -> Vec<Name> {
    cards.iter().map(|card| card.def.id).collect()
}

pub fn titles(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().map(|card| card.def.title).collect()
}

/// "A", "A and B", "A, B and C", or "nothing".
pub fn list(items: &[&str]) -> String {
    match items {
        [] => "nothing".to_owned(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Matchup;
    use icebreach_engine::{Counters, Game, Kinds, cards};

    #[test]
    fn a_subroutine_can_be_left_or_broken_after_all() {
        let way = |breaks: [bool; 2], with: &str| Shown {
            breaks: Some(breaks.to_vec()),
            with: vec![with.to_owned()],
            goes_on: breaks == [false; 2],
            ..Shown::default()
        };
        let prompt = Prompt {
            kind: DecisionKind::Window,
            title: String::new(),
            detail: String::new(),
            options: vec![
                way([true, true], "Botulus"),
                way([true, true], "Buzzsaw"),
                way([true, false], "Botulus"),
                way([true, false], "Buzzsaw"),
                way([false, false], ""),
            ],
        };
        assert_eq!(prompt.ways().count(), 4);
        // With the same card if that can do it.
        assert_eq!(prompt.way_changing(Some(0), 1), Some(Some(2)));
        assert_eq!(prompt.way_changing(Some(1), 1), Some(Some(3)));
        assert_eq!(prompt.way_changing(Some(3), 1), Some(Some(1)));
        // Nothing breaks only the second: leaving the first leaves both, and
        // breaking the second breaks both.
        assert_eq!(prompt.way_changing(Some(0), 0), Some(None));
        assert_eq!(prompt.way_changing(None, 0), Some(Some(2)));
        assert_eq!(prompt.way_changing(None, 1), Some(Some(0)));
        // Back to breaking nothing.
        assert_eq!(prompt.way_changing(Some(2), 0), Some(None));
        // Nothing breaks the second here, whatever is marked.
        let first_only = Prompt {
            options: prompt.options[2..].to_vec(),
            ..prompt
        };
        assert_eq!(first_only.way_changing(Some(0), 1), None);
        assert_eq!(first_only.way_changing(None, 1), None);
    }

    #[test]
    fn ice_says_what_kinds_a_card_on_it_makes_it() {
        let (game, _) = Game::new(Matchup::STARTER.setup(1)).expect("the decks can be played");
        let mut view = game.view(Side::Runner);
        let ids: Vec<ObjectId> = view.own.hand.iter().map(|card| card.id).collect();
        let installed = |id, name, host| InstalledView {
            card: SeenCard {
                id,
                known: cards::find(name).map(|def| Card { id, def }),
            },
            faceup: true,
            counters: Counters::default(),
            host,
            strength: None,
            became: Kinds::default(),
            blank: false,
            requirement: None,
            rez_cost: None,
            extra_subroutines: (0, 0),
            unbreakable: false,
        };
        let ice = installed(ids[0], "bran_1_0", None);
        assert!(gained(&view, &ice).is_empty());
        view.rig
            .push(installed(ids[1], "chromatophores", Some(ids[0])));
        assert_eq!(gained(&view, &ice), ["Code gate", "Sentry"]);
    }
}
