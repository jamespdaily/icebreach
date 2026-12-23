//! System Gateway. So far, every card in the two starter decks, Ping, and
//! everything that belongs to Anarch or Weyland.

use crate::Condition::{DamageTrashedOddCost, RunnerCreditsAtMost};
use crate::Constant::{
    Advanceable, CheaperAfterSuccessfulRun, FirstBasicDraw, FirstHqBreach, HandSize, Memory,
    OnlyIfTagged, StrengthOnRemote, StrengthWhenAdvanced,
};
use crate::Cost::{Clicks, Credits, LoseClicks as LosingClicks, VirusCounters};
use crate::Effect::{
    AccessMore, AddStrength, AddStrengthPerIcebreaker, Break, BreakOnHost, CorpPicks, Draw, EndRun,
    EndRunIf, EndRunUnlessPaid, GainCredits, GiveTags, LoseClicks, MayInstallIceInward, MayJackOut,
    NetDamage, NetDamagePlusAdvancement, PlaceAdvancement, PlaceCredits, PlaceVirus,
    PlaceVirusOnInstalled, RezIceForFree, Run, RunnerLosesCredits, SearchForNonAgenda, TakeCredits,
    TrashProgram, TrashProgramOrHardware, TrashResource, TrashSelf, TrashSelfAfterRun,
    TrashSelfForCredits, TrashSelfForMeatDamage, WeakenIce,
};
use crate::IceKind::{Barrier, CodeGate, Sentry};
use crate::Trigger::{
    AccessedWhileInstalled, AdvancedUntouched, Emptied, FirstTrashedWhileAccessing, Installed,
    Rezzed, RezzedDuringRunHere, Scored, ScoredHere, ServerApproached, Stolen, SuccessfulRun,
    SuccessfulRunOnCentral, TurnBegan, VirusInstalled,
};
use crate::{CardDef, RunPlan, Servers};

use super::card;

pub(super) fn cards() -> Vec<CardDef> {
    let mut cards = runner();
    cards.extend(corp());
    cards
}

fn runner() -> Vec<CardDef> {
    let run = |servers, if_successful| {
        Run(RunPlan {
            servers,
            rez_cost_increase: 0,
            if_successful,
        })
    };
    vec![
        card("the_catalyst_convention_breaker"),
        card("rene_loup_arcemont_party_animal")
            .when(FirstTrashedWhileAccessing, [GainCredits(1), Draw(1)]),
        card("wildcat_strike").on_play([CorpPicks(&[&[GainCredits(6)], &[Draw(4)]])]),
        card("carnivore").always(Memory(1)).trashes_accessed(2),
        card("botulus")
            .when(Installed, [PlaceVirus(1)])
            .when(TurnBegan, [PlaceVirus(1)])
            .paid(VirusCounters(1), [BreakOnHost]),
        card("buzzsaw")
            .interface(
                Credits(1),
                [Break {
                    up_to: 2,
                    kind: Some(CodeGate),
                }],
            )
            .paid(Credits(3), [AddStrength(1)]),
        card("fermenter")
            .when(Installed, [PlaceVirus(1)])
            .when(TurnBegan, [PlaceVirus(1)])
            .action([TrashSelfForCredits(2)]),
        card("leech")
            .when(SuccessfulRunOnCentral, [PlaceVirus(1)])
            .paid(VirusCounters(1), [WeakenIce(1)]),
        card("cookbook").may_when(VirusInstalled, [PlaceVirusOnInstalled(1)]),
        card("creative_commission").on_play([GainCredits(5), LoseClicks(1)]),
        card("jailbreak").on_play([run(Servers::HqOrRd, &[Draw(1), AccessMore(1)])]),
        card("overclock").on_play([PlaceCredits(5), run(Servers::Any, &[])]),
        card("sure_gamble").on_play([GainCredits(9)]),
        card("tread_lightly").on_play([Run(RunPlan {
            servers: Servers::Any,
            rez_cost_increase: 3,
            if_successful: &[],
        })]),
        card("vrcation").on_play([Draw(4), LoseClicks(1)]),
        card("docklands_pass").always(FirstHqBreach(1)),
        card("pennyshaver")
            .always(Memory(1))
            .when(SuccessfulRun, [PlaceCredits(1)])
            .action([PlaceCredits(1), TakeCredits(u32::MAX)]),
        card("carmen")
            .always(CheaperAfterSuccessfulRun(2))
            .interface(
                Credits(1),
                [Break {
                    up_to: 1,
                    kind: Some(Sentry),
                }],
            )
            .paid(Credits(2), [AddStrength(3)]),
        card("cleaver")
            .interface(
                Credits(1),
                [Break {
                    up_to: 2,
                    kind: Some(Barrier),
                }],
            )
            .paid(Credits(2), [AddStrength(1)]),
        card("mayfly")
            .interface(
                Credits(1),
                [
                    Break {
                        up_to: 1,
                        kind: None,
                    },
                    TrashSelfAfterRun,
                ],
            )
            .paid(Credits(1), [AddStrength(1)]),
        card("unity")
            .interface(
                Credits(1),
                [Break {
                    up_to: 1,
                    kind: Some(CodeGate),
                }],
            )
            .paid(Credits(1), [AddStrengthPerIcebreaker]),
        card("red_team")
            .when(Installed, [PlaceCredits(12)])
            .when(Emptied, [TrashSelf])
            .action([run(Servers::CentralNotRunThisTurn, &[TakeCredits(3)])]),
        card("smartware_distributor")
            .action([PlaceCredits(3)])
            .when(TurnBegan, [TakeCredits(1)]),
        card("telework_contract")
            .when(Installed, [PlaceCredits(9)])
            .when(Emptied, [TrashSelf])
            .action_once_per_turn([TakeCredits(3)]),
        card("verbal_plasticity").always(FirstBasicDraw(2)),
    ]
}

