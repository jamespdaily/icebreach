//! The cards of Rebellion Without Rehearsal, a faction at a time.

use super::card;
use super::words::{
    and_then, both, break_up_to, but_not, core_damage, corp_may, draw, either, gain, install,
    last_turn, may_install, may_install_free, more, net_damage, not, one_of, pay, pick, pick_up_to,
    place, plan, ran_every_central, revealing, run, runner_may, strengthen, tag, this_turn,
    trash_from_rig, unless, weaken_ice, when_true,
};
use crate::CardDef;
use crate::DamageKind::Net;
use crate::IceKind::{self, Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, This};
use crate::ability::Amount::{Each, Plus};
use crate::ability::Condition::{
    AccessesLeft, CopiesInScoreArea, EncounteredStrengthAtMost, FirstPlayed, HappenedTimes,
    HoldsCard, HostIsNot, IsKind, MoreInHqThanGrip, NoIceHere, Running, Tagged, Threat,
    TrashedThisEncounter, TurnOf, Untagged,
};
use crate::ability::Constant::{
    BreaksLimited, HostsFromArchives, PaysFor, PlayAlsoCosts, PlayOnlyIf, RemovedAfterPlay,
    RezAlsoCosts, TrashingTaxed,
};
use crate::ability::Cost::{
    AddThisToHand, Clicks, CreditPerSubroutine, Credits, DerezThis, RevealAndTrashThis, Suffer,
    TakeBadPublicity, TakeTags, TrashAnother, TrashFromHand, TrashThis, TrashTopOfDeck,
};
use crate::ability::Counter::{Advancement, Agenda, Credit, Power, Virus};
use crate::ability::Effect::{
    AccessMore, AddToHand, AddToScoreArea, AfterRun, As, BecomeKind, Breach, Bypass, CannotScore,
    ClicksNextTurn, Derez, EncounterAgain, EndRun, GainClicks, GainSubroutine, InsteadOfBreach,
    LookAtTop, LoseClicks, LoseCredits, MayPlay, MoveToAnotherRoot, MoveToOutermost,
    RemoveCounters, RemoveFromTop, RemoveTags, RemoveThis, RevealAtRandom, Rez, RezIt, Search,
    Shuffle, ShuffleAllIn, TakeCredits, TrashEncountered, TrashFromHqAtRandom, WhenTurnEnds, Win,
};
use crate::ability::Filter::{
    Advanceable, Hardware, Ice, Is, Operation, PointsAtMost, Program, Resource, Rezzed, Unrezzed,
    With,
};
use crate::ability::Purpose::DuringRuns;
use crate::ability::Stat::{Memory, Strength};
use crate::ability::Trigger::{
    AnyIceBypassed, AnyIceEncountered, AnyRezzed, AnyTurnEnded, BecameTagged, Breached,
    DiscardPhaseEnded, Emptied, EncounterEnded, Encountered, Finished, FullyBroke, HostEncountered,
    InDiscard, Installed, InstalledFromElsewhere, Moved, Purged, RezzedDuringRun,
    RezzedDuringRunOnHere, RezzedIcePassed, RunBegan, RunEnded, RunSucceeded, Scored, Stolen,
    TookActionOn, TrashedFromRd, TurnBegan, YouRemovedTags,
};
use crate::ability::{
    Alternative, Condition, Constant, Cost, Count, Do, Duration, Effect, Filter, Install, Price,
    Scope, Trigger, Where, Which, Zone,
};
use crate::{Deed, RunPlan, ServerId, Servers, Span, Subtype, WinReason};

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

/// Do this if the threat level is at least this high.
fn threat(level: u32, effects: impl Into<Vec<Effect>>) -> Effect {
    when_true(Threat(level), effects)
}

/// Pick a card of the Corp's like this and place an advancement counter on it.
fn advance_one(like: Filter) -> Effect {
    pick(
        1,
        like,
        [Zone::Installed(Corp)],
        Do::Place(Advancement, 1.into()),
    )
}

