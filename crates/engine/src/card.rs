use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Side;
use crate::printed::Printed;
use crate::run::RunPlan;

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
    /// The most copies a deck may have.
    pub deck_limit: usize,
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
    Operation,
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
        /// Which icebreakers work on it.
        kind: IceKind,
        /// Printed strength.
        strength: u32,
    },
}

/// The factions, and what belongs to none of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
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

/// Every subtype printed on a card [2.16].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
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
    Connection,
    Console,
    Corp,
    Cyborg,
    Decoder,
    DeepNet,
    Destroyer,
    Division,
    Double,
    Executive,
    Expansion,
    Fracter,
    GMod,
    Genetics,
    GrayOps,
    Hostile,
    Icebreaker,
    Industrial,
    Initiative,
    Job,
    Killer,
    Location,
    Megacorp,
    Mod,
    Natural,
    Observer,
    Region,
    Research,
    Run,
    Security,
    Seedy,
    Sentry,
    Transaction,
    Trojan,
    Unsubstantiated,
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
}

/// What an ability costs to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Cost {
    /// Pay this many credits.
    Credits(u32),
    /// Spend this many clicks.
    Clicks(u32),
    /// Lose this many clicks.
    LoseClicks(u32),
    /// Remove this many virus counters from the card itself.
    VirusCounters(u32),
}

/// One ability on a card [9.3.7].
#[derive(Debug)]
pub enum Ability {
    /// Carried out when an event or operation is played.
    Play(Vec<Effect>),
    /// An action its controller may spend a click on. No card has two.
    Action {
        /// Whether it can be used only once each turn.
        once_per_turn: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// Something the Runner may pay for while encountering ice: with an
    /// icebreaker, or on the encountered ice itself.
    Paid {
        /// What it costs.
        cost: Cost,
        /// Whether it needs an icebreaker at least as strong as the ice
        /// [3.9.5g].
        interface: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// Once each turn, while accessing a card, the Runner may trash this many
    /// cards from their grip to trash the accessed one [7.2.2].
    TrashAccessed {
        /// How many cards it takes.
        from_grip: usize,
    },
    /// Resolves when the Runner encounters the ice and does not break it.
    Subroutine(Vec<Effect>),
    /// Happens when something else does.
    When {
        /// What sets it off.
        trigger: Trigger,
        /// Whether its controller may decline it.
        optional: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// True for as long as the card is active.
    Always(Constant),
}

/// What sets off a conditional ability. Each is about the card it is on, or
/// about what its controller does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// The card was installed face up.
    Installed,
    /// The card was rezzed.
    Rezzed,
    /// This ice was rezzed during a run on the server it protects.
    RezzedDuringRunHere,
    /// The last credit was taken from the card [10.9].
    Emptied,
    /// The Corp scored this agenda.
    Scored,
    /// The Corp scored an agenda from the root this card is in.
    ScoredHere,
    /// The Runner stole this agenda.
    Stolen,
    /// Its controller's turn began.
    TurnBegan,
    /// The Runner made a successful run.
    SuccessfulRun,
    /// The Runner made a successful run on a central server.
    SuccessfulRunOnCentral,
    /// The Runner installed a virus program.
    VirusInstalled,
    /// The Runner approached the server this card is in the root of.
    ServerApproached,
    /// The Runner accessed the card while it was installed. This works even
    /// face down [7.1.3].
    AccessedWhileInstalled,
    /// The Corp advanced a card that had no advancement counters.
    AdvancedUntouched,
    /// The Runner trashed a card they were accessing, for the first time this
    /// turn.
    FirstTrashedWhileAccessing,
}

/// Something that is true while a card is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constant {
    /// The Corp can advance the card, rezzed or not [1.18.3].
    Advanceable,
    /// Its controller's maximum hand size is this much larger.
    HandSize(i32),
    /// The Runner has this much more memory.
    Memory(u32),
    /// Its controller's first basic draw each turn is this many cards.
    FirstBasicDraw(usize),
    /// This ice has this much more strength while protecting a remote server.
    StrengthOnRemote(u32),
    /// This ice has more strength while it has enough advancement counters.
    StrengthWhenAdvanced {
        /// How many counters are enough.
        counters: u32,
        /// How much more strength it has.
        strength: u32,
    },
    /// This card can be played only while the Runner is tagged.
    OnlyIfTagged,
    /// The Runner accesses this many more cards the first time they breach HQ
    /// each turn.
    FirstHqBreach(usize),
    /// This card costs this much less to install after a successful run this
    /// turn. It works from the hand.
    CheaperAfterSuccessfulRun(u32),
}

/// One instruction [9.3.4]. "You" is the player who controls the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Gain this many credits.
    GainCredits(u32),
    /// Draw this many cards.
    Draw(usize),
    /// Lose this many clicks, or as many as remain.
    LoseClicks(u32),
    /// Place this many credits on this card.
    PlaceCredits(u32),
    /// Take this many credits from this card, or as many as it has.
    TakeCredits(u32),
    /// Place this many virus counters on this card.
    PlaceVirus(u32),
    /// Place this many virus counters on the card just installed.
    PlaceVirusOnInstalled(u32),
    /// Trash this card.
    TrashSelf,
    /// Trash this card and gain this many credits for each virus counter that
    /// was on it.
    TrashSelfForCredits(u32),
    /// Trash this card and do 1 meat damage for each advancement counter that
    /// was on it.
    TrashSelfForMeatDamage,
    /// The Corp picks one of these for you to carry out.
    CorpPicks(&'static [&'static [Effect]]),
    /// You may take a card that is not an agenda from your deck, reveal it and
    /// add it to your hand. The deck is shuffled either way.
    SearchForNonAgenda,
    /// Choose an installed card you did not install this turn, and place this
    /// many advancement counters on it.
    PlaceAdvancement(u32),
    /// Choose an installed piece of ice and rez it, ignoring all costs.
    RezIceForFree,
    /// Choose a server and run it.
    Run(RunPlan),
    /// Access this many more cards when this run breaches HQ or R&D.
    AccessMore(usize),
    /// The Runner loses this many credits, or as many as they have.
    RunnerLosesCredits(u32),
    /// Do this much net damage.
    NetDamage(u32),
    /// Do this much net damage, plus 1 for each advancement counter on this
    /// card, all at once.
    NetDamagePlusAdvancement(u32),
    /// End the run.
    EndRun,
    /// End the run if this is true.
    EndRunIf(Condition),
    /// End the run unless the Runner pays one of these costs.
    EndRunUnlessPaid(&'static [Cost]),
    /// The Runner may jack out.
    MayJackOut,
    /// You may install ice from hand or discard just inward of the ice being
    /// encountered, ignoring all costs.
    MayInstallIceInward,
    /// Break up to this many subroutines on ice of this kind, or on any ice.
    Break {
        /// The most it breaks.
        up_to: usize,
        /// The only kind it works on.
        kind: Option<IceKind>,
    },
    /// Break a subroutine, if the ice being encountered hosts this card.
    BreakOnHost,
    /// The ice being encountered has this much less strength for the
    /// encounter.
    WeakenIce(u32),
    /// This icebreaker has this much more strength for the encounter.
    AddStrength(u32),
    /// This icebreaker has 1 more strength for the encounter for each
    /// installed icebreaker.
    AddStrengthPerIcebreaker,
    /// Trash this card when the run ends.
    TrashSelfAfterRun,
    /// Give the Runner this many tags.
    GiveTags(u32),
    /// Do this much core damage, which also lowers the Runner's maximum hand
    /// size for good.
    CoreDamage(u32),
    /// The Corp trashes an installed program of its choice.
    TrashProgram,
    /// The Corp trashes an installed program or piece of hardware of its
    /// choice.
    TrashProgramOrHardware,
    /// The Corp trashes an installed resource of its choice.
    TrashResource,
    /// The Corp trashes an installed trojan of its choice.
    TrashTrojan,
}

