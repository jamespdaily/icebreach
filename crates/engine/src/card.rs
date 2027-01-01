use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ability::{
    Ability, Amount, Change, Condition, Constant, Cost, Effect, Filter, Limit, Preventable, Timing,
    Trigger, Users,
};
use crate::printed::Printed;
use crate::{Side, cards};

/// What a card is and does. Definitions are plain data: the engine carries
/// them out, and an AI or interface can read them.
#[derive(Debug)]
pub struct CardDef {
    /// Stable name used in decks, matching NetrunnerDB's card id.
    pub id: &'static str,
    /// Printed title.
    pub title: &'static str,
    /// Whose deck the card belongs to.
    pub side: Side,
    /// The faction it comes from.
    pub faction: Faction,
    /// The kind of card.
    pub card_type: CardType,
    /// Printed play, install or rez cost in credits.
    pub cost: u32,
    /// Whether only one copy may be active at a time.
    pub unique: bool,
    /// The printed subtypes.
    pub subtypes: &'static [Subtype],
    /// What it costs a deck of another faction to include, in influence. Most
    /// agendas and all identities cannot be in one at all.
    pub influence: Option<u32>,
    /// The influence a deck with this identity can spend, if it is an identity
    /// with a limit.
    pub influence_limit: Option<u32>,
    /// The link printed on it, if it is a Runner's identity.
    pub base_link: u32,
    /// The most copies a deck may have.
    pub deck_limit: usize,
    /// The id of what is printed on the other side, if that is not a card back.
    pub other_side: Option<&'static str>,
    /// Whether this is the side of an identity that no game starts on.
    pub back: bool,
    /// Who made the picture.
    pub artist: &'static str,
    /// Everything the card does.
    pub abilities: Vec<Ability>,
}

/// The kinds of card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardType {
    /// Represents the player.
    Identity {
        /// Fewest cards its deck may hold.
        minimum_deck_size: usize,
    },
    /// Played by the Runner, then trashed.
    Event,
    /// The Runner's equipment.
    Hardware {
        /// Whether it is a console, of which the Runner may have one.
        console: bool,
    },
    /// The Runner's software.
    Program {
        /// Memory it takes up while installed.
        memory: u32,
        /// Printed strength. Only icebreakers have one [3.9.5a].
        strength: Option<u32>,
    },
    /// The Runner's contacts and jobs.
    Resource,
    /// Played by the Corp, then trashed.
    Operation {
        /// What the Runner pays to trash it when accessing it, if they can.
        trash_cost: Option<u32>,
    },
    /// What the Corp scores and the Runner steals.
    Agenda {
        /// Advancement counters needed to score it.
        requirement: u32,
        /// Points it is worth.
        points: u32,
    },
    /// Installed in a remote server.
    Asset {
        /// What the Runner pays to trash it when accessing it.
        trash_cost: u32,
    },
    /// Installed in any server, alongside anything else.
    Upgrade {
        /// What the Runner pays to trash it when accessing it.
        trash_cost: u32,
    },
    /// Protects a server.
    Ice {
        /// Which icebreakers work on it. A few pieces are of two kinds, which
        /// [`CardDef::is_kind`] knows about.
        kind: IceKind,
        /// Printed strength.
        strength: u32,
    },
}

/// The factions, and what belongs to none of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs, reason = "the names say what they are")]
pub enum Faction {
    Anarch,
    Criminal,
    Shaper,
    NeutralRunner,
    HaasBioroid,
    Jinteki,
    Nbn,
    WeylandConsortium,
    NeutralCorp,
}

impl Faction {
    /// Whether it stands for belonging to none.
    #[must_use]
    pub const fn is_neutral(self) -> bool {
        matches!(self, Self::NeutralCorp | Self::NeutralRunner)
    }
}

