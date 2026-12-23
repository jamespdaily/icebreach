//! What cards can do, in pieces that combine. A new card should need new
//! pieces only when it does something no other card does.

use serde::{Deserialize, Serialize};

use crate::run::{RunPlan, Servers};
use crate::{DamageKind, IceKind, ServerId, Side, Subtype};

/// One ability on a card [9.3.7].
#[derive(Debug)]
pub enum Ability {
    /// Carried out when an event or operation is played.
    Play(Vec<Effect>),
    /// An action its controller may spend a click on. No card has two.
    Action {
        /// What it costs besides the click.
        costs: Vec<Cost>,
        /// Whether it can be used only once each turn.
        once_per_turn: bool,
        /// Whether either player can use it. If not, only its controller can.
        anyone: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// Something a player may pay for outside of actions.
    Paid {
        /// What it costs.
        cost: Cost,
        /// How many credits less it costs while something is true.
        cheaper: Option<(u32, Condition)>,
        /// When it can be used, and by whom.
        timing: Timing,
        /// Whether it can be used only once each turn.
        once_per_turn: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// While accessing a card, the Runner may use this to trash it [7.2.2].
    /// No card has two.
    TrashAccessed {
        /// What it costs.
        cost: Cost,
        /// The cards it works on.
        like: Filter,
        /// Whether it can be used only once each turn.
        once_per_turn: bool,
        /// What else happens once the card is trashed.
        then: Vec<Effect>,
    },
    /// Resolves when the Runner encounters the ice and does not break it.
    Subroutine(Vec<Effect>),
    /// Happens when something else does.
    When {
        /// What sets it off. Any one of them will do.
        triggers: Vec<Trigger>,
        /// How often it can happen.
        limit: Limit,
        /// Whether its controller may decline it.
        optional: bool,
        /// Whether it still works for the rest of a run in which the Runner
        /// trashed the card while accessing it [9.1.7a].
        persistent: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// True for as long as the card is active.
    Always(Constant),
}

/// When a paid ability can be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    /// By the Runner while encountering ice, with an icebreaker at least as
    /// strong as the ice [3.9.5g].
    Interface,
    /// By the Runner while encountering ice, or while encountering this ice.
    Encounter,
    /// By its controller in any paid ability window.
    Anytime,
}

/// How often a conditional ability can happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// Every time.
    None,
    /// Only the first time each turn that its condition is met.
    FirstEachTurn,
    /// Once each turn, whenever its controller likes.
    OncePerTurn,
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
    /// Remove this many counters of this kind from the card itself.
    Counters(Counter, u32),
    /// Trash the card itself.
    TrashThis,
    /// Trash another of your installed cards.
    TrashAnother,
    /// Remove the card itself from the game.
    RemoveThis,
    /// Trash this many cards from hand.
    TrashFromHand(usize),
    /// Take this many tags.
    TakeTags(u32),
    /// Forfeit an agenda.
    Forfeit,
    /// Reveal this many cards from hand and trash them.
    RevealAndTrash(usize),
    /// Reveal this many random cards from hand and trash them.
    TrashAtRandom(usize),
    /// Return this many of the Corp's cards on this card to HQ.
    ReturnHosted(usize),
    /// Remove this many tags.
    RemoveTags(u32),
    /// Remove as many tags as some agenda the Runner stole is worth.
    TagsForStolen,
    /// The Runner suffers this much net damage. They do it to themselves
    /// [10.4.1].
    SufferNetDamage(u32),
    /// During a run, trash a rezzed card with this subtype in or protecting
    /// the attacked server.
    TrashWhereAttacked(Subtype),
}

/// The kinds of counter that sit on cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[allow(missing_docs, reason = "the names say what they are")]
pub enum Counter {
    Credit,
    Virus,
    Advancement,
    Power,
    Agenda,
}

/// How much of something, which may depend on how the game stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    /// Always this much.
    Fixed(u32),
    /// This much for each of something.
    Each(u32, Count),
    /// This much, plus 1 for each of something.
    Plus(u32, Count),
}

