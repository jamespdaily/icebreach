//! The cards of Elevation, a faction or two at a time.

use super::card;
use super::words::{
    both, break_up_to, core_damage, draw, either, gain, install, less, may_install, may_install_it,
    meat_damage, more, net_damage, not, one_of, pay, pick, pick_any, pick_up_to, place, run,
    strengthen, tag, trash_from_rig, unless, when_true,
};
use crate::CardDef;
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, FromHere, This};
use crate::ability::Amount::Each;
use crate::ability::Condition::{
    CorpCreditsAtLeast, MemoryFull, MemoryUnused, NoActionYet, PlayedFromDiscard, RunEventActive,
    SuccessfulRunLastTurn, Tagged, Threat,
};
use crate::ability::Constant::{
    Advanceable, FaceupAgendas, HostIsEveryKind, HostStaysStrong, HostedAsInHand, PaysFor,
    PlayAlsoCosts, PlayOnlyIf, PlayableFromDiscard, Recurring, RezAlsoCosts, RezForLess,
    RunnerCannotTrash,
};
use crate::ability::Cost::{
    Clicks, Credits, Forfeit, LoseClicks, ReturnHosted, RevealAndTrash, TrashAnother, TrashThis,
};
use crate::ability::Counter::{Advancement, Agenda, Credit, Power, Virus};
use crate::ability::Effect::{
    AccessHq, AccessMore, Bypass, EndRun, Flip, GainClicks, HostFromHq, HostFromTop, LoseCredits,
    MayPlayFromDiscard, Purge, RemoveTags, Sabotage, Search, TakeCredits, TakeFromTop, TrashFromHq,
    TrashHosted,
};
use crate::ability::Filter::{Asset, Hardware, Ice, Is, Operation, Program, Resource, Unrezzed};
use crate::ability::Purpose::{Installing, RezzingHere, Trashing};
use crate::ability::Stat::{InstallCost, Memory, RezCost, Strength, TrashCost};
use crate::ability::Trigger::{
    ActionPhaseEnded, AnyIceEncountered, AnyIceRezzed, Breached, DiscardPhaseEnded, DiscardedDown,
    Emptied, Encountered, FaceupAgendaAccessed, Forfeited, GainedCreditsFrom, Installed,
    InstalledForNothing, Rezzed, RezzedDuringRunHere, RunBegan, RunSucceeded,
    RunSucceededAfterSubroutine, RunnerTrashed, Scored, Stolen, TurnBegan,
};
use crate::ability::{
    Alternative, Condition, Cost, Count, Do, Effect, Filter, Install, Price, Which, Zone,
};
use crate::{RunPlan, ServerId, Servers, Subtype};

pub(super) fn cards() -> Vec<CardDef> {
    [
        anarch(),
        criminal(),
        shaper(),
        haas_bioroid(),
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
            servers: Servers::Any,
            during: Vec::new(),
            instead: None,
            if_successful: Vec::new(),
            holds_out: true,
        })]),
        card("bling")
            .always(more(Memory, 1))
            .may_when([InstalledForNothing], [HostFromTop])
            .always(HostedAsInHand)
            .when([DiscardPhaseEnded], [TrashHosted]),
        card("gourmand").trashes_accessed(TrashThis, not(Filter::Agenda), [draw(1)]),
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
                    Do::Attach,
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
                [RunBegan],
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
            [AnyIceRezzed],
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
                servers: Servers::Archives,
                during: Vec::new(),
                instead: Some(ServerId::Hq),
                if_successful: Vec::new(),
                holds_out: false,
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
            .for_anyone(),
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
            .when([Emptied], [Effect::TrashThis])
            .when([TurnBegan], [TakeCredits(1)])
            .always(PaysFor(Installing(both([
                Resource,
                either([Is(Subtype::Connection), Is(Subtype::Job)]),
            ])))),
        card("side_hustle").when(
            [Installed, RunBegan],
            [
                place(Credit, 1),
                when_true(
                    Condition::Counters(Credit, 6),
                    [TakeCredits(u32::MAX), Effect::TrashThis, draw(1)],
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
    ]
}

fn weyland() -> Vec<CardDef> {
    let transaction = || both([Operation, Is(Subtype::Transaction)]);
    let advance_one = || {
        pick_up_to(
            1,
            Filter::Advanceable,
            [Zone::Installed(Corp)],
            Do::Place(Advancement, 1),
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
            Do::Place(Advancement, 1),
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
            .when(
                [Scored(This)],
                [Effect::Place(
                    Agenda,
                    Each(1, Count::ExcessAdvancements),
                    Which::This,
                )],
            )
            .may_when(
                [DiscardPhaseEnded],
                [pay(
                    [Cost::Counters(Agenda, 1)],
                    [Search(Filter::Any), may_install_it(Price::Free)],
                )],
            ),
        card("anthill_excavation_contract")
            .when([Rezzed], [place(Credit, 8)])
            .when([Emptied], [Effect::TrashThis])
            .when([TurnBegan], [TakeCredits(4), draw(1)]),
        card("plutus")
            .always(RezAlsoCosts(vec![Forfeit, RevealAndTrash(3)]))
            .when([TurnBegan], [MayPlayFromDiscard(transaction())]),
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
            times: 2,
            options: indicators.into(),
        }]),
        card("measured_response")
            .always(PlayOnlyIf(Threat(4)))
            .always(PlayOnlyIf(SuccessfulRunLastTurn))
            .on_play([unless([Credits(8)], [meat_damage(4)])]),
    ]
}

fn neutral() -> Vec<CardDef> {
    vec![
        card("flyswatter")
            .when([RezzedDuringRunHere], [Purge])
            .subroutine([EndRun]),
        card("lamplighter")
            .when([Scored(FromHere), Stolen(FromHere)], [Effect::TrashThis])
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
