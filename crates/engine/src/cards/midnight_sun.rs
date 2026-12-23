//! The cards of Midnight Sun, a faction at a time.

use super::card;
use super::words::{
    and_then, both, break_up_to, but_not, charge, core_damage, corp_may, draw, either, gain,
    install, less, meat_damage, more, net_damage, not, one_of, pay, pick, pick_up_to, place, plan,
    ran_every_central, revealing, run, runner_may, strengthen, tag, trash_from_rig, when_true,
};
use crate::CardDef;
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, This};
use crate::ability::Amount::{Each, Plus};
use crate::ability::Condition::{
    ArchivesUntouched, CorpCreditsAtLeast, Protects, RunOn, RunOnMark, Tagged, ThisIs, TurnOf,
};
use crate::ability::Constant::{
    ChosenUnbreakable, PaysFor, PlayAlsoCosts, PlayOnlyIf, Recurring, RemovedAfterPlay,
    RevealedInRd, ScoringAlsoCosts, SubroutineForEach,
};
use crate::ability::Cost::{Clicks, Credits, Suffer, TrashAnother, TrashFromHand, TrashThis};
use crate::ability::Counter::{Advancement, Power};
use crate::ability::Effect::{
    AccessMore, AddToScoreArea, AfterRun, Breach, Bypass, CannotRez, CannotScore, EndRun, Forbid,
    GainClicks, GiveTags, IdentifyMark, InsteadOfBreach, LoseCredits, MayScore, Purge,
    RemoveCounters, RemoveTags, Repeat, RezIt, Sabotage, Search, SetAside, SkipDiscard, TrashRoot,
};
use crate::ability::Filter::{
    Advanceable, Agenda, Asset, Event, Hardware, Ice, Is, Program, Resource, Rezzed, Upgrade, With,
};
use crate::ability::Forbidden::PayingIce;
use crate::ability::Purpose::DuringRuns;
use crate::ability::Stat::{MaximumHandSize, Memory, PlayCost, Requirement, RezCost, Strength};
use crate::ability::Trigger::{
    AccessedAnywhere, AccessedWhileInstalled, AnyIceEncountered, AnyRezzed, Breached,
    CoreDamageSuffered, CorpTrashedRezzed, Encountered, InDiscard, Installed, Reached,
    Rezzed as WasRezzed, RezzedDuringRunHere, RunBegan, RunSucceeded, Scored, SpentFromInstalled,
    Stolen, TrashedUnplayed, TurnBegan, YouInstalled,
};
use crate::ability::{
    Alternative, Condition, Constant, Cost, Count, Do, Duration, Effect, Filter, Install, Price,
    Where, Which, Zone,
};
use crate::{DamageKind, RunPlan, ServerId, Servers, Subtype};

