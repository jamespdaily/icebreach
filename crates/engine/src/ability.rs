//! What cards can do, in pieces that combine. A new card should need new
//! pieces only when it does something no other card does.

use serde::{Deserialize, Serialize};

use crate::past::{Deed, Span};
use crate::run::{RunCost, RunPlan, Servers};
use crate::{DamageKind, IceKind, ServerId, Side, Subtype, WinReason};

/// One ability on a card [9.3.7].
#[derive(Debug)]
pub enum Ability {
    /// Carried out when an event or operation is played.
    Play(Vec<Effect>),
    /// An action its controller may spend a click on.
    Action {
        /// What it costs besides the click.
        costs: Vec<Cost>,
        /// Whether it can be used only once each turn.
        once_per_turn: bool,
        /// Who can use it.
        users: Users,
        /// When it can be used, if not always.
        only_if: Option<Condition>,
        /// Whether it is used from hand, and not once the card is in play.
        from_hand: bool,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// Something a player may pay for outside of actions.
    Paid {
        /// What it costs, all of it.
        costs: Vec<Cost>,
        /// How many credits less it costs, and what has to be true for that.
        cheaper: Option<(Amount, Option<Condition>)>,
        /// When it can be used, and by whom.
        timing: Timing,
        /// What else has to be true to use it, if anything.
        only_if: Option<Condition>,
        /// How often it can be used.
        limit: Limit,
        /// What it does.
        effects: Vec<Effect>,
    },
    /// While accessing a card, the Runner may use this to trash it [7.2.2].
    /// No card has two.
    TrashAccessed {
        /// What it costs, all of it.
        costs: Vec<Cost>,
        /// The cards it works on.
        like: Filter,
        /// Whether it can be used only once each turn.
        once_per_turn: bool,
        /// Whether the card goes on this one, face up, and is not trashed.
        hosts: bool,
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
    /// Something its controller may pay for to keep a thing from happening
    /// [9.9].
    Prevents {
        /// What it prevents.
        what: Preventable,
        /// What it costs, all of it.
        costs: Vec<Cost>,
        /// What else has to be true to use it, if anything.
        only_if: Option<Condition>,
        /// What it does besides.
        then: Vec<Effect>,
    },
    /// True for as long as the card is active.
    Always(Constant),
}

/// What an ability can keep from happening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preventable {
    /// 1 net damage.
    NetDamage,
    /// 1 net damage that its controller would do.
    OwnNetDamage,
    /// An ability of a piece of ice that happens when it is encountered.
    WhenEncountered,
    /// The base strength of a trace, which becomes 0.
    TraceStrength,
    /// An ability of the Corp's ending the run.
    EndingTheRun,
}

/// Who can use an action on a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Users {
    /// The player who controls it.
    Controller,
    /// Only the other player.
    Opponent,
    /// Either of them.
    Either,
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

/// How often an ability can happen or be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// Every time.
    None,
    /// Only the first time each turn that its condition is met.
    FirstEachTurn,
    /// Once each turn, whenever its controller likes.
    OncePerTurn,
    /// Only the first time each run that its condition is met.
    FirstEachRun,
    /// Once each run.
    OncePerRun,
    /// Once each encounter.
    OncePerEncounter,
}

/// What an ability costs to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Cost {
    /// Pay this many credits.
    Credits(u32),
    /// Pay this many credits, all of them from cards with the stealth subtype.
    StealthCredits(u32),
    /// Pay the printed rez or play cost of the card being accessed, all of it
    /// from cards with the stealth subtype.
    StealthForAccessed,
    /// Spend this many clicks.
    Clicks(u32),
    /// Lose this many clicks.
    LoseClicks(u32),
    /// Remove this many counters of this kind from the card itself.
    Counters(Counter, u32),
    /// Pay this many credits for each piece of ice with an advancement counter
    /// that protects this card's server.
    CreditsPerAdvancedIce(u32),
    /// Pay a credit for each subroutine of the ice being encountered.
    CreditPerSubroutine,
    /// Trash the card itself.
    TrashThis,
    /// Trash the card itself while the Runner is accessing it, wherever that is
    /// but in Archives.
    TrashWhileAccessed,
    /// Turn the card itself face down.
    DerezThis,
    /// Add the card itself to your hand.
    AddThisToHand,
    /// Trash the top card of your deck.
    TrashTopOfDeck,
    /// Trash another of your installed cards.
    TrashAnother,
    /// Trash one of your installed resources.
    TrashResource,
    /// Trash one of your installed programs.
    TrashProgram,
    /// Add one of your installed programs or pieces of hardware to your hand.
    TakeBackGear,
    /// Remove this many virus counters from your installed cards.
    VirusCounters(u32),
    /// Remove the card itself from the game.
    RemoveThis,
    /// Trash this many cards from hand.
    TrashFromHand(usize),
    /// Trash a piece of hardware from hand.
    TrashHardwareFromHand,
    /// Reveal this card in hand and trash it.
    RevealAndTrashThis,
    /// Put a card from hand on this one, face down, if it has fewer than this
    /// many.
    HostFacedown(usize),
    /// Move one of the Corp's bad publicity onto this card, where it does
    /// nothing.
    HostBadPublicity,
    /// The Runner jacks out.
    JackOut,
    /// Take this many tags.
    TakeTags(u32),
    /// Forfeit an agenda.
    Forfeit,
    /// Forfeit the agenda itself.
    ForfeitThis,
    /// Reveal this many cards from hand and trash them.
    RevealAndTrash(usize),
    /// Reveal this many random cards from hand and trash them.
    TrashAtRandom(usize),
    /// Put this many random cards from hand on the bottom of your deck.
    BottomAtRandom(usize),
    /// Return this many of the Corp's cards on this card to HQ.
    ReturnHosted(usize),
    /// Take this many bad publicity.
    TakeBadPublicity(u32),
    /// Remove this many tags.
    RemoveTags(u32),
    /// Remove as many tags as some agenda the Runner stole is worth.
    TagsForStolen,
    /// The Runner suffers this much damage. They do it to themselves [10.4.1].
    Suffer(DamageKind, u32),
    /// During a run, trash a rezzed card with this subtype in or protecting
    /// the attacked server.
    TrashWhereAttacked(Subtype),
    /// Turn a faceup card on this one face down.
    TurnHostedDown,
    /// Derez another rezzed piece of ice with this subtype.
    DerezOther(Subtype),
}

impl Cost {
    /// How many cards this takes from the payer's hand.
    pub fn cards_from_hand(&self) -> usize {
        match self {
            Self::TrashFromHand(cards)
            | Self::RevealAndTrash(cards)
            | Self::TrashAtRandom(cards)
            | Self::BottomAtRandom(cards) => *cards,
            Self::TrashHardwareFromHand => 1,
            _ => 0,
        }
    }
}