/// Something that can be counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// Counters of this kind on this card, or that were when it left play.
    Counters(Counter),
    /// Installed icebreakers.
    Icebreakers,
    /// Cards with this subtype in the Runner's heap.
    InHeap(Subtype),
    /// Clicks the player whose turn it is has left.
    ClicksLeft,
    /// Credits printed as the cost of the card just trashed to pay for this.
    CostOfTrashed,
    /// Printed points on agendas the Corp scored this turn.
    PointsScoredThisTurn,
    /// Cards accessed in this run, or in the one that just ended.
    AccessedThisRun,
    /// Advancement counters that were on this agenda when it was scored,
    /// beyond what it needed [10.13.1].
    ExcessAdvancements,
    /// Credits lost to the last instruction that made someone lose some.
    CreditsJustLost,
    /// Tags last removed to pay for something.
    TagsJustRemoved,
}

impl Amount {
    /// What it comes to, given a way to count things.
    pub fn count(self, count: impl FnOnce(Count) -> u32) -> u32 {
        match self {
            Self::Fixed(amount) => amount,
            Self::Each(each, of) => each * count(of),
            Self::Plus(least, of) => least + count(of),
        }
    }

    /// The least it could be.
    #[must_use]
    pub fn least(self) -> u32 {
        self.count(|_| 0)
    }
}

impl From<u32> for Amount {
    fn from(amount: u32) -> Self {
        Self::Fixed(amount)
    }
}

/// What sets off a conditional ability. "You" is the player who controls the
/// card.
#[derive(Debug, PartialEq, Eq)]
pub enum Trigger {
    /// The card was installed face up.
    Installed,
    /// The card was rezzed.
    Rezzed,
    /// This ice was rezzed during a run on the server it protects.
    RezzedDuringRunHere,
    /// The last credit was taken from the card [10.9].
    Emptied,
    /// The Runner encountered this ice.
    Encountered,
    /// The Runner encountered any ice.
    AnyIceEncountered,
    /// The Runner approached ice protecting the server this card is in.
    IceApproachedHere,
    /// The Corp rezzed any ice.
    AnyIceRezzed,
    /// The Runner accessed the card while it was installed. This works even
    /// face down [7.1.3].
    AccessedWhileInstalled,
    /// The Runner accessed the card anywhere but in Archives.
    Accessed,
    /// The Runner accessed an agenda installed face up.
    FaceupAgendaAccessed,
    /// The agenda was forfeited.
    Forfeited,
    /// An ability of yours on a card like this gained you credits.
    GainedCreditsFrom(Filter),
    /// The Corp scored an agenda.
    Scored(Agendas),
    /// The Runner stole an agenda.
    Stolen(Agendas),
    /// Your turn began.
    TurnBegan,
    /// Your discard phase ended.
    DiscardPhaseEnded,
    /// You installed a card like this.
    YouInstalled(Filter),
    /// The Corp advanced a card that had no advancement counters.
    AdvancedUntouched,
    /// The Runner took one or more tags.
    TagsTaken,
    /// One or more tags were removed.
    TagsRemoved,
    /// You did damage.
    YouDidDamage,
    /// You trashed one or more cards from your hand.
    YouTrashedFromHand,
    /// You played a card like this.
    YouPlayed(Filter),
    /// The Runner began a run.
    RunBegan,
    /// The Runner approached the server this card is in the root of.
    ServerApproached,
    /// The Runner made a successful run on one of these servers.
    RunSucceeded(Servers),
    /// The Runner made a successful run in which a subroutine resolved.
    RunSucceededAfterSubroutine,
    /// The Runner breached this server.
    Breached(ServerId),
    /// A run on one of these servers ended.
    RunEnded(Servers),
    /// A successful run on one of these servers ended.
    SuccessfulRunEnded(Servers),
    /// A run ended on the server this card is in or protecting.
    RunEndedHere,
    /// The Runner trashed a card they were accessing.
    TrashedWhileAccessing,
    /// The Runner trashed a card of the Corp's, however they did it.
    RunnerTrashed,
    /// The Runner trashed an installed card of the Corp's on their own turn.
    RunnerTrashedInstalled,
    /// The Runner trashed this card while it was rezzed.
    TrashedByRunner,
    /// You installed a card without spending credits.
    InstalledForNothing,
    /// Your action phase ended.
    ActionPhaseEnded,
    /// You discarded cards for being over your maximum hand size.
    DiscardedDown,
}

