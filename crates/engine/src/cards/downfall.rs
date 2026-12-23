//! The cards of Downfall, a faction at a time.

use super::card;
use super::words::{
    BAD_PUBLICITY, RAN_SUCCESSFULLY_LAST_TURN, RUN_SUCCESSFUL, and_then, both, break_up_to,
    companion, corp_may, draw, either, gain, install, last_turn, less, more, net_damage, not,
    not_true, one_of, pay, pick, pick_up_to, place, plan, run, runner_may, strengthen, tag,
    this_turn, trace, trash_from_rig, unless, when_true,
};
use crate::CardDef;
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::ServerId;
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, This};
use crate::ability::Amount::{AtMost, Each, Plus};
use crate::ability::Condition::{
    ActionPhaseOf, DamageTrashedNamed, DamageTrashedNamedCard, EncounteredStrengthAtMost,
    EncounteredWithin, EncounteringKind, InstalledAtLeast, NoActionYet, Not, PickedAny,
    PointsAtLeast, Protects, Running, SameCredits, SameHandSizes, ThisIs, TurnOf,
};
use crate::ability::Constant::{
    BeforeFirstDraw, BlanksIdentities, BreaksLimitedWhile, PlayAlsoCosts, PlayOnlyIf, RevealedInRd,
    RezOnlyIf, RezzedLikeOthers, RunningHereAlsoCosts, ScoreOnlyIf, StealingAlsoCosts,
};
use crate::ability::Cost::{
    Clicks, Credits, ForfeitThis, JackOut, RemoveThis, TakeBackGear, TakeTags, TrashProgram,
    TrashResource, TrashThis, TrashTopOfDeck, VirusCounters,
};
use crate::ability::Counter::{Advancement, Agenda, Power, Virus};
use crate::ability::Effect::{
    AccessMore, As, BackToOutermost, Break, Bypass, ChooseServer, Derez, EncounteredBecomes,
    EndRun, Forbid, GainClicks, InsteadOfBreach, LookAtTop, LoseCredits, MayJackOut, NameCard,
    NameType, PayAsMany, Psi, RemoveBadPublicity, RemoveCounters, RemoveTags, Repeat, RepeatWhile,
    RevealAtRandom, RevealGrip, RevealLookedAt, SetAside, ShuffleThisIn, StealAccessed,
    TakeDifferentAction, TrashUnlessPaid, Whenever,
};
use crate::ability::Filter::{CostAtLeast, Hardware, Is, NotInstalledThisTurn, Program, Resource};
use crate::ability::Stat::{InstallCost, MaximumHandSize, Memory, Strength, TrashCost};
use crate::ability::Trigger::{
    AccessedAnywhere, AccessedNamed, AnyIceEncountered, AnyTurnEnded, Breached, CorpTrashedLoyal,
    DiscardPhaseEnded, Encountered, FullyBroke, HostEncountered, Installed, Passed, Rezzed,
    RunBegan, RunSucceeded, RunSucceededHere, RunnerTrashed, Scored, ServerApproached, Stolen,
    TookThreeDifferentActions, TrashedByRunner, TurnBegan, YouInstalled, YouRevealed,
};
use crate::ability::{
    Alternative, Cost, Count, Do, Duration, Effect, Filter, Forbidden, Install, Preventable, Price,
    Purpose, RigType, Watch, Where, Which, Zone,
};
use crate::{Deed, RunCost, RunPlan, Servers, Subtype};

