//! The cards of Downfall, a faction at a time.

use super::card;
use super::words::{
    BAD_PUBLICITY, both, break_up_to, corp_may, draw, either, gain, install, less, more, not,
    one_of, pay, pick, pick_up_to, place, strengthen, trace, trash_from_rig, unless, when_true,
};
use crate::CardDef;
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::This;
use crate::ability::Amount::{Each, Plus};
use crate::ability::Condition::{
    ActionPhaseOf, EncounteredStrengthAtMost, InstalledAtLeast, LeftAloneLastTurn,
    NoneInstalledThisTurn, Protects, SameCredits, SameHandSizes, ThisIs,
};
use crate::ability::Constant::{
    BreaksLimitedWhile, PlayAlsoCosts, RevealedInRd, RezOnlyIf, RunningHereAlsoCosts, ScoreOnlyIf,
    StealingAlsoCosts,
};
use crate::ability::Cost::{Clicks, Credits, TakeTags, TrashProgram, TrashResource};
use crate::ability::Counter::{Advancement, Agenda, Power, Virus};
use crate::ability::Effect::{
    As, Break, EndRun, Forbid, GainClicks, LookAtTop, LoseCredits, RemoveBadPublicity,
    RemoveCounters, Repeat,
};
use crate::ability::Filter::{Hardware, Is, NotInstalledThisTurn, Program, Resource};
use crate::ability::Stat::{InstallCost, MaximumHandSize, Memory, Strength, TrashCost};
use crate::ability::Trigger::{
    AccessedAnywhere, DiscardPhaseEnded, Encountered, FullyBroke, HostEncountered, Installed,
    Passed, Rezzed, RunBegan, RunSucceeded, RunSucceededHere, RunnerTrashed, Scored,
    TrashedByRunner, TurnBegan,
};
use crate::ability::{
    Alternative, Cost, Count, Do, Duration, Effect, Filter, Forbidden, Install, Price, Which, Zone,
};
use crate::{RunCost, Servers, Subtype};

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
        card("az_mccaffrey_mechanical_prodigy").always(
            less(InstallCost, 1)
                .every(for_az())
                .only_if(NoneInstalledThisTurn(for_az())),
        ),
        card("blueberry_diesel").on_play([
            LookAtTop {
                deck: Runner,
                cards: 2,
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
        card("lat_ethical_freelancer")
            .may_when([DiscardPhaseEnded], [when_true(SameHandSizes, [draw(1)])]),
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
    vec![card("public_health_portal").when(
        [TurnBegan],
        [
            LookAtTop {
                deck: Corp,
                cards: 1,
                then: vec![pick(1, Filter::Any, [Zone::LookedAt], Do::Reveal)],
            },
            gain(2),
        ],
    )]
}

fn nbn() -> Vec<CardDef> {
    vec![
        card("congratulations")
            .when([Passed], [gain(1)])
            .subroutine([gain(2), As(Runner, vec![gain(1)])]),
        card("daily_quest")
            .always(RezOnlyIf(ActionPhaseOf(Corp)))
            .when([RunSucceededHere], [As(Runner, vec![gain(2)])])
            .when([TurnBegan], [when_true(LeftAloneLastTurn, [gain(3)])]),
        card("increased_drop_rates").always(RevealedInRd).when(
            [AccessedAnywhere],
            [unless(TakeTags(1), [RemoveBadPublicity(1)])],
        ),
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
        card("csr_campaign").may_when([TurnBegan], [draw(1)]),
        card("vulnerability_audit").always(ScoreOnlyIf(ThisIs(NotInstalledThisTurn))),
    ]
}
