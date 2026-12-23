//! The cards of The Automata Initiative, a faction at a time.

use super::card;
use super::words::{
    RUN_SUCCESSFUL, and_then, both, break_up_to, core_damage, corp_may, draw, either, gain,
    install, last_turn, less, may_install, meat_damage, more, net_damage, not, not_true, one_of,
    pay, pick, pick_up_to, place, plan, run, runner_may, strengthen, tag, this_run, unless,
    when_true,
};
use crate::CardDef;
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, FromHere, This};
use crate::ability::Amount::{AtMost, Each};
use crate::ability::Condition::{
    All, CorpRicher, EncounteredHosts, Encountering, FaceupInArchives, GripAtLeast, HappenedTimes,
    IsStolen, NoIceHere, PickedAny, PrintedUnbrokenBy, RunElsewhere, RunHere, RunOn,
    RunOnHostServer, Running, Tagged, Threat, TurnOf,
};
use crate::ability::Constant::{
    Advanceable, FirstRunNotRemote, FreezesCredits, OnlyIn, PaysFor, PlayAlsoCosts, PlayOnlyIf,
    RemoteLimit, RevealedInRd, RezAlsoCosts, RezOnlyIf, StealingAlsoCosts, TrashingAlsoCosts,
    WorksWhenStolen,
};
use crate::ability::Cost::{
    BottomAtRandom, Clicks, Credits, RevealAndTrashThis, TakeBadPublicity, TakeTags, TrashFromHand,
    TrashThis, TrashTopOfDeck,
};
use crate::ability::Counter::{Advancement, Credit, Power, Virus};
use crate::ability::Effect::{
    AccessMore, AccessOnly, AddToHand, AfterRun, As, BreachInstead, BreakOnHost, Bypass,
    CannotAccess, CannotScore, Derez, EndRun, Forbid, GainClicks, GainSubroutine, IfIt, LookAtTop,
    LoseClicks, LoseCredits, MayPlay, MoveToAnotherRoot, RemoveTags, RezIt, Search, ShuffleThisIn,
    TakeCredits, TrashFromTop,
};
use crate::ability::Filter::{Asset, Ice, Is, Operation, Program, Rezzed, Unrezzed, Upgrade};
use crate::ability::Forbidden::EndingTheRunHere;
use crate::ability::Preventable::{NetDamage, WhenEncountered};
use crate::ability::Purpose::{DuringItsRuns, Installing, Trashing};
use crate::ability::Stat::{Memory, RezCost, Strength};
use crate::ability::Trigger::{
    Accessed, AccessedWhileInstalled, AnyIceBypassed, AnyIceEncountered, AnyRezzed, Breached,
    DiscardPhaseEnded, Emptied, Encountered, FullyBroke, HostDerezzed, HostPassed, HostRezzed,
    InDiscard, Installed, InstalledInRemote, InstalledInRoot, Passed, RezzedDuringRunHere,
    RunBegan, RunSucceededHere, RunnerTrashed, Scored, Stolen, TookSameAction, TrashedUnplayed,
    TrashedWhileAccessing, TurnBegan, YouInstalled, YouPlayed,
};
use crate::ability::{
    Alternative, Change, Cost, Count, Do, Duration, Effect, Filter, Install, Price, Scope, Where,
    Which, Zone,
};
use crate::{Deed, RunPlan, ServerId, Servers, Span, Subtype};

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

/// Place advancement counters on an installed card of the Corp's like this.
fn advance(like: Filter, counters: u32) -> Effect {
    let then = Do::Place(Advancement, counters.into());
    pick(1, like, [Zone::Installed(Corp)], then)
}