impl From<Cost> for Vec<Cost> {
    fn from(cost: Cost) -> Self {
        vec![cost]
    }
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
    BadPublicity,
}

impl Counter {
    /// How many kinds there are.
    pub(crate) const KINDS: usize = Self::BadPublicity as usize + 1;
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
    /// 1 for each of something, but no more than this.
    AtMost(u32, Count),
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
    /// Credits printed as the cost of the card just trashed to pay for this, or
    /// taken back to hand for it.
    CostOfTrashed,
    /// Credits printed as the cost of the first card just picked.
    CostOfPicked,
    /// The Runner's installed cards that cost as much as the first card just
    /// picked.
    RigAtCostPicked,
    /// Cards the Runner is about to draw.
    AboutToDraw,
    /// Cards of a type in the Runner's grip.
    InGrip(RigType),
    /// Credits just paid for as much of something as you liked.
    JustPaid,
    /// Copies of this agenda in the score area it is not in.
    CopiesAcross,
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
    /// Tags on the Runner.
    Tags,
    /// Ice protecting this server.
    IceProtecting(ServerId),
    /// Remote servers with ice and a card in the root.
    GuardedRemotes,
    /// Unrezzed ice other than this.
    OtherUnrezzedIce,
    /// Kinds of card face up in Archives, such as agendas and ice.
    TypesInArchives,
    /// Cards picked for the last instruction that had you pick some.
    JustPicked,
    /// Agendas among those.
    AgendasPicked,
    /// Cards in HQ.
    CardsInHq,
    /// Cards in the grip.
    CardsInGrip,
    /// Times the Runner passed ice in this run.
    IcePassed,
    /// Credits printed as the cost of the top card you are looking at.
    CostOfLookedAt,
    /// The Runner's installed unique resources with this subtype.
    UniqueResources(Subtype),
    /// Installed pieces of hardware with this subtype.
    HardwareInRig(Subtype),
    /// Rezzed pieces of ice with this subtype.
    RezzedIce(Subtype),
    /// Core damage the Runner has taken this game.
    CoreDamage,
    /// Bad publicity the Corp has.
    BadPublicity,
}

