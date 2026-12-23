//! System Gateway. So far, every card in the two starter decks, Ping, and
//! everything that belongs to Anarch or Weyland.

use crate::CardType::{
    Agenda, Asset, Event, Hardware, Ice, Identity, Operation, Program, Resource, Upgrade,
};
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
use crate::Side::{Corp, Runner};
use crate::Subtype::{Trojan, Virus};
use crate::Trigger::{
    AccessedWhileInstalled, AdvancedUntouched, Emptied, FirstTrashedWhileAccessing, Installed,
    Rezzed, RezzedDuringRunHere, Scored, ScoredHere, ServerApproached, Stolen, SuccessfulRun,
    SuccessfulRunOnCentral, TurnBegan, VirusInstalled,
};
use crate::{CardDef, CardType, RunPlan, Servers};

const STARTER_IDENTITY: CardType = Identity {
    minimum_deck_size: 30,
};
const IDENTITY: CardType = Identity {
    minimum_deck_size: 40,
};

pub(super) fn cards() -> Vec<CardDef> {
    let mut cards = runner();
    cards.extend(corp());
    cards
}

fn runner() -> Vec<CardDef> {
    let card = |id, title, card_type, cost| CardDef::new(id, title, Runner, card_type, cost);
    let gear = Hardware { console: false };
    let console = Hardware { console: true };
    let icebreaker = |memory, strength| Program {
        memory,
        strength: Some(strength),
    };
    let program = Program {
        memory: 1,
        strength: None,
    };
    let run = |servers, if_successful| {
        Run(RunPlan {
            servers,
            rez_cost_increase: 0,
            if_successful,
        })
    };
    vec![
        card(
            "the_catalyst_convention_breaker",
            "The Catalyst: Convention Breaker",
            STARTER_IDENTITY,
            0,
        ),
        card(
            "rene_loup_arcemont_party_animal",
            "René “Loup” Arcemont: Party Animal",
            IDENTITY,
            0,
        )
        .when(FirstTrashedWhileAccessing, [GainCredits(1), Draw(1)]),
        card("wildcat_strike", "Wildcat Strike", Event, 2)
            .on_play([CorpPicks(&[&[GainCredits(6)], &[Draw(4)]])]),
        card("carnivore", "Carnivore", console, 4)
            .unique()
            .always(Memory(1))
            .trashes_accessed(2),
        card("botulus", "Botulus", program, 2)
            .subtypes([Virus, Trojan])
            .when(Installed, [PlaceVirus(1)])
            .when(TurnBegan, [PlaceVirus(1)])
            .paid(VirusCounters(1), [BreakOnHost]),
        card("buzzsaw", "Buzzsaw", icebreaker(1, 3), 4)
            .interface(
                Credits(1),
                [Break {
                    up_to: 2,
                    kind: Some(CodeGate),
                }],
            )
            .paid(Credits(3), [AddStrength(1)]),
        card("fermenter", "Fermenter", program, 1)
            .subtypes([Virus])
            .when(Installed, [PlaceVirus(1)])
            .when(TurnBegan, [PlaceVirus(1)])
            .action([TrashSelfForCredits(2)]),
        card("leech", "Leech", program, 1)
            .subtypes([Virus])
            .when(SuccessfulRunOnCentral, [PlaceVirus(1)])
            .paid(VirusCounters(1), [WeakenIce(1)]),
        card("cookbook", "Cookbook", Resource, 1)
            .unique()
            .may_when(VirusInstalled, [PlaceVirusOnInstalled(1)]),
        card("creative_commission", "Creative Commission", Event, 1)
            .on_play([GainCredits(5), LoseClicks(1)]),
        card("jailbreak", "Jailbreak", Event, 0)
            .on_play([run(Servers::HqOrRd, &[Draw(1), AccessMore(1)])]),
        card("overclock", "Overclock", Event, 1).on_play([PlaceCredits(5), run(Servers::Any, &[])]),
        card("sure_gamble", "Sure Gamble", Event, 5).on_play([GainCredits(9)]),
        card("tread_lightly", "Tread Lightly", Event, 1).on_play([Run(RunPlan {
            servers: Servers::Any,
            rez_cost_increase: 3,
            if_successful: &[],
        })]),
        card("vrcation", "VRcation", Event, 1).on_play([Draw(4), LoseClicks(1)]),
        card("docklands_pass", "Docklands Pass", gear, 2)
            .unique()
            .always(FirstHqBreach(1)),
        card("pennyshaver", "Pennyshaver", console, 3)
            .unique()
            .always(Memory(1))
            .when(SuccessfulRun, [PlaceCredits(1)])
            .action([PlaceCredits(1), TakeCredits(u32::MAX)]),
        card("carmen", "Carmen", icebreaker(1, 2), 5)
            .always(CheaperAfterSuccessfulRun(2))
            .interface(
                Credits(1),
                [Break {
                    up_to: 1,
                    kind: Some(Sentry),
                }],
            )
            .paid(Credits(2), [AddStrength(3)]),
        card("cleaver", "Cleaver", icebreaker(1, 3), 3)
            .interface(
                Credits(1),
                [Break {
                    up_to: 2,
                    kind: Some(Barrier),
                }],
            )
            .paid(Credits(2), [AddStrength(1)]),
        card("mayfly", "Mayfly", icebreaker(2, 1), 1)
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
        card("unity", "Unity", icebreaker(1, 1), 3)
            .interface(
                Credits(1),
                [Break {
                    up_to: 1,
                    kind: Some(CodeGate),
                }],
            )
            .paid(Credits(1), [AddStrengthPerIcebreaker]),
        card("red_team", "Red Team", Resource, 5)
            .when(Installed, [PlaceCredits(12)])
            .when(Emptied, [TrashSelf])
            .action([run(Servers::CentralNotRunThisTurn, &[TakeCredits(3)])]),
        card(
            "smartware_distributor",
            "Smartware Distributor",
            Resource,
            0,
        )
        .action([PlaceCredits(3)])
        .when(TurnBegan, [TakeCredits(1)]),
        card("telework_contract", "Telework Contract", Resource, 1)
            .when(Installed, [PlaceCredits(9)])
            .when(Emptied, [TrashSelf])
            .action_once_per_turn([TakeCredits(3)]),
        card("verbal_plasticity", "Verbal Plasticity", Resource, 3)
            .unique()
            .always(FirstBasicDraw(2)),
    ]
}