fn anarch() -> Vec<CardDef> {
    vec![
        card("audrey_v2")
            .when([TrashedWhileAccessing], [place(Virus, 1)])
            .interface(Cost::Counters(Virus, 1), [break_up_to(2, None)])
            .encounter(TrashFromHand(1), [strengthen(3)]),
        card("banner")
            .interface(Credits(2), [Forbid(Duration::Encounter, EndingTheRunHere)])
            .usable_if(Encountering(Is(Subtype::Barrier))),
        card("eru_ayase_pessoa")
            .action_costing(
                TakeTags(1),
                [run(Servers::Archives, [BreachInstead(ServerId::Rd)])],
            )
            .once_per_turn()
            .when(
                [Breached(ServerId::Rd)],
                [when_true(
                    RunOn(ServerId::Archives),
                    [threat(3, [AccessMore(1.into())])],
                )],
            ),
        card("hannah_wheels_pilintra")
            .action([
                GainClicks(1),
                Effect::Run(RunPlan {
                    afterwards: vec![Effect::If {
                        condition: RUN_SUCCESSFUL,
                        then: Vec::new(),
                        otherwise: vec![tag(1)],
                    }],
                    ..plan(Servers::Remote)
                }),
            ])
            .once_per_turn()
            .action_costing(TrashThis, [GainClicks(2), RemoveTags(1)]),
        card("lago_paranoa_shelter")
            .may_when([InstalledInRoot], [pay(TrashTopOfDeck, [draw(1)])])
            .first_each_turn(),
        card("monkeywrench")
            .always(less(Strength, 2).host())
            .always(Change {
                of: Scope::AroundHost(Ice),
                ..less(Strength, 1)
            }),
        card("solidarity_badge")
            .when([RunnerTrashed], [place(Power, 1)])
            .first_each_turn()
            .may_when(
                [TurnBegan],
                [pay(
                    Cost::Counters(Power, 1),
                    [one_of(Runner, [vec![draw(1)], vec![RemoveTags(1)]])],
                )],
            ),
        card("strike_fund")
            .on_play([gain(4)])
            .may_when([InDiscard(Box::new(TrashedUnplayed))], [gain(2)]),
        card("the_price").on_play([
            TrashFromTop(4),
            Effect::Install(Install {
                price: Price::Less(3),
                optional: true,
                ..install([Zone::JustDiscarded], Filter::Any)
            }),
        ]),
    ]
}

fn criminal() -> Vec<CardDef> {
    vec![
        card("mercury_chrome_libertador")
            .may_when(
                [Breached(ServerId::Hq), Breached(ServerId::Rd)],
                [when_true(
                    All(vec![Running, not_true(this_run(Deed::BrokeSubroutine))]),
                    [AccessMore(1.into())],
                )],
            )
            .once_per_turn(),
        card("chrysopoeian_skimming").on_play([
            As(
                Corp,
                vec![pick_up_to(1, Filter::Agenda, [Zone::Hand], Do::Reveal)],
            ),
            Effect::If {
                condition: PickedAny,
                then: vec![GainClicks(1), draw(1)],
                otherwise: vec![LookAtTop {
                    deck: Corp,
                    cards: 3.into(),
                    then: Vec::new(),
                }],
            },
        ]),
        card("s_dobrado").on_play([Effect::Run(RunPlan {
            on_ice: vec![
                vec![Bypass],
                vec![threat(4, [runner_may([pay(Clicks(1), [Bypass])])])],
            ],
            ..plan(Servers::Central)
        })]),
        card("capybara").may_when(
            [AnyIceBypassed],
            [pay(Cost::RemoveThis, [Derez(Which::It)])],
        ),
        card("hermes").always(more(Memory, 1)).when(
            [Scored(Any), Stolen(Any)],
            [pick(1, Unrezzed, [Zone::Installed(Corp)], Do::AddToHand)],
        ),
        card("curupira")
            .may_when(
                [AnyIceEncountered],
                [when_true(
                    Encountering(Is(Subtype::Barrier)),
                    [pay(Cost::Counters(Power, 3), [Bypass])],
                )],
            )
            .when([FullyBroke(Some(Barrier))], [place(Power, 1)])
            .interface(Credits(1), [break_up_to(1, Barrier)])
            .encounter(Credits(1), [strengthen(1)]),
        card("laser_pointer").may_when(
            [AnyIceEncountered],
            [when_true(
                Encountering(either([
                    Is(Subtype::Ap),
                    Is(Subtype::Destroyer),
                    Is(Subtype::Observer),
                ])),
                [pay(TrashThis, [Bypass])],
            )],
        ),
        card("saci").when([HostRezzed, HostDerezzed], [gain(3)]),
        card("shibboleth")
            .always(less(Strength, 2).only_if(Threat(4)))
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .encounter(Credits(2), [strengthen(2)]),
        card("debbie_downtown_moreira")
            .when([Installed], [threat(4, [place(Credit, 2)])])
            .when([YouPlayed(Is(Subtype::Run))], [place(Credit, 1)])
            .action([run(Servers::Any, [])])
            .always(PaysFor(DuringItsRuns)),
    ]
}