/// Every subtype printed on a card [2.16].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs, reason = "the names say what they are")]
pub enum Subtype {
    Academic,
    Advertisement,
    Ai,
    Ambush,
    Ap,
    Barrier,
    Bioroid,
    BlackOps,
    Character,
    Chip,
    Clone,
    CodeGate,
    Companion,
    Connection,
    Console,
    Corp,
    Cybernetic,
    Cyborg,
    Daemon,
    Decoder,
    DeepNet,
    Department,
    Destroyer,
    Digital,
    Division,
    Double,
    Enforcer,
    Executive,
    Expansion,
    Expendable,
    Facility,
    Fracter,
    GMod,
    Genetics,
    GrayOps,
    Harmonic,
    Hostile,
    Icebreaker,
    Industrial,
    Initiative,
    Job,
    Killer,
    Liability,
    Location,
    Lockdown,
    Mandate,
    Megacorp,
    Mod,
    Mythic,
    Natural,
    Observer,
    Political,
    Priority,
    Psi,
    Public,
    Region,
    Research,
    Ritzy,
    Run,
    Sabotage,
    Security,
    Seedy,
    Sentry,
    Stealth,
    Sysop,
    Terminal,
    Tracer,
    Transaction,
    Trap,
    Triple,
    Trojan,
    Unsubstantiated,
    Vehicle,
    Virtual,
    Virus,
    Weapon,
}

/// The kinds of ice that icebreakers care about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the names say what they are")]
pub enum IceKind {
    Barrier,
    CodeGate,
    Sentry,
    /// None of those three.
    Other,
}

impl IceKind {
    /// How many there are.
    pub(crate) const KINDS: usize = Self::Other as usize + 1;
}

impl Subtype {
    /// The kind of ice that has this subtype, if it makes one.
    pub(crate) const fn ice_kind(self) -> Option<IceKind> {
        match self {
            Self::Barrier => Some(IceKind::Barrier),
            Self::CodeGate => Some(IceKind::CodeGate),
            Self::Sentry => Some(IceKind::Sentry),
            _ => None,
        }
    }
}

impl CardDef {
    /// The card with this id, which does nothing yet beyond what is printed
    /// around its text.
    pub(crate) fn new(id: &str) -> Self {
        let printed = Printed::find(id);
        Self {
            id: &printed.id,
            title: &printed.title,
            side: printed.side.into(),
            faction: printed.faction,
            card_type: printed.card_type(),
            cost: printed.cost.unwrap_or_default(),
            unique: printed.unique,
            subtypes: &printed.subtypes,
            influence: printed.influence,
            base_link: printed.base_link,
            influence_limit: printed.influence_limit,
            deck_limit: printed.deck_limit,
            other_side: printed.other_side.as_deref(),
            back: printed.back,
            artist: &printed.artist,
            abilities: Vec::new(),
        }
    }

    fn with(mut self, ability: Ability) -> Self {
        self.abilities.push(ability);
        self
    }