/// Something an instruction checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    /// The Runner has at most this many credits in their pool.
    RunnerCreditsAtMost(u32),
    /// The last damage trashed a card with an odd printed cost.
    DamageTrashedOddCost,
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
            influence_limit: printed.influence_limit,
            deck_limit: printed.deck_limit,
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

    pub(crate) fn action(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Action {
            once_per_turn: false,
            effects: effects.into(),
        })
    }

    pub(crate) fn action_once_per_turn(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Action {
            once_per_turn: true,
            effects: effects.into(),
        })
    }

    pub(crate) fn when(self, trigger: Trigger, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::When {
            trigger,
            optional: false,
            effects: effects.into(),
        })
    }

    pub(crate) fn may_when(self, trigger: Trigger, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::When {
            trigger,
            optional: true,
            effects: effects.into(),
        })
    }

    pub(crate) fn subroutine(self, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Subroutine(effects.into()))
    }

    pub(crate) fn interface(self, cost: Cost, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Paid {
            cost,
            interface: true,
            effects: effects.into(),
        })
    }

    pub(crate) fn paid(self, cost: Cost, effects: impl Into<Vec<Effect>>) -> Self {
        self.with(Ability::Paid {
            cost,
            interface: false,
            effects: effects.into(),
        })
    }

    pub(crate) fn trashes_accessed(self, from_grip: usize) -> Self {
        self.with(Ability::TrashAccessed { from_grip })
    }

    pub(crate) fn always(self, constant: Constant) -> Self {
        self.with(Ability::Always(constant))
    }

    /// Whether the card has this subtype.
    #[must_use]
    pub fn is(&self, subtype: Subtype) -> bool {
        self.subtypes.contains(&subtype)
    }

    /// Whether the card is played, not installed.
    #[must_use]
    pub const fn is_playable(&self) -> bool {
        matches!(self.card_type, CardType::Event | CardType::Operation)
    }

    /// Whether the Corp can pay to advance the card.
    #[must_use]
    pub fn is_advanceable(&self) -> bool {
        matches!(self.card_type, CardType::Agenda { .. })
            || self.constants().any(|c| c == Constant::Advanceable)
    }

    /// Whether the Corp may rez the card in a paid ability window. Ice waits
    /// until the Runner approaches it [3.4.3a].
    pub(crate) const fn rezzes_in_a_window(&self) -> bool {
        matches!(
            self.card_type,
            CardType::Asset { .. } | CardType::Upgrade { .. }
        )
    }

    /// Whether the card shares a remote's one agenda or asset slot [3.3.1].
    pub(crate) const fn fills_a_remote(&self) -> bool {
        matches!(
            self.card_type,
            CardType::Agenda { .. } | CardType::Asset { .. }
        )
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

    pub(crate) fn constants(&self) -> impl Iterator<Item = Constant> {
        self.abilities.iter().filter_map(|ability| match ability {
            Ability::Always(constant) => Some(*constant),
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
