use crate::ongoing::Spending;
use crate::run::{Accessed, RunCost};
use crate::server::{Installed, Kinds};
use crate::state::State;
use crate::{Card, Counters, Destination, Effect, ObjectId, PlayedCard, SeenCard, ServerId, Side};

/// The game as one player is allowed to see it.
#[derive(Clone, Debug)]
pub struct View {
    /// Whose turn it is.
    pub active: Side,
    /// The turn number, counted across both players.
    pub turn: u32,
    /// The viewer's own side.
    pub own: OwnView,
    /// What the viewer can see of the other side.
    pub opponent: OpponentView,
    /// Cards being played.
    pub play_area: Vec<PlayedCard>,
    /// The card being installed, if any.
    pub installing: Option<InstallingView>,
    /// HQ, R&D and Archives, then remotes from oldest to newest.
    pub servers: Vec<ServerView>,
    /// The Runner's installed cards, oldest first.
    pub rig: Vec<InstalledView>,
    /// Memory the Runner's programs use.
    pub memory_used: u32,
    /// Memory the Runner has.
    pub memory_limit: u32,
    /// Tags on the Runner.
    pub tags: u32,
    /// Core damage the Runner has taken.
    pub core_damage: u32,
    /// Bad publicity the Corp has.
    pub bad_publicity: u32,
    /// Everything the Runner could spend on an ability now: their pool and
    /// whatever cards give them.
    pub funds: u32,
    /// Printed points on the agendas the Corp scored this turn.
    pub scored_this_turn: u32,
    /// The Runner's mark, if they have one this turn.
    pub mark: Option<ServerId>,
    /// Servers chosen for cards this turn.
    pub chosen_servers: Vec<(ObjectId, ServerId)>,
    /// Cards on other cards that are not installed themselves.
    pub hosted: Vec<HostedView>,
    /// Counters on agendas in score areas and on the Corp's identity.
    pub on_others: Vec<(ObjectId, Counters)>,
    /// Cards from a hand that an operation has both players looking at.
    pub revealed: Vec<Card>,
    /// Cards accessed in this breach or revealed that are still in the same hand,
    /// deck or discard pile.
    pub left_there: Vec<SeenCard>,
    /// The run in progress, if any.
    pub run: Option<RunView>,
    /// The card being accessed.
    pub accessing: Option<SeenCard>,
}

/// A run as a player sees it.
#[derive(Clone, Debug)]
pub struct RunView {
    /// The server being run.
    pub server: ServerId,
    /// The server the Runner will get to, which an event can make another.
    pub bound_for: ServerId,
    /// The ice being encountered, or else the ice at the Runner's position.
    pub ice: Option<ObjectId>,
    /// How many more pieces of ice are ahead.
    pub ice_ahead: usize,
    /// Runner cards that cannot break subroutines for the rest of the run.
    pub cannot_break: Vec<ObjectId>,
    /// How the encounter with that ice stands, if it has begun.
    pub encounter: Option<EncounterView>,
    /// Whether the run has been successful.
    pub successful: bool,
    /// What is left of the credits the Runner got for bad publicity.
    pub fund: u32,
    /// Cards accessed so far, including the current one.
    pub accessed: Vec<SeenCard>,
}

/// An encounter with a piece of ice.
#[derive(Clone, Debug)]
pub struct EncounterView {
    /// The ice's subroutines, with any it gained for the encounter, or what
    /// resolves instead of each.
    pub subroutines: Vec<&'static [Effect]>,
    /// Whether each subroutine has been broken.
    pub broken: Vec<bool>,
    /// How many more printed subroutines can be broken, if the Corp has put a
    /// limit on that.
    pub most_to_break: Option<usize>,
}

/// A server as a player sees it.
#[derive(Clone, Debug)]
pub struct ServerView {
    /// Which server.
    pub id: ServerId,
    /// What it costs the Runner to run it, on top of anything else.
    pub run_cost: RunCost,
    /// Ice protecting it, innermost first.
    pub ice: Vec<InstalledView>,
    /// Cards in its root, oldest first.
    pub root: Vec<InstalledView>,
}

/// An installed card as a player sees it.
#[derive(Clone, Copy, Debug)]
pub struct InstalledView {
    /// The card.
    pub card: SeenCard,
    /// Whether both players can see it.
    pub faceup: bool,
    /// What is on it.
    pub counters: Counters,
    /// The installed card it is on: ice for a trojan, or an icebreaker.
    pub host: Option<ObjectId>,
    /// Its strength now, if it is known ice or an icebreaker.
    pub strength: Option<u32>,
    /// Kinds of ice it is beyond what is printed on it.
    pub became: Kinds,
    /// Whether it has lost its abilities. Ice keeps its printed subroutines.
    pub blank: bool,
    /// How many advancement counters it takes to score it now, if it is a
    /// known agenda.
    pub requirement: Option<u32>,
    /// What it costs to rez now, if it is a known card that can be.
    pub rez_cost: Option<u32>,
    /// How many subroutines it has before its printed ones, and after them, if
    /// it is known ice.
    pub extra_subroutines: (usize, usize),
    /// Whether the Runner's cards cannot break its subroutines.
    pub unbreakable: bool,
}

