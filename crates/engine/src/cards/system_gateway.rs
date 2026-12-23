//! Every card in System Gateway.

use super::card;
use super::words::{
    RAN_SUCCESSFULLY, RAN_SUCCESSFULLY_LAST_TURN, both, break_up_to, draw, either, gain, less,
    may_install, may_install_it, meat_damage, more, net_damage, not, not_true, one_of, pay, pick,
    pick_up_to, place, plan, run, strengthen, tag, this_run, this_turn, trash_from_rig, unless,
    weaken_ice, when_true,
};
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, FromHere, This};
use crate::ability::Amount::{Each, Plus};
use crate::ability::Condition::{
    DamageTrashedOddCost, FacedownInArchives, Protects, RunnerCreditsAtMost, Tagged,
};
use crate::ability::Constant::{Advanceable, FirstBasicDraw, PlayOnlyIf};
use crate::ability::Cost::{Clicks, Credits, LoseClicks as LosingClicks, TrashThis};
use crate::ability::Counter::{Advancement, Credit, Virus};
use crate::ability::Effect::{
    AccessMore, AfterRun, BreakOnHost, Derez, EndRun, Forbid, GainClicks, LoseClicks, LoseCredits,
    MayJackOut, Search, TakeCredits,
};
use crate::ability::Filter::{Agenda, Hardware, Ice, NotInstalledThisTurn, Program, Unrezzed};
use crate::ability::Stat::{InstallCost, MaximumHandSize, Memory, RezCost, Strength};
use crate::ability::Trigger::{
    AccessedWhileInstalled, AdvancedUntouched, Breached, DiscardPhaseEnded, Emptied, Encountered,
    Installed, Rezzed, RezzedDuringRunHere, RunEnded, RunEndedHere, RunSucceeded, Scored,
    ServerApproached, Stolen, SuccessfulRunEnded, TagsTaken, TrashedWhileAccessing, TurnBegan,
    YouInstalled,
};
use crate::ability::{
    Alternative, Condition, Cost, Count, Do, Duration, Effect, Filter, Forbidden, Price, Which,
    Zone,
};
use crate::{CardDef, Deed, RunPlan, ServerId, Servers, Subtype};

pub(super) fn cards() -> Vec<CardDef> {
    let mut cards = runner();
    cards.extend(corp());
    cards
}