/// Which agendas a trigger is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agendas {
    /// The card itself.
    This,
    /// Any in the root this card is in.
    FromHere,
    /// Any at all.
    Any,
}

/// Something that is true while a card is active.
#[derive(Debug, PartialEq, Eq)]
pub enum Constant {
    /// The Corp can advance the card, rezzed or not [1.18.3].
    Advanceable,
    /// This card can be played only while this is true.
    PlayOnlyIf(Condition),
    /// Playing this card costs this too [1.16.10].
    PlayAlsoCosts(Cost),
    /// This card can also be played from the discard pile. It is then removed
    /// from the game.
    PlayableFromDiscard,
    /// Rezzing this card costs one of these too [1.16.10].
    RezAlsoCosts(Vec<Cost>),
    /// Rezzing this card can cost this many credits less for something else.
    RezForLess(Cost, u32),
    /// The card refills to this many credits when it becomes active and before
    /// your turn begins [1.10.5].
    Recurring(u32),
    /// Credits on this card can be spent on this.
    PaysFor(Purpose),
    /// You may install agendas face up.
    FaceupAgendas,
    /// The cards on this card can be played and installed as if they were in
    /// your hand.
    HostedAsInHand,
    /// The ice this card is on is every kind of ice.
    HostIsEveryKind,
    /// Whatever makes the card this is on stronger lasts at least as long as
    /// the run.
    HostStaysStrong,
    /// The Runner cannot trash the card.
    RunnerCannotTrash,
    /// The Runner reveals the card when they access it in R&D.
    RevealedInRd,
    /// The Corp can use this agenda even after the Runner steals it.
    WorksWhenStolen,
    /// Only cards with this subtype can break this ice's subroutines.
    OnlyBrokenBy(Subtype),
    /// Its controller's first basic draw each turn is this many cards.
    FirstBasicDraw(usize),
    /// Some number is higher or lower than printed.
    Change(Change),
}

/// What the credits on some cards are for.
#[derive(Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Installing cards like this.
    Installing(Filter),
    /// Trashing cards while accessing them.
    Trashing,
    /// Rezzing assets in the root of this server and ice protecting it.
    RezzingHere,
}

/// A number that is higher or lower than it would be.
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    /// The number.
    pub stat: Stat,
    /// Whose it is.
    pub of: Scope,
    /// How much higher, or lower if `less`.
    pub by: Amount,
    /// Whether it is lower.
    pub less: bool,
    /// When it applies, if not always.
    pub only_if: Option<Condition>,
    /// Whether it still applies for the rest of a run in which the Runner
    /// trashed the card while accessing it [9.1.7a].
    pub persistent: bool,
}

/// The numbers that cards change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the names say what they are")]
pub enum Stat {
    MaximumHandSize,
    Memory,
    Strength,
    InstallCost,
    RezCost,
    TrashCost,
}

/// Which cards a change is about.
#[derive(Debug, PartialEq, Eq)]
pub enum Scope {
    /// This card. What it costs to install changes even in hand. Numbers that
    /// belong to a player are its controller's.
    This,
    /// The card this one is on.
    Host,
    /// The ice being encountered.
    EncounteredIce,
    /// Every card like this.
    Every(Filter),
    /// Every card like this in or protecting the server this card is in.
    Here(Filter),
}

/// How long something lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duration {
    /// Until the encounter ends.
    Encounter,
    /// Until the run ends.
    Run,
    /// Until the turn ends.
    Turn,
}

/// Something a player cannot do for a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forbidden {
    /// The Corp cannot score agendas.
    Scoring,
    /// The Runner cannot steal or trash the Corp's cards.
    StealingAndTrashing,
}

/// A card an instruction is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The card with the ability.
    This,
    /// The card that set the ability off, or that it just found.
    It,
    /// The card this one is on.
    Host,
}

/// Where cards are picked from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// One side's installed cards.
    Installed(Side),
    /// Your hand.
    Hand,
    /// Your discard pile.
    Discard,
    /// The cards in your discard pile that you have just discarded.
    JustDiscarded,
    /// The cards on this card.
    OnThis,
    /// The cards you are looking at from the top of your deck.
    LookedAt,
    /// Agendas in the Runner's score area worth as many points as tags were
    /// just removed.
    StolenForTags,
    /// The Runner's hand, which has been revealed.
    Grip,
    /// Rezzed cards that are copies of ones the Runner accessed in Archives
    /// during the last run.
    CopiesOfAccessed,
}