/// A card that sits on another without being installed.
#[derive(Clone, Copy, Debug)]
pub struct HostedView {
    /// Whose card it is.
    pub side: Side,
    /// The card.
    pub card: SeenCard,
    /// The installed card it is on.
    pub on: ObjectId,
    /// Whether it has been used by turning it face down.
    pub turned_down: bool,
}

/// A card partway through being installed.
#[derive(Clone, Copy, Debug)]
pub struct InstallingView {
    /// Who is installing it.
    pub side: Side,
    /// The card.
    pub card: SeenCard,
    /// Where it is going.
    pub at: Destination,
}

/// A player's view of their own side.
#[derive(Clone, Debug)]
#[allow(missing_docs, reason = "the fields say what they are")]
pub struct OwnView {
    pub identity: Card,
    pub credits: u32,
    pub clicks: u32,
    pub hand: Vec<Card>,
    pub maximum_hand_size: i32,
    pub deck_size: usize,
    /// The cards they are looking at from the top of a deck, in no order that
    /// means anything.
    pub searching: Vec<Card>,
    pub discard: Vec<Card>,
    /// Which of those the other side cannot see.
    pub facedown: Vec<ObjectId>,
    pub removed: Vec<Card>,
    pub score_area: Vec<Card>,
    pub points: u32,
    pub points_to_win: u32,
    /// The side they have secretly given their identity.
    pub other_side: Option<&'static str>,
}

/// A player's view of the other side.
#[derive(Clone, Debug)]
pub struct OpponentView {
    /// Their identity.
    pub identity: Card,
    /// Credits in their pool.
    pub credits: u32,
    /// Clicks they have left.
    pub clicks: u32,
    /// Cards in their hand.
    pub hand_size: usize,
    /// Cards in their deck.
    pub deck_size: usize,
    /// Faceup cards in their discard pile.
    pub discard: Vec<Card>,
    /// How many more cards in their discard pile are face down.
    pub facedown_discards: usize,
    /// Their cards that are out of the game.
    pub removed: Vec<Card>,
    /// Agendas they have scored or stolen.
    pub score_area: Vec<Card>,
    /// What those agendas are worth.
    pub points: u32,
    /// The agenda points they need to win.
    pub points_to_win: u32,
}

impl ServerView {
    /// Its ice, innermost first, and then the cards in its root.
    pub fn cards(&self) -> impl Iterator<Item = &InstalledView> {
        self.ice.iter().chain(&self.root)
    }

    /// Whether a card is in it or protects it.
    #[must_use]
    pub fn holds(&self, card: ObjectId) -> bool {
        self.cards().any(|installed| installed.card.id == card)
    }
}

impl View {
    /// The Corp's installed cards.
    pub fn in_servers(&self) -> impl Iterator<Item = &InstalledView> {
        self.servers.iter().flat_map(ServerView::cards)
    }

    /// The ice the Runner is at, if any.
    #[must_use]
    pub fn ice_here(&self) -> Option<&InstalledView> {
        let ice = self.run.as_ref()?.ice?;
        let mut all = self.servers.iter().flat_map(|server| &server.ice);
        all.find(|installed| installed.card.id == ice)
    }

