use crate::server::Installed;
use crate::state::State;
use crate::{Card, CardDef, Destination, SeenCard, ServerId, Side};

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
    pub play_area: Vec<Card>,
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
}

/// A server as a player sees it.
#[derive(Clone, Debug)]
pub struct ServerView {
    /// Which server.
    pub id: ServerId,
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
    /// Advancement counters on it.
    pub advancement: u32,
    /// Credits on it.
    pub credits: u32,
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
    pub identity: &'static CardDef,
    pub credits: u32,
    pub clicks: u32,
    pub hand: Vec<Card>,
    pub deck_size: usize,
    pub discard: Vec<Card>,
    pub score_area: Vec<Card>,
    pub points: u32,
}

/// A player's view of the other side.
#[derive(Clone, Debug)]
pub struct OpponentView {
    /// Their identity.
    pub identity: &'static CardDef,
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
    /// Agendas they have scored or stolen.
    pub score_area: Vec<Card>,
    /// What those agendas are worth.
    pub points: u32,
}

impl View {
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
                deck_size: own.deck.len(),
                discard: own.discard.iter().map(|d| d.card).collect(),
                score_area: own.score_area.clone(),
                points: own.points(),
            },
            opponent: OpponentView {
                identity: opponent.identity,
                credits: opponent.credits,
                clicks: opponent.clicks,
                hand_size: opponent.hand.len(),
                deck_size: opponent.deck.len(),
                facedown_discards: opponent.discard.len() - visible.len(),
                discard: visible,
                score_area: opponent.score_area.clone(),
                points: opponent.points(),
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
                    ice: installed(&server.ice, viewer),
                    root: installed(&server.root, viewer),
                })
                .collect(),
            rig: installed(&state.rig, viewer),
            memory_used: state.memory_used(),
            memory_limit: state.memory_limit(),
        }
    }
}

fn seen(card: Card, visible: bool) -> SeenCard {
    let seen = SeenCard::from(card);
    if visible { seen } else { seen.hidden() }
}

fn installed(cards: &[Installed], viewer: Side) -> Vec<InstalledView> {
    cards
        .iter()
        .map(|installed| InstalledView {
            card: seen(
                installed.card,
                installed.is_faceup() || installed.card.def.side == viewer,
            ),
            faceup: installed.is_faceup(),
            advancement: installed.advancement,
            credits: installed.credits,
        })
        .collect()
}