pub(super) fn cards() -> Vec<CardDef> {
    [
        anarch(),
        criminal(),
        shaper(),
        haas_bioroid(),
        jinteki(),
        nbn(),
        weyland(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Suffering core damage to do something.
const CORE_DAMAGE: Cost = Suffer(DamageKind::Core, 1);

/// The Corp places advancement counters on an installed card.
fn advance(counters: u32, like: Filter) -> Effect {
    pick(
        1,
        like,
        [Zone::Installed(Corp)],
        Do::Place(Advancement, counters.into()),
    )
}

/// Charge an installed card, if any can be. Unlike [`charge`], this is not
/// optional.
fn must_charge() -> Effect {
    pick(
        1,
        With(Power),
        [Zone::Installed(Runner)],
        Do::Place(Power, 1.into()),
    )
}

/// A subroutine that ends the run for each power counter on this ice.
fn end_run_for_each_counter(first: bool) -> Constant {
    SubroutineForEach {
        each: Count::Counters(Power),
        first,
        effects: vec![EndRun],
    }
}

fn anarch() -> Vec<CardDef> {
    let access_for = |counters| {
        vec![pay(
            Cost::Counters(Power, counters),
            [AccessMore(counters.into())],
        )]
    };
    vec![
        card("avgustina_ivanovskaya")
            .when(
                [YouInstalled(both([Is(Subtype::Virus), Program]))],
                [Sabotage(1)],
            )
            .first_each_turn(),
        card("begemot")
            .when([Installed], [core_damage(1)])
            .always(more(Strength, Each(1, Count::CoreDamage)))
            .interface(Credits(1), [break_up_to(usize::MAX, Barrier)]),
        card("chastushka").on_play([run(Servers::Hq, [InsteadOfBreach, Sabotage(4)])]),
        card("esa_afontov_eco_insurrectionist")
            .may_when([CoreDamageSuffered], [draw(1), Sabotage(2)])
            .first_each_turn(),
        card("ghosttongue")
            .when([Installed], [core_damage(1)])
            .always(less(PlayCost, 1).every(Event)),
        card("light_the_fire").action_costing(
            [Clicks(1), TrashThis, CORE_DAMAGE],
            [Effect::Run(RunPlan {
                blanks_root: true,
                if_successful: vec![TrashRoot],
                ..plan(Servers::Remote)
            })],
        ),
        card("marrow")
            .always(more(Memory, 1))
            .always(more(MaximumHandSize, 3))
            .when([Installed], [core_damage(1)])
            .when([Scored(Any)], [Sabotage(1)]),
        card("running_hot")
            .always(PlayAlsoCosts(CORE_DAMAGE))
            .on_play([GainClicks(3)]),
        card("steelskin_scarring")
            .on_play([draw(3)])
            .may_when([InDiscard(Box::new(TrashedUnplayed))], [draw(2)]),
        card("the_twinning")
            .when([SpentFromInstalled(Filter::Any)], [place(Power, 1)])
            .first_each_turn()
            .may_when(
                [Breached(ServerId::Hq), Breached(ServerId::Rd)],
                [one_of(Runner, [access_for(1), access_for(2)])],
            ),
    ]
}

fn criminal() -> Vec<CardDef> {
    vec![
        card("backstitching")
            .when([TurnBegan], [IdentifyMark])
            .when(
                [AnyIceEncountered],
                [when_true(
                    RunOnMark,
                    [runner_may([pay(TrashThis, [Bypass])])],
                )],
            ),
        card("carpe_diem").on_play([
            IdentifyMark,
            gain(4),
            Effect::Run(RunPlan {
                optional: true,
                ..plan(Servers::Mark)
            }),
        ]),
        card("cats_cradle")
            .always(more(RezCost, 1).every(both([Ice, Is(Subtype::CodeGate)])))
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .encounter(Credits(1), [strengthen(1)]),
        card("cezve")
            .always(Recurring(2))
            .always(PaysFor(DuringRuns(Servers::Central))),
        card("no_free_lunch")
            .anytime(TrashThis, [gain(3)])
            .anytime(TrashThis, [RemoveTags(1)])
            .usable_if(Tagged),
        card("nyusha_sable_sintashta_symphonic_prodigy")
            .when([TurnBegan], [IdentifyMark])
            .when([RunSucceeded(Servers::Mark)], [GainClicks(1)])
            .first_each_turn(),
        card("pan_weave")
            .when([Installed], [meat_damage(1)])
            .when(
                [RunSucceeded(Servers::Hq)],
                [
                    LoseCredits(Corp, 1.into()),
                    gain(Each(1, Count::CreditsJustLost)),
                ],
            )
            .first_each_turn(),
        card("pinhole_threading").on_play([run(
            Servers::Any,
            [
                InsteadOfBreach,
                pick(
                    1,
                    Filter::Any,
                    [Zone::OtherRoots],
                    Do::Access {
                        spares_agendas: true,
                    },
                ),
            ],
        )]),
        card("revolver")
            .when([Installed], [place(Power, 6)])
            .interface(TrashThis, [break_up_to(1, Sentry)])
            .interface(Cost::Counters(Power, 1), [break_up_to(1, Sentry)])
            .encounter(Credits(2), [strengthen(3)]),
        card("virtuoso")
            .always(more(Memory, 1))
            .when([TurnBegan], [IdentifyMark])
            .when(
                [RunSucceeded(Servers::Mark)],
                [Effect::If {
                    condition: RunOn(ServerId::Hq),
                    then: vec![AccessMore(1.into())],
                    otherwise: vec![AfterRun(vec![Breach(ServerId::Hq)])],
                }],
            )
            .first_each_turn(),
    ]
}

fn shaper() -> Vec<CardDef> {
    let access_one = || {
        pick(
            1,
            Filter::Any,
            [Zone::LookedAt],
            Do::Access {
                spares_agendas: false,
            },
        )
    };
    let alternative = |effects| Alternative {
        only_if: None,
        effects,
    };
    vec![
        card("captain_padma_isbister_intrepid_explorer")
            .when([RunBegan(Servers::Rd)], [charge()])
            .first_each_turn(),
        card("daeg_first_net_cat").when([Scored(Any), Stolen(Any)], [charge()]),
        card("deep_dive")
            .always(PlayOnlyIf(ran_every_central()))
            .on_play([SetAside {
                deck: Corp,
                cards: 8.into(),
                then: vec![access_one(), runner_may([pay(Clicks(1), [access_one()])])],
            }]),
        card("endurance")
            .always(more(Memory, 2))
            .when([Installed], [place(Power, 3)])
            .when([RunSucceeded(Servers::Any)], [place(Power, 1)])
            .first_each_turn()
            .encounter(Cost::Counters(Power, 2), [break_up_to(2, None)]),
        card("environmental_testing")
            .when(
                [YouInstalled(either([Program, Hardware]))],
                [place(Power, 1)],
            )
            .when([Reached(Power, 4)], [Effect::Trash(Which::This), gain(9)]),
        card("hyperbaric")
            .when([Installed], [place(Power, 1)])
            .always(more(Strength, Each(1, Count::Counters(Power))))
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .anytime(Credits(2), [place(Power, 1)]),
        card("into_the_depths").on_play([run(
            Servers::Any,
            [Effect::OneOf {
                by: Runner,
                times: Each(1, Count::IcePassed),
                options: vec![
                    alternative(vec![gain(4)]),
                    alternative(vec![Effect::Install(Install {
                        optional: true,
                        ..install([Zone::Deck], Program)
                    })]),
                    alternative(vec![must_charge()]),
                ],
            }],
        )]),
        card("propeller")
            .when([Installed], [place(Power, 4)])
            .interface(Credits(1), [break_up_to(1, Barrier)])
            .encounter(Cost::Counters(Power, 1), [strengthen(2)]),
        card("rigging_up").on_play([Effect::Install(Install {
            price: Price::Less(3),
            then: vec![Effect::IfIt(
                With(Power),
                vec![runner_may([Effect::Place(Power, 1.into(), Which::It)])],
            )],
            ..install([Zone::Hand], either([Program, Hardware]))
        })]),
        card("stoneship_chart_room")
            .anytime(TrashThis, [draw(2)])
            .anytime(TrashThis, [must_charge()])
            .usable_if(Condition::Installed(Runner, With(Power))),
    ]
}

fn haas_bioroid() -> Vec<CardDef> {
    let rezzed_bioroid = both([Rezzed, Ice, Is(Subtype::Bioroid)]);
    vec![
        card("big_deal")
            .always(RemovedAfterPlay)
            .on_play([and_then(advance(4, Filter::Any), [MayScore(Which::It)])]),
        card("echo")
            .when(
                [AnyRezzed(both([Ice, Is(Subtype::Harmonic)]))],
                [place(Power, 1)],
            )
            .always(end_run_for_each_counter(false)),
        card("elivagar_bifurcation").may_when(
            [Scored(This)],
            [pick(1, Rezzed, [Zone::Installed(Corp)], Do::Derez)],
        ),
        card("hakarl_1_0")
            .may_when(
                [RezzedDuringRunHere],
                [but_not(
                    and_then(
                        pick(1, Rezzed, [Zone::Installed(Corp)], Do::Derez),
                        [Forbid(Duration::Turn, PayingIce(Subtype::Bioroid))],
                    ),
                    Which::This,
                )],
            )
            .encounter(Cost::LoseClicks(1), [break_up_to(1, None)])
            .subroutine([core_damage(1)])
            .subroutine([EndRun]),
        card("midnight_3_arcology").when([Scored(This)], [draw(3), SkipDiscard]),
        card("refuge_campaign").when([TurnBegan], [gain(2)]),
        card("trieste_model_bioroids")
            .when(
                [WasRezzed],
                [pick(
                    1,
                    rezzed_bioroid,
                    [Zone::Installed(Corp)],
                    Do::Remember,
                )],
            )
            .always(ChosenUnbreakable),
        card("wave")
            .may_when([RezzedDuringRunHere], [Search(Ice)])
            .subroutine([gain(Each(1, Count::RezzedIce(Subtype::Harmonic)))]),
    ]
}

fn jinteki() -> Vec<CardDef> {
    vec![
        card("anemone")
            .may_when(
                [RezzedDuringRunHere],
                [pay(TrashFromHand(1), [net_damage(2)])],
            )
            .subroutine([net_damage(1)]),
        card("bathynomus")
            .always(more(Strength, 3).only_if(Protects(Servers::Archives)))
            .subroutine([net_damage(3)]),
        card("bladderwort").when(
            [TurnBegan],
            [
                gain(1),
                Effect::If {
                    condition: CorpCreditsAtLeast(5),
                    then: Vec::new(),
                    otherwise: vec![net_damage(1)],
                },
            ],
        ),
        card("blood_in_the_water").always(more(Requirement, Each(1, Count::CardsInGrip))),
        card("ivik")
            .always(less(RezCost, Each(1, Count::RezzedIce(Subtype::CodeGate))))
            .subroutine([net_damage(2)])
            .subroutine([EndRun]),
        card("mavirus")
            .always(RevealedInRd)
            .when(
                [AccessedAnywhere],
                [
                    corp_may([Purge]),
                    when_true(ThisIs(Rezzed), [net_damage(1)]),
                ],
            )
            .anytime(TrashThis, [Purge]),
        card("mitosis")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([Effect::Install(Install {
                up_to: 2,
                to: Where::NewRemote,
                optional: true,
                then: vec![
                    Effect::Place(Advancement, 2.into(), Which::It),
                    CannotScore(Which::It),
                    CannotRez(Which::It),
                ],
                ..install([Zone::Hand], Filter::Any)
            })]),
        card("moon_pool").anytime(
            Cost::RemoveThis,
            [
                pick_up_to(2, Filter::Any, [Zone::Hand], Do::Trash),
                revealing(and_then(
                    pick_up_to(
                        2,
                        Filter::Any,
                        [Zone::FacedownArchives],
                        Do::ShuffleIntoDeck,
                    ),
                    [Repeat(
                        Each(1, Count::AgendasPicked),
                        vec![pick_up_to(
                            1,
                            Filter::Any,
                            [Zone::Installed(Corp)],
                            Do::Place(Advancement, 1.into()),
                        )],
                    )],
                )),
            ],
        ),
        card("regenesis").when(
            [Scored(This)],
            [when_true(
                ArchivesUntouched,
                [revealing(pick_up_to(
                    1,
                    Agenda,
                    [Zone::FacedownArchives],
                    Do::Claim,
                ))],
            )],
        ),
    ]
}

fn nbn() -> Vec<CardDef> {
    vec![
        card("artificial_cryptocrash").when([Scored(This)], [LoseCredits(Runner, 7.into())]),
        card("backroom_machinations")
            .always(PlayAlsoCosts(Cost::RemoveTags(1)))
            .on_play([AddToScoreArea(1)]),
        card("chekist_scion").always(Constant::Advanceable).when(
            [AccessedWhileInstalled],
            [GiveTags(Plus(1, Count::Counters(Advancement)))],
        ),
        card("drago_ivanov")
            .always(Constant::Advanceable)
            .anytime(Cost::Counters(Advancement, 2), [tag(1)])
            .usable_if(TurnOf(Corp)),
        card("mestnichestvo")
            .always(Constant::Advanceable)
            .may_when(
                [Encountered],
                [pay(
                    Cost::Counters(Advancement, 1),
                    [LoseCredits(Runner, 3.into())],
                )],
            )
            .subroutine([LoseCredits(Runner, 3.into())])
            .subroutine([EndRun]),
        card("pravdivost_consulting_political_solutions")
            .may_when([RunSucceeded(Servers::Any)], [advance(1, Advanceable)])
            .first_each_turn(),
        card("ubiquitous_vig")
            .always(Constant::Advanceable)
            .when([TurnBegan], [gain(Each(1, Count::Counters(Advancement)))]),
        card("vasilisa")
            .may_when([Encountered], [pay(Credits(1), [advance(1, Advanceable)])])
            .subroutine([tag(1)]),
        card("vladisibirsk_city_grid")
            .always(Constant::Advanceable)
            .anytime(
                Cost::Counters(Advancement, 2),
                [but_not(
                    pick(
                        1,
                        Advanceable,
                        [Zone::RootHere],
                        Do::Place(Advancement, 2.into()),
                    ),
                    Which::This,
                )],
            )
            .once_per_turn(),
    ]
}

fn weyland() -> Vec<CardDef> {
    vec![
        card("azef_protocol")
            .always(ScoringAlsoCosts(TrashAnother))
            .when([Scored(This)], [meat_damage(2)]),
        card("envelopment")
            .when([WasRezzed], [place(Power, 4)])
            .when([TurnBegan], [RemoveCounters(Power, 1)])
            .always(end_run_for_each_counter(true))
            .subroutine([Effect::Trash(Which::This)]),
        card("extract").on_play([gain(6), corp_may([pay(TrashAnother, [gain(3)])])]),
        card("maskirovka")
            .subroutine([gain(2)])
            .subroutine([EndRun]),
        card("mutually_assured_destruction")
            .always(PlayAlsoCosts(Clicks(2)))
            .on_play([and_then(
                pick_up_to(usize::MAX, Rezzed, [Zone::Installed(Corp)], Do::Trash),
                [GiveTags(Each(1, Count::JustPicked))],
            )]),
        card("ob_superheavy_logistics_extract_export_excel")
            .may_when(
                [CorpTrashedRezzed(either([Asset, Upgrade, Ice]))],
                [Effect::Install(Install {
                    price: Price::NoCredits,
                    optional: true,
                    then: vec![RezIt],
                    ..install([Zone::DeckJustBelow], not(Agenda))
                })],
            )
            .once_per_turn(),
        card("stavka")
            .may_when(
                [WasRezzed],
                [pay(
                    TrashAnother,
                    [Effect::Change(Duration::Run, more(Strength, 5))],
                )],
            )
            .subroutine([trash_from_rig(Program)])
            .subroutine([trash_from_rig(Program)]),
        card("svyatogor_excavator").may_when([TurnBegan], [pay(TrashAnother, [gain(3)])]),
        card("trust_operation").always(PlayOnlyIf(Tagged)).on_play([
            trash_from_rig(Resource),
            Effect::Install(Install {
                price: Price::Free,
                then: vec![Effect::Rez(Which::It)],
                ..install([Zone::Discard], Filter::Any)
            }),
        ]),
    ]
}
