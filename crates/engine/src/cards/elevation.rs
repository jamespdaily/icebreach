//! The cards of Elevation, a faction or two at a time.

use super::card;
use super::words::{
    RAN_SUCCESSFULLY_LAST_TURN, both, break_up_to, core_damage, draw, either, gain, install, less,
    may_install, may_install_free, may_install_it, meat_damage, more, net_damage, not, one_of, pay,
    pick, pick_any, pick_up_to, place, plan, run, strengthen, tag, this_turn, trash_from_rig,
    unless, when_true,
};
use crate::CardDef;
use crate::DamageKind::Net;
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, FromHere, This};
use crate::ability::Amount::{Each, Fixed};
use crate::ability::Condition::{
    CardsInHqAtMost, CorpCreditsAtLeast, MemoryFull, MemoryUnused, NoActionYet, OnlyIceHere,
    PlayedFromDiscard, RunEventActive, Tagged, TagsAtLeast, Threat,
};
use crate::ability::Constant::{
    Advanceable, FaceupAgendas, HostIsEveryKind, HostStaysStrong, HostedAsInHand, OnlyBrokenBy,
    PaysFor, PlayAlsoCosts, PlayOnlyIf, PlayableFromDiscard, Recurring, RevealedInRd, RezAlsoCosts,
    RezForLess, RunnerCannotTrash, WorksWhenStolen,
};
use crate::ability::Cost::{
    Clicks, Credits, Forfeit, LoseClicks, ReturnHosted, RevealAndTrash, Suffer, TagsForStolen,
    TrashAnother, TrashThis, TrashWhereAttacked,
};
use crate::ability::Counter::{Advancement, Agenda, Credit, Power, Virus};
use crate::ability::Effect::{
    AccessHq, AccessMore, Bypass, ClicksNextTurn, EndRun, Flip, GainClicks, HostFromHq,
    HostFromTop, LookAtTop, LoseCredits, MayPlay, MayRez, MoveRunner, MoveToServerOf, Purge,
    RemoveAnyTags, RemoveTags, ResolveSubroutine, RevealGrip, Sabotage, Search, SearchToTop,
    TakeCredits, TakeFromTop, TakeLookedAt, TrashFromHq, TrashHosted,
};
use crate::ability::Filter::{Asset, Hardware, Ice, Is, Operation, Program, Resource, Unrezzed};
use crate::ability::Purpose::{Installing, RezzingHere, Trashing};
use crate::ability::Stat::{InstallCost, Memory, RezCost, Strength, TrashCost};
use crate::ability::Trigger::{
    Accessed, ActionPhaseEnded, AnyIceEncountered, AnyRezzed, Breached, DiscardPhaseEnded,
    DiscardedDown, Emptied, Encountered, FaceupAgendaAccessed, Forfeited, GainedCreditsFrom,
    IceApproachedHere, Installed, InstalledForNothing, Rezzed, RezzedDuringRunHere, RunBegan,
    RunSucceeded, RunSucceededAfterSubroutine, RunnerTrashed, RunnerTrashedInstalled, Scored,
    Stolen, TagsRemoved, TrashedByRunner, TurnBegan, YouDidDamage, YouPlayed, YouTrashedFromHand,
};
use crate::ability::{
    Alternative, Condition, Cost, Count, Do, Effect, Filter, Install, Price, Users, Where, Which,
    Zone,
};
use crate::{Deed, Detour, RunPlan, ServerId, Servers, Subtype};

/// Place this many agenda counters on the agenda for each advancement counter
/// it had to spare.
fn dividends(each: u32) -> Effect {
    let amount = Each(each, Count::ExcessAdvancements);
    Effect::Place(Agenda, amount, Which::This)
}

/// Install up to this many cards from HQ.
fn install_up_to(cards: usize) -> Effect {
    Effect::Install(Install {
        optional: true,
        up_to: cards,
        ..install([Zone::Hand], Filter::Any)
    })
}

