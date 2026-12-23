//! The cards of Uprising, a faction at a time.

use super::card;
use super::words::{
    all_different, and_then, both, break_up_to, but_not, core_damage, corp_may, draw, either, gain,
    install, less, may_install_free, meat_damage, more, net_damage, not, one_of, pay, pick,
    pick_up_to, place, plan, strengthen, tag, trash_from_rig, unless, when_true,
};
use crate::CardDef;
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, This};
use crate::ability::Amount::{Each, Plus};
use crate::ability::Condition::{
    AccessedThisTurn, AdvancedIceHere, AnotherCopyScored, Encountering, EncounteringChosen,
    HqLeftAloneLastTurn, IdentityIs, InstalledAtLeast, IsStolen, LastRunSuccessful, LinkAtLeast,
    NoneActive, NoneInstalledFromHere, OtherInstalled, Protects, RigTrashedThisTurn,
    RunnerClicksAtLeast, Running, SuccessfulRunLastTurn, SuccessfulRunOn, ThisIs, TurnOf,
    TypeNamed, Untagged,
};
use crate::ability::Constant::{
    BreaksLimitedWhile, OnlyIcebreakersBreak, OnlyIn, PaysFor, PlayAlsoCosts, PlayOnlyIf,
    Recurring, RemoteLimit, RemovedAfterPlay, RevealedInRd, RunningAlsoCosts, StaysUntilNextTurn,
    StealingAlsoCosts, StealingCostsPerAdvancement, StolenWithCounters, SubroutineWhile,
    WorksWhenStolen, WorthMoreWithCounter,
};
use crate::ability::Cost::{
    Clicks, Credits, ForfeitThis, RemoveThis, StealthCredits, TrashAtRandom, TrashFromHand,
    TrashProgram, TrashThis, TrashWhileAccessed,
};
use crate::ability::Counter::{Advancement, Agenda, Credit, Power, Virus};
use crate::ability::Effect::{
    AccessMore, AfterRun, As, Bypass, ChooseServer, ClicksNextTurn, EncounterIce, EndRun, Flip,
    GainClicks, LookAtTop, LoseClicks, LoseCredits, NameType, Psi, Purge, RemoveCounters, Repeat,
    RevealGrip, Search, SetAside, TakeCredits, Trace, TurnArchivesDown,
};
use crate::ability::Filter::{
    Asset, Called, Event, Hardware, Ice, Is, NotInstalledThisTurn, Program, Resource, Rezzed,
    TrashesItself,
};
use crate::ability::Preventable::OwnNetDamage;
use crate::ability::Purpose::{DuringRuns, Installing, Playing, Using};
use crate::ability::Stat::{InstallCost, Link, Memory, Strength};
use crate::ability::Trigger::{
    AccessedAnywhere, AccessedWhileInstalled, AnyIceEncountered, CorpCostRunnerInRun,
    DiscardPhaseEnded, Emptied, Encountered, FullyBroke, Installed, InstalledInRootHere,
    PrintedSubroutineBroken, Purged, RunBegan, RunSucceeded, RunSucceededOnChosen, RunnerTurnBegan,
    RunnersTrashed, Scored, ServerApproached, SpentFromInstalled, Stolen, TrashedByRunner,
    TrashedFromGripOrStack, TurnBegan, UsedInRun, YouInstalled, YouPlayed,
};
use crate::ability::{
    Alternative, Change, Condition, Constant, Cost, Count, Do, Duration, Effect, Filter, Forbidden,
    Install, Price, RigType, Scope, Where, Which, Zone,
};
use crate::{DamageKind, RunPlan, Servers, Subtype};