fn anarch() -> Vec<CardDef> {
    // Turn over the stack until two cards of one type turn up.
    let dig = |like: fn() -> Filter| {
        vec![
            Effect::Dig {
                like: like(),
                cards: 2,
                then: vec![may_install_free([Zone::LookedAt], like())],
            },
            Shuffle,
        ]
    };
    let connection = || both([Resource, Is(Subtype::Connection)]);
    vec![
        card("sebastiao_souza_pessoa_activist_organizer")
            .when(
                [BecameTagged],
                [Effect::Install(Install {
                    price: Price::Less(2),
                    optional: true,
                    ..install([Zone::Hand], connection())
                })],
            )
            .always(TrashingTaxed(Scope::Every(connection()), None)),
        card("eye_for_an_eye")
            .always(PlayOnlyIf(Untagged))
            .on_play([run(Servers::Hq, [tag(1), AccessMore(1.into())])])
            .trashes_accessed(TrashFromHand(1), Filter::Any, []),
        card("privileged_access")
            .always(PlayOnlyIf(Untagged))
            .on_play([run(
                Servers::Archives,
                [
                    InsteadOfBreach,
                    tag(1),
                    Effect::Install(Install {
                        price: Price::Less(2),
                        optional: true,
                        ..install([Zone::Discard], Resource)
                    }),
                    threat(3, [may_install([Zone::Discard], Program)]),
                ],
            )]),
        card("amanuensis")
            .always(more(Memory, 1))
            .when([DiscardPhaseEnded], [when_true(Tagged, [place(Power, 1)])])
            .may_when([YouRemovedTags], [pay(Cost::Counters(Power, 1), [draw(2)])]),
        card("the_wizards_chest")
            .anytime(
                TrashThis,
                [one_of(
                    Runner,
                    [dig(|| Hardware), dig(|| Program), dig(|| Resource)],
                )],
            )
            .usable_if(ran_every_central()),
        card("boi_tata")
            .interface(Credits(2), [break_up_to(2, Sentry)])
            .cheaper_if(1, this_turn(Deed::TrashedOwn))
            .encounter(Credits(3), [strengthen(3)])
            .cheaper_if(1, this_turn(Deed::TrashedOwn)),
        card("heliamphora").always(HostsFromArchives).when(
            [Purged],
            [TrashFromHqAtRandom(2), Effect::Trash(Which::This)],
        ),
        card("arruaceiras_crew")
            .encounter(TakeTags(1), [weaken_ice(2)])
            .once_per_turn()
            .encounter([TrashThis, Credits(2)], [TrashEncountered])
            .usable_if(EncounteredStrengthAtMost(0)),
        card("friend_of_a_friend").action_costing(
            TrashThis,
            [Effect::OneOf {
                by: Runner,
                times: 1.into(),
                options: vec![
                    Alternative {
                        only_if: None,
                        effects: vec![gain(5), RemoveTags(1)],
                    },
                    Alternative {
                        only_if: Some(Untagged),
                        effects: vec![gain(9), tag(1)],
                    },
                ],
            }],
        ),
        card("manuel_lattes_de_moura")
            .when(
                [Breached(ServerId::Hq), Breached(ServerId::Rd)],
                [when_true(Tagged, [AccessMore(1.into())])],
            )
            .always(TrashingTaxed(Scope::This, Some(Threat(3)))),
    ]
}