    pub(crate) fn on_play(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Play(effects.into()))
    }

    /// An action that costs a click and these costs.
    pub(crate) fn action_costing(
        self,
        costs: impl Into<Vec<Cost>>,
        effects: impl Into<Vec<Effect>>,
    ) -> Self {
        self.with(Ability::Action {
            costs: costs.into(),
            once_per_turn: false,
            users: Users::Controller,
            only_if: None,
            from_hand: false,
            effects: effects.into(),
        })
    }

    /// Lets other players use the action just added.
    pub(crate) fn used_by(mut self, who: Users) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::Action { users, .. }) => *users = who,
            other => unreachable!("{other:?} is not an action"),
        }
        self
    }

    /// Has the action just added be used from hand.
    pub(crate) fn while_in_hand(mut self) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::Action { from_hand, .. }) => *from_hand = true,
            other => unreachable!("{other:?} is not an action"),
        }
        self
    }

    /// Lets the ability just added be used only while something is true.
    pub(crate) fn usable_if(mut self, condition: Condition) -> Self {
        match self.abilities.last_mut() {
            Some(
                Ability::Action { only_if, .. }
                | Ability::Paid { only_if, .. }
                | Ability::Prevents { only_if, .. },
            ) => {
                *only_if = Some(condition);
            }
            other => unreachable!("{other:?} is not used"),
        }
        self
    }

    pub(crate) fn action(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.action_costing([], effects)
    }

    pub(crate) fn when(
        self,
        triggers: impl Into<Vec<Trigger>>,
        effects: impl Into<Vec<Effect>>,
    ) -> Self {
        self.with(Ability::When {
            triggers: triggers.into(),
            limit: Limit::None,
            optional: false,
            persistent: false,
            effects: effects.into(),
        })
    }

    pub(crate) fn may_when(
        self,
        triggers: impl Into<Vec<Trigger>>,
        effects: impl Into<Vec<Effect>>,
    ) -> Self {
        let mut card = self.when(triggers, effects);
        if let Some(Ability::When { optional, .. }) = card.abilities.last_mut() {
            *optional = true;
        }
        card
    }

    /// Limits the ability just added to the first time each turn.
    pub(crate) fn first_each_turn(mut self) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::When { limit, .. }) => *limit = Limit::FirstEachTurn,
            other => unreachable!("{other:?} has no first time"),
        }
        self
    }

    /// Limits the ability just added to the first time each run.
    pub(crate) fn first_each_run(mut self) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::When { limit, .. }) => *limit = Limit::FirstEachRun,
            other => unreachable!("{other:?} has no first time"),
        }
        self
    }

    /// Limits the ability just added to once each turn.
    pub(crate) fn once_per_turn(mut self) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::When { limit, .. }) => *limit = Limit::OncePerTurn,
            Some(Ability::Paid { limit, .. }) => *limit = Limit::OncePerTurn,
            Some(
                Ability::Action { once_per_turn, .. }
                | Ability::TrashAccessed { once_per_turn, .. },
            ) => *once_per_turn = true,
            other => unreachable!("{other:?} has no such limit"),
        }
        self
    }

    /// Limits the paid ability just added to once each run.
    pub(crate) fn once_per_run(mut self) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::Paid { limit, .. }) => *limit = Limit::OncePerRun,
            other => unreachable!("{other:?} has no such limit"),
        }
        self
    }

    /// Limits the paid ability just added to once each encounter.
    pub(crate) fn once_per_encounter(mut self) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::Paid { limit, .. }) => *limit = Limit::OncePerEncounter,
            other => unreachable!("{other:?} has no such limit"),
        }
        self
    }

    /// Lets the ability just added outlast the card.
    pub(crate) fn persistent(mut self) -> Self {
        match self.abilities.last_mut() {
            Some(
                Ability::When { persistent, .. }
                | Ability::Always(Constant::Change(Change { persistent, .. })),
            ) => *persistent = true,
            other => unreachable!("{other:?} cannot be persistent"),
        }
        self
    }

    /// Makes the paid ability just added cost less while something is true.
    pub(crate) fn cheaper_if(self, by: u32, condition: Condition) -> Self {
        self.discount((by.into(), Some(condition)))
    }

    /// Makes the paid ability just added cost this much less.
    pub(crate) fn cheaper_by(self, by: Amount) -> Self {
        self.discount((by, None))
    }

    fn discount(mut self, by: (Amount, Option<Condition>)) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::Paid { cheaper, .. }) => *cheaper = Some(by),
            other => unreachable!("{other:?} costs nothing"),
        }
        self
    }

    pub(crate) fn subroutine(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Subroutine(effects.into()))
    }

    fn paid_when(
        self,
        timing: Timing,
        costs: impl Into<Vec<Cost>>,
        effects: impl Into<Vec<Effect>>,
    ) -> Self {
        self.with(Ability::Paid {
            costs: costs.into(),
            cheaper: None,
            timing,
            only_if: None,
            limit: Limit::None,
            effects: effects.into(),
        })
    }

    pub(crate) fn interface(
        self,
        costs: impl Into<Vec<Cost>>,
        effects: impl Into<Vec<Effect>>,
    ) -> Self {
        self.paid_when(Timing::Interface, costs, effects)
    }

    /// An ability the Runner can use in encounters.
    pub(crate) fn encounter(
        self,
        costs: impl Into<Vec<Cost>>,
        effects: impl Into<Vec<Effect>>,
    ) -> Self {
        self.paid_when(Timing::Encounter, costs, effects)
    }

    pub(crate) fn anytime(
        self,
        costs: impl Into<Vec<Cost>>,
        effects: impl Into<Vec<Effect>>,
    ) -> Self {
        self.paid_when(Timing::Anytime, costs, effects)
    }

    /// Keeps something from happening, for a price.
    pub(crate) fn prevents(self, what: Preventable, costs: impl Into<Vec<Cost>>) -> Self {
        self.with(Ability::Prevents {
            what,
            costs: costs.into(),
            only_if: None,
            then: Vec::new(),
        })
    }

    /// Has the prevention just added do something more.
    pub(crate) fn and_does(mut self, effects: impl Into<Vec<Effect>>) -> Self {
        match self.abilities.last_mut() {
            Some(Ability::Prevents { then, .. }) => *then = effects.into(),
            other => unreachable!("{other:?} prevents nothing"),
        }
        self
    }

    /// Trashes a card like this while the Runner is accessing it.
    pub(crate) fn trashes_accessed(
        self,
        costs: impl Into<Vec<Cost>>,
        like: Filter,
        then: impl Into<Vec<Effect>>,
    ) -> Self {
        self.with(Ability::TrashAccessed {
            costs: costs.into(),
            like,
            once_per_turn: false,
            hosts: false,
            then: then.into(),
        })
    }

    /// Puts a card like this on this one while the Runner is accessing it.
    pub(crate) fn hosts_accessed(self, costs: impl Into<Vec<Cost>>, like: Filter) -> Self {
        self.with(Ability::TrashAccessed {
            costs: costs.into(),
            like,
            once_per_turn: false,
            hosts: true,
            then: Vec::new(),
        })
    }

    pub(crate) fn always(self, constant: impl Into<Constant>) -> Self {
        self.with(Ability::Always(constant.into()))
    }

    /// Whether the card has this subtype.
    #[must_use]
    pub fn is(&self, subtype: Subtype) -> bool {
        self.subtypes.contains(&subtype)
    }

    /// Whether the card is played, not installed.
    #[must_use]
    pub const fn is_playable(&self) -> bool {
        matches!(self.card_type, CardType::Event | CardType::Operation { .. })
    }

    /// Whether the Corp can pay to advance the card.
    #[must_use]
    pub fn is_advanceable(&self) -> bool {
        self.is_agenda() || self.constants().any(|c| *c == Constant::Advanceable)
    }

    /// Whether this agenda goes in face up and works from then on.
    pub(crate) fn installs_faceup(&self) -> bool {
        self.constants().any(|c| *c == Constant::InstalledFaceup)
    }

    /// Whether the Corp may rez the card in a paid ability window. Ice waits
    /// until the Runner approaches it [3.4.3a].
    pub(crate) const fn rezzes_in_a_window(&self) -> bool {
        matches!(
            self.card_type,
            CardType::Asset { .. } | CardType::Upgrade { .. }
        )
    }

    /// Whether the card is an agenda.
    #[must_use]
    pub const fn is_agenda(&self) -> bool {
        matches!(self.card_type, CardType::Agenda { .. })
    }

    /// Whether the card shares a remote's one agenda or asset slot [3.3.1].
    #[must_use]
    pub const fn fills_a_remote(&self) -> bool {
        matches!(
            self.card_type,
            CardType::Agenda { .. } | CardType::Asset { .. }
        )
    }

    /// Whether it can be installed there, as `ice` or in the root of a server.
    #[must_use]
    pub fn can_be_in_server(&self, ice: bool, server: crate::ServerId) -> bool {
        self.goes_there(ice, !server.is_remote()) && self.can_be_in(server)
    }

    /// Whether cards of its type can, whatever this one says of itself.
    pub(crate) const fn goes_there(&self, ice: bool, central: bool) -> bool {
        match self.card_type {
            CardType::Ice { .. } => ice,
            CardType::Agenda { .. } | CardType::Asset { .. } => !ice && !central,
            CardType::Upgrade { .. } => !ice,
            _ => false,
        }
    }

    pub(crate) const fn memory(&self) -> u32 {
        match self.card_type {
            CardType::Program { memory, .. } => memory,
            _ => 0,
        }
    }

    /// Whether the card is ice.
    #[must_use]
    pub const fn is_ice(&self) -> bool {
        matches!(self.card_type, CardType::Ice { .. })
    }

    /// Whether the card is ice of this kind, as printed.
    #[must_use]
    pub fn is_kind(&self, wanted: IceKind) -> bool {
        let printed = matches!(self.card_type, CardType::Ice { kind, .. } if kind == wanted);
        let mut subtypes = self.subtypes.iter();
        printed || (self.is_ice() && subtypes.any(|s| s.ice_kind() == Some(wanted)))
    }

    /// Whether the card is an icebreaker.
    #[must_use]
    pub const fn is_icebreaker(&self) -> bool {
        matches!(
            self.card_type,
            CardType::Program {
                strength: Some(_),
                ..
            }
        )
    }

    /// Printed strength, for ice and icebreakers.
    #[must_use]
    pub const fn strength(&self) -> Option<u32> {
        match self.card_type {
            CardType::Ice { strength, .. } => Some(strength),
            CardType::Program { strength, .. } => strength,
            _ => None,
        }
    }

    /// What the Runner pays to trash the card when accessing it, if they can.
    #[must_use]
    pub const fn trash_cost(&self) -> Option<u32> {
        match self.card_type {
            CardType::Asset { trash_cost } | CardType::Upgrade { trash_cost } => Some(trash_cost),
            CardType::Operation { trash_cost } => trash_cost,
            _ => None,
        }
    }

    /// The card's subroutines, in order.
    pub fn subroutines(&self) -> impl Iterator<Item = &[Effect]> {
        self.abilities.iter().filter_map(|ability| match ability {
            Ability::Subroutine(effects) => Some(effects.as_slice()),
            _ => None,
        })
    }

    /// What is true while the card is active.
    pub fn constants(&self) -> impl Iterator<Item = &Constant> {
        self.abilities.iter().filter_map(|ability| match ability {
            Ability::Always(constant) => Some(constant),
            _ => None,
        })
    }
}

