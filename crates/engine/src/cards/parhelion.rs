//! The cards of Parhelion, a faction at a time.

use super::card;
use super::words::{
    BAD_PUBLICITY, all_different, and_then, both, break_up_to, but_not, charge, core_damage,
    corp_may, draw, either, gain, install, last_turn, less, may_install, meat_damage, more,
    net_damage, not, one_of, pay, pick, pick_as_many, pick_up_to, place, plan, run, strengthen,
    tag, this_run, this_turn, trash_from_rig, unless, when_true,
};
use crate::CardDef;
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, FromHere, This};
use crate::ability::Amount::{AtMost, Each};
use crate::ability::Condition::{
    BrokeThisEncounter, HoldsCard, OtherInstalled, RunOnMark, RunnerOutOfClicks, Tagged,
    TagsAtLeast,
};
use crate::ability::Constant::{
    AgendasFromEachFaction, HostIsBlank, InstallOnlyIf, OnlyIn, PlayAlsoCosts, PlayOnlyIf,
    RemovedAfterPlay, RemovedWhenUninstalled, RevealedInRd, RezAlsoCosts, Singletons,
    SoftensEncounters, TalliesSubroutines,
};
use crate::ability::Cost::{
    Clicks, Credits, DerezOther, Suffer, TrashAnother, TrashFromHand, TrashThis, TurnHostedDown,
};
use crate::ability::Counter::{Advancement, BadPublicity, Credit, Power};
use crate::ability::Effect::{
    AccessMore, AddToScoreArea, As, Break, ChooseServer, ClicksNextTurn, Dig, EndRun, Forbid,
    IdentifyMark, LimitBreaks, LoseClicks, LoseCredits, RemoveCounters, RemoveThis, ResolveOn,
    RevealGrip, Sabotage, Search, Shuffle, TakeLookedAt, TrashToResolve, TurnHostedUp, Win,
};
use crate::ability::Filter::{
    Advanceable, Agenda, Called, Hardware, Ice, Is, Operation, Program, Resource, Rezzed,
};
use crate::ability::Forbidden::BreakingPrinted;
use crate::ability::Stat::{MaximumHandSize, PointsToWin, Requirement, Strength};
use crate::ability::Trigger::{
    AccessedAnywhere, AccessedWhileInstalled, Breached, Emptied, Encountered, FullyBroke,
    HostFirstBroken, IceEncounteredHere, Installed, Rezzed as WasRezzed, RezzedDuringRunHere,
    RunEnded, RunSucceeded, RunnerTrashedAnyInstalled, Scored, ScoredUntouched, ServerApproached,
    Stolen, TrashedHere, TurnBegan,
};
use crate::ability::{
    Alternative, Condition, Cost, Count, Do, Duration, Effect, Filter, Install, Price, Stat, Which,
    Zone,
};
use crate::{DamageKind, Deed, RunPlan, ServerId, Servers, Subtype, WinReason};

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