fn criminal() -> Vec<CardDef> {
    let meet = |subtype| {
        vec![
            Search(both([Resource, Is(subtype)])),
            and_then(
                pick_up_to(usize::MAX, Is(subtype), [Zone::Hand], Do::Reveal),
                [gain(Each(1, Count::JustPicked))],
            ),
        ]
    };
    vec![
        card("meeting_of_minds").on_play([one_of(
            Runner,
            [meet(Subtype::Connection), meet(Subtype::Virtual)],
        )]),
        card("window_of_opportunity").on_play([
            may_install([Zone::Hand], either([Program, Hardware])),
            Effect::Run(RunPlan {
                at_first: vec![and_then(
                    pick(1, both([Ice, Rezzed]), [Zone::IceWhereRun], Do::Derez),
                    [AfterRun(vec![corp_may([Rez(Which::It)])])],
                )],
                ..plan(Servers::Any)
            }),
        ]),
        card("alarm_clock").may_when(
            [TurnBegan],
            [Effect::Run(RunPlan {
                on_ice: vec![vec![runner_may([pay(Clicks(2), [Bypass])])]],
                ..plan(Servers::Hq)
            })],
        ),
        card("jeitinho")
            .may_when(
                [DiscardPhaseEnded],
                [when_true(
                    ran_every_central(),
                    [
                        AddToScoreArea(0),
                        when_true(
                            CopiesInScoreArea("jeitinho", 3),
                            [Win(WinReason::Assassinations)],
                        ),
                    ],
                )],
            )
            .may_when(
                [InDiscard(Box::new(AnyIceBypassed))],
                [threat(
                    3,
                    [pay(
                        Clicks(1),
                        [Effect::Install(Install {
                            only: Some(Which::This),
                            ..install([Zone::Discard], Hardware)
                        })],
                    )],
                )],
            ),
        card("cupellation")
            .hosts_accessed(Credits(1), not(Filter::Agenda))
            .may_when(
                [Breached(ServerId::Hq)],
                [when_true(
                    HoldsCard,
                    [pay([Credits(1), TrashThis], [AccessMore(2.into())])],
                )],
            ),
        card("malandragem")
            .when([Installed], [place(Power, 2)])
            .when([Emptied], [RemoveThis])
            .may_when(
                [AnyIceEncountered],
                [when_true(
                    EncounteredStrengthAtMost(3),
                    [pay(Cost::Counters(Power, 1), [Bypass])],
                )],
            )
            .once_per_turn()
            .may_when(
                [AnyIceEncountered],
                [threat(4, [pay(Cost::RemoveThis, [Bypass])])],
            ),
        card("physarum_entangler")
            .may_when(
                [HostEncountered],
                [when_true(
                    HostIsNot(Barrier),
                    [pay(CreditPerSubroutine, [Bypass])],
                )],
            )
            .when([Purged], [Effect::Trash(Which::This)]),
        card("amelia_earhart")
            .when(
                [RunEnded(Servers::HqOrRd)],
                [when_true(
                    HappenedTimes(3, Span::ThisRun, Deed::Accessed),
                    [place(Power, 1)],
                )],
            )
            .may_when(
                [TurnBegan],
                [pay(
                    [Cost::Counters(Power, 3), TrashThis],
                    [LoseCredits(Corp, 10.into())],
                )],
            ),
        card("juli_moreira_lee")
            .when([Installed], [place(Power, 4)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .when(
                [TookActionOn(Resource)],
                [RemoveCounters(Power, 1), GainClicks(1)],
            )
            .first_each_turn(),
    ]
}

fn shaper() -> Vec<CardDef> {
    let revealed = |then| vec![pick(1, Filter::Any, [Zone::Revealed], then)];
    let put_back = || one_of(Runner, [revealed(Do::PutOnTop), revealed(Do::PutOnBottom)]);
    vec![
        card("burner").on_play([run(
            Servers::Hq,
            [
                InsteadOfBreach,
                RevealAtRandom(Corp, 3, Do::Choose),
                put_back(),
                put_back(),
            ],
        )]),
        card("spree")
            .on_play([place(Power, 3), run(Servers::Any, [])])
            .anytime(
                Cost::Counters(Power, 1),
                [and_then(
                    pick(
                        1,
                        both([Program, Is(Subtype::Trojan)]),
                        [Zone::Installed(Runner)],
                        Do::Choose,
                    ),
                    [pick(1, Ice, [Zone::IceWhereRun], Do::Attach(Which::It))],
                )],
            )
            .usable_if(Running),
        card("trick_shot")
            .always(PaysFor(DuringRuns(Servers::Any)))
            .on_play([
                place(Credit, 4),
                Effect::Run(RunPlan {
                    if_successful: vec![place(Credit, 2), AccessMore(1.into())],
                    afterwards: vec![Effect::Run(RunPlan {
                        optional: true,
                        ..plan(Servers::Remote)
                    })],
                    ..plan(Servers::Rd)
                }),
            ]),
        card("cataloguer")
            .when([Installed], [place(Power, 2)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .may_when(
                [RunSucceeded(Servers::Rd)],
                [pay(
                    Cost::Counters(Power, 1),
                    [
                        InsteadOfBreach,
                        LookAtTop {
                            deck: Corp,
                            cards: 4.into(),
                            then: vec![pick(4, Filter::Any, [Zone::LookedAt], Do::Arrange)],
                        },
                    ],
                )],
            )
            .action_costing(Cost::Counters(Power, 1), [Breach(ServerId::Rd)])
            .usable_if(this_turn(Deed::RanSuccessfully(Servers::Rd))),
        card("coalescence")
            .when([Installed], [place(Power, 2)])
            .anytime(Cost::Counters(Power, 1), [gain(2)])
            .usable_if(TurnOf(Runner)),
        card("lobisomem")
            .when([Installed, FullyBroke(Some(CodeGate))], [place(Power, 1)])
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .interface(
                Cost::Counters(Power, 1),
                [Effect::Break {
                    up_to: usize::MAX,
                    kind: Some(Barrier),
                    each: 1,
                }],
            )
            .encounter(Credits(1), [strengthen(2)]),
        card("muse").when(
            [Installed],
            [Effect::Install(Install {
                optional: true,
                to: Where::OnThis,
                ..install(
                    [Zone::Deck, Zone::Discard, Zone::Hand],
                    both([Program, not(Is(Subtype::Daemon))]),
                )
            })],
        ),
        card("pressure_spike")
            .interface(Credits(1), [break_up_to(1, Barrier)])
            .encounter(Credits(2), [strengthen(3)])
            .encounter(Credits(2), [strengthen(9)])
            .usable_if(Threat(4))
            .once_per_run(),
        card("pretty_mary_da_silva").may_when(
            [Breached(ServerId::Rd)],
            [when_true(AccessesLeft(2), [AccessMore(1.into())])],
        ),
    ]
}

fn neutral_runner() -> Vec<CardDef> {
    vec![
        card("ashen_epilogue")
            .on_play([ShuffleAllIn, RemoveFromTop(5), draw(5)])
            .always(RemovedAfterPlay),
        card("valentina_ferreira_carvalho")
            .when([YouRemovedTags], [gain(1)])
            .may_when(
                [Installed],
                [threat(
                    3,
                    [when_true(
                        TurnOf(Runner),
                        [Effect::OneOf {
                            by: Runner,
                            times: 1.into(),
                            options: vec![
                                Alternative {
                                    only_if: Some(Tagged),
                                    effects: vec![RemoveTags(1)],
                                },
                                Alternative {
                                    only_if: None,
                                    effects: vec![gain(2)],
                                },
                            ],
                        }],
                    )],
                )],
            ),
    ]
}

fn haas_bioroid() -> Vec<CardDef> {
    let fewer_clicks = ClicksNextTurn(Runner, -1);
    let armed = either([Is(Subtype::Ap), Is(Subtype::Destroyer)]);
    // One card in an encounter, whichever subroutine gets to it.
    let trash_first = |like| Effect::If {
        condition: TrashedThisEncounter,
        then: Vec::new(),
        otherwise: vec![trash_from_rig(like)],
    };
    let become_these =
        |kinds: &[IceKind]| -> Vec<Effect> { kinds.iter().copied().map(BecomeKind).collect() };
    vec![
        card("thunderbolt_armaments_peace_through_power").when(
            [RezzedDuringRun(both([Ice, armed]))],
            [
                Effect::Change(Duration::Run, more(Strength, 1).cause()),
                GainSubroutine(Which::Cause, 1.into(), vec![unless(TrashAnother, [EndRun])]),
            ],
        ),
        card("lightning_laboratory")
            .when([Scored(This)], [place(Agenda, 1)])
            .may_when(
                [RunBegan(Servers::Any)],
                [pay(
                    Cost::Counters(Agenda, 1),
                    [
                        pick_up_to(2, both([Ice, Unrezzed]), [Zone::IceWhereRun], Do::Rez),
                        WhenTurnEnds(vec![pick(
                            2,
                            both([Ice, Rezzed]),
                            [Zone::IceWhereRun],
                            Do::Derez,
                        )]),
                    ],
                )],
            ),
        card("warm_reception").when(
            [TurnBegan],
            [
                Effect::Install(Install {
                    optional: true,
                    then: vec![CannotScore(Which::It)],
                    ..install([Zone::Hand], Filter::Any)
                }),
                when_true(
                    NoIceHere,
                    [corp_may([pay(
                        DerezThis,
                        [but_not(
                            pick(1, Rezzed, [Zone::Installed(Corp)], Do::Derez),
                            Which::This,
                        )],
                    )])],
                ),
            ],
        ),
        card("working_prototype")
            .when([AnyRezzed(Filter::Any)], [place(Power, 1)])
            .action([one_of(
                Corp,
                [
                    vec![pay(Cost::Counters(Power, 1), [gain(3)])],
                    vec![pay(
                        Cost::Counters(Power, 5),
                        [
                            gain(6),
                            pick(1, Resource, [Zone::Installed(Runner)], Do::PutOnTop),
                        ],
                    )],
                ],
            )])
            .usable_if(Condition::Counters(Power, 1)),
        card("lycian_multi_munition")
            .when(
                [Trigger::Rezzed],
                [one_of(
                    Corp,
                    [
                        become_these(&[Barrier]),
                        become_these(&[CodeGate]),
                        become_these(&[Sentry]),
                        become_these(&[Barrier, CodeGate]),
                        become_these(&[Barrier, Sentry]),
                        become_these(&[CodeGate, Sentry]),
                        become_these(&[Barrier, CodeGate, Sentry]),
                    ],
                )],
            )
            .when([AnyTurnEnded], [Derez(Which::This)])
            .subroutine([when_true(
                IsKind(CodeGate),
                [
                    As(Runner, vec![LoseClicks(1)]),
                    LoseCredits(Runner, 1.into()),
                ],
            )])
            .subroutine([when_true(IsKind(Sentry), [trash_from_rig(Program)])])
            .subroutine([when_true(IsKind(Barrier), [gain(1), EndRun])]),
        card("sorocaban_blade")
            .subroutine([trash_first(Resource)])
            .subroutine([trash_first(Hardware)])
            .subroutine([trash_first(Program)]),
        card("active_policing")
            .always(PlayOnlyIf(last_turn(Deed::Robbed)))
            .on_play([
                may_install([Zone::Hand], Filter::Any),
                fewer_clicks,
                threat(
                    3,
                    [corp_may([pay(Credits(2), [ClicksNextTurn(Runner, -1)])])],
                ),
            ]),
        card("corporate_hospitality")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([
                gain(6),
                draw(2),
                pick(1, Filter::Any, [Zone::Discard], Do::AddToHand),
            ]),
        card("brasilia_government_grid")
            .may_when(
                [RezzedDuringRunOnHere(Ice)],
                [and_then(
                    but_not(
                        pick(1, both([Ice, Rezzed]), [Zone::Installed(Corp)], Do::Derez),
                        Which::Cause,
                    ),
                    [Effect::Change(Duration::Run, more(Strength, 3).cause())],
                )],
            )
            .once_per_turn(),
    ]
}

fn jinteki() -> Vec<CardDef> {
    let trash_to_end = || corp_may([pay(TrashFromHand(1), [EndRun])]);
    let again = |cost| vec![pay(cost, [EncounterAgain])];
    vec![
        card("see_how_they_run").when(
            [Scored(This)],
            [
                tag(1),
                Effect::Psi {
                    differ: vec![core_damage(1)],
                    same: vec![net_damage(1)],
                },
            ],
        ),
        card("sisyphus_protocol")
            .may_when(
                [RezzedIcePassed(vec![CodeGate, Sentry])],
                [one_of(Corp, [again(Credits(1)), again(TrashFromHand(1))])],
            )
            .first_each_turn(),
        card("charlotte_cacador")
            .always(Constant::Advanceable)
            .may_when(
                [TurnBegan],
                [pay(Cost::Counters(Advancement, 1), [gain(4), draw(1)])],
            )
            .anytime([Cost::Counters(Advancement, 1), TrashThis], [gain(3)]),
        card("cohort_guidance_program").may_when(
            [TurnBegan],
            [one_of(
                Corp,
                [
                    vec![pay(TrashFromHand(1), [gain(2), draw(1)])],
                    vec![and_then(
                        pick(1, Filter::Any, [Zone::FacedownArchives], Do::TurnUp),
                        [advance_one(Filter::Any)],
                    )],
                ],
            )],
        ),
        card("boto")
            .always(more(Strength, 2).only_if(Threat(4)))
            .subroutine([net_damage(2)])
            .subroutine([trash_to_end()])
            .subroutine([trash_to_end()]),
        card("cloud_eater")
            .when(
                [EncounterEnded],
                [when_true(
                    this_turn(Deed::RezzedThis),
                    [unless(
                        [TakeTags(2), Suffer(Net, 3)],
                        [trash_from_rig(Filter::Any)],
                    )],
                )],
            )
            .subroutine([trash_from_rig(Filter::Any)])
            .subroutine([tag(2)])
            .subroutine([net_damage(3)]),
        card("tributary")
            .may_when([RunBegan(Servers::Any)], [MoveToOutermost])
            .first_each_turn()
            .subroutine([
                corp_may([draw(1)]),
                Effect::Install(Install {
                    price: Price::Free,
                    optional: true,
                    to: Where::AnotherServer,
                    ..install([Zone::Hand], Ice)
                }),
            ])
            .subroutine([Effect::Change(Duration::Run, more(Strength, 2).every(Ice))]),
        card("bring_them_home")
            .always(PlayOnlyIf(last_turn(Deed::Robbed)))
            .on_play([
                RevealAtRandom(Runner, 2, Do::PutOnTop),
                threat(
                    3,
                    [corp_may([pay(
                        Credits(2),
                        [RevealAtRandom(Runner, 1, Do::ShuffleIntoDeck)],
                    )])],
                ),
            ]),
    ]
}

fn nbn() -> Vec<CardDef> {
    let advance_here = |counters: u32| {
        pick(
            1,
            Filter::Any,
            [Zone::RootHere, Zone::IceHere],
            Do::Place(Advancement, counters.into()),
        )
    };
    vec![
        card("kingmaking").when(
            [Scored(This)],
            [
                one_of(
                    Corp,
                    [vec![draw(3)], vec![draw(2)], vec![draw(1)], Vec::new()],
                ),
                pick_up_to(
                    1,
                    both([Filter::Agenda, PointsAtMost(1)]),
                    [Zone::Hand],
                    Do::Claim,
                ),
            ],
        ),
        card("stoke_the_embers")
            .when([Scored(This)], [gain(3), advance_one(Filter::Any)])
            .may_when(
                [InstalledFromElsewhere],
                [
                    Effect::Reveal(Which::This),
                    gain(2),
                    advance_one(Filter::Any),
                ],
            ),
        card("janaina_jk_dumont_kindelan")
            .when([TurnBegan], [place(Credit, 3)])
            .action_costing(
                AddThisToHand,
                [
                    TakeCredits(u32::MAX),
                    may_install([Zone::Hand], Filter::Any),
                ],
            ),
        card("capacitor")
            .always(more(Strength, 2).only_if(Tagged))
            .subroutine([gain(Each(1, Count::Tags))])
            .subroutine([EndRun]),
        card("piranhas")
            .always(RezAlsoCosts(vec![TakeBadPublicity(1), Cost::RemoveTags(1)]))
            .subroutine([corp_may([draw(1)])])
            .subroutine([net_damage(1)])
            .subroutine([when_true(MoreInHqThanGrip, [EndRun])]),
        card("seraph")
            .when(
                [Encountered],
                [unless(
                    [Suffer(Net, 2), TakeTags(1)],
                    [LoseCredits(Runner, 3.into())],
                )],
            )
            .subroutine([LoseCredits(Runner, 3.into())])
            .subroutine([net_damage(2)])
            .subroutine([tag(1)]),
        card("sudden_commandment").on_play([
            draw(2),
            MayPlay(Zone::Hand, both([Operation, not(Is(Subtype::Terminal))])),
            threat(
                3,
                [when_true(
                    FirstPlayed(Is(Subtype::Mandate)),
                    [corp_may([pay(Credits(3), [GainClicks(1)])])],
                )],
            ),
        ]),
        card("the_holo_man")
            .may_when([TurnBegan], [MoveToAnotherRoot])
            .action_costing(
                Credits(4),
                [Effect::If {
                    condition: this_turn(Deed::InstalledFromHq),
                    then: vec![advance_here(2)],
                    otherwise: vec![advance_here(3)],
                }],
            )
            .once_per_turn(),
    ]
}

fn weyland() -> Vec<CardDef> {
    let recover = || pick(1, Filter::Any, [Zone::Discard], Do::AddToHand);
    let advance_two = || {
        pick_up_to(
            2,
            Advanceable,
            [Zone::Installed(Corp)],
            Do::Place(Advancement, 1.into()),
        )
    };
    let disinfect = || {
        pick(
            1,
            With(Virus),
            [Zone::Installed(Runner), Zone::Installed(Corp)],
            Do::Uncount(Virus, u32::MAX),
        )
    };
    let breakers = either([
        Is(Subtype::Decoder),
        Is(Subtype::Fracter),
        Is(Subtype::Killer),
    ]);
    vec![
        card("nuvem_sa_law_of_the_land")
            .when(
                [Finished(either([Operation, Is(Subtype::Expendable)]))],
                [LookAtTop {
                    deck: Corp,
                    cards: 1.into(),
                    then: vec![pick_up_to(1, Filter::Any, [Zone::LookedAt], Do::Trash)],
                }],
            )
            .when([TrashedFromRd], [when_true(TurnOf(Corp), [gain(2)])])
            .first_each_turn(),
        card("eminent_domain")
            .action_costing(
                [Credits(1), RevealAndTrashThis],
                [Effect::Install(Install {
                    price: Price::Less(5),
                    then: vec![RezIt],
                    ..install([Zone::Hand], Filter::Any)
                })],
            )
            .while_in_hand()
            .may_when(
                [Scored(This)],
                [Effect::Install(Install {
                    price: Price::Free,
                    optional: true,
                    then: vec![Rez(Which::It)],
                    ..install([Zone::Deck], Filter::Any)
                })],
            ),
        card("the_basalt_spire")
            .may_when([Stolen(This)], [recover()])
            .when([Scored(This)], [place(Agenda, 2)])
            .anytime([Cost::Counters(Agenda, 1), TrashTopOfDeck], [recover()])
            .once_per_turn(),
        card("hearts_and_minds").when(
            [TurnBegan],
            [
                and_then(
                    pick_up_to(1, With(Advancement), [Zone::Installed(Corp)], Do::Choose),
                    [but_not(
                        pick(
                            1,
                            Advanceable,
                            [Zone::Installed(Corp)],
                            Do::MoveCounter(Advancement, Which::It),
                        ),
                        Which::It,
                    )],
                ),
                when_true(
                    NoIceHere,
                    [pick_up_to(
                        1,
                        Advanceable,
                        [Zone::Installed(Corp)],
                        Do::Place(Advancement, 1.into()),
                    )],
                ),
            ],
        ),
        card("descent")
            .action_costing(
                [Credits(1), RevealAndTrashThis],
                [
                    draw(1),
                    revealing(pick_up_to(
                        2,
                        Filter::Agenda,
                        [Zone::Hand, Zone::Discard],
                        Do::ShuffleIntoDeck,
                    )),
                ],
            )
            .while_in_hand()
            .may_when([TurnBegan], [AddToHand(Which::This)])
            .subroutine([EndRun]),
        card("hammer")
            .always(BreaksLimited(Subtype::Killer))
            .subroutine([tag(1)])
            .subroutine([trash_from_rig(either([Resource, Hardware]))])
            .subroutine([trash_from_rig(both([Program, not(breakers)]))]),
        card("logjam")
            .always(Constant::Advanceable)
            .always(more(Strength, Each(1, Count::Counters(Advancement))))
            .when(
                [Trigger::Rezzed],
                [Effect::Place(
                    Advancement,
                    Plus(1, Count::TypesInArchives),
                    Which::This,
                )],
            )
            .subroutine([gain(2), EndRun])
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("business_as_usual").on_play([Effect::If {
            condition: Threat(3),
            then: vec![advance_two(), disinfect()],
            otherwise: vec![one_of(Corp, [vec![advance_two()], vec![disinfect()]])],
        }]),
        card("isaac_liberdade")
            .always(more(Strength, 2).here(both([Ice, With(Advancement)])))
            .may_when(
                [Moved],
                [pick(
                    1,
                    both([Ice, not(With(Advancement))]),
                    [Zone::IceHere],
                    Do::Place(Advancement, 1.into()),
                )],
            )
            .may_when([DiscardPhaseEnded], [MoveToAnotherRoot]),
    ]
}

fn neutral_corp() -> Vec<CardDef> {
    vec![card("the_powers_that_be").when(
        [Scored(Any)],
        [may_install_free([Zone::Hand, Zone::Discard], Filter::Any)],
    )]
}