pub(super) fn cards() -> Vec<CardDef> {
    [
        anarch(),
        criminal(),
        shaper(),
        haas_bioroid(),
        jinteki(),
        nbn(),
        weyland(),
        neutral_corp(),
        neutral_runner(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn anarch() -> Vec<CardDef> {
    vec![
        card("chisel")
            .always(less(Strength, Each(1, Count::Counters(Virus))).host())
            .when(
                [HostEncountered],
                [Effect::If {
                    condition: EncounteredStrengthAtMost(0),
                    then: vec![Effect::Trash(Which::Host)],
                    otherwise: vec![place(Virus, 1)],
                }],
            ),
        card("demolisher")
            .always(more(Memory, 1))
            .always(less(TrashCost, 1).every(Filter::Any))
            .when([RunnerTrashed], [gain(1)])
            .first_each_turn(),
        companion(
            "fencer_fueno",
            Purpose::DuringSuccess,
            one_of(
                Runner,
                [vec![pay(Credits(1), [])], vec![Effect::Trash(Which::This)]],
            ),
        ),
        card("climactic_showdown").when(
            [TurnBegan],
            [
                Effect::RemoveThis,
                ChooseServer {
                    optional: false,
                    guarded: true,
                },
                As(
                    Corp,
                    vec![pick_up_to(
                        1,
                        Filter::Ice,
                        [Zone::IceWhereChosen],
                        Do::Trash,
                    )],
                ),
                when_true(
                    not_true(PickedAny),
                    [Whenever(Watch {
                        until: Duration::Turn,
                        once: true,
                        triggers: vec![Breached(ServerId::Hq), Breached(ServerId::Rd)],
                        effects: vec![AccessMore(2.into())],
                    })],
                ),
            ],
        ),
        card("stargate")
            .action([Effect::Run(RunPlan {
                if_successful: vec![
                    InsteadOfBreach,
                    LookAtTop {
                        deck: Corp,
                        cards: 3.into(),
                        then: vec![
                            RevealLookedAt,
                            pick(1, Filter::Any, [Zone::LookedAt], Do::Trash),
                        ],
                    },
                ],
                ..plan(Servers::Rd)
            })])
            .once_per_turn(),
        card("the_nihilist")
            .when(
                [YouInstalled(both([Program, Is(Subtype::Virus)]))],
                [place(Virus, 2)],
            )
            .first_each_turn()
            .may_when(
                [TurnBegan],
                [pay(
                    VirusCounters(2),
                    [one_of(
                        Corp,
                        [vec![As(Corp, vec![pay(TrashTopOfDeck, [])])], vec![draw(2)]],
                    )],
                )],
            ),
        companion(
            "trickster_taka",
            Purpose::UsingInRuns(Program),
            one_of(
                Runner,
                [vec![pay(TakeTags(1), [])], vec![Effect::Trash(Which::This)]],
            ),
        ),
        card("isolation")
            .always(PlayAlsoCosts(TrashResource))
            .on_play([gain(7)]),
        card("utae")
            .interface(
                [],
                [Break {
                    up_to: usize::MAX,
                    kind: Some(CodeGate),
                    each: 1,
                }],
            )
            .once_per_run()
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .usable_if(InstalledAtLeast(
                Runner,
                3,
                both([Resource, Is(Subtype::Virtual)]),
            ))
            .encounter(Credits(1), [strengthen(1)]),
    ]
}

fn criminal() -> Vec<CardDef> {
    let for_az = || {
        either([
            both([
                Resource,
                either([Is(Subtype::Job), Is(Subtype::Connection)]),
            ]),
            Hardware,
        ])
    };
    vec![
        card("always_have_a_backup_plan").on_play([Effect::Run(RunPlan {
            afterwards: vec![when_true(
                not_true(RUN_SUCCESSFUL),
                [Effect::Run(RunPlan {
                    optional: true,
                    free: true,
                    on_last_ice: vec![Bypass],
                    ..plan(Servers::LastRun)
                })],
            )],
            ..plan(Servers::Any)
        })]),
        card("az_mccaffrey_mechanical_prodigy").always(
            less(InstallCost, 1)
                .every(for_az())
                .only_if(not_true(this_turn(Deed::Installed(for_az())))),
        ),
        card("baklan_bochkin")
            .when([AnyIceEncountered], [place(Power, 1)])
            .first_each_run()
            .encounter(TrashThis, [Derez(Which::Encountered), tag(1)])
            .usable_if(EncounteredWithin(Power)),
        card("blueberry_diesel").on_play([
            LookAtTop {
                deck: Runner,
                cards: 2.into(),
                then: vec![pick_up_to(
                    1,
                    Filter::Any,
                    [Zone::LookedAt],
                    Do::PutOnBottom,
                )],
            },
            draw(2),
        ]),
        card("bukhgalter")
            .interface(Credits(1), [break_up_to(1, Sentry)])
            .encounter(Credits(1), [strengthen(1)])
            .when([FullyBroke(None)], [gain(2)])
            .first_each_turn(),
        card("flip_switch")
            .prevents(Preventable::TraceStrength, TrashThis)
            .usable_if(TurnOf(Runner))
            .anytime(TrashThis, [pay(JackOut, [])])
            .usable_if(Running)
            .anytime(TrashThis, [RemoveTags(1)])
            .usable_if(TurnOf(Runner)),
        card("lucky_charm")
            .prevents(Preventable::EndingTheRun, RemoveThis)
            .usable_if(this_turn(Deed::RanSuccessfully(Servers::Hq))),
        card("masterwork_v37")
            .always(more(Memory, 1))
            .when([YouInstalled(Hardware)], [draw(1)])
            .first_each_turn()
            .may_when(
                [RunBegan(Servers::Any)],
                [Effect::Install(Install {
                    price: Price::More(1),
                    ..install([Zone::Hand], Hardware)
                })],
            ),
        card("the_class_act")
            .when(
                [AnyTurnEnded],
                [when_true(ThisIs(not(NotInstalledThisTurn)), [draw(4)])],
            )
            .always(BeforeFirstDraw(vec![LookAtTop {
                deck: Runner,
                cards: Plus(1, Count::AboutToDraw),
                then: vec![pick(1, Filter::Any, [Zone::LookedAt], Do::PutOnBottom)],
            }])),
    ]
}

fn shaper() -> Vec<CardDef> {
    vec![
        card("gauss")
            .when(
                [Installed],
                [Effect::Change(Duration::Turn, more(Strength, 3))],
            )
            .interface(Credits(1), [break_up_to(1, Barrier)])
            .encounter(Credits(2), [strengthen(2)]),
        card("in_the_groove")
            .always(PlayOnlyIf(NoActionYet))
            .on_play([Whenever(Watch {
                until: Duration::Turn,
                once: false,
                triggers: vec![YouInstalled(CostAtLeast(1))],
                effects: vec![one_of(Runner, [vec![draw(1)], vec![gain(1)]])],
            })]),
        card("khusyuk").on_play([run(
            Servers::Rd,
            [
                InsteadOfBreach,
                and_then(
                    pick(1, CostAtLeast(1), [Zone::Installed(Runner)], Do::Choose),
                    [SetAside {
                        deck: Corp,
                        cards: AtMost(6, Count::RigAtCostPicked),
                        then: vec![pick(
                            1,
                            Filter::Any,
                            [Zone::LookedAt],
                            Do::Access {
                                spares_agendas: false,
                            },
                        )],
                    }],
                ),
            ],
        )]),
        card("lat_ethical_freelancer")
            .may_when([DiscardPhaseEnded], [when_true(SameHandSizes, [draw(1)])]),
        // It could choose any subtype, but only these three matter to anything
        // the Runner has.
        card("pelangi")
            .when([Installed], [place(Virus, 2)])
            .encounter(
                Cost::Counters(Virus, 1),
                [Effect::OneOf {
                    by: Runner,
                    times: 1.into(),
                    options: [Barrier, CodeGate, Sentry]
                        .map(|kind| Alternative {
                            only_if: Some(Not(Box::new(EncounteringKind(kind)))),
                            effects: vec![EncounteredBecomes(kind)],
                        })
                        .into(),
                }],
            )
            .once_per_turn(),
        card("supercorridor")
            .always(more(Memory, 2))
            .always(more(MaximumHandSize, 1))
            .may_when([DiscardPhaseEnded], [when_true(SameCredits, [gain(2)])]),
        card("rezeki").when([TurnBegan], [gain(1)]),
        card("spec_work")
            .always(PlayAlsoCosts(TrashProgram))
            .on_play([gain(4), draw(2)]),
        card("the_artist")
            .action([gain(2)])
            .once_per_turn()
            .action([Effect::Install(Install {
                price: Price::Less(1),
                ..install([Zone::Hand], either([Program, Hardware]))
            })])
            .once_per_turn(),
    ]
}

fn haas_bioroid() -> Vec<CardDef> {
    let resolve = |effects| Alternative {
        only_if: None,
        effects,
    };
    vec![
        card("architect_deployment_test").when(
            [Scored(This)],
            [LookAtTop {
                deck: Corp,
                cards: 5.into(),
                then: vec![Effect::Install(Install {
                    optional: true,
                    price: Price::Free,
                    then: vec![Effect::Rez(Which::It)],
                    ..install([Zone::LookedAt], Filter::Any)
                })],
            }],
        ),
        card("calvin_b4l3y")
            .action([draw(2)])
            .once_per_turn()
            .may_when([TrashedByRunner], [draw(2)]),
        card("cold_site_server")
            .action([place(Power, 1)])
            .always(RunningHereAlsoCosts(RunCost {
                credits: 1,
                clicks: 1,
            }))
            .when([TurnBegan], [RemoveCounters(Power, u32::MAX)]),
        card("fully_operational").on_play([Repeat(
            Plus(1, Count::GuardedRemotes),
            vec![one_of(Corp, [vec![gain(2)], vec![draw(2)]])],
        )]),
        card("hagen")
            .always(less(Strength, Each(1, Count::Icebreakers)))
            .subroutine([trash_from_rig(both([
                Program,
                not(either([
                    Is(Subtype::Decoder),
                    Is(Subtype::Fracter),
                    Is(Subtype::Killer),
                ])),
            ]))])
            .subroutine([EndRun]),
        card("mirrormorph_endless_iteration").when(
            [TookThreeDifferentActions],
            [one_of(Corp, [vec![gain(1)], vec![TakeDifferentAction]])],
        ),
        card("nanoetching_matrix")
            .action([gain(2)])
            .once_per_turn()
            .may_when([TrashedByRunner], [gain(2)]),
        card("red_level_clearance").on_play([Effect::OneOf {
            by: Corp,
            times: 2.into(),
            options: [
                vec![draw(2)],
                vec![gain(2)],
                vec![Effect::Install(install([Zone::Hand], not(Filter::Agenda)))],
                vec![GainClicks(1)],
            ]
            .into_iter()
            .map(resolve)
            .collect(),
        }]),
    ]
}

fn jinteki() -> Vec<CardDef> {
    let hurt = || {
        [
            net_damage(1),
            when_true(DamageTrashedNamed, [net_damage(1)]),
        ]
    };
    vec![
        card("complete_image")
            .always(PlayOnlyIf(PointsAtLeast(Runner, 3)))
            .always(PlayOnlyIf(RAN_SUCCESSFULLY_LAST_TURN))
            .on_play([RepeatWhile(
                DamageTrashedNamedCard,
                vec![NameCard(Filter::Any), net_damage(1)],
            )]),
        card("hyoubu_institute_absolute_clarity")
            .when([YouRevealed], [gain(1)])
            .first_each_turn()
            .action([one_of(
                Corp,
                [
                    vec![RevealAtRandom(Runner, 1, Do::Choose)],
                    vec![LookAtTop {
                        deck: Runner,
                        cards: 1.into(),
                        then: vec![RevealLookedAt],
                    }],
                ],
            )]),
        card("letheia_nisei")
            .when(
                [ServerApproached],
                [Psi {
                    differ: vec![corp_may([pay(TrashThis, [BackToOutermost])])],
                    same: Vec::new(),
                }],
            )
            .first_each_run(),
        card("project_yagi_uda")
            .when(
                [Scored(This)],
                [Effect::Place(
                    Agenda,
                    Each(1, Count::ExcessAdvancements),
                    Which::This,
                )],
            )
            .anytime(
                Cost::Counters(Agenda, 1),
                [
                    and_then(
                        pick(1, Filter::Any, [Zone::ReplaceableWhereRun], Do::Choose),
                        [pick(1, Filter::Any, [Zone::Hand], Do::SwapInFor(Which::It))],
                    ),
                    MayJackOut,
                ],
            )
            .usable_if(Running),
        card("public_health_portal").when(
            [TurnBegan],
            [
                LookAtTop {
                    deck: Corp,
                    cards: 1.into(),
                    then: vec![RevealLookedAt],
                },
                gain(2),
            ],
        ),
        card("saisentan")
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
            .subroutine(hurt())
            .subroutine(hurt())
            .subroutine(hurt()),
        card("sting").when(
            [Scored(This), Stolen(This)],
            [net_damage(Plus(1, Count::CopiesAcross))],
        ),
        card("storgotic_resonator")
            .when([CorpTrashedLoyal], [place(Power, 1)])
            .first_each_turn()
            .action_costing(Cost::Counters(Power, 1), [net_damage(1)]),
    ]
}

fn nbn() -> Vec<CardDef> {
    let advance_for = |kind| {
        let place = Do::Place(Advancement, Each(1, Count::JustPaid));
        vec![
            RevealGrip,
            PayAsMany(
                Count::InGrip(kind),
                vec![pick(1, Filter::Any, [Zone::Installed(Corp)], place)],
            ),
        ]
    };
    vec![
        card("congratulations")
            .when([Passed], [gain(1)])
            .subroutine([gain(2), As(Runner, vec![gain(1)])]),
        card("daily_quest")
            .always(RezOnlyIf(ActionPhaseOf(Corp)))
            .when([RunSucceededHere], [As(Runner, vec![gain(2)])])
            .when(
                [TurnBegan],
                [when_true(not_true(last_turn(Deed::RanHere)), [gain(3)])],
            ),
        card("focus_group")
            .always(PlayOnlyIf(RAN_SUCCESSFULLY_LAST_TURN))
            .on_play([one_of(
                Corp,
                [
                    RigType::Event,
                    RigType::Hardware,
                    RigType::Program,
                    RigType::Resource,
                ]
                .map(advance_for),
            )]),
        card("game_over")
            .always(PlayOnlyIf(last_turn(Deed::Stole)))
            .on_play([
                one_of(
                    Corp,
                    [Hardware, Program, Resource].map(|kind| {
                        let like = both([kind, not(Is(Subtype::Icebreaker))]);
                        vec![TrashUnlessPaid(like, 3)]
                    }),
                ),
                BAD_PUBLICITY,
            ]),
        card("increased_drop_rates").always(RevealedInRd).when(
            [AccessedAnywhere],
            [unless(TakeTags(1), [RemoveBadPublicity(1)])],
        ),
        card("loot_box")
            .subroutine([unless(Credits(2), [EndRun])])
            .subroutine([
                SetAside {
                    deck: Runner,
                    cards: 3.into(),
                    then: vec![and_then(
                        pick(1, Filter::Any, [Zone::LookedAt], Do::AddToHand),
                        [gain(Each(1, Count::CostOfPicked))],
                    )],
                },
                Effect::Trash(Which::This),
            ]),
        card("remastered_edition")
            .when([Scored(This)], [place(Agenda, 1)])
            .anytime(
                Cost::Counters(Agenda, 1),
                [pick(
                    1,
                    Filter::Any,
                    [Zone::Installed(Corp)],
                    Do::Place(Advancement, 1.into()),
                )],
            ),
        card("tiered_subscription")
            .when([RunBegan(Servers::Any)], [gain(1)])
            .first_each_turn(),
    ]
}

fn weyland() -> Vec<CardDef> {
    let with_counters = |power| vec![pay(Credits(power), [place(Power, power)])];
    vec![
        card("afshar")
            .always(BreaksLimitedWhile(Protects(Servers::Hq)))
            .subroutine([LoseCredits(Runner, 2.into())])
            .subroutine([EndRun]),
        card("divested_trust").may_when(
            [Stolen(Any)],
            [pay(ForfeitThis, [gain(5), Effect::AddToHand(Which::It)])],
        ),
        card("reduced_service")
            .when(
                [Rezzed],
                [one_of(
                    Corp,
                    [
                        with_counters(4),
                        with_counters(3),
                        with_counters(2),
                        with_counters(1),
                        Vec::new(),
                    ],
                )],
            )
            .always(RunningHereAlsoCosts(RunCost {
                credits: 2,
                clicks: 0,
            }))
            .when([RunSucceeded(Servers::Central)], [RemoveCounters(Power, 1)]),
        card("roughneck_repair_squad")
            .action_costing(Clicks(2), [gain(6), corp_may([RemoveBadPublicity(1)])]),
        card("sandstone")
            .when([Encountered], [place(Virus, 1)])
            .always(less(Strength, Each(1, Count::Counters(Virus))))
            .subroutine([EndRun]),
        card("sds_drone_deployment")
            .always(StealingAlsoCosts(This, TrashProgram))
            .when([Scored(This)], [trash_from_rig(Program)]),
        card("secure_and_protect")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([Effect::Install(Install {
                price: Price::Less(3),
                revealed: true,
                optional: true,
                to: Where::Central,
                ..install([Zone::Deck], Filter::Ice)
            })]),
        card("trebuchet")
            .when([Rezzed], [BAD_PUBLICITY])
            .subroutine([trash_from_rig(Filter::Any)])
            .subroutine([trace(
                6,
                [Forbid(Duration::Run, Forbidden::StealingAndTrashing)],
            )]),
    ]
}

fn neutral_corp() -> Vec<CardDef> {
    vec![
        card("rime")
            .always(RezzedLikeOthers)
            .always(more(Strength, 1).here(Filter::Ice))
            .subroutine([LoseCredits(Runner, 1.into())]),
        card("csr_campaign").may_when([TurnBegan], [draw(1)]),
        card("vulnerability_audit").always(ScoreOnlyIf(ThisIs(NotInstalledThisTurn))),
    ]
}

fn neutral_runner() -> Vec<CardDef> {
    let gear = || either([Program, Hardware]);
    vec![
        card("direct_access")
            .always(BlanksIdentities)
            .on_play([Effect::Run(RunPlan {
                afterwards: vec![runner_may([ShuffleThisIn])],
                ..plan(Servers::Any)
            })]),
        card("rejig")
            .always(PlayAlsoCosts(TakeBackGear))
            .on_play([Effect::Install(Install {
                price: Price::LessEach(Count::CostOfTrashed),
                ..install([Zone::Hand], gear())
            })]),
        card("whistleblower").may_when(
            [RunSucceeded(Servers::Any)],
            [pay(
                TrashThis,
                [
                    NameCard(Filter::Agenda),
                    Whenever(Watch {
                        until: Duration::Run,
                        once: true,
                        triggers: vec![AccessedNamed],
                        effects: vec![StealAccessed],
                    }),
                ],
            )],
        ),
    ]
}