/// Identifies a card for as long as it stays in one zone. A card that changes
/// zone becomes a new object with a new id [1.12.1].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectId(pub(crate) u32);

/// A card in a zone.
#[derive(Clone, Copy)]
pub struct Card {
    /// This object's id.
    pub id: ObjectId,
    /// What the card is.
    pub def: &'static CardDef,
}

impl PartialEq for Card {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.def.id == other.def.id
    }
}

impl Eq for Card {}

impl fmt::Debug for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.def.id, self.id.0)
    }
}

/// A card as someone sees it. A facedown card is only a card.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SeenCard {
    /// This object's id.
    pub id: ObjectId,
    /// What the card is, if the viewer may know.
    pub known: Option<Card>,
}

impl SeenCard {
    pub(crate) const fn hidden(self) -> Self {
        Self {
            known: None,
            ..self
        }
    }
}

impl From<Card> for SeenCard {
    fn from(card: Card) -> Self {
        Self {
            id: card.id,
            known: Some(card),
        }
    }
}

impl fmt::Debug for SeenCard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.known {
            Some(card) => card.fmt(f),
            None => write!(f, "?#{}", self.id.0),
        }
    }
}

/// The name of a card, which is the same for every copy of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CardName(&'static str);

impl CardName {
    /// The id of the card.
    #[must_use]
    pub const fn id(self) -> &'static str {
        self.0
    }
}

impl Serialize for CardName {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for CardName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        let card = cards::find(&id);
        card.map(CardDef::name)
            .ok_or_else(|| D::Error::custom(format!("there is no card called {id}")))
    }
}

impl CardDef {
    /// The card's name, to name it by.
    #[must_use]
    pub const fn name(&self) -> CardName {
        CardName(self.id)
    }
}