pub(super) fn cards() -> Vec<CardDef> {
    [
        anarch(),
        criminal(),
        shaper(),
        haas_bioroid(),
        jinteki(),
        nbn(),
        weyland(),
        neutral(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn anarch() -> Vec<CardDef> {
    vec![
        card("ryo_phoenix_ono_out_of_the_ashes")
            .when([RunSucceededAfterSubroutine], [gain(1), TrashFromHq(1)])
            .first_each_turn(),
        card("topan_ormas_leader")
            .action([Effect::Install(Install {
                price: Price::Less(2),
                then: vec![meat_damage(1)],
                at_once: true,
                ..install([Zone::Hand], Filter::Any)
            })])
            .once_per_turn(),
        card("charm_offensive").on_play([
            run(Servers::Archives, []),
            pick_up_to(1, Filter::Any, [Zone::CopiesOfAccessed], Do::Trash),
        ]),
        card("scrounge").always(PlayAlsoCosts(Clicks(1))).on_play([
            Effect::Install(install([Zone::Discard], Program)),
            pick_up_to(1, Program, [Zone::Discard], Do::PutOnBottom),
        ]),
        card("shred").on_play([Effect::Run(RunPlan {
            holds_out: true,
            ..plan(Servers::Any)
        })]),
        card("bling")
            .always(more(Memory, 1))
            .may_when([InstalledForNothing], [HostFromTop])
            .always(HostedAsInHand)
            .when([DiscardPhaseEnded], [TrashHosted]),
        card("gourmand").trashes_accessed([TrashThis], not(Filter::Agenda), [draw(1)]),
        card("hantu")
            .when([Installed], [place(Virus, 2)])
            .interface(Credits(1), [break_up_to(1, Sentry)])
            .encounter(Cost::Counters(Virus, 1), [strengthen(2)]),
        card("rising_tide")
            .always(more(Strength, Each(1, Count::InHeap(Subtype::Fracter))))
            .interface(Credits(1), [break_up_to(1, Barrier)])
            .encounter(Credits(1), [strengthen(1)]),
        card("cacophony")
            .when([Stolen(Any), RunnerTrashed], [place(Power, 1)])
            .first_each_turn()
            .may_when(
                [ActionPhaseEnded],
                [pay([Cost::Counters(Power, 2)], [Sabotage(3)])],
            ),
        card("rent_rioters").action_costing([Clicks(2), TrashThis], [gain(9)]),
    ]
}

fn shaper() -> Vec<CardDef> {
    let icebreaker = || Is(Subtype::Icebreaker);
    vec![
        card("dewi_subrotoputri_pedagogical_dhalang").may_when(
            [RunSucceeded(Servers::Any)],
            [when_true(MemoryFull, [Flip, gain(1)])],
        ),
        card("dewi_subrotoputri_shadow_guide").may_when(
            [RunSucceeded(Servers::Any)],
            [when_true(MemoryUnused, [Flip, draw(1)])],
        ),
        card("magdalene_keino_chemutai_cryptarchitect").when(
            [DiscardedDown],
            [may_install(
                [Zone::JustDiscarded],
                either([Program, Hardware]),
            )],
        ),
        card("illumination").on_play([run(
            Servers::Rd,
            [Effect::Install(Install {
                price: Price::Less(1),
                optional: true,
                up_to: 3,
                ..install([Zone::Hand], Filter::Any)
            })],
        )]),
        card("ritual").on_play([draw(Each(1, Count::ClicksLeft))]),
        card("gamedragon_pro")
            .when(
                [Installed, TurnBegan],
                [pick_up_to(
                    1,
                    both([icebreaker(), not(Is(Subtype::Ai))]),
                    [Zone::Installed(Runner)],
                    Do::Attach(Which::This),
                )],
            )
            .always(more(Strength, 1).host())
            .always(HostStaysStrong),
        card("madani")
            .action([pick_any(Program, [Zone::Hand], Do::Host)])
            .anytime(
                Credits(0),
                [Effect::Install(install([Zone::OnThis], Program))],
            )
            .once_per_turn(),
        card("azimat")
            .always(Recurring(2))
            .always(PaysFor(Trashing)),
        card("chromatophores").always(HostIsEveryKind),
        card("devadatta_drone")
            .when([Installed], [place(Power, 2)])
            .may_when(
                [Breached(ServerId::Rd)],
                [pay([Cost::Counters(Power, 1)], [AccessMore(1.into())])],
            ),
        card("principia")
            .always(less(InstallCost, Each(1, Count::Icebreakers)))
            .interface(Credits(1), [break_up_to(1, Barrier)])
            .encounter(Credits(2), [strengthen(2)]),
        card("knickknack_obrian")
            .may_when(
                [RunBegan(Servers::Any)],
                [pay(
                    [TrashAnother],
                    [gain(Each(1, Count::CostOfTrashed)), draw(1)],
                )],
            )
            .first_each_turn(),
    ]
}

fn criminal() -> Vec<CardDef> {
    let run_event = both([Is(Subtype::Run), Filter::Event]);
    vec![
        card("barry_baz_wong_tri_maf_veteran").when(
            [AnyRezzed(Ice)],
            [may_install([Zone::Hand], either([Resource, Hardware]))],
        ),
        card("muslihat_multifarious_marketeer").when(
            [TurnBegan],
            [TakeFromTop(either([Is(Subtype::Icebreaker), run_event]))],
        ),
        card("clean_getaway").on_play([run(Servers::Any, [gain(6)])]),
        card("lie_low")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([one_of(Runner, [vec![draw(4)], vec![RemoveTags(2)]])]),
        card("maintenance_access")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([Effect::Run(RunPlan {
                detour: Some(Detour {
                    to: Servers::Hq,
                    cost: None,
                }),
                ..plan(Servers::Archives)
            })]),
        card("transfer_of_wealth").on_play([run(
            Servers::Hq,
            [
                tag(1),
                LoseCredits(Corp, 3.into()),
                gain(Each(2, Count::CreditsJustLost)),
            ],
        )]),
        card("detente")
            .always(more(Memory, 1))
            .may_when([RunSucceeded(Servers::Hq)], [HostFromHq])
            .first_each_turn()
            .action_costing(
                [ReturnHosted(2)],
                [one_of(Runner, [vec![AccessHq], Vec::new()])],
            )
            .used_by(Users::Either),
        card("maglectric_rapid_748_mod").may_when(
            [RunSucceeded(Servers::Hq)],
            [pay(
                [TrashThis],
                [pick(
                    1,
                    both([not(Unrezzed), not(Filter::Agenda)]),
                    [Zone::Installed(Corp)],
                    Do::Derez,
                )],
            )],
        ),
        card("sang_kancil")
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .encounter(Credits(3), [strengthen(2)])
            .cheaper_if(2, RunEventActive),
        card("fransofia_ward")
            .always(more(RezCost, 1).every(Ice))
            .may_when(
                [AnyIceEncountered],
                [when_true(
                    CorpCreditsAtLeast(15),
                    [pay([TrashThis], [Bypass])],
                )],
            ),
        card("open_market")
            .when([Installed], [place(Credit, 6)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .when([TurnBegan], [TakeCredits(1)])
            .always(PaysFor(Installing(both([
                Resource,
                either([Is(Subtype::Connection), Is(Subtype::Job)]),
            ])))),
        card("side_hustle").when(
            [Installed, RunBegan(Servers::Any)],
            [
                place(Credit, 1),
                when_true(
                    Condition::Counters(Credit, 6),
                    [TakeCredits(u32::MAX), Effect::Trash(Which::This), draw(1)],
                ),
            ],
        ),
    ]
}

fn haas_bioroid() -> Vec<CardDef> {
    vec![
        card("bumi_1_0")
            .may_when([RezzedDuringRunHere], [trash_from_rig(Is(Subtype::Trojan))])
            .encounter(LoseClicks(1), [break_up_to(1, None)])
            .subroutine([trash_from_rig(Program)])
            .subroutine([core_damage(1)]),
        card("leo_construction_labor_solutions")
            .anytime(TrashWhereAttacked(Subtype::Bioroid), [EndRun])
            .once_per_turn(),
        card("poetri_luxury_brands_all_the_rage")
            .when(
                [Scored(Any)],
                [LookAtTop {
                    deck: Corp,
                    cards: 3.into(),
                    then: vec![may_install([Zone::LookedAt], not(Filter::Agenda))],
                }],
            )
            .when(
                [Stolen(Any)],
                [may_install([Zone::Hand], not(Filter::Agenda))],
            ),
        card("aggressive_trendsetting")
            .when(
                [RunnerTrashedInstalled],
                [unless([Clicks(1)], [ClicksNextTurn(Corp, 1)])],
            )
            .first_each_turn(),
        card("project_ingatan")
            .when([Scored(This)], [dividends(1)])
            .may_when(
                [DiscardPhaseEnded],
                [pay(
                    [Cost::Counters(Agenda, 1)],
                    [may_install_free([Zone::Discard], Filter::Any)],
                )],
            ),
        card("humanoid_resources").action_costing(
            [Clicks(2), TrashThis],
            [
                gain(4),
                draw(3),
                install_up_to(2),
                MayPlay(Zone::Hand, Operation),
            ],
        ),
        card("otto_campaign")
            .when([Rezzed], [place(Credit, 6)])
            .when([Emptied], [Effect::Trash(Which::This), GainClicks(2)])
            .when([TurnBegan], [TakeCredits(2)]),
        card("nanomanagement").on_play([GainClicks(2)]),
        card("top_down_solutions").on_play([draw(2), install_up_to(2)]),
        card("scatter_field")
            .always(more(Strength, 4).only_if(OnlyIceHere))
            .subroutine([may_install([Zone::Hand], Filter::Any)])
            .subroutine([EndRun]),
        card("mercia_b4ll4rd").when(
            [ActionPhaseEnded],
            [Effect::Install(Install {
                optional: true,
                price: Price::Less(1),
                then: vec![MoveToServerOf(Which::It)],
                ..install([Zone::Hand], Ice)
            })],
        ),
    ]
}

fn jinteki() -> Vec<CardDef> {
    let revenge = |removed: u32| {
        let damage = net_damage(1 + removed);
        match removed {
            0 => vec![damage],
            _ => vec![pay([Cost::Counters(Power, removed)], [damage])],
        }
    };
    let up_to_two_counters = Effect::OneOf {
        by: Corp,
        times: 1.into(),
        options: (0..=2)
            .map(|removed| Alternative {
                only_if: (removed > 0).then_some(Condition::Counters(Power, removed)),
                effects: revenge(removed),
            })
            .collect(),
    };
    vec![
        card("au_co_the_gold_standard_in_clones")
            .when([YouDidDamage, YouTrashedFromHand], [place(Power, 1)])
            .may_when(
                [TurnBegan],
                [pay(
                    [Cost::Counters(Power, 2)],
                    [LookAtTop {
                        deck: Corp,
                        cards: 3.into(),
                        then: vec![
                            pick(1, Filter::Any, [Zone::LookedAt], Do::Trash),
                            TakeLookedAt,
                        ],
                    }],
                )],
            ),
        card("pt_untaian_lifes_building_blocks").may_when(
            [DiscardPhaseEnded],
            [when_true(
                CardsInHqAtMost(3),
                [pay(
                    [Credits(1)],
                    [pick(
                        1,
                        both([Unrezzed, Filter::Advanceable]),
                        [Zone::Installed(Corp)],
                        Do::Place(Advancement, Fixed(1)),
                    )],
                )],
            )],
        ),
        card("proprionegation")
            .when([Scored(This)], [place(Agenda, 1)])
            .anytime(Cost::Counters(Agenda, 1), [MoveRunner(ServerId::Archives)]),
        card("sericulture_expansion")
            .when([Scored(This)], [dividends(1)])
            .may_when(
                [DiscardPhaseEnded],
                [pay(
                    [Cost::Counters(Agenda, 1)],
                    [pick(
                        1,
                        Filter::Any,
                        [Zone::Installed(Corp)],
                        Do::Place(Advancement, Fixed(2)),
                    )],
                )],
            ),
        card("byte")
            .always(RevealedInRd)
            .may_when([Accessed], [pay([Credits(4)], [tag(1), net_damage(3)])]),
        card("phat_gioan_baotixita")
            .when([DiscardPhaseEnded], [place(Power, 1)])
            .when(
                [Scored(Any), Stolen(Any)],
                [Effect::If {
                    condition: Condition::Counters(Power, 1),
                    then: vec![up_to_two_counters],
                    otherwise: revenge(0),
                }],
            )
            .first_each_turn(),
        card("peer_review").on_play([
            pick(1, Filter::Any, [Zone::Hand], Do::RevealOthers),
            gain(7),
            Effect::Install(Install {
                optional: true,
                to: Where::Remote,
                ..install([Zone::Hand], not(Ice))
            }),
        ]),
        card("mitra_aman").may_when(
            [IceApproachedHere],
            [pay(
                [TrashThis],
                [
                    gain(3),
                    pick_up_to(1, Ice, [Zone::Discard, Zone::Hand], Do::SwapWithApproached),
                ],
            )],
        ),
        card("empiricist")
            .subroutine([
                draw(1),
                pick_up_to(1, Filter::Any, [Zone::Hand], Do::PutOnTop),
            ])
            .subroutine([net_damage(1), tag(1)])
            .subroutine([net_damage(2)]),
        card("mycoweb")
            .subroutine([may_install_free([Zone::Discard], Ice)])
            .subroutine([MayRez(Ice, 2)])
            .subroutine([ResolveSubroutine(Sentry)])
            .subroutine([ResolveSubroutine(CodeGate)]),
        card("semak_samun")
            .always(OnlyBrokenBy(Subtype::Fracter))
            .subroutine([unless([Suffer(Net, 3)], [EndRun])]),
    ]
}

fn nbn() -> Vec<CardDef> {
    let shuffle_away = |like| {
        let up_to_two = pick_up_to(2, like, [Zone::Grip], Do::ShuffleIntoDeck);
        vec![RevealGrip, up_to_two]
    };
    vec![
        card("nebula_talent_management_making_stars").when(
            [ActionPhaseEnded],
            [when_true(
                this_turn(Deed::Played(Operation)),
                [gain(1), Flip],
            )],
        ),
        card("gemilang_arena_burning_bright")
            .when([YouPlayed(Operation)], [GainClicks(1)])
            .first_each_turn()
            .when([RunSucceeded(Servers::HqOrRd)], [Flip]),
        card("synapse_global_faster_than_thought")
            .when(
                [TagsRemoved],
                [Effect::Install(Install {
                    optional: true,
                    price: Price::Free,
                    revealed: true,
                    ..install([Zone::Hand], Filter::Any)
                })],
            )
            .first_each_turn()
            .action_costing([Cost::RemoveTags(1)], [gain(2)]),
        card("embedded_reporting")
            .when([Scored(This)], [dividends(2)])
            .may_when(
                [DiscardPhaseEnded],
                [pay([Cost::Counters(Agenda, 1)], [SearchToTop(Operation)])],
            ),
        card("next_big_thing")
            .always(WorksWhenStolen)
            .when([Scored(This), Stolen(This)], [place(Agenda, 1)])
            .action_costing(
                [Cost::Counters(Agenda, 1)],
                [
                    draw(4),
                    pick_up_to(usize::MAX, Filter::Any, [Zone::Hand], Do::ShuffleIntoDeck),
                ],
            ),
        card("idiosyncresis").always(Advanceable).may_when(
            [TurnBegan],
            [pay(
                [TrashThis],
                [
                    gain(Each(3, Count::Counters(Advancement))),
                    LoseCredits(Runner, Each(2, Count::Counters(Advancement))),
                ],
            )],
        ),
        card("public_access_plaza")
            .when([TurnBegan], [gain(1)])
            .when([TrashedByRunner], [when_true(Threat(2), [tag(1)])]),
        card("bigger_picture")
            .always(PlayOnlyIf(Tagged))
            .on_play([one_of(
                Corp,
                [
                    vec![tag(1)],
                    vec![
                        RemoveAnyTags,
                        LoseCredits(Runner, Each(5, Count::TagsJustRemoved)),
                        gain(Each(1, Count::CreditsJustLost)),
                    ],
                ],
            )]),
        card("ip_enforcement")
            .always(PlayAlsoCosts(TagsForStolen))
            .on_play([Effect::Install(Install {
                then: vec![when_true(
                    Tagged,
                    [Effect::Place(Advancement, 1.into(), Which::It)],
                )],
                ..install([Zone::StolenForTags], Filter::Agenda)
            })]),
        card("touch_ups")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([when_true(
                Condition::Installed(Corp, Filter::Advanceable),
                [
                    pick(
                        1,
                        Filter::Advanceable,
                        [Zone::Installed(Corp)],
                        Do::Place(Advancement, Fixed(2)),
                    ),
                    one_of(
                        Corp,
                        [
                            shuffle_away(Filter::Event),
                            shuffle_away(Hardware),
                            shuffle_away(Program),
                            shuffle_away(Resource),
                        ],
                    ),
                ],
            )]),
        card("n_pot")
            .encounter(Credits(3), [break_up_to(1, None)])
            .subroutine([EndRun])
            .subroutine([when_true(Threat(2), [EndRun])])
            .subroutine([when_true(Threat(4), [EndRun])]),
        card("doomscroll")
            .subroutine([tag(1)])
            .subroutine([net_damage(1)])
            .subroutine([when_true(TagsAtLeast(2), [net_damage(2)])]),
    ]
}

fn weyland() -> Vec<CardDef> {
    let transaction = || both([Operation, Is(Subtype::Transaction)]);
    let advance_one = || {
        pick_up_to(
            1,
            Filter::Advanceable,
            [Zone::Installed(Corp)],
            Do::Place(Advancement, Fixed(1)),
        )
    };
    let or_end_the_run = |like| one_of(Corp, [vec![trash_from_rig(like)], vec![EndRun]]);
    let indicators = [
        vec![
            draw(1),
            pick(1, Filter::Any, [Zone::Hand], Do::ShuffleIntoDeck),
        ],
        vec![Effect::Install(Install {
            price: Price::Free,
            ..install([Zone::Hand], Ice)
        })],
        vec![pick(
            1,
            Filter::Advanceable,
            [Zone::Installed(Corp)],
            Do::Place(Advancement, Fixed(1)),
        )],
        vec![gain(2)],
    ];
    let indicators = indicators.map(|effects| Alternative {
        only_if: None,
        effects,
    });
    vec![
        card("bangun_when_disaster_strikes")
            .always(FaceupAgendas)
            .when([FaceupAgendaAccessed], [meat_damage(2), tag(1)]),
        card("the_zwicky_group_invisible_hands")
            .may_when(
                [GainedCreditsFrom(either([Filter::Agenda, Operation]))],
                [draw(1)],
            )
            .first_each_turn(),
        card("greenmail")
            .when([Scored(This)], [gain(2)])
            .when([Forfeited], [gain(4)]),
        card("off_the_books")
            .when([Scored(This)], [dividends(1)])
            .may_when(
                [DiscardPhaseEnded],
                [pay(
                    [Cost::Counters(Agenda, 1)],
                    [Search(Filter::Any), may_install_it(Price::Free)],
                )],
            ),
        card("anthill_excavation_contract")
            .when([Rezzed], [place(Credit, 8)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .when([TurnBegan], [TakeCredits(4), draw(1)]),
        card("plutus")
            .always(RezAlsoCosts(vec![Forfeit, RevealAndTrash(3)]))
            .when([TurnBegan], [MayPlay(Zone::Discard, transaction())]),
        card("biawak")
            .always(RezForLess(Forfeit, 10))
            .subroutine([or_end_the_run(Program)])
            .subroutine([or_end_the_run(Resource)])
            .subroutine([EndRun]),
        card("kessleroid")
            .always(RunnerCannotTrash)
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("syailendra")
            .always(Advanceable)
            .when(
                [Encountered],
                [when_true(
                    Condition::Counters(Advancement, 3),
                    [advance_one()],
                )],
            )
            .subroutine([advance_one()])
            .subroutine([LoseCredits(Runner, 2.into())])
            .subroutine([net_damage(1)]),
        card("key_performance_indicators").on_play([Effect::OneOf {
            by: Corp,
            times: 2.into(),
            options: indicators.into(),
        }]),
        card("measured_response")
            .always(PlayOnlyIf(Threat(4)))
            .always(PlayOnlyIf(RAN_SUCCESSFULLY_LAST_TURN))
            .on_play([unless([Credits(8)], [meat_damage(4)])]),
    ]
}

fn neutral() -> Vec<CardDef> {
    vec![
        card("flyswatter")
            .when([RezzedDuringRunHere], [Purge])
            .subroutine([EndRun]),
        card("lamplighter")
            .when(
                [Scored(FromHere), Stolen(FromHere)],
                [Effect::Trash(Which::This)],
            )
            .subroutine([unless([Credits(3)], [tag(1)])])
            .subroutine([when_true(Tagged, [EndRun])]),
        card("petty_cash")
            .always(PlayOnlyIf(NoActionYet))
            .always(PlayableFromDiscard)
            .on_play([gain(5), when_true(PlayedFromDiscard, [GainClicks(1)])]),
        card("mahkota_langit_grid")
            .always(Recurring(2))
            .always(PaysFor(RezzingHere))
            .always(more(TrashCost, 2).here(Asset))
            .persistent(),
    ]
}