impl Amount {
    /// What it comes to, given a way to count things.
    pub fn count(self, count: impl FnOnce(Count) -> u32) -> u32 {
        match self {
            Self::Fixed(amount) => amount,
            Self::Each(each, of) => each * count(of),
            Self::Plus(least, of) => least + count(of),
            Self::AtMost(most, of) => count(of).min(most),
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
    /// The last counter of this kind, which the card is loaded with, was taken
    /// from it [10.9].
    Emptied(Counter),
    /// The card came to have at least this many counters of this kind.
    Reached(Counter, u32),
    /// The Runner encountered this ice.
    Encountered,
    /// The Runner encountered any ice.
    AnyIceEncountered,
    /// The Runner encountered ice protecting the server this card is in. The
    /// ice itself has the ability.
    IceEncounteredHere,
    /// An encounter with this ice ended.
    EncounterEnded,
    /// The Runner broke the last subroutine on this ice [6.5.7].
    FullyBroken,
    /// This card broke every subroutine on ice of this kind, or on any ice
    /// [6.5.7b].
    FullyBroke(Option<IceKind>),
    /// The Runner broke the first subroutine of an encounter with the ice this
    /// card is on.
    HostFirstBroken,
    /// The Runner bypassed this ice.
    Bypassed,
    /// The Runner passed this ice.
    Passed,
    /// The Runner passed the outermost ice protecting a server after fully
    /// breaking it.
    OutermostIceBeaten,
    /// The Runner broke a subroutine on ice with no strength left.
    WeakIceBroken,
    /// The Runner approached ice protecting the server this card is in.
    IceApproachedHere,
    /// The Corp rezzed a card like this.
    AnyRezzed(Filter),
    /// The Corp rezzed a card like this during a run.
    RezzedDuringRun(Filter),
    /// The Corp rezzed a card like this during a run on the server this card
    /// is in.
    RezzedDuringRunOnHere(Filter),
    /// The Runner encountered the ice this card is on.
    HostEncountered,
    /// The Runner passed the ice this card is on.
    HostPassed,
    /// The Corp rezzed the ice this card is on.
    HostRezzed,
    /// The ice this card is on was turned face down again.
    HostDerezzed,
    /// The Runner bypassed any ice.
    AnyIceBypassed,
    /// The Runner passed rezzed ice of one of these kinds.
    RezzedIcePassed(Vec<IceKind>),
    /// This card moved to the root of a server.
    Moved,
    /// The Corp installed this card from anywhere but HQ. This works even face
    /// down.
    InstalledFromElsewhere,
    /// The Corp installed a card in the root of a server.
    InstalledInRoot,
    /// The Corp installed a card in the root of the server this card is in.
    InstalledInRootHere,
    /// The Corp installed a card in or protecting a remote server.
    InstalledInRemote,
    /// The Runner accessed the card while it was installed. This works even
    /// face down [7.1.3].
    AccessedWhileInstalled,
    /// The Runner accessed the card anywhere but in Archives.
    Accessed,
    /// The Runner accessed the card, wherever it was.
    AccessedAnywhere,
    /// The Runner accessed an agenda installed face up.
    FaceupAgendaAccessed,
    /// The agenda was forfeited.
    Forfeited,
    /// An ability of yours on a card like this gained you credits.
    GainedCreditsFrom(Filter),
    /// The Corp scored an agenda.
    Scored(Agendas),
    /// The Corp scored an agenda that it had not installed that turn.
    ScoredAfterWaiting,
    /// The Corp scored an agenda that it had neither installed nor advanced
    /// that turn.
    ScoredUntouched,
    /// The Runner stole an agenda.
    Stolen(Agendas),
    /// Your turn began.
    TurnBegan,
    /// Your discard phase ended, and your turn with it.
    DiscardPhaseEnded,
    /// Anyone's turn ended.
    AnyTurnEnded,
    /// You installed a card like this.
    YouInstalled(Filter),
    /// You trashed a card of yours like this, wherever it was.
    YouTrashed(Filter),
    /// The Corp trashed a card of the Runner's, from anywhere, that belongs to
    /// the faction of their identity.
    CorpTrashedLoyal,
    /// The Corp trashed a rezzed card of its own like this, and not to install
    /// another.
    CorpTrashedRezzed(Filter),
    /// A card like this of the Runner's was trashed, from anywhere and whoever
    /// did it. That goes for events once they are played.
    RunnersTrashed(Filter),
    /// One or more cards were trashed from the grip or the stack.
    TrashedFromGripOrStack,
    /// You used an installed card like this during a run [9.1.6].
    UsedInRun(Filter),
    /// This card was trashed from a hand or a deck, whoever did it.
    TrashedUnplayed,
    /// The Corp advanced a card that had no advancement counters.
    AdvancedUntouched,
    /// The Corp advanced this card.
    Advanced,
    /// The Corp took bad publicity.
    BadPublicityTaken,
    /// At least this many facedown cards in Archives were turned face up.
    TurnedUpInArchives(usize),
    /// The Runner took one or more tags.
    TagsTaken,
    /// The Runner took one or more tags when they had none.
    BecameTagged,
    /// One or more tags were removed.
    TagsRemoved,
    /// You removed one or more tags.
    YouRemovedTags,
    /// The Corp purged virus counters.
    Purged,
    /// The Corp trashed a card from R&D.
    TrashedFromRd,
    /// You finished resolving a card like this that you played, or an action
    /// on one.
    Finished(Filter),
    /// You took the action on an installed card like this.
    TookActionOn(Filter),
    /// You finished an action that you have now taken exactly this many times
    /// this turn.
    TookSameAction(usize),
    /// This happened while the card was in your discard pile. Its other
    /// abilities do not work there.
    InDiscard(Box<Self>),
    /// You did damage.
    YouDidDamage,
    /// The Runner suffered core damage, whoever did it.
    CoreDamageSuffered,
    /// You trashed one or more cards from your hand.
    YouTrashedFromHand,
    /// You played a card like this.
    YouPlayed(Filter),
    /// The Runner began a run on one of these servers.
    RunBegan(Servers),
    /// The Runner approached the server this card is in the root of.
    ServerApproached,
    /// The first three actions you took this turn were all different.
    TookThreeDifferentActions,
    /// The Runner accessed the card that was named.
    AccessedNamed,
    /// You revealed at least one card.
    YouRevealed,
    /// The Runner made a successful run on one of these servers.
    RunSucceeded(Servers),
    /// The Runner made a successful run on this card's server.
    RunSucceededHere,
    /// The Runner made a successful run on another server than this card's.
    RunSucceededElsewhere,
    /// The Runner made a successful run on the server that the ice this card
    /// is on protects.
    RunSucceededOnHost,
    /// The Runner broke a subroutine printed on this ice.
    PrintedSubroutineBroken,
    /// An ability of a card of the Corp's had the Runner spend or lose credits
    /// during a run.
    CorpCostRunnerInRun,
    /// The Runner's turn began.
    RunnerTurnBegan,
    /// The Runner made a successful run on the server chosen for this card.
    RunSucceededOnChosen,
    /// The Runner spent credits from outside their credit pool during a run on
    /// this card's server.
    SpentFromCardsHere,
    /// You spent credits from an installed card like this.
    SpentFromInstalled(Filter),
    /// This identity was turned to this side during a run on this server.
    FlippedDuringRunOn(ServerId),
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
    /// The Runner trashed an installed card of the Corp's, whoever's turn it
    /// was.
    RunnerTrashedAnyInstalled,
    /// Someone trashed a card in or protecting the server this card is in, and
    /// not to install another.
    TrashedHere,
    /// The Runner trashed this card while it was rezzed.
    TrashedByRunner,
    /// You installed a card without spending credits.
    InstalledForNothing,
    /// Your action phase ended.
    ActionPhaseEnded,
    /// The Runner's action phase ended.
    RunnerActionPhaseEnded,
    /// The Runner's discard phase ended.
    RunnerDiscardPhaseEnded,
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
    /// This card is removed from the game once it has been played.
    RemovedAfterPlay,
    /// This operation is not trashed until the Corp's next turn begins, and
    /// works until then.
    StaysUntilNextTurn,
    /// The Runner can neither spend nor lose the credits in their pool.
    PoolLocked,
    /// The first operation with the double subtype that you play each turn
    /// costs a click less.
    FirstDoubleCheaper,
    /// This card can be rezzed only while this is true.
    RezOnlyIf(Condition),
    /// Rezzing this card costs one of these too [1.16.10].
    RezAlsoCosts(Vec<Cost>),
    /// This agenda can be scored only while this is true.
    ScoreOnlyIf(Condition),
    /// Scoring this agenda costs this too [1.16.10].
    ScoringAlsoCosts(Cost),
    /// This ice has this subroutine for each of something, before its others or
    /// after them.
    SubroutineForEach {
        /// What there is one for each of.
        each: Count,
        /// Whether they come before the printed ones.
        first: bool,
        /// What each does.
        effects: Vec<Effect>,
    },
    /// This ice has this subroutine after its others while this is true.
    SubroutineWhile(Condition, Vec<Effect>),
    /// The Runner's cards cannot break subroutines on the ice chosen for this
    /// card.
    ChosenUnbreakable,
    /// Rezzing this card can cost this many credits less for something else.
    RezForLess(Cost, u32),
    /// The card refills to this many credits when it becomes active and before
    /// your turn begins [1.10.5].
    Recurring(u32),
    /// Credits on this card can be spent on this.
    PaysFor(Purpose),
    /// You may install agendas face up.
    FaceupAgendas,
    /// This agenda is always installed face up, and works while it is.
    InstalledFaceup,
    /// This card can only be in these servers.
    OnlyIn(Servers),
    /// There can be no more than this many remote servers.
    RemoteLimit(usize),
    /// The Corp can rez this ice whenever it could rez other cards during a run
    /// on its server.
    RezzedLikeOthers,
    /// While this event is being resolved, neither identity has any abilities.
    BlanksIdentities,
    /// Do this before the Runner draws any number of cards for the first time
    /// each turn.
    BeforeFirstDraw(Vec<Effect>),
    /// The first run each turn cannot be on a remote server.
    FirstRunNotRemote,
    /// Cards like this can be installed on this one, for so many credits less.
    HostsInstalls(Filter, u32),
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
    /// To trash a resource like this with the basic action, the Corp has to
    /// trash a card from HQ too.
    TrashingTaxed(Scope, Option<Condition>),
    /// While the Runner encounters this ice, they cannot break more than one
    /// of its printed subroutines, except with cards of this subtype.
    BreaksLimited(Subtype),
    /// While this is true, the Runner cannot break more than one of this ice's
    /// printed subroutines in each encounter.
    BreaksLimitedWhile(Condition),
    /// The Runner can use nothing but icebreakers to break subroutines.
    OnlyIcebreakersBreak,
    /// Once each time the Runner breaches Archives, they may put a card they
    /// would access there on this one, face up, and not access it.
    HostsFromArchives,
    /// The Runner has to pay this too to trash this card while accessing it.
    TrashingAlsoCosts(Cost),
    /// While its subroutines resolve, the Runner cannot spend credits if this
    /// is true.
    FreezesCredits(Condition),
    /// The Runner has to pay this too to steal one of these agendas. For
    /// those in the card's own server that is persistent [9.1.7a].
    StealingAlsoCosts(Agendas, Cost),
    /// The Runner has to pay this many more credits to steal an agenda for each
    /// advancement counter on it.
    StealingCostsPerAdvancement(u32),
    /// This agenda is worth this many points less to the Runner.
    WorthLessToRunner(u32),
    /// This agenda is worth 1 point more with an agenda counter on it.
    WorthMoreWithCounter,
    /// The Runner steals this agenda with this many agenda counters on it,
    /// unless it was in Archives, and it is worth nothing to them with any left.
    StolenWithCounters(u32),
    /// The Runner has to pay this many credits too to run one of these servers.
    RunningAlsoCosts(Servers, u32),
    /// The Runner has to pay this too to run this card's server, for each power
    /// counter on the card.
    RunningHereAlsoCosts(RunCost),
    /// Runs on this card's server cannot be declared successful.
    NoSuccessHere,
    /// The Runner can access only this many cards besides this one in a run on
    /// its server. That still goes for the rest of the run if they trash it.
    AccessesHere(usize),
    /// To score an agenda it installed this turn, the Corp has to add this card
    /// to its score area as an agenda worth -1 point that it cannot forfeit.
    BurdensHaste,
    /// The Runner reveals the card when they access it in R&D.
    RevealedInRd,
    /// The Corp can use this agenda even after the Runner steals it.
    WorksWhenStolen,
    /// Only cards with this subtype can break this ice's subroutines.
    OnlyBrokenBy(Subtype),
    /// Its controller's first basic draw each turn is this many cards.
    FirstBasicDraw(usize),
    /// The ice this card is on has no abilities but its printed subroutines,
    /// and cannot gain any.
    HostIsBlank,
    /// Whenever a subroutine resolves during a run, this card in the play area
    /// gets a power counter.
    TalliesSubroutines,
    /// This card can be installed only while this is true.
    InstallOnlyIf(Condition),
    /// The Corp takes the bad publicity on this card when it is uninstalled.
    ReturnsBadPublicity,
    /// This card is removed from the game when it is uninstalled.
    RemovedWhenUninstalled,
    /// In the first encounter each turn with ice protecting the server chosen
    /// for this card, every subroutine that would resolve is this one instead.
    SoftensEncounters(Vec<Effect>),
    /// This identity's deck has no more than one copy of any card.
    Singletons,
    /// This identity's deck can have this many different agendas from each
    /// faction.
    AgendasFromEachFaction(usize),
    /// Some number is higher or lower than printed.
    Change(Change),
}

/// What the credits on some cards are for.
#[derive(Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Installing cards like this.
    Installing(Filter),
    /// Playing cards like this.
    Playing(Filter),
    /// Using cards like this.
    Using(Filter),
    /// Trashing cards while accessing them.
    Trashing,
    /// Using cards like this during a run.
    UsingInRuns(Filter),
    /// Anything, during a run on one of these servers.
    DuringRuns(Servers),
    /// Anything, during a run that has been successful.
    DuringSuccess,
    /// Anything, during a run that this card started.
    DuringItsRuns,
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
    PlayCost,
    InstallCost,
    RezCost,
    TrashCost,
    /// Advancement counters it takes to score an agenda.
    Requirement,
    /// Clicks a player is allotted each turn.
    Clicks,
    /// Agenda points a player needs to win.
    PointsToWin,
    /// What the Runner's link strength starts from in a trace [10.7].
    Link,
}

/// Which cards a change is about.
#[derive(Debug, PartialEq, Eq)]
pub enum Scope {
    /// This card. What it costs to install changes even in hand. Numbers that
    /// belong to a player are its controller's.
    This,
    /// The other player, for numbers that belong to one.
    Opponent,
    /// The card this one is on.
    Host,
    /// The card that set the ability off.
    Cause,
    /// The ice being encountered, if it is of this kind.
    EncounteredIce(Option<IceKind>),
    /// Every card like this.
    Every(Filter),
    /// Every card like this in or protecting the server this card is in.
    Here(Filter),
    /// Every other card like this where the card this one is on is.
    AroundHost(Filter),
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
    /// Runs cannot be declared successful.
    Success,
    /// The Runner cannot steal or trash the Corp's cards.
    StealingAndTrashing,
    /// Subroutines on the ice being encountered cannot end the run.
    EndingTheRunHere,
    /// The Runner cannot break printed subroutines on the ice being
    /// encountered.
    BreakingPrinted,
    /// The Runner cannot use paid abilities printed on ice with this subtype.
    PayingIce(Subtype),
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
    /// The card that set the ability off, whatever it has found since.
    Cause,
    /// The ice being encountered.
    Encountered,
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
    /// The Runner's heap.
    Heap,
    /// Your deck. It is shuffled once you have searched it.
    Deck,
    /// The same, but only cards printed as costing exactly 1 credit less than
    /// the card that set the ability off.
    DeckJustBelow,
    /// The roots of every server but the attacked one.
    OtherRoots,
    /// The cards in Archives that are face down.
    FacedownArchives,
    /// Cards that have just been revealed and are still in a hand.
    Revealed,
    /// Ice protecting the server that was last run on, or that was when this
    /// was promised.
    IceWhereRun,
    /// In the root of the attacked server or protecting it, where a card from
    /// your hand could go instead.
    ReplaceableWhereRun,
    /// Protecting the server chosen for this card.
    IceWhereChosen,
    /// Ice that does not protect the attacked server.
    IceElsewhere,
    /// Ice protecting the server this card is in, or was in.
    IceHere,
    /// The root of the server this card is in, or was in.
    RootHere,
    /// Rezzed cards that are copies of ones the Runner accessed in Archives
    /// during the last run.
    CopiesOfAccessed,
    /// The Runner's installed cards that cost no more to install than the
    /// card just trashed cost.
    RigWithinTrashed,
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
    /// An upgrade.
    Upgrade,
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
    /// A copy of the card with this id.
    Called(&'static str),
    /// A unique card.
    Unique,
    /// An installed card that is face up.
    Rezzed,
    /// A card that is face down.
    Unrezzed,
    /// A card that was installed on an earlier turn.
    NotInstalledThisTurn,
    /// An installed card with at least one counter of this kind on it.
    With(Counter),
    /// A card with an ability that costs trashing it.
    TrashesItself,
    /// An agenda with at most this many points printed on it.
    PointsAtMost(u32),
    /// A card with at least this printed cost.
    CostAtLeast(u32),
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
    /// A card that cannot be picked.
    pub except: Option<Which>,
    /// Whether they are revealed before anything happens to them.
    pub revealed: bool,
    /// The fewest you may pick, if there are that many.
    pub at_least: usize,
    /// The most you may pick.
    pub at_most: usize,
    /// How many you pick instead, as near as there are, if it depends.
    pub exactly: Option<Count>,
    /// Whether no two may have the same name.
    pub distinct: bool,
    /// What happens to them.
    pub then: Do,
    /// What happens after that, if you picked any. The first of them is
    /// [`Which::It`].
    pub after: Vec<Effect>,
}

/// What happens to cards that were picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// Nothing yet. Something is about to.
    Choose,
    /// Trash them.
    Trash,
    /// Remove them from the game.
    Remove,
    /// Rez them, ignoring all costs.
    Rez,
    /// Turn them face down again.
    Derez,
    /// Gain what each cost to rez, then turn them face down again.
    DerezForCost,
    /// Place this many counters on each.
    Place(Counter, Amount),
    /// Remove this many counters from each, or as many as there are.
    Uncount(Counter, u32),
    /// Move a counter of this kind from another card to each.
    MoveCounter(Counter, Which),
    /// Turn them face up in Archives.
    TurnUp,
    /// Add them to your score area, for as many points as are printed on them.
    Claim,
    /// Add them to your hand.
    AddToHand,
    /// Shuffle them into your deck.
    ShuffleIntoDeck,
    /// Put them on the bottom of your deck.
    PutOnBottom,
    /// Put them on top of your deck.
    PutOnTop,
    /// Reveal them, wherever they are.
    Reveal,
    /// Reveal every other card in your hand.
    RevealOthers,
    /// Swap the ice being approached with the one picked, which is not
    /// installed.
    SwapWithApproached,
    /// Swap this ice with the one picked, which is not installed.
    SwapInFor(Which),
    /// Put them on this card, face up. They are not installed.
    Host,
    /// Move this card, which stays installed, onto the one picked.
    Attach(Which),
    /// Install them just inward of the ice being encountered, ignoring all
    /// costs.
    InstallInward,
    /// Swap where they are.
    Swap,
    /// Swap where this card and the one picked are.
    SwapWith(Which),
    /// Leave them where they are, and remove every other card you are looking at
    /// from the game.
    KeepOnly,
    /// Put the cards you are looking at in the order you pick them, the first
    /// on top.
    Arrange,
    /// Move them to the root of another server of your choice.
    MoveToAnotherRoot,
    /// Reveal them. The Runner cannot steal or trash copies of them for the
    /// rest of the run.
    Protect,
    /// They lose every ability until the Corp's next turn ends.
    Blank,
    /// They cannot break subroutines for the rest of the run.
    CannotBreak,
    /// Remember it as the card chosen for this one.
    Remember,
    /// The Runner accesses it. If it is an agenda, they may not be able to
    /// steal or trash it.
    Access {
        /// Whether agendas are safe.
        spares_agendas: bool,
    },
}

/// What a card costs to install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Price {
    /// What it always does.
    Full,
    /// This many credits less.
    Less(u32),
    /// This many credits more.
    More(u32),
    /// A credit less for each of something.
    LessEach(Count),
    /// Nothing at all.
    Free,
    /// No credits, and none to rez it afterwards, but whatever else it costs.
    NoCredits,
}