/// A kind of card.
#[derive(Debug, PartialEq, Eq)]
pub enum Filter {
    /// Any card.
    Any,
    /// An agenda.
    Agenda,
    /// An asset.
    Asset,
    /// An operation.
    Operation,
    /// An event.
    Event,
    /// A card that can be advanced.
    Advanceable,
    /// A piece of ice.
    Ice,
    /// A program.
    Program,
    /// A piece of hardware.
    Hardware,
    /// A resource.
    Resource,
    /// A card with this subtype.
    Is(Subtype),
    /// A card that is face down.
    Unrezzed,
    /// A card that was installed on an earlier turn.
    NotInstalledThisTurn,
    /// Anything but this.
    Not(Box<Self>),
    /// Any of these.
    Either(Vec<Self>),
    /// All of these at once.
    Both(Vec<Self>),
}

/// Cards for you to pick, and what happens to them.
#[derive(Debug, PartialEq, Eq)]
pub struct Pick {
    /// Where they are.
    pub from: Vec<Zone>,
    /// What they are.
    pub like: Filter,
    /// The fewest you may pick, if there are that many.
    pub at_least: usize,
    /// The most you may pick.
    pub at_most: usize,
    /// What happens to them.
    pub then: Do,
}

/// What happens to cards that were picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// Trash them.
    Trash,
    /// Rez them, ignoring all costs.
    Rez,
    /// Turn them face down again.
    Derez,
    /// Place this many counters on each.
    Place(Counter, u32),
    /// Add them to your hand.
    AddToHand,
    /// Shuffle them into your deck.
    ShuffleIntoDeck,
    /// Put them on the bottom of your deck.
    PutOnBottom,
    /// Put them on top of your deck.
    PutOnTop,
    /// Reveal every other card in your hand.
    RevealOthers,
    /// Swap the ice being approached with the one picked, which is not
    /// installed.
    SwapWithApproached,
    /// Put them on this card, face up. They are not installed.
    Host,
    /// Move this card, which stays installed, onto the one picked.
    Attach,
    /// Install them just inward of the ice being encountered, ignoring all
    /// costs.
    InstallInward,
    /// Swap where they are.
    Swap,
}

/// What a card costs to install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Price {
    /// What it always does.
    Full,
    /// This many credits less.
    Less(u32),
    /// Nothing at all.
    Free,
}

/// A card to install.
#[derive(Debug, PartialEq, Eq)]
pub struct Install {
    /// Where it comes from.
    pub from: Vec<Zone>,
    /// What it is.
    pub like: Filter,
    /// Whether it has to be the card just found.
    pub only_it: bool,
    /// What it costs.
    pub price: Price,
    /// Whether you may choose not to.
    pub optional: bool,
    /// The most you may install this way, one at a time.
    pub up_to: usize,
    /// Whether it has to go in or protect a remote server.
    pub in_remote: bool,
    /// Whether you reveal it first.
    pub revealed: bool,
    /// What happens when the card is installed. It is [`Which::It`].
    pub then: Vec<Effect>,
}

/// One of several things to choose between.
#[derive(Debug, PartialEq, Eq)]
pub struct Alternative {
    /// When it can be chosen, if not always.
    pub only_if: Option<Condition>,
    /// What it does.
    pub effects: Vec<Effect>,
}

