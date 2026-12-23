//! System Gateway. So far, every card in the two starter decks, Ping, and
//! everything that belongs to Anarch or Weyland.

use super::card;
use super::words::{
    both, break_up_to, draw, either, gain, less, meat_damage, more, net_damage, not, one_of, pay,
    pick, pick_up_to, place, run, strengthen, tag, trash_from_rig, unless, weaken_ice, when_true,
};
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Side::Corp;
use crate::ability::Agendas::{FromHere, This};
use crate::ability::Amount::{Each, Plus};
use crate::ability::Condition::{
    DamageTrashedOddCost, ProtectsRemote, RunnerCreditsAtMost, SuccessfulRunThisTurn, Tagged,
};
use crate::ability::Constant::{Advanceable, FirstBasicDraw, PlayOnlyIf};
use crate::ability::Cost::{Clicks, Credits, LoseClicks as LosingClicks, TrashThis};
use crate::ability::Counter::{Advancement, Credit, Virus};
use crate::ability::Effect::{
    AccessMore, AfterRun, BreakOnHost, EndRun, LoseClicks, MayJackOut, RunnerLosesCredits, Search,
    TakeCredits,
};
use crate::ability::Filter::{Agenda, Hardware, Ice, NotInstalledThisTurn, Program, Unrezzed};
use crate::ability::Stat::{InstallCost, MaximumHandSize, Memory, RezCost, Strength};
use crate::ability::Trigger::{
    AccessedWhileInstalled, AdvancedUntouched, Breached, Emptied, Installed, Rezzed,
    RezzedDuringRunHere, RunSucceeded, Scored, ServerApproached, Stolen, TrashedWhileAccessing,
    TurnBegan, YouInstalled,
};
use crate::ability::{Condition, Cost, Count, Do, Effect, Filter, Which, Zone};
use crate::{CardDef, RunPlan, ServerId, Servers, Subtype};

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
            .trashes_accessed(2),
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
        card("tread_lightly").on_play([Effect::Run(RunPlan {
            servers: Servers::Any,
            during: vec![more(RezCost, 3).every(Ice)],
            if_successful: Vec::new(),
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
            .always(less(InstallCost, 2).only_if(SuccessfulRunThisTurn))
            .interface(Credits(1), [break_up_to(1, Sentry)])
            .encounter(Credits(2), [strengthen(3)]),
        card("cleaver")
            .interface(Credits(1), [break_up_to(2, Barrier)])
            .encounter(Credits(2), [strengthen(1)]),
        card("mayfly")
            .interface(
                Credits(1),
                [break_up_to(1, None), AfterRun(vec![Effect::TrashThis])],
            )
            .encounter(Credits(1), [strengthen(1)]),
        card("unity")
            .interface(Credits(1), [break_up_to(1, CodeGate)])
            .encounter(Credits(1), [strengthen(Each(1, Count::Icebreakers))]),
        card("red_team")
            .when([Installed], [place(Credit, 12)])
            .when([Emptied], [Effect::TrashThis])
            .action([run(Servers::CentralNotRunThisTurn, [TakeCredits(3)])]),
        card("smartware_distributor")
            .action([place(Credit, 3)])
            .when([TurnBegan], [TakeCredits(1)]),
        card("telework_contract")
            .when([Installed], [place(Credit, 9)])
            .when([Emptied], [Effect::TrashThis])
            .action([TakeCredits(3)])
            .once_per_turn(),
        card("verbal_plasticity").always(FirstBasicDraw(2)),
    ]
}

fn corp() -> Vec<CardDef> {
    let end_the_run_if = |condition: Condition| when_true(condition, [EndRun]);
    let rez_ice_for_free = pick(1, both([Ice, Unrezzed]), [Zone::Installed(Corp)], Do::Rez);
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
        card("nico_campaign")
            .when([Rezzed], [place(Credit, 9)])
            .when([Emptied], [Effect::TrashThis, draw(1)])
            .when([TurnBegan], [TakeCredits(3)]),
        card("regolith_mining_license")
            .when([Rezzed], [place(Credit, 15)])
            .when([Emptied], [Effect::TrashThis])
            .action([TakeCredits(3)]),
        card("urtica_cipher")
            .always(Advanceable)
            .when([AccessedWhileInstalled], [net_damage(Plus(2, on_this))]),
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
            .always(more(Strength, 2).only_if(ProtectsRemote))
            .subroutine([EndRun]),
        card("ping")
            .when([RezzedDuringRunHere], [tag(1)])
            .subroutine([EndRun]),
        card("tithe")
            .subroutine([net_damage(1)])
            .subroutine([gain(1)]),
        card("whitespace")
            .subroutine([RunnerLosesCredits(3.into())])
            .subroutine([end_the_run_if(RunnerCreditsAtMost(6))]),
        card("government_subsidy").on_play([gain(15)]),
        card("hedge_fund").on_play([gain(9)]),
        card("seamless_launch").on_play([pick(
            1,
            NotInstalledThisTurn,
            // The text allows the Runner's cards too, where the counters would
            // do nothing. They are left out.
            [Zone::Installed(Corp)],
            Do::Place(Advancement, 2),
        )]),
        card("manegarm_skunkworks").when(
            [ServerApproached],
            [unless([Clicks(2), Credits(5)], [EndRun])],
        ),
    ]
}