/// Where a card can be installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// Wherever it could always go.
    Anywhere,
    /// In or protecting a remote server.
    Remote,
    /// In or protecting a central server.
    Central,
    /// In or protecting a new remote server.
    NewRemote,
    /// In or protecting another server than this card.
    AnotherServer,
    /// Anywhere but in the root of this card's server.
    NotInThisRoot,
    /// In or protecting another remote server than the card that set the
    /// ability off.
    AnotherRemote,
    /// On this card, or on ice if it is a trojan.
    OnThis,
}

/// A card to install.
#[derive(Debug, PartialEq, Eq)]
pub struct Install {
    /// Where it comes from.
    pub from: Vec<Zone>,
    /// What it is.
    pub like: Filter,
    /// The one card it can be, if there is only one.
    pub only: Option<Which>,
    /// What it costs.
    pub price: Price,
    /// Whether you may choose not to.
    pub optional: bool,
    /// The most you may install this way, one at a time.
    pub up_to: usize,
    /// Where it can go.
    pub to: Where,
    /// Whether you reveal it first.
    pub revealed: bool,
    /// What happens to the card once it is installed. It is [`Which::It`].
    pub then: Vec<Effect>,
    /// Whether that happens along with whatever else happens when the card is
    /// installed, and not after it.
    pub at_once: bool,
}