    pub(crate) fn new(state: &State, viewer: Side) -> Self {
        let own = &state.players[viewer];
        let opponent = &state.players[viewer.opponent()];
        let visible: Vec<Card> = opponent
            .discard
            .iter()
            .filter(|discarded| discarded.faceup)
            .map(|discarded| discarded.card)
            .collect();
        Self {
            active: state.active,
            turn: state.turn,
            own: OwnView {
                identity: own.identity,
                credits: own.credits,
                clicks: own.clicks,
                hand: own.hand.clone(),
                maximum_hand_size: state.maximum_hand_size(viewer),
                deck_size: own.deck.len(),
                searching: {
                    let mut cards: Vec<Card> = state.looked_at(viewer).collect();
                    cards.sort_by_key(|card| card.def.id);
                    cards
                },
                discard: own.discard.iter().map(|d| d.card).collect(),
                facedown: own
                    .discard
                    .iter()
                    .filter(|discarded| !discarded.faceup)
                    .map(|discarded| discarded.card.id)
                    .collect(),
                removed: own.removed.clone(),
                score_area: own.score_area.clone(),
                points: state.points(viewer),
                points_to_win: state.points_to_win(viewer),
                other_side: state.other_side.filter(|_| viewer == Side::Corp),
            },
            opponent: OpponentView {
                identity: opponent.identity,
                credits: opponent.credits,
                clicks: opponent.clicks,
                hand_size: opponent.hand.len(),
                deck_size: opponent.deck.len(),
                facedown_discards: opponent.discard.len() - visible.len(),
                discard: visible,
                removed: opponent.removed.clone(),
                score_area: opponent.score_area.clone(),
                points: state.points(viewer.opponent()),
                points_to_win: state.points_to_win(viewer.opponent()),
            },
            play_area: state.play_area.clone(),
            installing: state.installing.map(|installing| InstallingView {
                side: installing.side,
                card: seen(
                    installing.card,
                    installing.side == viewer || installing.side == Side::Runner,
                ),
                at: installing.at,
            }),
            servers: state
                .servers
                .iter()
                .map(|server| ServerView {
                    id: server.id,
                    run_cost: state.cost_to_run(server.id),
                    ice: installed(state, &server.ice, viewer),
                    root: installed(state, &server.root, viewer),
                })
                .collect(),
            rig: installed(state, &state.rig, viewer),
            memory_used: state.memory_used(),
            memory_limit: state.memory_limit(),
            tags: state.tags,
            core_damage: state.core_damage,
            bad_publicity: state.bad_publicity,
            funds: state.funds(Side::Runner, Spending::Other),
            scored_this_turn: state.points_scored_this_turn(),
            mark: state.mark,
            chosen_servers: state.chosen_servers.clone(),
            hosted: state
                .hosted
                .iter()
                .map(|hosted| HostedView {
                    side: hosted.card.def.side,
                    card: seen(hosted.card, hosted.faceup || hosted.card.def.side == viewer),
                    on: hosted.on,
                    turned_down: hosted.turned_down,
                })
                .collect(),
            on_others: state.on_others.clone(),
            revealed: state.revealed.clone(),
            left_there: left_there(state, viewer),
            accessing: state.accessing.map(|accessed| accessed.seen_by(viewer)),
            run: state.run.as_ref().map(|run| {
                let breach = state.breach.as_ref();
                RunView {
                    bound_for: run
                        .detour
                        .filter(|(_, detour)| detour.cost.is_none())
                        .and_then(|(_, detour)| state.servers_to_run(detour.to).first().copied())
                        .or(run.breaches)
                        .unwrap_or(run.server),
                    fund: run.fund,
                    server: run.server,
                    ice: state.encounter.as_ref().map(|now| now.ice).or(run.ice),
                    ice_ahead: run.inward,
                    cannot_break: run.cannot_break.clone(),
                    encounter: state.encounter.as_ref().map(|encounter| EncounterView {
                        subroutines: match state.softened() {
                            Some(instead) => vec![instead; encounter.subroutines.len()],
                            None => encounter.subroutines.clone(),
                        },
                        broken: encounter.broken.clone(),
                        most_to_break: state.most_to_break(),
                    }),
                    successful: run.successful,
                    accessed: breach.map_or_else(Vec::new, |breach| {
                        let seen = |accessed: &Accessed| accessed.seen_by(viewer);
                        breach.accessed.iter().map(seen).collect()
                    }),
                }
            }),
        }
    }
}

fn left_there(state: &State, viewer: Side) -> Vec<SeenCard> {
    let accessed = state.breach.iter().flat_map(|breach| &breach.accessed);
    let shown = accessed.map(|accessed| accessed.seen_by(viewer));
    let shown = shown.chain(state.revealed.iter().map(|card| SeenCard::from(*card)));
    let there = |card: &SeenCard| {
        [Side::Corp, Side::Runner].into_iter().any(|side| {
            let player = &state.players[side];
            let mut hidden = player.hand.iter().chain(&player.deck);
            let mut discard = player.discard.iter();
            hidden.any(|it| it.id == card.id) || discard.any(|it| it.card.id == card.id)
        })
    };
    shown.filter(there).collect()
}

fn seen(card: Card, visible: bool) -> SeenCard {
    let seen = SeenCard::from(card);
    if visible { seen } else { seen.hidden() }
}

fn installed(state: &State, cards: &[Installed], viewer: Side) -> Vec<InstalledView> {
    let breach = state.breach.as_ref();
    cards
        .iter()
        .map(|installed| {
            let id = installed.card.id;
            let accessed = breach.is_some_and(|breach| breach.has_accessed(id));
            let visible = installed.is_faceup() || installed.card.def.side == viewer || accessed;
            let card = installed.card;
            let can_be_rezzed = visible
                && card.def.side == Side::Corp
                && !installed.is_faceup()
                && !card.def.is_agenda();
            InstalledView {
                card: seen(installed.card, visible),
                faceup: installed.is_faceup(),
                counters: installed.counters,
                host: installed.host,
                became: state.became(installed),
                strength: if visible { state.strength(id) } else { None },
                blank: state.is_blank(id),
                requirement: if visible {
                    state.requirement(installed.card)
                } else {
                    None
                },
                rez_cost: can_be_rezzed.then(|| state.rez_cost(card)),
                extra_subroutines: if visible && installed.card.def.is_ice() {
                    let (all, printed) = state.subroutines(installed.card);
                    (printed.start, all.len() - printed.end)
                } else {
                    (0, 0)
                },
                unbreakable: state.is_unbreakable(id),
            }
        })
        .collect()
}