pub(super) fn cards() -> Vec<CardDef> {
    [
        anarch(),
        criminal(),
        shaper(),
        neutral_runner(),
        haas_bioroid(),
        jinteki(),
        nbn(),
        weyland(),
        neutral_corp(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A trace that does something if it succeeds.
fn trace(base: u32, then: impl Into<Vec<Effect>>) -> Effect {
    Trace {
        base,
        then: then.into(),
    }
}

/// An operation that stays in play until the Corp's next turn begins, one at a
/// time.
fn lockdown(id: &str) -> CardDef {
    card(id)
        .always(PlayOnlyIf(NoneActive(Subtype::Lockdown)))
        .always(StaysUntilNextTurn)
}

fn rezzed_ice() -> Filter {
    both([Ice, Rezzed])
}

/// Works once the Corp scored the card and put agenda counters on it, a counter
/// at a time.
fn with_agenda_counters(id: &str, counters: u32, does: impl Into<Vec<Effect>>) -> CardDef {
    card(id)
        .when([Scored(This)], [place(Agenda, counters)])
        .anytime(Cost::Counters(Agenda, 1), does)
        .once_per_turn()
}

/// Something else happens instead while this has 3 advancement counters.
fn with_three(then: impl Into<Vec<Effect>>, otherwise: impl Into<Vec<Effect>>) -> Effect {
    Effect::If {
        condition: Condition::Counters(Advancement, 3),
        then: then.into(),
        otherwise: otherwise.into(),
    }
}

/// A card that comes with this many credits, and is trashed with none left.
fn loaded(id: &str, credits: u32) -> CardDef {
    card(id)
        .when([Installed], [place(Credit, credits)])
        .when([Emptied], [Effect::Trash(Which::This)])
}

/// Only while this is not true.
fn otherwise(condition: Condition) -> Condition {
    Condition::Not(Box::new(condition))
}

/// Whether this card was installed this turn.
fn new_this_turn() -> Condition {
    ThisIs(not(NotInstalledThisTurn))
}

fn anarch() -> Vec<CardDef> {
    // Each gathers credits, and is trouble once it has too many.
    let companion = |id, pays_for, trouble| {
        card(id)
            .when([TurnBegan, Stolen(Any)], [place(Credit, 1)])
            .always(PaysFor(pays_for))
            .when(
                [DiscardPhaseEnded],
                [when_true(Condition::Counters(Credit, 3), [trouble])],
            )
    };
    vec![
        card("devil_charm").may_when(
            [AnyIceEncountered],
            [pay(
                RemoveThis,
                [Effect::Change(
                    Duration::Run,
                    Change {
                        of: Scope::EncounteredIce(None),
                        ..less(Strength, 6)
                    },
                )],
            )],
        ),
        card("gachapon").anytime(
            TrashThis,
            [SetAside {
                deck: Runner,
                cards: 6,
                then: vec![
                    Effect::Install(Install {
                        price: Price::Less(2),
                        optional: true,
                        ..install(
                            [Zone::LookedAt],
                            either([Program, both([Resource, Is(Subtype::Virtual)])]),
                        )
                    }),
                    pick(3, Filter::Any, [Zone::LookedAt], Do::KeepOnly),
                ],
            }],
        ),
        card("hoshiko_shiro_mahou_shoujo")
            .when([TurnBegan], [draw(1), LoseCredits(Runner, 1.into())])
            .when(
                [DiscardPhaseEnded],
                [when_true(otherwise(AccessedThisTurn), [Flip])],
            ),
        card("hoshiko_shiro_untold_protagonist").when(
            [DiscardPhaseEnded],
            [when_true(AccessedThisTurn, [gain(2), Flip])],
        ),
        card("keiko")
            .always(more(Memory, 2))
            .when(
                [
                    YouInstalled(Is(Subtype::Companion)),
                    SpentFromInstalled(Is(Subtype::Companion)),
                ],
                [gain(1)],
            )
            .first_each_turn(),
        card("moshing")
            .always(PlayAlsoCosts(TrashFromHand(3)))
            .on_play([gain(3), draw(3)]),
        companion(
            "mystic_maemi",
            Playing(Event),
            one_of(
                Runner,
                [
                    vec![pay(TrashAtRandom(1), [])],
                    vec![Effect::Trash(Which::This)],
                ],
            ),
        ),
        card("odore")
            .interface(Credits(2), [break_up_to(usize::MAX, Sentry)])
            .interface([], [break_up_to(1, Sentry)])
            .usable_if(InstalledAtLeast(
                Runner,
                3,
                both([Resource, Is(Subtype::Virtual)]),
            ))
            .encounter(Credits(3), [strengthen(3)]),
        companion(
            "paladin_poemu",
            Installing(not(Is(Subtype::Connection))),
            trash_from_rig(Filter::Any),
        ),
    ]
}

fn criminal() -> Vec<CardDef> {
    vec![
        card("afterimage")
            .may_when(
                [AnyIceEncountered],
                [when_true(
                    Encountering(Is(Subtype::Sentry)),
                    [pay(StealthCredits(2), [Bypass])],
                )],
            )
            .once_per_turn()
            .interface(Credits(1), [break_up_to(2, Sentry)])
            .encounter(StealthCredits(1), [strengthen(2)]),
        card("boomerang")
            .when(
                [Installed],
                [pick(1, Ice, [Zone::Installed(Corp)], Do::Remember)],
            )
            .encounter(
                TrashThis,
                [
                    break_up_to(2, None),
                    AfterRun(vec![when_true(
                        LastRunSuccessful,
                        [pick_up_to(
                            1,
                            Called("boomerang"),
                            [Zone::Discard],
                            Do::ShuffleIntoDeck,
                        )],
                    )]),
                ],
            )
            .usable_if(EncounteringChosen),
        card("bravado").on_play([Effect::Run(RunPlan {
            afterwards: vec![gain(Plus(6, Count::IcePassed))],
            ..plan(Servers::ProtectedByIce)
        })]),
        card("makler")
            .interface(Credits(2), [break_up_to(2, Barrier)])
            .encounter(Credits(2), [strengthen(2)])
            .when([FullyBroke(None)], [gain(1)])
            .first_each_turn(),
        card("mu_safecracker")
            .may_when(
                [RunSucceeded(Servers::Hq)],
                [pay(StealthCredits(1), [AccessMore(1.into())])],
            )
            .may_when(
                [RunSucceeded(Servers::Rd)],
                [pay(StealthCredits(2), [AccessMore(1.into())])],
            ),
        loaded("penumbral_toolkit", 4)
            .always(less(InstallCost, 2).only_if(SuccessfulRunOn(Servers::Hq)))
            .always(PaysFor(DuringRuns(Servers::Any))),
        card("prognostic_q_loop")
            .may_when(
                [RunBegan(Servers::Any)],
                [LookAtTop {
                    deck: Runner,
                    cards: 2,
                    then: Vec::new(),
                }],
            )
            .first_each_turn()
            .anytime(
                Credits(1),
                [LookAtTop {
                    deck: Runner,
                    cards: 1,
                    then: vec![and_then(
                        pick(1, Filter::Any, [Zone::LookedAt], Do::Reveal),
                        [Effect::Install(Install {
                            only: Some(Which::It),
                            optional: true,
                            ..install([Zone::LookedAt], either([Program, Hardware]))
                        })],
                    )],
                }],
            )
            .once_per_turn(),
        card("swift")
            .always(more(Memory, 1))
            .when([YouPlayed(Is(Subtype::Run))], [GainClicks(1)])
            .first_each_turn(),
        card("the_back")
            .when([UsedInRun(Hardware)], [place(Power, 1)])
            .first_each_turn()
            .action_costing(
                RemoveThis,
                [Repeat(
                    Each(1, Count::Counters(Power)),
                    vec![pick_up_to(
                        2,
                        TrashesItself,
                        [Zone::Discard],
                        Do::ShuffleIntoDeck,
                    )],
                )],
            ),
    ]
}

fn shaper() -> Vec<CardDef> {
    let from_cafe = |price| {
        Effect::Install(Install {
            price,
            ..install([Zone::OnThis], Filter::Any)
        })
    };
    let from_heap = || {
        Effect::Install(Install {
            price: Price::Less(3),
            ..install([Zone::Discard], Program)
        })
    };
    vec![
        card("aniccam")
            .always(more(Memory, 1))
            .when([RunnersTrashed(Event)], [draw(1)])
            .first_each_turn(),
        card("cordyceps")
            .when([Installed], [place(Virus, 2)])
            .may_when(
                [RunSucceeded(Servers::Central)],
                [pay(
                    Cost::Counters(Virus, 1),
                    [and_then(
                        pick(1, Ice, [Zone::IceWhereRun], Do::Choose),
                        [but_not(
                            pick(1, Ice, [Zone::Installed(Corp)], Do::SwapWith(Which::It)),
                            Which::It,
                        )],
                    )],
                )],
            )
            .once_per_turn(),
        card("cybertrooper_talut").always(more(Link, 1)).when(
            [YouInstalled(both([
                Is(Subtype::Icebreaker),
                not(Is(Subtype::Ai)),
            ]))],
            [Effect::Change(Duration::Turn, more(Strength, 2).cause())],
        ),
        card("euler")
            .interface([], [break_up_to(1, CodeGate)])
            .usable_if(new_this_turn())
            .interface(Credits(2), [break_up_to(2, CodeGate)])
            .encounter(Credits(1), [strengthen(1)]),
        card("harmony_ar_therapy")
            .always(RemovedAfterPlay)
            .on_play([all_different(pick_up_to(
                5,
                Filter::Any,
                [Zone::Discard],
                Do::ShuffleIntoDeck,
            ))]),
        card("mantle")
            .always(Recurring(1))
            .always(PaysFor(Using(either([Hardware, Program])))),
        card("paules_cafe")
            .action([pick(1, either([Program, Hardware]), [Zone::Hand], Do::Host)])
            .anytime(
                Credits(1),
                [Effect::If {
                    condition: TurnOf(Runner),
                    then: vec![Effect::If {
                        condition: NoneInstalledFromHere,
                        then: vec![from_cafe(Price::LessEach(Count::UniqueResources(
                            Subtype::Connection,
                        )))],
                        otherwise: vec![from_cafe(Price::Full)],
                    }],
                    otherwise: vec![from_cafe(Price::Full)],
                }],
            ),
        card("penrose")
            .interface(Credits(1), [break_up_to(1, Barrier)])
            .usable_if(new_this_turn())
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .encounter(StealthCredits(1), [strengthen(3)]),
        card("self_modifying_code").anytime(
            [Credits(2), TrashThis],
            [Effect::Install(Install {
                optional: true,
                ..install([Zone::Deck], Program)
            })],
        ),
        card("simulchip")
            .anytime(TrashThis, [from_heap()])
            .usable_if(RigTrashedThisTurn(Program))
            .anytime([TrashThis, TrashProgram], [from_heap()])
            .usable_if(otherwise(RigTrashedThisTurn(Program))),
    ]
}

fn neutral_runner() -> Vec<CardDef> {
    vec![
        card("buffer_drive")
            .may_when(
                [TrashedFromGripOrStack],
                [pick(1, Filter::Any, [Zone::JustDiscarded], Do::PutOnBottom)],
            )
            .first_each_turn()
            .anytime(
                RemoveThis,
                [pick(1, Filter::Any, [Zone::Discard], Do::PutOnTop)],
            ),
        loaded("daily_casts", 8).when([TurnBegan], [TakeCredits(2)]),
        card("dreamnet")
            .when(
                [RunSucceeded(Servers::Any)],
                [
                    draw(1),
                    Effect::If {
                        condition: IdentityIs(Subtype::Digital),
                        then: vec![gain(1)],
                        otherwise: vec![when_true(LinkAtLeast(2), [gain(1)])],
                    },
                ],
            )
            .first_each_turn(),
    ]
}

fn haas_bioroid() -> Vec<CardDef> {
    vec![
        card("bass_ch1r180g4").action_costing(TrashThis, [GainClicks(2)]),
        card("cerebral_overwriter")
            .always(Constant::Advanceable)
            .may_when(
                [AccessedWhileInstalled],
                [pay(
                    Credits(3),
                    [Effect::Damage(
                        DamageKind::Core,
                        Each(1, Count::Counters(Advancement)),
                    )],
                )],
            ),
        card("drafter")
            .subroutine([pick_up_to(1, Filter::Any, [Zone::Discard], Do::AddToHand)])
            .subroutine([may_install_free([Zone::Discard, Zone::Hand], Filter::Any)]),
        card("megaprix_qualifier")
            .when(
                [Scored(This)],
                [when_true(AnotherCopyScored, [place(Agenda, 1)])],
            )
            .always(WorthMoreWithCounter),
        lockdown("next_activation_command")
            .always(more(Strength, 2).every(Ice))
            .always(OnlyIcebreakersBreak),
        card("project_vacheron")
            .always(StolenWithCounters(4))
            .always(WorksWhenStolen)
            .when(
                [RunnerTurnBegan],
                [when_true(IsStolen, [RemoveCounters(Agenda, 1)])],
            ),
        card("scapenet")
            .always(PlayOnlyIf(SuccessfulRunLastTurn))
            .on_play([trace(
                7,
                [pick(
                    1,
                    Filter::Either(vec![Is(Subtype::Chip), Is(Subtype::Virtual)]),
                    [Zone::Installed(Runner)],
                    Do::Remove,
                )],
            )]),
        card("tranquility_home_grid")
            .always(OnlyIn(Servers::Remote))
            .when(
                [InstalledInRootHere],
                [one_of(Corp, [vec![gain(2)], vec![draw(1)]])],
            )
            .first_each_turn(),
        card("tyr")
            .encounter(
                Cost::LoseClicks(1),
                [break_up_to(1, None), ClicksNextTurn(Corp, 1)],
            )
            .subroutine([core_damage(2)])
            .subroutine([trash_from_rig(Filter::Any), gain(3)])
            .subroutine([EndRun]),
        card("vaporframe_fabricator")
            .action([Effect::Install(Install {
                price: Price::Free,
                ..install([Zone::Hand], Filter::Any)
            })])
            .once_per_turn()
            .when(
                [TrashedByRunner],
                [Effect::Install(Install {
                    price: Price::Free,
                    optional: true,
                    to: Where::NotInThisRoot,
                    ..install([Zone::Hand], Filter::Any)
                })],
            ),
    ]
}

fn jinteki() -> Vec<CardDef> {
    let trash_named = |named, like| {
        when_true(
            TypeNamed(named),
            [pick_up_to(1, like, [Zone::Grip], Do::Trash)],
        )
    };
    let flush = || {
        [
            RevealGrip,
            trash_named(RigType::Event, Event),
            trash_named(RigType::Hardware, Hardware),
            trash_named(RigType::Program, Program),
            trash_named(RigType::Resource, Resource),
        ]
    };
    vec![
        card("engram_flush")
            .when(
                [Encountered],
                [one_of(
                    Corp,
                    [
                        vec![NameType(RigType::Event)],
                        vec![NameType(RigType::Hardware)],
                        vec![NameType(RigType::Program)],
                        vec![NameType(RigType::Resource)],
                    ],
                )],
            )
            .subroutine(flush())
            .subroutine(flush()),
        with_agenda_counters(
            "flower_sermon",
            5,
            [
                LookAtTop {
                    deck: Corp,
                    cards: 1,
                    then: vec![pick(1, Filter::Any, [Zone::LookedAt], Do::Reveal)],
                },
                draw(2),
                pick(1, Filter::Any, [Zone::Hand], Do::PutOnTop),
            ],
        ),
        card("kakurenbo")
            .always(PlayAlsoCosts(Clicks(2)))
            .always(RemovedAfterPlay)
            .on_play([
                pick_up_to(usize::MAX, Filter::Any, [Zone::Hand], Do::Trash),
                TurnArchivesDown,
                Effect::Install(Install {
                    optional: true,
                    to: Where::Remote,
                    then: vec![Effect::Place(Advancement, 2.into(), Which::It)],
                    ..install([Zone::Discard], not(Ice))
                }),
            ]),
        card("konjin").when(
            [Encountered],
            [Psi {
                differ: vec![but_not(
                    and_then(
                        pick_up_to(1, rezzed_ice(), [Zone::Installed(Corp)], Do::Choose),
                        [EncounterIce(Which::It)],
                    ),
                    Which::This,
                )],
                same: Vec::new(),
            }],
        ),
        lockdown("hyoubu_precog_manifold")
            .on_play([ChooseServer { optional: false }])
            .when(
                [RunSucceededOnChosen],
                [Psi {
                    differ: vec![EndRun],
                    same: Vec::new(),
                }],
            ),
        card("la_costa_grid").always(OnlyIn(Servers::Remote)).when(
            [TurnBegan],
            [pick(
                1,
                Filter::Any,
                [Zone::RootHere],
                Do::Place(Advancement, 1.into()),
            )],
        ),
        card("prana_condenser")
            .prevents(OwnNetDamage, [])
            .and_does([place(Power, 1), gain(3)])
            .action_costing(
                [Clicks(1), TrashThis],
                [net_damage(Each(1, Count::Counters(Power)))],
            ),
    ]
}

fn nbn() -> Vec<CardDef> {
    vec![
        card("bellona")
            .always(StealingAlsoCosts(This, Credits(5)))
            .when([Scored(This)], [gain(5)]),
        card("digital_rights_management")
            .always(PlayOnlyIf(HqLeftAloneLastTurn))
            .on_play([
                Search(Filter::Agenda),
                Effect::Install(Install {
                    optional: true,
                    to: Where::Remote,
                    ..install([Zone::Hand], not(Ice))
                }),
                Effect::Forbid(Duration::Turn, Forbidden::Scoring),
            ]),
        card("f2p")
            .encounter(Credits(2), [break_up_to(1, None)])
            .usable_if(Untagged)
            .subroutine([pick(
                1,
                Filter::Any,
                [Zone::Installed(Runner)],
                Do::AddToHand,
            )])
            .subroutine([tag(1)]),
        card("gamenet_where_dreams_are_real").when([CorpCostRunnerInRun], [gain(1)]),
        card("ganked").always(RevealedInRd).when(
            [AccessedAnywhere],
            [corp_may([pay(
                TrashWhileAccessed,
                [and_then(
                    pick(1, rezzed_ice(), [Zone::IceHere], Do::Choose),
                    [EncounterIce(Which::It)],
                )],
            )])],
        ),
        card("gold_farmer")
            .when(
                [PrintedSubroutineBroken],
                [Effect::LoseCredits(Runner, 1.into())],
            )
            .subroutine([unless(Credits(3), [EndRun])])
            .subroutine([unless(Credits(3), [EndRun])]),
        lockdown("sync_rerouting").when([RunBegan(Servers::Any)], [unless(Credits(4), [tag(1)])]),
    ]
}

/// What Wall to Wall does, up to so many of them. The last is to stop.
fn wall_to_wall(times: u32) -> Effect {
    let options = [
        vec![draw(1)],
        vec![gain(1)],
        vec![pick(
            1,
            Ice,
            [Zone::Installed(Corp)],
            Do::Place(Advancement, 1.into()),
        )],
        vec![pay(Cost::AddThisToHand, [])],
        Vec::new(),
    ];
    let enough = if times == 1 { 4 } else { options.len() };
    let option = |effects| Alternative {
        only_if: None,
        effects,
    };
    Effect::OneOf {
        by: Corp,
        times: times.into(),
        options: options.into_iter().take(enough).map(option).collect(),
    }
}

fn weyland() -> Vec<CardDef> {
    vec![
        card("akhet")
            .always(Constant::Advanceable)
            .always(more(Strength, 3).only_if(Condition::Counters(Advancement, 3)))
            .always(BreaksLimitedWhile(Condition::Counters(Advancement, 3)))
            .subroutine([
                gain(1),
                pick(
                    1,
                    Filter::Any,
                    [Zone::Installed(Corp)],
                    Do::Place(Advancement, 1.into()),
                ),
            ])
            .subroutine([EndRun]),
        lockdown("argus_crackdown").when([RunSucceeded(Servers::ProtectedByIce)], [meat_damage(2)]),
        card("cayambe_grid")
            .when(
                [TurnBegan],
                [pick(
                    1,
                    Ice,
                    [Zone::IceHere],
                    Do::Place(Advancement, 1.into()),
                )],
            )
            .when(
                [ServerApproached],
                [when_true(
                    AdvancedIceHere,
                    [unless(Cost::CreditsPerAdvancedIce(2), [EndRun])],
                )],
            ),
        card("colossus")
            .always(Constant::Advanceable)
            .always(more(Strength, Each(1, Count::Counters(Advancement))))
            .subroutine([with_three([tag(2)], [tag(1)])])
            .subroutine([
                trash_from_rig(Program),
                with_three([trash_from_rig(Resource)], []),
            ]),
        card("earth_station_ascending_to_orbit")
            .always(RemoteLimit(1))
            .always(RunningAlsoCosts(Servers::Remote, 6))
            .when([RunSucceeded(Servers::Hq)], [Flip]),
        card("earth_station_sea_headquarters")
            .always(RemoteLimit(1))
            .always(RunningAlsoCosts(Servers::Hq, 1))
            .action([Flip]),
        with_agenda_counters(
            "transport_monopoly",
            2,
            [Effect::Forbid(Duration::Run, Forbidden::Success)],
        )
        .usable_if(Running),
        card("wall_to_wall").when(
            [TurnBegan],
            [Effect::If {
                condition: OtherInstalled(Corp, both([Asset, Rezzed])),
                then: vec![wall_to_wall(1)],
                otherwise: vec![wall_to_wall(3)],
            }],
        ),
        card("winchester")
            .subroutine([trace(4, [trash_from_rig(Program)])])
            .subroutine([trace(3, [trash_from_rig(Hardware)])])
            .always(SubroutineWhile(
                Protects(Servers::Hq),
                vec![trace(3, [EndRun])],
            )),
    ]
}

fn neutral_corp() -> Vec<CardDef> {
    vec![
        card("cyberdex_sandbox")
            .when([Purged], [gain(4)])
            .first_each_turn()
            .may_when([Scored(This)], [Purge]),
        card("false_lead").anytime(
            ForfeitThis,
            [when_true(
                RunnerClicksAtLeast(2),
                [As(Runner, vec![LoseClicks(2)])],
            )],
        ),
        lockdown("napd_cordon")
            .always(StealingAlsoCosts(Any, Credits(4)))
            .always(StealingCostsPerAdvancement(2)),
    ]
}