/// Something a card waits for once it has done what it does.
#[derive(Debug, PartialEq, Eq)]
pub struct Watch {
    /// How long it waits.
    pub until: Duration,
    /// Whether it happens only the first time.
    pub once: bool,
    /// What sets it off.
    pub triggers: Vec<Trigger>,
    /// What it does then.
    pub effects: Vec<Effect>,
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
    /// Shuffle your hand and discard pile into your deck.
    ShuffleAllIn,
    /// Shuffle your deck.
    Shuffle,
    /// Remove this many cards on top of your deck from the game.
    RemoveFromTop(usize),
    /// Gain this many clicks.
    GainClicks(u32),
    /// Lose this many clicks, or as many as remain.
    LoseClicks(u32),
    /// Someone is allotted this many more clicks for their next turn, or fewer
    /// if it is negative.
    ClicksNextTurn(Side, i32),
    /// Give the Runner this many tags.
    GiveTags(Amount),
    /// Remove this many tags, or as many as there are. Cards say "up to", but
    /// nothing yet makes it better to remove fewer.
    RemoveTags(u32),
    /// Remove any number of tags.
    RemoveAnyTags,
    /// The Corp takes this many bad publicity [10.6].
    TakeBadPublicity(u32),
    /// The Corp removes this many bad publicity, or as many as it has.
    RemoveBadPublicity(u32),
    /// The Runner reveals every card in their hand.
    RevealGrip,
    /// Reveal a card where it is.
    Reveal(Which),
    /// Someone reveals this many random cards from their hand, and does this
    /// with them.
    RevealAtRandom(Side, usize, Do),
    /// Do this much damage, all at once. Core damage also lowers the Runner's
    /// maximum hand size for good.
    Damage(DamageKind, Amount),