/// One instruction [9.3.4]. "You" is the player who controls the card.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    /// Gain this many credits.
    GainCredits(Amount),
    /// Someone loses this many credits, or as many as they have.
    LoseCredits(Side, Amount),
    /// Draw this many cards.
    Draw(Amount),
    /// Gain this many clicks.
    GainClicks(u32),
    /// Lose this many clicks, or as many as remain.
    LoseClicks(u32),
    /// You are allotted this many more clicks for your next turn.
    MoreClicksNextTurn(u32),
    /// Give the Runner this many tags.
    GiveTags(Amount),
    /// Remove this many tags, or as many as there are. Cards say "up to", but
    /// nothing yet makes it better to remove fewer.
    RemoveTags(u32),
    /// Remove any number of tags.
    RemoveAnyTags,
    /// The Runner reveals every card in their hand.
    RevealGrip,
    /// Do this much damage, all at once. Core damage also lowers the Runner's
    /// maximum hand size for good.
    Damage(DamageKind, Amount),

    /// Place this many counters on a card.
    Place(Counter, Amount, Which),
    /// Take this many credits from this card, or as many as it has.
    TakeCredits(u32),
    /// Trash this card.
    TrashThis,
    /// Turn a card face down again.
    Derez(Which),
    /// Remove every virus counter.
    Purge,
    /// Pick some cards and do something to them.
    Pick(Pick),
    /// You may take a card like this from your deck, reveal it and add it to
    /// your hand. The deck is shuffled either way.
    Search(Filter),
    /// The same, but it goes on top of your deck instead.
    SearchToTop(Filter),
    /// Look at this many cards from the top of your deck, and do something
    /// before they go back.
    LookAtTop {
        /// How many cards.
        cards: usize,
        /// What happens while you look at them.
        then: Vec<Self>,
    },
    /// Add the cards you are looking at to your hand.
    TakeLookedAt,
    /// Look at the top card of your deck. If it is like this, you may reveal it
    /// and add it to your hand.
    TakeFromTop(Filter),
    /// Install a card, or a few.
    Install(Install),
    /// You may play a card like this from here, paying what it costs. One from
    /// the discard pile is then removed from the game.
    MayPlay(Zone, Filter),
    /// You may rez a card like this for so many credits less.
    MayRez(Filter, u32),
    /// Move this card to the root of the server that one is in or protecting.
    MoveToServerOf(Which),
    /// Put a random card from HQ on this card, face up.
    HostFromHq,
    /// Put the top card of your deck on this card, face up.
    HostFromTop,
    /// Trash every card on this card.
    TrashHosted,
    /// Turn this identity over.
    Flip,
    /// The Corp trashes this many cards from HQ.
    TrashFromHq(usize),
    /// The Corp trashes this many cards, some from HQ if it likes and the rest
    /// from the top of R&D [10.12].
    Sabotage(usize),

    /// Do something if this is true, and something else if not.
    If {
        /// What is checked.
        condition: Condition,
        /// What happens if it is true.
        then: Vec<Self>,
        /// What happens if it is not.
        otherwise: Vec<Self>,
    },
    /// Someone picks some of these for you to carry out, one at a time.
    OneOf {
        /// Who picks.
        by: Side,
        /// How many they pick, each a different one.
        times: usize,
        /// What there is to pick from.
        options: Vec<Alternative>,
    },
    /// Pay these costs. If you do, something happens.
    Pay {
        /// The costs. Unless all can be paid, none are.
        costs: Vec<Cost>,
        /// What happens then.
        then: Vec<Self>,
    },
    /// Something happens unless the Runner pays one of these costs.
    UnlessRunnerPays {
        /// The costs to pick from.
        costs: Vec<Cost>,
        /// What happens if they do not.
        effects: Vec<Self>,
    },

    /// Some number is different for a while.
    Change(Duration, Change),
    /// Something cannot be done for a while.
    Forbid(Duration, Forbidden),

    /// Choose a server and run it.
    Run(RunPlan),
    /// Access this many more cards when this run breaches HQ or R&D.
    AccessMore(Amount),
    /// The Runner accesses a random card in HQ, without a run.
    AccessHq,
    /// Pass the ice being encountered without more ado [6.5.8].
    Bypass,
    /// End the run.
    EndRun,
    /// The Runner moves to the outermost position of this server, which they
    /// are now running [6.2.8b].
    MoveRunner(ServerId),
    /// Resolve a subroutine on another rezzed piece of ice of this kind.
    ResolveSubroutine(IceKind),
    /// The Runner may jack out.
    MayJackOut,
    /// Break up to this many subroutines on ice of this kind, or on any ice.
    Break {
        /// The most it breaks.
        up_to: usize,
        /// The only kind it works on.
        kind: Option<IceKind>,
    },
    /// Break a subroutine, if the ice being encountered hosts this card.
    BreakOnHost,
    /// When the run ends, do this. However often this card says so in one run,
    /// it happens once.
    AfterRun(Vec<Self>),
}