fn corp() -> Vec<CardDef> {
    vec![
        card("the_syndicate_profit_over_principle"),
        card("weyland_consortium_built_to_last").when(AdvancedUntouched, [GainCredits(2)]),
        card("above_the_law").may_when(Scored, [TrashResource]),
        card("clearinghouse")
            .always(Advanceable)
            .may_when(TurnBegan, [TrashSelfForMeatDamage]),
        card("ballista").subroutine([CorpPicks(&[&[TrashProgram], &[EndRun]])]),
        card("pharos")
            .always(Advanceable)
            .always(StrengthWhenAdvanced {
                counters: 3,
                strength: 5,
            })
            .subroutine([GiveTags(1)])
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("retribution")
            .always(OnlyIfTagged)
            .on_play([TrashProgramOrHardware]),
        card("malapert_data_vault").may_when(ScoredHere, [SearchForNonAgenda]),
        card("offworld_office").when(Scored, [GainCredits(7)]),
        card("send_a_message")
            .may_when(Scored, [RezIceForFree])
            .may_when(Stolen, [RezIceForFree]),
        card("superconducting_hub")
            .may_when(Scored, [Draw(2)])
            .always(HandSize(2)),
        card("nico_campaign")
            .when(Rezzed, [PlaceCredits(9)])
            .when(Emptied, [TrashSelf, Draw(1)])
            .when(TurnBegan, [TakeCredits(3)]),
        card("regolith_mining_license")
            .when(Rezzed, [PlaceCredits(15)])
            .when(Emptied, [TrashSelf])
            .action([TakeCredits(3)]),
        card("urtica_cipher")
            .always(Advanceable)
            .when(AccessedWhileInstalled, [NetDamagePlusAdvancement(2)]),
        card("bran_1_0")
            .paid(
                LosingClicks(1),
                [Break {
                    up_to: 1,
                    kind: None,
                }],
            )
            .subroutine([MayInstallIceInward])
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("diviner").subroutine([NetDamage(1), EndRunIf(DamageTrashedOddCost)]),
        card("karuna")
            .subroutine([NetDamage(2), MayJackOut])
            .subroutine([NetDamage(2)]),
        card("palisade")
            .always(StrengthOnRemote(2))
            .subroutine([EndRun]),
        card("ping")
            .when(RezzedDuringRunHere, [GiveTags(1)])
            .subroutine([EndRun]),
        card("tithe")
            .subroutine([NetDamage(1)])
            .subroutine([GainCredits(1)]),
        card("whitespace")
            .subroutine([RunnerLosesCredits(3)])
            .subroutine([EndRunIf(RunnerCreditsAtMost(6))]),
        card("government_subsidy").on_play([GainCredits(15)]),
        card("hedge_fund").on_play([GainCredits(9)]),
        card("seamless_launch").on_play([PlaceAdvancement(2)]),
        card("manegarm_skunkworks").when(
            ServerApproached,
            [EndRunUnlessPaid(&[Clicks(2), Credits(5)])],
        ),
    ]
}