    /// Place this many counters on a card.
    Place(Counter, Amount, Which),
    /// Remove this many counters from this card, or as many as it has.
    RemoveCounters(Counter, u32),
    /// Take this many credits from this card, or as many as it has.
    TakeCredits(u32),
    /// Trash an installed card.
    Trash(Which),
    /// Trash this many cards from the top of your deck.
    TrashFromTop(usize),
    /// Shuffle this card into its owner's deck.
    ShuffleThisIn,
    /// Remove this card from the game.
    RemoveThis,
    /// Turn a card face down again.
    Derez(Which),
    /// Rez a card, ignoring all costs. The Corp reveals one that cannot be
    /// rezzed [8.5.13d].
    Rez(Which),
    /// The Corp cannot score a card for the rest of the turn.
    CannotScore(Which),
    /// The Corp cannot rez a card for the rest of the turn.
    CannotRez(Which),
    /// The Corp may score a card, if it can be scored.
    MayScore(Which),
    /// Your discard step does not happen this turn.
    SkipDiscard,
    /// Do this so many times.
    Repeat(Amount, Vec<Self>),
    /// Set aside this many cards from the top of a deck, face up, for you to do
    /// something with before they are shuffled back.
    SetAside {
        /// Whose deck.
        deck: Side,
        /// How many cards.
        cards: Amount,
        /// What happens to them.
        then: Vec<Self>,
    },
    /// Trash every card in the root of the attacked server.
    TrashRoot,
    /// This ice is of this kind too for as long as it is rezzed.
    BecomeKind(IceKind),
    /// Remove every virus counter.
    Purge,
    /// Turn every card in Archives face down.
    TurnArchivesDown,
    /// The ice being encountered is of this kind too for the rest of the
    /// encounter.
    EncounteredBecomes(IceKind),
    /// Name a type of the Runner's cards for the rest of the encounter.
    NameType(RigType),
    /// For a while, do something when something else happens.
    Whenever(Watch),
    /// Do this, and again for as long as this is true once it is done.
    RepeatWhile(Condition, Vec<Self>),
    /// You may pay as many credits as there are of something, or fewer. Then do
    /// something if you paid any.
    PayAsMany(Count, Vec<Self>),
    /// Trash every installed card of the Runner's like this, except each that
    /// they pay so many credits for.
    TrashUnlessPaid(Filter, u32),
    /// Take an action unlike any other you have taken this turn, for a click
    /// less.
    TakeDifferentAction,
    /// Name a card of your opponent's.
    NameCard(Filter),
    /// The Runner steals the agenda they are accessing, ignoring all costs.
    StealAccessed,
    /// Pick some cards and do something to them.
    Pick(Pick),
    /// You may take a card like this from your deck, reveal it and add it to
    /// your hand. The deck is shuffled either way.
    Search(Filter),
    /// The same, but it goes on top of your deck instead.
    SearchToTop(Filter),
    /// Look at this many cards from the top of a deck, and do something before
    /// they go back.
    LookAtTop {
        /// Whose deck.
        deck: Side,
        /// How many cards.
        cards: Amount,
        /// What happens while you look at them.
        then: Vec<Self>,
    },
    /// Reveal cards from the top of your deck until so many are like this, and
    /// do something before they go back.
    Dig {
        /// What to look for.
        like: Filter,
        /// How many to find.
        cards: usize,
        /// What happens then.
        then: Vec<Self>,
    },
    /// The Runner looks at the top card of R&D.
    LookAtRd,
    /// Put a card on top of its owner's deck.
    PutOnTop(Which),
    /// Put a card from your hand or discard pile on the bottom of your deck.
    PutOnBottom(Which),
    /// Add a card from your discard pile, or one the Runner stole, to your hand,
    /// or leave it there if that is where it is.
    AddToHand(Which),
    /// Reveal the cards you are looking at.
    RevealLookedAt,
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
    /// Rez the card just installed, for whatever is left of the credits it was
    /// to be cheaper by. The Corp reveals one it cannot rez [8.5.13d].
    RezIt,
    /// Move this card to the root of the server that one is in or protecting.
    MoveToServerOf(Which),
    /// Move this card to the root of another server of your choice.
    MoveToAnotherRoot,
    /// Move this ice to the outermost position protecting the attacked server.
    MoveToOutermost,
    /// Put a random card from HQ on this card, face up.
    HostFromHq,
    /// Put the top card of your deck on this card, face up.
    HostFromTop,
    /// Trash every card on this card.
    TrashHosted,
    /// Shuffle every card on this card into your deck, even if the card itself
    /// is gone.
    ShuffleHostedIn,
    /// Turn this identity over.
    Flip,
    /// Secretly make this the other side of your identity.
    SetOtherSide(&'static str),
    /// Add this card to your score area as an agenda worth this many points.
    AddToScoreArea(i32),
    /// You win the game.
    Win(WinReason),
    /// The Corp trashes this many cards from HQ.
    TrashFromHq(usize),
    /// The Corp trashes this many random cards from HQ.
    TrashFromHqAtRandom(usize),
    /// The Corp trashes this many cards, some from HQ if it likes and the rest
    /// from the top of R&D [10.12].
    Sabotage(usize),

    /// Someone else carries this out. For them, "you" is them.
    As(Side, Vec<Self>),
    /// Do something if [`Which::It`] is like this.
    IfIt(Filter, Vec<Self>),
    /// Do something if this is true, and something else if not.
    If {
        /// What is checked.
        condition: Condition,
        /// What happens if it is true.
        then: Vec<Self>,
        /// What happens if it is not.
        otherwise: Vec<Self>,
    },
    /// Both players secretly bid 0 to 2 credits, then reveal their bids and
    /// spend them [10.14.6].
    Psi {
        /// What happens if the bids differ.
        differ: Vec<Self>,
        /// What happens if they match.
        same: Vec<Self>,
    },
    /// The Corp spends credits to raise this trace strength, then the Runner
    /// spends some to raise their link strength [10.8].
    Trace {
        /// The trace strength before anyone spends anything.
        base: u32,
        /// What happens if it ends up above the Runner's link strength.
        then: Vec<Self>,
    },
    /// Someone picks some of these for you to carry out, one at a time.
    OneOf {
        /// Who picks.
        by: Side,
        /// How many they pick, each a different one.
        times: Amount,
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
    /// The Runner breaches this server, without a run.
    Breach(ServerId),
    /// This run does not breach the server it reaches.
    InsteadOfBreach,
    /// This run breaches this server, and not the one it reaches.
    BreachInstead(ServerId),
    /// For the rest of the run the Runner can access nothing but this card.
    AccessOnly(Which),
    /// For the rest of the run the Runner cannot access this card.
    CannotAccess(Which),
    /// The Runner encounters a piece of ice, wherever it is. When that is over
    /// they go on with what they were doing [6.5.9].
    EncounterIce(Which),
    /// The Runner encounters the ice they just passed again.
    EncounterAgain,
    /// The Runner trashes the ice they are encountering.
    TrashEncountered,
    /// A piece of ice gains this subroutine, so many times, after its others
    /// for the rest of the run.
    GainSubroutine(Which, Amount, Vec<Self>),
    /// Pass the ice being encountered without more ado [6.5.8].
    Bypass,
    /// End the run.
    EndRun,
    /// The Runner moves to the outermost position of this server, which they
    /// are now running [6.2.8b].
    MoveRunner(ServerId),
    /// Resolve a subroutine on another rezzed piece of ice of this kind.
    ResolveSubroutine(IceKind),
    /// Resolve a subroutine on this card, which may be in Archives.
    ResolveOn {
        /// The card.
        which: Which,
        /// Whether you may choose not to.
        optional: bool,
    },
    /// You may trash the ice being encountered to resolve one of its
    /// subroutines.
    TrashToResolve,
    /// For the rest of the run the Runner cannot break more than one printed
    /// subroutine of this ice in each encounter.
    LimitBreaks,
    /// A random central server is the Runner's mark for the turn, unless they
    /// have one [10.11].
    IdentifyMark,
    /// You choose a server for this card.
    ChooseServer {
        /// Whether you may choose not to.
        optional: bool,
        /// Whether ice has to protect it.
        guarded: bool,
    },
    /// Turn every card on this one face up.
    TurnHostedUp,
    /// The ice being encountered gains this subroutine before its others, for
    /// the rest of the encounter.
    IceGains(Vec<Self>),
    /// The Runner may jack out.
    MayJackOut,
    /// The Runner moves to the outermost position of the server this card is or
    /// was in, and may jack out.
    BackToOutermost,
    /// Break up to this many subroutines on ice of this kind, or on any ice.
    Break {
        /// The most it breaks.
        up_to: usize,
        /// The only kind it works on.
        kind: Option<IceKind>,
        /// Credits to pay for each.
        each: u32,
    },
    /// Break a subroutine, if the ice being encountered hosts this card.
    BreakOnHost,
    /// When the run ends, do this. However often this card says so in one run,
    /// it happens once.
    AfterRun(Vec<Self>),
    /// When this turn ends, do this.
    WhenTurnEnds(Vec<Self>),
}

/// The types of card in the Runner's deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the names say what they are")]
pub enum RigType {
    Event,
    Hardware,
    Program,
    Resource,
}

/// Something an ability checks.
#[derive(Debug, PartialEq, Eq)]
pub enum Condition {
    /// The Runner is tagged.
    Tagged,
    /// The last run was unsuccessful. The Runner never reached the server, and
    /// it is still there [6.8.4].
    RanUnsuccessfully,
    /// The Runner is not tagged.
    Untagged,
    /// This happened then.
    Happened(Span, Deed),
    /// This happened at least this many times then.
    HappenedTimes(u32, Span, Deed),
    /// All of these are true.
    All(Vec<Self>),
    /// This is not true.
    Not(Box<Self>),
    /// The Runner has at least this much link.
    LinkAtLeast(u32),
    /// Your identity has this subtype.
    IdentityIs(Subtype),
    /// The Runner is encountering the ice chosen for this card.
    EncounteringChosen,
    /// This side has at least this many cards like this installed.
    InstalledAtLeast(Side, usize, Filter),
    /// This type was named in this encounter.
    TypeNamed(RigType),
    /// It is this player's action phase.
    ActionPhaseOf(Side),
    /// The grip and HQ have the same number of cards.
    SameHandSizes,
    /// Both players have the same number of credits in their pools.
    SameCredits,
    /// Ice with an advancement counter protects this card's server.
    AdvancedIceHere,
    /// Another copy of this agenda is in someone's score area.
    AnotherCopyScored,
    /// No active card has this subtype.
    NoneActive(Subtype),
    /// It is this player's turn.
    TurnOf(Side),
    /// The Runner has at least this many tags.
    TagsAtLeast(u32),
    /// HQ has at most this many cards.
    CardsInHqAtMost(usize),
    /// HQ has more cards than the grip.
    MoreInHqThanGrip,
    /// This card is the first like this that you played this turn.
    FirstPlayed(Filter),
    /// No ice protects the server this card is in.
    NoIceHere,
    /// This ice is of this kind.
    IsKind(IceKind),
    /// The ice this card is on is not of this kind.
    HostIsNot(IceKind),
    /// The Runner is encountering ice like this.
    Encountering(Filter),
    /// The ice being encountered is of this kind.
    EncounteringKind(IceKind),
    /// A card like this is on the ice being encountered.
    EncounteredHosts(Filter),
    /// The ice this card is on protects the attacked server.
    RunOnHostServer,
    /// The attacked server is this one.
    RunOn(ServerId),
    /// In the encounter that just ended, no card with this subtype broke a
    /// printed subroutine.
    PrintedUnbrokenBy(Subtype),
    /// Something was picked for the last instruction that had someone pick.
    PickedAny,
    /// A card like this is face up in Archives.
    FaceupInArchives(Filter),
    /// This agenda is in the Runner's score area.
    IsStolen,
    /// The grip has at least this many cards.
    GripAtLeast(usize),
    /// The Corp has more credits in their pool than the Runner.
    CorpRicher,
    /// The ice being encountered has no more strength than there are counters of
    /// this kind on this card.
    EncounteredWithin(Counter),
    /// The last damage trashed the card that was named.
    DamageTrashedNamedCard,
    /// A player has at least this many agenda points.
    PointsAtLeast(Side, u32),
    /// The last damage trashed a card of the type named in this encounter.
    DamageTrashedNamed,
    /// The ice being encountered has at most this much strength.
    EncounteredStrengthAtMost(u32),
    /// This ice has trashed an installed card of the Runner's during this
    /// encounter.
    TrashedThisEncounter,
    /// The Runner may access at least this many more cards in HQ or R&D during
    /// this breach.
    AccessesLeft(usize),
    /// A card that is not installed is on this one.
    HoldsCard,
    /// Someone has at least this many copies of the card with this id in their
    /// score area.
    CopiesInScoreArea(&'static str, usize),
    /// The attacked server is the Runner's mark.
    RunOnMark,
    /// The Runner has broken a subroutine during this encounter.
    BrokeThisEncounter,
    /// Ice protects the attacked server.
    IceWhereRun,
    /// This is the only ice protecting its server.
    OnlyIceHere,
    /// This side has a card like this installed.
    Installed(Side, Filter),
    /// This side has a card like this installed besides this one.
    OtherInstalled(Side, Filter),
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
    /// This ice protects one of these servers.
    Protects(Servers),
    /// This card is like this.
    ThisIs(Filter),
    /// No card has gone to Archives this turn.
    ArchivesUntouched,
    /// At least this many counters are on this card.
    Counters(Counter, u32),
    /// Archives has a card face down.
    FacedownInArchives,
    /// The Runner's programs leave no memory unused.
    MemoryFull,
    /// The Runner has memory to spare.
    MemoryUnused,
    /// Rezzed ice protects the server that was last run on.
    RezzedIceWhereRun,
    /// A run is in progress.
    Running,
    /// This card is in or protecting the attacked server.
    RunHere,
    /// There is a run on another server than this card's.
    RunElsewhere,
    /// The Runner has no clicks left.
    RunnerOutOfClicks,
    /// The Runner has at least this many clicks left.
    RunnerClicksAtLeast(u32),
    /// For each of these, a card like it is installed on this card.
    Hosts(Vec<Filter>),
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

    /// How much weaker this makes the ice being encountered, and the only kind
    /// it works on, if that is what it does.
    #[must_use]
    pub const fn weakens_ice(&self) -> Option<(Amount, Option<IceKind>)> {
        match self {
            Self::Change(
                _,
                Change {
                    stat: Stat::Strength,
                    of: Scope::EncounteredIce(kind),
                    by,
                    less: true,
                    ..
                },
            ) => Some((*by, *kind)),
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
            | Self::As(_, effects)
            | Self::IfIt(_, effects)
            | Self::GainSubroutine(_, _, effects)
            | Self::Repeat(_, effects)
            | Self::RepeatWhile(_, effects)
            | Self::PayAsMany(_, effects)
            | Self::WhenTurnEnds(effects)
            | Self::IceGains(effects)
            | Self::AfterRun(effects) => Box::new(effects.iter()),
            Self::Pick(pick) => Box::new(pick.after.iter()),
            Self::Whenever(watch) => Box::new(watch.effects.iter()),
            Self::LookAtTop { then, .. }
            | Self::Dig { then, .. }
            | Self::SetAside { then, .. }
            | Self::Trace { then, .. } => Box::new(then.iter()),
            Self::Psi { differ, same } => Box::new(differ.iter().chain(same)),
            Self::Run(plan) => {
                let RunPlan {
                    at_first,
                    on_ice,
                    on_last_ice,
                    if_successful,
                    afterwards,
                    servers: _,
                    optional: _,
                    during: _,
                    detour: _,
                    wherever: _,
                    holds_out: _,
                    blanks_root: _,
                    free: _,
                } = plan;
                Box::new(
                    at_first
                        .iter()
                        .chain(on_ice.iter().flatten())
                        .chain(on_last_ice)
                        .chain(if_successful)
                        .chain(afterwards),
                )
            }
            Self::Install(install) => Box::new(install.then.iter()),
            Self::GainCredits(..)
            | Self::LoseCredits(..)
            | Self::Draw(..)
            | Self::ShuffleAllIn
            | Self::Shuffle
            | Self::RemoveFromTop(..)
            | Self::GainClicks(..)
            | Self::LoseClicks(..)
            | Self::ClicksNextTurn(..)
            | Self::GiveTags(..)
            | Self::RemoveTags(..)
            | Self::RemoveAnyTags
            | Self::TakeBadPublicity(..)
            | Self::RemoveBadPublicity(..)
            | Self::RevealGrip
            | Self::Reveal(..)
            | Self::RevealAtRandom(..)
            | Self::Damage(..)
            | Self::Place(..)
            | Self::RemoveCounters(..)
            | Self::TakeCredits(..)
            | Self::Trash(..)
            | Self::TrashFromTop(..)
            | Self::ShuffleThisIn
            | Self::RemoveThis
            | Self::Derez(..)
            | Self::Rez(..)
            | Self::CannotScore(..)
            | Self::CannotRez(..)
            | Self::MayScore(..)
            | Self::SkipDiscard
            | Self::TrashRoot
            | Self::BecomeKind(..)
            | Self::Purge
            | Self::TurnArchivesDown
            | Self::EncounteredBecomes(..)
            | Self::NameType(..)
            | Self::TrashUnlessPaid(..)
            | Self::TakeDifferentAction
            | Self::NameCard(..)
            | Self::StealAccessed
            | Self::Search(..)
            | Self::SearchToTop(..)
            | Self::LookAtRd
            | Self::PutOnTop(..)
            | Self::PutOnBottom(..)
            | Self::AddToHand(..)
            | Self::RevealLookedAt
            | Self::TakeLookedAt
            | Self::TakeFromTop(..)
            | Self::MayPlay(..)
            | Self::MayRez(..)
            | Self::RezIt
            | Self::MoveToServerOf(..)
            | Self::MoveToAnotherRoot
            | Self::MoveToOutermost
            | Self::HostFromHq
            | Self::HostFromTop
            | Self::TrashHosted
            | Self::ShuffleHostedIn
            | Self::Flip
            | Self::SetOtherSide(..)
            | Self::AddToScoreArea(..)
            | Self::Win(..)
            | Self::TrashFromHq(..)
            | Self::TrashFromHqAtRandom(..)
            | Self::Sabotage(..)
            | Self::Change(..)
            | Self::Forbid(..)
            | Self::AccessMore(..)
            | Self::AccessHq
            | Self::Breach(..)
            | Self::InsteadOfBreach
            | Self::BreachInstead(..)
            | Self::AccessOnly(..)
            | Self::CannotAccess(..)
            | Self::EncounterIce(..)
            | Self::EncounterAgain
            | Self::TrashEncountered
            | Self::Bypass
            | Self::EndRun
            | Self::MoveRunner(..)
            | Self::ResolveSubroutine(..)
            | Self::ResolveOn { .. }
            | Self::TrashToResolve
            | Self::LimitBreaks
            | Self::IdentifyMark
            | Self::ChooseServer { .. }
            | Self::TurnHostedUp
            | Self::MayJackOut
            | Self::BackToOutermost
            | Self::Break { .. }
            | Self::BreakOnHost => Box::new(std::iter::empty()),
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
            } | Self::Always(
                Constant::AccessesHere(_)
                    | Constant::StealingAlsoCosts(Agendas::FromHere, _)
                    | Constant::Change(Change {
                        persistent: true,
                        ..
                    })
            )
        )
    }

    /// Whether using it costs trashing the card.
    pub fn trashes_itself(&self) -> bool {
        match self {
            Self::Action { costs, .. }
            | Self::Paid { costs, .. }
            | Self::TrashAccessed { costs, .. }
            | Self::Prevents { costs, .. } => costs.contains(&Cost::TrashThis),
            _ => false,
        }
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
            Self::Prevents { then, .. } => then,
            Self::Always(_) => &[],
        }
    }
}