fn shaper() -> Vec<CardDef> {
    let trojan = || both([Program, Is(Subtype::Trojan)]);
    vec![
        card("arissana_rocha_nahu_street_artist")
            .anytime(
                [],
                [Effect::Install(Install {
                    then: vec![IfIt(
                        not(Is(Subtype::Trojan)),
                        vec![AfterRun(vec![Effect::Trash(Which::It)])],
                    )],
                    ..install([Zone::Hand], Program)
                })],
            )
            .once_per_turn()
            .usable_if(Running),
        card("joy_ride").on_play([run(Servers::Rd, [draw(5)])]),
        card("airbladex_jsrf_ed")
            .when([Installed], [place(Power, 3)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .prevents(NetDamage, Cost::Counters(Power, 1))
            .usable_if(Running)
            .prevents(WhenEncountered, Cost::Counters(Power, 1)),
        card("lilypad")
            .always(more(Memory, 2))
            .may_when([YouInstalled(Program)], [draw(1)])
            .first_each_turn(),
        card("living_mural")
            .when(
                [Installed],
                [threat(
                    4,
                    [Effect::Change(Duration::Turn, more(Strength, 3))],
                )],
            )
            .interface(Credits(1), [break_up_to(1, Sentry)])
            .usable_if(RunOnHostServer)
            .encounter(Credits(1), [strengthen(2)]),
        card("pichacao").may_when(
            [HostPassed],
            [
                GainClicks(1),
                when_true(
                    HappenedTimes(2, Span::ThisTurn, Deed::GainedClicksInRun),
                    [AddToHand(Which::This)],
                ),
            ],
        ),
        card("slap_vandal")
            .interface(Credits(1), [BreakOnHost])
            .once_per_encounter(),
        card("umbrella")
            .interface(
                Credits(2),
                [
                    break_up_to(3, CodeGate),
                    runner_may([draw(1)]),
                    corp_may([As(Corp, vec![draw(1)])]),
                ],
            )
            .usable_if(EncounteredHosts(trojan())),
        card("beatriz_friere_gonzalez").action_costing(
            Clicks(1),
            [run(
                Servers::Hq,
                [BreachInstead(ServerId::Rd), AccessMore(1.into())],
            )],
        ),
        card("urban_art_vernissage")
            .may_when(
                [TurnBegan],
                [and_then(
                    pick(
                        1,
                        both([trojan(), not(Is(Subtype::Virus))]),
                        [Zone::Installed(Runner)],
                        Do::AddToHand,
                    ),
                    [place(Credit, 2)],
                )],
            )
            .always(PaysFor(Installing(Filter::Any))),
    ]
}

fn neutral_runner() -> Vec<CardDef> {
    let option = |effects| Alternative {
        only_if: None,
        effects,
    };
    vec![
        card("bahia_bands")
            .on_play([run(
                Servers::Any,
                [Effect::OneOf {
                    by: Runner,
                    times: 2.into(),
                    options: vec![
                        option(vec![draw(2)]),
                        option(vec![Effect::Install(Install {
                            price: Price::Less(1),
                            ..install([Zone::Hand], Filter::Any)
                        })]),
                        option(vec![RemoveTags(1)]),
                        option(vec![place(Credit, 4)]),
                    ],
                }],
            )])
            .always(PaysFor(Trashing)),
    ]
}

fn haas_bioroid() -> Vec<CardDef> {
    vec![
        card("salvo_testing").may_when([Scored(Any)], [core_damage(1)]),
        card("stegodon_mk_iv")
            .always(
                less(Strength, 2)
                    .every(Is(Subtype::Icebreaker))
                    .only_if(All(vec![Running, this_run(Deed::DerezzedIce)])),
            )
            .may_when(
                [RunBegan(Servers::Any)],
                [and_then(
                    pick(1, both([Ice, Rezzed]), [Zone::IceElsewhere], Do::Derez),
                    [gain(1)],
                )],
            )
            .once_per_turn(),
        card("wage_workers").when([TookSameAction(3)], [GainClicks(1)]),
        card("ablative_barrier")
            .when(
                [RezzedDuringRunHere],
                [threat(
                    3,
                    [Effect::Install(Install {
                        optional: true,
                        to: Where::AnotherServer,
                        ..install([Zone::Hand, Zone::Discard], not(Filter::Agenda))
                    })],
                )],
            )
            .subroutine([EndRun]),
        card("jaguarundi")
            .when([Encountered], [threat(4, [unless(Clicks(1), [tag(1)])])])
            .subroutine([tag(1)])
            .subroutine([when_true(Tagged, [core_damage(1)])]),
        card("m_i_c")
            .anytime(TrashThis, [unless(Clicks(1), [EndRun])])
            .usable_if(RunHere)
            .subroutine([As(Runner, vec![LoseClicks(1)])])
            .subroutine([As(Runner, vec![LoseClicks(1)])])
            .subroutine([EndRun]),
        card("greasing_the_palm").on_play([
            gain(5),
            Effect::Install(Install {
                optional: true,
                then: vec![corp_may([pay(
                    Cost::RemoveTags(1),
                    [Effect::Place(Advancement, 1.into(), Which::It)],
                )])],
                ..install([Zone::Hand], Filter::Any)
            }),
        ]),
        card("vovo_ozetti")
            .always(less(RezCost, 2).here(Ice))
            .always(less(RezCost, 2).here(not(Ice)).only_if(Threat(4)))
            .may_when([DiscardPhaseEnded], [MoveToAnotherRoot]),
    ]
}

fn jinteki() -> Vec<CardDef> {
    let sting = || unless(Credits(2), [net_damage(1)]);
    vec![
        card("a_teia_ip_recovery")
            .always(RemoteLimit(2))
            .when(
                [InstalledInRemote],
                [Effect::Install(Install {
                    price: Price::Free,
                    optional: true,
                    to: Where::AnotherRemote,
                    then: vec![CannotScore(Which::It)],
                    ..install([Zone::Hand], Filter::Any)
                })],
            )
            .first_each_turn(),
        card("fujii_asset_retrieval").when([Scored(This), Stolen(This)], [net_damage(2)]),
        card("front_company")
            .always(RezOnlyIf(TurnOf(Corp)))
            .always(FirstRunNotRemote)
            .when(
                [RunBegan(Servers::Archives)],
                [when_true(NoIceHere, [net_damage(2)])],
            )
            .first_each_turn(),
        card("attini")
            .always(FreezesCredits(Threat(3)))
            .subroutine([sting()])
            .subroutine([sting()])
            .subroutine([sting()]),
        card("phoneutria")
            .when([Passed], [when_true(GripAtLeast(4), [tag(1)])])
            .subroutine([net_damage(1)])
            .subroutine([net_damage(1)]),
        card("tatu_bola")
            .may_when(
                [Passed],
                [and_then(
                    pick(1, Ice, [Zone::Hand], Do::SwapInFor(Which::This)),
                    [gain(4)],
                )],
            )
            .subroutine([EndRun]),
        card("mindscaping").on_play([one_of(
            Corp,
            [
                vec![
                    gain(4),
                    draw(2),
                    pick(1, Filter::Any, [Zone::Hand], Do::PutOnTop),
                ],
                vec![net_damage(AtMost(3, Count::Tags))],
            ],
        )]),
        card("adrian_seis")
            .when(
                [RunSucceededHere],
                [Effect::Psi {
                    differ: vec![AccessOnly(Which::This)],
                    same: vec![CannotAccess(Which::This)],
                }],
            )
            .may_when([DiscardPhaseEnded], [MoveToAnotherRoot]),
        card("daniela_jorge_inacio")
            .always(TrashingAlsoCosts(BottomAtRandom(2)))
            .always(StealingAlsoCosts(FromHere, BottomAtRandom(2))),
    ]
}

fn nbn() -> Vec<CardDef> {
    let top_three = |then| LookAtTop {
        deck: Corp,
        cards: 3.into(),
        then: vec![then],
    };
    let guess = |like| {
        vec![LookAtTop {
            deck: Corp,
            cards: 1.into(),
            then: vec![and_then(
                pick_up_to(1, like, [Zone::LookedAt], Do::Reveal),
                [gain(2)],
            )],
        }]
    };
    vec![
        card("epiphany_analytica_nations_undivided")
            .when([RunnerTrashed, Stolen(Any)], [place(Power, 1)])
            .first_each_turn()
            .action_costing(
                Cost::Counters(Power, 1),
                [top_three(may_install([Zone::LookedAt], Filter::Any))],
            ),
        card("oracle_thinktank")
            .when([Stolen(This)], [tag(1)])
            .always(WorksWhenStolen)
            .action_costing(Cost::RemoveTags(1), [ShuffleThisIn])
            .usable_if(IsStolen),
        card("balanced_coverage").may_when(
            [TurnBegan],
            [one_of(
                Corp,
                [
                    guess(Filter::Agenda),
                    guess(Asset),
                    guess(Ice),
                    guess(Operation),
                    guess(Upgrade),
                ],
            )],
        ),
        card("behold")
            .always(RevealedInRd)
            .may_when([Accessed], [pay(Credits(4), [tag(2)])]),
        card("federal_fundraising").when(
            [TurnBegan],
            [
                corp_may([top_three(pick(
                    3,
                    Filter::Any,
                    [Zone::LookedAt],
                    Do::Arrange,
                ))]),
                when_true(NoIceHere, [corp_may([draw(1)])]),
            ],
        ),
        card("starlit_knight")
            .when(
                [Encountered],
                [threat(
                    4,
                    [GainSubroutine(
                        Which::This,
                        Each(1, Count::Tags),
                        vec![EndRun],
                    )],
                )],
            )
            .subroutine([tag(1)])
            .subroutine([tag(1)]),
        card("virtual_service_agent")
            .when(
                [Passed],
                [when_true(PrintedUnbrokenBy(Subtype::Decoder), [tag(1)])],
            )
            .subroutine([LoseCredits(Runner, 1.into())]),
        card("oppo_research")
            .always(PlayOnlyIf(last_turn(Deed::Robbed)))
            .on_play([tag(2), threat(3, [corp_may([pay(Credits(5), [tag(2)])])])]),
        card("your_digital_life").on_play([gain(Each(1, Count::CardsInHq))]),
    ]
}

fn weyland() -> Vec<CardDef> {
    vec![
        card("slash_and_burn_agriculture")
            .action_costing(
                [Credits(1), RevealAndTrashThis],
                [advance(Filter::Advanceable, 2)],
            )
            .while_in_hand(),
        card("cybersand_harvester")
            .when([AnyRezzed(Ice)], [place(Credit, 2)])
            .always(PaysFor(Installing(Filter::Any)))
            .anytime(TrashThis, [TakeCredits(u32::MAX)]),
        card("tree_line")
            .action_costing([Credits(1), RevealAndTrashThis], [advance(Ice, 3)])
            .while_in_hand()
            .always(Advanceable)
            .always(more(Strength, Each(1, Count::Counters(Advancement))))
            .subroutine([gain(1), EndRun]),
        card("valentao")
            .always(RezAlsoCosts(vec![TakeBadPublicity(1), Cost::RemoveTags(1)]))
            .subroutine([gain(2)])
            .subroutine([LoseCredits(Runner, 2.into())])
            .subroutine([when_true(CorpRicher, [EndRun])]),
        card("armed_asset_protection").on_play([
            gain(3),
            gain(Each(1, Count::TypesInArchives)),
            when_true(FaceupInArchives(Filter::Agenda), [gain(2)]),
        ]),
        card("pivot").always(PlayAlsoCosts(Clicks(1))).on_play([
            Search(either([Operation, Filter::Agenda])),
            threat(
                3,
                [one_of(
                    Corp,
                    [
                        vec![MayPlay(Zone::Hand, Operation)],
                        vec![may_install([Zone::Hand], Filter::Any)],
                    ],
                )],
            ),
        ]),
        card("angelique_garza_correa")
            .action_costing([Credits(1), RevealAndTrashThis], [meat_damage(1)])
            .while_in_hand()
            .usable_if(Threat(3))
            .may_when(
                [AccessedWhileInstalled],
                [IfIt(Rezzed, vec![pay(Credits(2), [meat_damage(2)])])],
            ),
        card("tucana")
            .always(OnlyIn(Servers::Remote))
            .may_when(
                [Scored(FromHere), Stolen(FromHere)],
                [Effect::Install(Install {
                    price: Price::Less(3),
                    optional: true,
                    then: vec![RezIt],
                    ..install([Zone::Deck], Ice)
                })],
            )
            .persistent(),
    ]
}

fn neutral_corp() -> Vec<CardDef> {
    vec![
        card("b_1001")
            .anytime(Cost::RemoveTags(1), [EndRun])
            .usable_if(RunElsewhere),
    ]
}
