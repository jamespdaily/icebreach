//! What the screen draws, as plain data. It holds only what the player may see,
//! whichever side they play, and is laid out by side: what is on the table is
//! the Runner's or the Corp's, wherever the player sits.

#![expect(
    missing_docs,
    reason = "the names say it; what they don't say is written down"
)]

mod beats;

pub use self::beats::{Beat, BeatKind, CardsHeld, beat, cards_held, changes, count_back};

use icebreach_engine::ability::Constant;
use icebreach_engine::{
    Ability, Card, CardDef, Counter, DecisionKind, Effect, IceKind, InstalledView, ObjectId,
    OpponentView, ServerId, ServerView, Side, View,
};
use serde::Serialize;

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
    /// The server that is the Runner's mark.
    pub mark: Option<ServerId>,
    pub servers: Vec<ServerShown>,
    /// Operations that stay in play for a while.
    pub lasting: Vec<Name>,
}

impl Board {
    /// Which server it is from the left, if it is there.
    #[must_use]
    pub fn number_of(&self, id: ServerId) -> Option<usize> {
        self.servers.iter().position(|server| server.id == id)
    }

    /// The server, if it is there.
    #[must_use]
    pub fn server(&self, id: ServerId) -> Option<&ServerShown> {
        self.servers.iter().find(|server| server.id == id)
    }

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
    pub id: ServerId,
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

/// What it would take to break all of a piece of ice.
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
    pub server: ServerId,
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
    pub server: Option<ServerId>,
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
    pub server: Option<ServerId>,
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
    let place = text::server(holding(view, card)?);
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
        id: server.id,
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
        mark: view.mark,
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
        server: run.server,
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

/// The server a card is installed in or in front of.
pub fn holding(view: &View, card: ObjectId) -> Option<ServerId> {
    let mut servers = view.servers.iter();
    let server = servers.find(|server| server.holds(card));
    server.map(|server| server.id)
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
    use icebreach_engine::SeenCard;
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