fn runner() -> Vec<CardDef> {
    let virus = || place(Virus, 1);
    let viruses = Count::Counters(Virus);
    vec![
        card("the_catalyst_convention_breaker"),
        card("rene_loup_arcemont_party_animal")
            .when([TrashedWhileAccessing], [gain(1), draw(1)])
            .first_each_turn(),
        card("wildcat_strike").on_play([one_of(Corp, [vec![gain(6)], vec![draw(4)]])]),
        card("carnivore")
            .always(more(Memory, 1))
            .trashes_accessed([Cost::TrashFromHand(2)], Filter::Any, [])
            .once_per_turn(),
        card("botulus")
            .when([Installed, TurnBegan], [virus()])
            .encounter(Cost::Counters(Virus, 1), [BreakOnHost]),
        card("buzzsaw")
            .interface(Credits(1), [break_up_to(2, CodeGate)])
            .encounter(Credits(3), [strengthen(1)]),
        card("fermenter")
            .when([Installed, TurnBegan], [virus()])
            .action_costing([TrashThis], [gain(Each(2, viruses))]),
        card("leech")
            .when([RunSucceeded(Servers::Central)], [virus()])
            .encounter(Cost::Counters(Virus, 1), [weaken_ice(1)]),
        card("cookbook").may_when(
            [YouInstalled(both([Program, Filter::Is(Subtype::Virus)]))],
            [Effect::Place(Virus, 1.into(), Which::It)],
        ),
        card("creative_commission").on_play([gain(5), LoseClicks(1)]),
        card("jailbreak").on_play([run(Servers::HqOrRd, [draw(1), AccessMore(1.into())])]),
        card("overclock").on_play([place(Credit, 5), run(Servers::Any, [])]),
        card("sure_gamble").on_play([gain(9)]),
        card("zahya_sadeghi_versatile_smuggler")
            .may_when(
                [RunEnded(Servers::HqOrRd)],
                [gain(Each(1, Count::AccessedThisRun))],
            )
            .once_per_turn(),
        card("mutual_favor").on_play([
            Search(Filter::Is(Subtype::Icebreaker)),
            when_true(RAN_SUCCESSFULLY, [may_install_it(Price::Full)]),
        ]),
        card("tread_lightly").on_play([Effect::Run(RunPlan {
            during: vec![more(RezCost, 3).every(Ice)],
            ..plan(Servers::Any)
        })]),
        card("vrcation").on_play([draw(4), LoseClicks(1)]),
        card("docklands_pass")
            .when([Breached(ServerId::Hq)], [AccessMore(1.into())])
            .first_each_turn(),
        card("pennyshaver")
            .always(more(Memory, 1))
            .when([RunSucceeded(Servers::Any)], [place(Credit, 1)])
            .action([place(Credit, 1), TakeCredits(u32::MAX)]),
        card("carmen")
            .always(less(InstallCost, 2).only_if(RAN_SUCCESSFULLY))
            .interface(Credits(1), [break_up_to(1, Sentry)])
            .encounter(Credits(2), [strengthen(3)]),
        card("cleaver")
            .interface(Credits(1), [break_up_to(2, Barrier)])
            .encounter(Credits(2), [strengthen(1)]),
        card("marjanah")
            .interface(Credits(2), [break_up_to(1, Barrier)])
            .cheaper_if(1, RAN_SUCCESSFULLY)
            .encounter(Credits(1), [strengthen(1)]),
        card("tranquilizer").when(
            [Installed, TurnBegan],
            [
                virus(),
                when_true(Condition::Counters(Virus, 3), [Derez(Which::Host)]),
            ],
        ),
        card("tao_salonga_telepresence_magician").may_when(
            [Scored(Any), Stolen(Any)],
            [pick(2, Ice, [Zone::Installed(Corp)], Do::Swap)],
        ),
        card("dzmz_optimizer").always(more(Memory, 1)).always(
            less(InstallCost, 1)
                .every(Program)
                .only_if(not_true(this_turn(Deed::Installed(Program)))),
        ),
        card("pantograph").always(more(Memory, 1)).when(
            [Scored(Any), Stolen(Any)],
            [gain(1), may_install([Zone::Hand], Filter::Any)],
        ),
        card("conduit")
            .may_when([SuccessfulRunEnded(Servers::Rd)], [virus()])
            .action([run(Servers::Rd, [AccessMore(Each(1, viruses))])]),
        card("echelon")
            .always(more(Strength, Each(1, Count::Icebreakers)))
            .interface(Credits(1), [break_up_to(1, Sentry)])
            .encounter(Credits(3), [strengthen(2)]),
        card("t400_memory_diamond")
            .always(more(Memory, 1))
            .always(more(MaximumHandSize, 1)),
        card("mayfly")
            .interface(
                Credits(1),
                [
                    break_up_to(1, None),
                    AfterRun(vec![Effect::Trash(Which::This)]),
                ],
            )
            .encounter(Credits(1), [strengthen(1)]),
        card("unity")
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .encounter(Credits(1), [strengthen(Each(1, Count::Icebreakers))]),
        card("red_team")
            .when([Installed], [place(Credit, 12)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .action([run(Servers::CentralNotRunThisTurn, [TakeCredits(3)])]),
        card("smartware_distributor")
            .action([place(Credit, 3)])
            .when([TurnBegan], [TakeCredits(1)]),
        card("telework_contract")
            .when([Installed], [place(Credit, 9)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .action([TakeCredits(3)])
            .once_per_turn(),
        card("verbal_plasticity").always(FirstBasicDraw(2)),
    ]
}

fn corp() -> Vec<CardDef> {
    let end_the_run_if = |condition: Condition| when_true(condition, [EndRun]);
    let rez_ice_for_free = pick(1, both([Ice, Unrezzed]), [Zone::Installed(Corp)], Do::Rez);
    let shuffle_back = |cards| pick_up_to(cards, Filter::Any, [Zone::Discard], Do::ShuffleIntoDeck);
    let on_this = Count::Counters(Advancement);
    vec![
        card("the_syndicate_profit_over_principle"),
        card("weyland_consortium_built_to_last").when([AdvancedUntouched], [gain(2)]),
        card("above_the_law").may_when([Scored(This)], [trash_from_rig(Filter::Resource)]),
        card("clearinghouse").always(Advanceable).may_when(
            [TurnBegan],
            [pay([TrashThis], [meat_damage(Each(1, on_this))])],
        ),
        card("ballista").subroutine([one_of(Corp, [vec![trash_from_rig(Program)], vec![EndRun]])]),
        card("pharos")
            .always(Advanceable)
            .always(more(Strength, 5).only_if(Condition::Counters(Advancement, 3)))
            .subroutine([tag(1)])
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("retribution")
            .always(PlayOnlyIf(Tagged))
            .on_play([trash_from_rig(either([Program, Hardware]))]),
        card("malapert_data_vault").may_when([Scored(FromHere)], [Search(not(Agenda))]),
        card("offworld_office").when([Scored(This)], [gain(7)]),
        card("send_a_message").may_when([Scored(This), Stolen(This)], [rez_ice_for_free]),
        card("superconducting_hub")
            .may_when([Scored(This)], [draw(2)])
            .always(more(MaximumHandSize, 2)),
        card("haas_bioroid_precision_design")
            .always(more(MaximumHandSize, 1))
            .may_when(
                [Scored(Any)],
                [pick(1, Filter::Any, [Zone::Discard], Do::AddToHand)],
            ),
        card("luminal_transubstantiation").when(
            [Scored(This)],
            [GainClicks(3), Forbid(Duration::Turn, Forbidden::Scoring)],
        ),
        card("jinteki_restoring_humanity").when(
            [DiscardPhaseEnded],
            [when_true(FacedownInArchives, [gain(1)])],
        ),
        card("longevity_serum").when(
            [Scored(This)],
            [
                pick_up_to(usize::MAX, Filter::Any, [Zone::Hand], Do::Trash),
                shuffle_back(3),
            ],
        ),
        card("nbn_reality_plus")
            .when([TagsTaken], [one_of(Corp, [vec![gain(2)], vec![draw(2)]])])
            .first_each_turn(),
        card("tomorrows_headline").when([Scored(This), Stolen(This)], [tag(1)]),
        card("orbital_superiority").when(
            [Scored(This)],
            [Effect::If {
                condition: Tagged,
                then: vec![meat_damage(4)],
                otherwise: vec![tag(1)],
            }],
        ),
        card("spin_doctor")
            .when([Rezzed], [draw(2)])
            .anytime(Cost::RemoveThis, [shuffle_back(2)]),
        card("nico_campaign")
            .when([Rezzed], [place(Credit, 9)])
            .when([Emptied], [Effect::Trash(Which::This), draw(1)])
            .when([TurnBegan], [TakeCredits(3)]),
        card("regolith_mining_license")
            .when([Rezzed], [place(Credit, 15)])
            .when([Emptied], [Effect::Trash(Which::This)])
            .action([TakeCredits(3)]),
        card("urtica_cipher")
            .always(Advanceable)
            .when([AccessedWhileInstalled], [net_damage(Plus(2, on_this))]),
        card("ansel_1_0")
            .encounter(LosingClicks(1), [break_up_to(1, None)])
            .subroutine([trash_from_rig(Filter::Any)])
            .subroutine([may_install([Zone::Hand, Zone::Discard], Filter::Any)])
            .subroutine([Forbid(Duration::Run, Forbidden::StealingAndTrashing)]),
        card("funhouse")
            .when([Encountered], [unless([Cost::TakeTags(1)], [EndRun])])
            .subroutine([unless([Credits(4)], [tag(1)])]),
        card("bran_1_0")
            .encounter(LosingClicks(1), [break_up_to(1, None)])
            .subroutine([pick_up_to(
                1,
                Ice,
                [Zone::Hand, Zone::Discard],
                Do::InstallInward,
            )])
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("diviner").subroutine([net_damage(1), end_the_run_if(DamageTrashedOddCost)]),
        card("karuna")
            .subroutine([net_damage(2), MayJackOut])
            .subroutine([net_damage(2)]),
        card("palisade")
            .always(more(Strength, 2).only_if(Protects(Servers::Remote)))
            .subroutine([EndRun]),
        card("ping")
            .when([RezzedDuringRunHere], [tag(1)])
            .subroutine([EndRun]),
        card("tithe")
            .subroutine([net_damage(1)])
            .subroutine([gain(1)]),
        card("whitespace")
            .subroutine([LoseCredits(Runner, 3.into())])
            .subroutine([end_the_run_if(RunnerCreditsAtMost(6))]),
        card("government_subsidy").on_play([gain(15)]),
        card("hedge_fund").on_play([gain(9)]),
        card("seamless_launch").on_play([pick(
            1,
            NotInstalledThisTurn,
            // The text allows the Runner's cards too, where the counters would
            // do nothing. They are left out.
            [Zone::Installed(Corp)],
            Do::Place(Advancement, 2.into()),
        )]),
        card("sprint").on_play([
            draw(3),
            pick(2, Filter::Any, [Zone::Hand], Do::ShuffleIntoDeck),
        ]),
        card("hansei_review").on_play([gain(10), pick(1, Filter::Any, [Zone::Hand], Do::Trash)]),
        card("neurospike").on_play([net_damage(Each(1, Count::PointsScoredThisTurn))]),
        card("predictive_planogram").on_play([Effect::OneOf {
            by: Corp,
            times: 1.into(),
            options: vec![
                Alternative {
                    only_if: None,
                    effects: vec![gain(3)],
                },
                Alternative {
                    only_if: None,
                    effects: vec![draw(3)],
                },
                Alternative {
                    only_if: Some(Tagged),
                    effects: vec![gain(3), draw(3)],
                },
            ],
        }]),
        card("public_trail")
            .always(PlayOnlyIf(RAN_SUCCESSFULLY_LAST_TURN))
            .on_play([unless([Credits(8)], [tag(1)])]),
        card("anoetic_void").may_when(
            [ServerApproached],
            [pay([Credits(2), Cost::TrashFromHand(2)], [EndRun])],
        ),
        card("amaze_amusements")
            .when([RunEndedHere], [when_true(this_run(Deed::Stole), [tag(2)])])
            .persistent(),
        card("manegarm_skunkworks").when(
            [ServerApproached],
            [unless([Clicks(2), Credits(5)], [EndRun])],
        ),
    ]
}