/// Something an ability checks.
#[derive(Debug, PartialEq, Eq)]
pub enum Condition {
    /// The Runner is tagged.
    Tagged,
    /// The Runner has at least this many tags.
    TagsAtLeast(u32),
    /// HQ has at most this many cards.
    CardsInHqAtMost(usize),
    /// You have played a card like this this turn.
    PlayedThisTurn(Filter),
    /// This is the only ice protecting its server.
    OnlyIceHere,
    /// This side has a card like this installed.
    Installed(Side, Filter),
    /// The Runner made a successful run this turn.
    SuccessfulRunThisTurn,
    /// The Runner made a successful run during their last turn.
    SuccessfulRunLastTurn,
    /// The Runner has at most this many credits in their pool.
    RunnerCreditsAtMost(u32),
    /// The Corp has at least this many credits in their pool.
    CorpCreditsAtLeast(u32),
    /// Either player has at least this many agenda points [1.17.1a].
    Threat(u32),
    /// A run event is being played.
    RunEventActive,
    /// You have not finished an action yet this turn.
    NoActionYet,
    /// This card was played from the discard pile.
    PlayedFromDiscard,
    /// The last damage trashed a card with an odd printed cost.
    DamageTrashedOddCost,
    /// This ice protects a remote server.
    ProtectsRemote,
    /// At least this many counters are on this card.
    Counters(Counter, u32),
    /// Archives has a card face down.
    FacedownInArchives,
    /// The Runner stole an agenda in this run, or in the one that just ended.
    StoleThisRun,
    /// The Runner's programs leave no memory unused.
    MemoryFull,
    /// The Runner has memory to spare.
    MemoryUnused,
    /// You have installed no card like this yet this turn.
    NoneInstalledThisTurn(Filter),
}

impl Effect {
    /// How much stronger this makes an icebreaker, if that is what it does.
    #[must_use]
    pub const fn strengthens(&self) -> Option<Amount> {
        match self {
            Self::Change(
                _,
                Change {
                    stat: Stat::Strength,
                    of: Scope::This,
                    by,
                    less: false,
                    ..
                },
            ) => Some(*by),
            _ => None,
        }
    }

    /// How much weaker this makes the ice being encountered, if that is what
    /// it does.
    #[must_use]
    pub const fn weakens_ice(&self) -> Option<Amount> {
        match self {
            Self::Change(
                _,
                Change {
                    stat: Stat::Strength,
                    of: Scope::EncounteredIce,
                    by,
                    less: true,
                    ..
                },
            ) => Some(*by),
            _ => None,
        }
    }

    /// This instruction and every one inside it, whatever has to happen first.
    pub fn all(&self) -> Box<dyn Iterator<Item = &Self> + '_> {
        let inside: Box<dyn Iterator<Item = &Self>> = match self {
            Self::If {
                then, otherwise, ..
            } => Box::new(then.iter().chain(otherwise)),
            Self::OneOf { options, .. } => {
                Box::new(options.iter().flat_map(|option| &option.effects))
            }
            Self::Pay { then: effects, .. }
            | Self::UnlessRunnerPays { effects, .. }
            | Self::AfterRun(effects) => Box::new(effects.iter()),
            Self::LookAtTop { then, .. } => Box::new(then.iter()),
            Self::Run(plan) => Box::new(plan.if_successful.iter()),
            Self::Install(install) => Box::new(install.then.iter()),
            _ => Box::new(std::iter::empty()),
        };
        Box::new(std::iter::once(self).chain(inside.flat_map(Self::all)))
    }
}

impl Ability {
    pub(crate) const fn is_persistent(&self) -> bool {
        matches!(
            self,
            Self::When {
                persistent: true,
                ..
            } | Self::Always(Constant::Change(Change {
                persistent: true,
                ..
            }))
        )
    }

    /// What it does, if it does anything by itself.
    #[must_use]
    pub fn effects(&self) -> &[Effect] {
        match self {
            Self::Play(effects)
            | Self::Action { effects, .. }
            | Self::Paid { effects, .. }
            | Self::Subroutine(effects)
            | Self::When { effects, .. }
            | Self::TrashAccessed { then: effects, .. } => effects,
            Self::Always(_) => &[],
        }
    }
}