fn corp() -> Vec<CardDef> {
    let card = |id, title, card_type, cost| CardDef::new(id, title, Corp, card_type, cost);
    let asset = |trash_cost| Asset { trash_cost };
    let ice = |id, title, cost, kind, strength| {
        CardDef::new(id, title, Corp, Ice { kind, strength }, cost)
    };
    let agenda = |id, title, requirement, points| {
        CardDef::new(
            id,
            title,
            Corp,
            Agenda {
                requirement,
                points,
            },
            0,
        )
    };
    vec![
        card(
            "the_syndicate_profit_over_principle",
            "The Syndicate: Profit over Principle",
            STARTER_IDENTITY,
            0,
        ),
        card(
            "weyland_consortium_built_to_last",
            "Weyland Consortium: Built to Last",
            IDENTITY,
            0,
        )
        .when(AdvancedUntouched, [GainCredits(2)]),
        agenda("above_the_law", "Above the Law", 3, 2).may_when(Scored, [TrashResource]),
        card("clearinghouse", "Clearinghouse", asset(3), 0)
            .always(Advanceable)
            .may_when(TurnBegan, [TrashSelfForMeatDamage]),
        ice("ballista", "Ballista", 5, Sentry, 4)
            .subroutine([CorpPicks(&[&[TrashProgram], &[EndRun]])]),
        ice("pharos", "Pharos", 7, Barrier, 5)
            .always(Advanceable)
            .always(StrengthWhenAdvanced {
                counters: 3,
                strength: 5,
            })
            .subroutine([GiveTags(1)])
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("retribution", "Retribution", Operation, 1)
            .always(OnlyIfTagged)
            .on_play([TrashProgramOrHardware]),
        card(
            "malapert_data_vault",
            "Malapert Data Vault",
            Upgrade { trash_cost: 4 },
            1,
        )
        .unique()
        .may_when(ScoredHere, [SearchForNonAgenda]),
        agenda("offworld_office", "Offworld Office", 4, 2).when(Scored, [GainCredits(7)]),
        agenda("send_a_message", "Send a Message", 5, 3)
            .may_when(Scored, [RezIceForFree])
            .may_when(Stolen, [RezIceForFree]),
        agenda("superconducting_hub", "Superconducting Hub", 3, 1)
            .may_when(Scored, [Draw(2)])
            .always(HandSize(2)),
        card("nico_campaign", "Nico Campaign", asset(2), 2)
            .when(Rezzed, [PlaceCredits(9)])
            .when(Emptied, [TrashSelf, Draw(1)])
            .when(TurnBegan, [TakeCredits(3)]),
        card(
            "regolith_mining_license",
            "Regolith Mining License",
            asset(3),
            2,
        )
        .when(Rezzed, [PlaceCredits(15)])
        .when(Emptied, [TrashSelf])
        .action([TakeCredits(3)]),
        card("urtica_cipher", "Urtica Cipher", asset(2), 0)
            .always(Advanceable)
            .when(AccessedWhileInstalled, [NetDamagePlusAdvancement(2)]),
        ice("bran_1_0", "Brân 1.0", 6, Barrier, 6)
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
        ice("diviner", "Diviner", 2, CodeGate, 3)
            .subroutine([NetDamage(1), EndRunIf(DamageTrashedOddCost)]),
        ice("karuna", "Karunā", 4, Sentry, 3)
            .subroutine([NetDamage(2), MayJackOut])
            .subroutine([NetDamage(2)]),
        ice("palisade", "Palisade", 3, Barrier, 2)
            .always(StrengthOnRemote(2))
            .subroutine([EndRun]),
        ice("ping", "Ping", 2, Barrier, 1)
            .when(RezzedDuringRunHere, [GiveTags(1)])
            .subroutine([EndRun]),
        ice("tithe", "Tithe", 1, Sentry, 1)
            .subroutine([NetDamage(1)])
            .subroutine([GainCredits(1)]),
        ice("whitespace", "Whitespace", 2, CodeGate, 0)
            .subroutine([RunnerLosesCredits(3)])
            .subroutine([EndRunIf(RunnerCreditsAtMost(6))]),
        card("government_subsidy", "Government Subsidy", Operation, 10).on_play([GainCredits(15)]),
        card("hedge_fund", "Hedge Fund", Operation, 5).on_play([GainCredits(9)]),
        card("seamless_launch", "Seamless Launch", Operation, 1).on_play([PlaceAdvancement(2)]),
        card(
            "manegarm_skunkworks",
            "Manegarm Skunkworks",
            Upgrade { trash_cost: 3 },
            2,
        )
        .unique()
        .when(
            ServerApproached,
            [EndRunUnlessPaid(&[Clicks(2), Credits(5)])],
        ),
    ]
}