fn anarch() -> Vec<CardDef> {
    vec![
        card("abaasy")
            .may_when([FullyBroke(None)], [pay(TrashFromHand(1), [draw(1)])])
            .first_each_turn()
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .encounter(Credits(2), [strengthen(2)]),
        card("finality")
            .always(PlayAlsoCosts(Suffer(DamageKind::Core, 1)))
            .on_play([run(Servers::Rd, [AccessMore(3.into())])]),
        card("hush").always(HostIsBlank).action([pick(
            1,
            Ice,
            [Zone::Installed(Corp)],
            Do::Attach(Which::This),
        )]),
        card("katorga_breakout").on_play([run(
            Servers::Any,
            [pick(1, Filter::Any, [Zone::Discard], Do::AddToHand)],
        )]),
        card("nga")
            .when([Installed], [place(Power, 3)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .may_when(
                [RunSucceeded(Servers::Any)],
                [pay(Cost::Counters(Power, 1), [Sabotage(1)])],
            )
            .first_each_turn(),
        card("num").interface(Credits(2), [break_up_to(1, Sentry)]),
        card("raindrops_cut_stone")
            .always(TalliesSubroutines)
            .on_play([Effect::Run(RunPlan {
                afterwards: vec![draw(Each(1, Count::Counters(Power))), gain(3)],
                ..plan(Servers::Any)
            })]),
        card("time_bomb")
            .always(InstallOnlyIf(this_turn(Deed::RanSuccessfully(
                Servers::Central,
            ))))
            .when([Installed], [place(Power, 1)])
            .when(
                [TurnBegan],
                [Effect::If {
                    condition: Condition::Counters(Power, 3),
                    then: vec![Effect::Trash(Which::This), Sabotage(3)],
                    otherwise: vec![place(Power, 1)],
                }],
            ),
        card("tsakhia_bankhar_gantulga")
            .when(
                [TurnBegan],
                [ChooseServer {
                    optional: true,
                    guarded: false,
                }],
            )
            .always(SoftensEncounters(vec![net_damage(1)])),
    ]
}

fn criminal() -> Vec<CardDef> {
    let wanted = either([Is(Subtype::Virus), Is(Subtype::Weapon)]);
    let access_for = |counters| {
        vec![pay(
            Cost::Counters(Power, counters),
            [AccessMore(counters.into())],
        )]
    };
    vec![
        card("asmund_pudlat")
            .when(
                [Installed],
                [all_different(pick_up_to(2, wanted, [Zone::Deck], Do::Host))],
            )
            .when(
                [TurnBegan],
                [
                    pick_up_to(1, Filter::Any, [Zone::OnThis], Do::AddToHand),
                    Effect::If {
                        condition: HoldsCard,
                        then: Vec::new(),
                        otherwise: vec![Effect::Trash(Which::This)],
                    },
                ],
            ),
        card("concerto").on_play([
            Dig {
                like: Filter::Any,
                cards: 1,
                then: vec![
                    Effect::Place(Credit, Each(1, Count::CostOfLookedAt), Which::This),
                    TakeLookedAt,
                ],
            },
            run(Servers::Any, []),
        ]),
        card("info_bounty")
            .when([TurnBegan], [IdentifyMark])
            .when(
                [RunEnded(Servers::Mark)],
                [when_true(
                    this_run(Deed::Breached(Servers::LastRun)),
                    [gain(2)],
                )],
            )
            .first_each_turn(),
        card("poison_vial")
            .when([Installed], [place(Power, 3)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .encounter(Cost::Counters(Power, 1), [break_up_to(2, None)])
            .usable_if(BrokeThisEncounter),
        card("reprise")
            .always(PlayOnlyIf(this_turn(Deed::Stole)))
            .on_play([
                pick(1, Filter::Any, [Zone::Installed(Corp)], Do::AddToHand),
                Effect::Run(RunPlan {
                    optional: true,
                    ..plan(Servers::Any)
                }),
            ]),
        card("tremolo")
            .interface(Credits(3), [break_up_to(2, Barrier)])
            .cheaper_by(Each(1, Count::HardwareInRig(Subtype::Cybernetic)))
            .encounter(Credits(2), [strengthen(2)]),
        card("tunnel_vision")
            .when([TurnBegan], [IdentifyMark])
            .interface(Credits(2), [break_up_to(2, None)])
            .usable_if(RunOnMark)
            .encounter(Credits(2), [strengthen(2)]),
        card("wake_implant_v2a_jrj")
            .when([Installed], [meat_damage(1)])
            .when([RunSucceeded(Servers::Hq)], [place(Power, 1)])
            .may_when(
                [Breached(ServerId::Rd)],
                [one_of(
                    Runner,
                    [access_for(1), access_for(2), access_for(3)],
                )],
            ),
        card("zenit_chip_jz_2mj")
            .when([Installed], [core_damage(1)])
            .when([RunSucceeded(Servers::Central)], [draw(1)])
            .first_each_turn(),
    ]
}

fn shaper() -> Vec<CardDef> {
    let traded_for = |like: fn() -> Filter| Alternative {
        only_if: Some(OtherInstalled(Runner, like())),
        effects: vec![
            but_not(
                pick(1, like(), [Zone::Installed(Runner)], Do::Trash),
                Which::This,
            ),
            Effect::Install(Install {
                price: Price::Less(3),
                optional: true,
                ..install([Zone::Deck], like())
            }),
        ],
    };
    vec![
        card("basilar_synthgland_2kvj")
            .when([Installed], [core_damage(2)])
            .always(more(Stat::Clicks, 1)),
        card("dr_nuka_vrolyck")
            .when([Installed], [place(Power, 2)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .action_costing(Cost::Counters(Power, 1), [draw(3)]),
        card("flux_capacitor").when([HostFirstBroken], [charge()]),
        card("hippocampic_mechanocytes")
            .when([Installed], [place(Power, 2), meat_damage(1)])
            .always(more(MaximumHandSize, Each(1, Count::Counters(Power)))),
        card("k2cp_turbine")
            .always(more(Strength, 2).every(both([Is(Subtype::Icebreaker), not(Is(Subtype::Ai))]))),
        card("nanuq")
            .always(RemovedWhenUninstalled)
            .when([Scored(Any), Stolen(Any)], [RemoveThis])
            .interface(Credits(2), [break_up_to(2, None)])
            .encounter(Credits(1), [strengthen(1)]),
        card("orca")
            .when([FullyBroke(None)], [charge()])
            .first_each_turn()
            .interface(Credits(2), [break_up_to(usize::MAX, Sentry)])
            .encounter(Credits(2), [strengthen(3)]),
        card("spark_of_inspiration").on_play([
            Dig {
                like: Program,
                cards: 1,
                then: vec![Effect::Install(Install {
                    price: Price::Less(10),
                    optional: true,
                    ..install([Zone::LookedAt], Program)
                })],
            },
            Shuffle,
        ]),
        card("world_tree")
            .may_when(
                [RunSucceeded(Servers::Any)],
                [Effect::OneOf {
                    by: Runner,
                    times: 1.into(),
                    options: vec![
                        traded_for(|| Program),
                        traded_for(|| Hardware),
                        traded_for(|| Resource),
                    ],
                }],
            )
            .first_each_turn(),
    ]
}

fn neutral_runner() -> Vec<CardDef> {
    vec![
        card("matryoshka")
            .when([TurnBegan], [TurnHostedUp])
            .action([pick(1, Called("matryoshka"), [Zone::Hand], Do::Host)])
            .interface(
                TurnHostedDown,
                [Break {
                    up_to: usize::MAX,
                    kind: None,
                    each: 1,
                }],
            )
            .encounter(Credits(1), [strengthen(1)]),
        card("nova_initiumia_catalyst_impetus").always(Singletons),
    ]
}

fn haas_bioroid() -> Vec<CardDef> {
    vec![
        card("bloop")
            .always(RezAlsoCosts(vec![DerezOther(Subtype::Harmonic)]))
            .subroutine([core_damage(1)])
            .subroutine([trash_from_rig(Program)])
            .subroutine([trash_from_rig(Program)]),
        card("distributed_tracing")
            .always(PlayAlsoCosts(Clicks(1)))
            .always(PlayOnlyIf(last_turn(Deed::Stole)))
            .on_play([tag(1)]),
        card("djupstad_grid").when([Scored(FromHere)], [core_damage(1)]),
        card("hypoxia")
            .always(PlayOnlyIf(Tagged))
            .always(RemovedAfterPlay)
            .on_play([core_damage(1), ClicksNextTurn(Runner, -1)]),
        card("mr_hendrik").may_when(
            [AccessedWhileInstalled],
            [pay(
                Credits(2),
                [Effect::If {
                    condition: RunnerOutOfClicks,
                    then: vec![core_damage(1)],
                    otherwise: vec![one_of(
                        Runner,
                        [
                            vec![As(Runner, vec![LoseClicks(u32::MAX)])],
                            vec![core_damage(1)],
                        ],
                    )],
                }],
            )],
        ),
        card("nightmare_archive").always(RevealedInRd).when(
            [AccessedAnywhere],
            [one_of(
                Runner,
                [
                    vec![As(Runner, vec![AddToScoreArea(-1)])],
                    vec![core_damage(1), RemoveThis],
                ],
            )],
        ),
        card("ontological_dependence").always(less(Requirement, Each(1, Count::CoreDamage))),
        card("pulse")
            .when([RezzedDuringRunHere], [As(Runner, vec![LoseClicks(1)])])
            .subroutine([LoseCredits(
                Runner,
                Each(1, Count::RezzedIce(Subtype::Harmonic)),
            )])
            .subroutine([unless(Clicks(1), [EndRun])]),
        card("thule_subsea_safety_below").when(
            [Stolen(Any)],
            [one_of(
                Runner,
                [
                    vec![As(Runner, vec![pay([Clicks(1), Credits(2)], [])])],
                    vec![core_damage(1)],
                ],
            )],
        ),
    ]
}

fn jinteki() -> Vec<CardDef> {
    vec![
        card("dr_vientiane_keeling")
            .when([WasRezzed, TurnBegan], [place(Power, 1)])
            .always(less(MaximumHandSize, Each(1, Count::Counters(Power))).opponent()),
        card("hafrun")
            .may_when(
                [RezzedDuringRunHere],
                [pay(
                    TrashFromHand(1),
                    [pick(
                        1,
                        Filter::Any,
                        [Zone::Installed(Runner)],
                        Do::CannotBreak,
                    )],
                )],
            )
            .subroutine([EndRun]),
        card("hybrid_release").when(
            [Scored(This)],
            [may_install([Zone::FacedownArchives], Filter::Any)],
        ),
        card("issuaq_adaptics_sustaining_diversity")
            .when([ScoredUntouched], [place(Power, 1)])
            .always(less(PointsToWin, Each(1, Count::Counters(Power)))),
        card("nanisivik_grid").may_when(
            [ServerApproached],
            [and_then(
                pick(1, Ice, [Zone::FacedownArchives], Do::TurnUp),
                [ResolveOn {
                    which: Which::It,
                    optional: false,
                }],
            )],
        ),
        card("reaper_function").may_when([TurnBegan], [pay(TrashThis, [net_damage(2)])]),
        card("simulation_reset").always(RemovedAfterPlay).on_play([
            pick_up_to(5, Filter::Any, [Zone::Hand], Do::Trash),
            pick_as_many(Filter::Any, [Zone::Discard], Do::ShuffleIntoDeck),
            draw(Each(1, Count::JustPicked)),
        ]),
        card("vampyronassa")
            .subroutine([LoseCredits(Runner, 2.into())])
            .subroutine([gain(2)])
            .subroutine([net_damage(2)])
            .subroutine([one_of(Corp, [vec![draw(2)], vec![draw(1)], Vec::new()])]),
    ]
}

fn nbn() -> Vec<CardDef> {
    let let_them_have = || As(Runner, vec![gain(2)]);
    let advance = || {
        pick(
            1,
            Advanceable,
            [Zone::Installed(Corp)],
            Do::Place(Advancement, 1.into()),
        )
    };
    vec![
        card("freedom_of_information").always(less(Requirement, Each(1, Count::Tags))),
        card("gaslight").may_when([TurnBegan], [pay(TrashThis, [Search(Operation)])]),
        card("klevetnik")
            .may_when(
                [RezzedDuringRunHere],
                [and_then(
                    pick(1, Resource, [Zone::Installed(Runner)], Do::Blank),
                    [let_them_have()],
                )],
            )
            .subroutine([EndRun]),
        card("nonequivalent_exchange").on_play([gain(5), corp_may([gain(2), let_them_have()])]),
        card("post_truth_dividend").may_when([Scored(This)], [draw(1)]),
        card("shipment_from_vladisibirsk")
            .always(PlayOnlyIf(TagsAtLeast(2)))
            .on_play([advance(), advance(), advance(), advance()]),
        card("unsmiling_tsarevna")
            .may_when([RezzedDuringRunHere], [let_them_have(), LimitBreaks])
            .subroutine([tag(1)])
            .subroutine([net_damage(2)])
            .subroutine([corp_may([draw(2)])]),
        card("vera_ivanovna_shuyskaya").may_when(
            [Scored(Any), Stolen(Any)],
            [RevealGrip, pick(1, Filter::Any, [Zone::Grip], Do::Trash)],
        ),
    ]
}

fn weyland() -> Vec<CardDef> {
    vec![
        card("anvil")
            .may_when(
                [Encountered],
                [pay(
                    TrashAnother,
                    [Forbid(Duration::Encounter, BreakingPrinted)],
                )],
            )
            .subroutine([gain(1), LoseCredits(Runner, 1.into())])
            .subroutine([As(
                Runner,
                vec![pick(1, Filter::Any, [Zone::Installed(Runner)], Do::Trash)],
            )]),
        card("end_of_the_line")
            .always(PlayAlsoCosts(Cost::RemoveTags(1)))
            .on_play([meat_damage(4)]),
        card("hostile_architecture")
            .when([RunnerTrashedAnyInstalled], [meat_damage(2)])
            .first_each_turn(),
        card("kimberlite_field").may_when(
            [Scored(This)],
            [and_then(
                pick(
                    1,
                    both([Rezzed, not(Agenda)]),
                    [Zone::Installed(Corp)],
                    Do::Trash,
                ),
                [pick(1, Filter::Any, [Zone::RigWithinTrashed], Do::Trash)],
            )],
        ),
        card("regulatory_capture").always(less(Requirement, AtMost(4, Count::BadPublicity))),
        card("superdeep_borehole")
            .when([WasRezzed], [place(BadPublicity, 6)])
            .when([Emptied], [Win(WinReason::BoreholeEmptied)])
            .when(
                [TurnBegan],
                [RemoveCounters(BadPublicity, 1), BAD_PUBLICITY],
            ),
        card("yakov_erikovich_avdakov").when([TrashedHere], [gain(2)]),
        card("zato_city_grid")
            .always(OnlyIn(Servers::Remote))
            .when([IceEncounteredHere], [TrashToResolve]),
    ]
}

fn neutral_corp() -> Vec<CardDef> {
    vec![
        card("ampere_cybernetics_for_anyone")
            .always(Singletons)
            .always(AgendasFromEachFaction(2)),
    ]
}
