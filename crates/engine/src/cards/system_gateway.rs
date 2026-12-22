//! System Gateway. Where a card also does something during a run, that part
//! arrives with runs: strength, subroutines, breaking, trash costs, and being
//! accessed. The starter decks' four run cards (Jailbreak, Overclock, Red Team
//! and Tread Lightly) are not here yet, since they would do nothing.

use crate::CardType::{
    Agenda, Asset, Event, Hardware, Ice, Identity, Operation, Program, Resource, Upgrade,
};
use crate::Constant::{Advanceable, FirstBasicDraw, HandSize, Memory};
use crate::Effect::{
    Draw, GainCredits, LoseClicks, PlaceAdvancement, PlaceCredits, RezIceForFree, TakeCredits,
    TrashSelf,
};
use crate::Side::{Corp, Runner};
use crate::Trigger::{Emptied, Installed, Rezzed, Scored, TurnBegan};
use crate::{CardDef, CardType};

const STARTER_IDENTITY: CardType = Identity {
    minimum_deck_size: 30,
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
    let program = |memory| Program { memory };
    vec![
        card(
            "the_catalyst_convention_breaker",
            "The Catalyst: Convention Breaker",
            STARTER_IDENTITY,
            0,
        ),
        card("creative_commission", "Creative Commission", Event, 1)
            .on_play([GainCredits(5), LoseClicks(1)]),
        card("sure_gamble", "Sure Gamble", Event, 5).on_play([GainCredits(9)]),
        card("vrcation", "VRcation", Event, 1).on_play([Draw(4), LoseClicks(1)]),
        card("docklands_pass", "Docklands Pass", gear, 2).unique(),
        card("pennyshaver", "Pennyshaver", console, 3)
            .unique()
            .always(Memory(1))
            .action([PlaceCredits(1), TakeCredits(u32::MAX)]),
        card("carmen", "Carmen", program(1), 5),
        card("cleaver", "Cleaver", program(1), 3),
        card("mayfly", "Mayfly", program(2), 1),
        card("unity", "Unity", program(1), 3),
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
        agenda("offworld_office", "Offworld Office", 4, 2).when(Scored, [GainCredits(7)]),
        agenda("send_a_message", "Send a Message", 5, 3).may_when(Scored, [RezIceForFree]),
        agenda("superconducting_hub", "Superconducting Hub", 3, 1)
            .may_when(Scored, [Draw(2)])
            .always(HandSize(2)),
        card("nico_campaign", "Nico Campaign", Asset, 2)
            .when(Rezzed, [PlaceCredits(9)])
            .when(Emptied, [TrashSelf, Draw(1)])
            .when(TurnBegan, [TakeCredits(3)]),
        card(
            "regolith_mining_license",
            "Regolith Mining License",
            Asset,
            2,
        )
        .when(Rezzed, [PlaceCredits(15)])
        .when(Emptied, [TrashSelf])
        .action([TakeCredits(3)]),
        card("urtica_cipher", "Urtica Cipher", Asset, 0).always(Advanceable),
        card("bran_1_0", "Brân 1.0", Ice, 6),
        card("diviner", "Diviner", Ice, 2),
        card("karuna", "Karunā", Ice, 4),
        card("palisade", "Palisade", Ice, 3),
        card("tithe", "Tithe", Ice, 1),
        card("whitespace", "Whitespace", Ice, 2),
        card("government_subsidy", "Government Subsidy", Operation, 10).on_play([GainCredits(15)]),
        card("hedge_fund", "Hedge Fund", Operation, 5).on_play([GainCredits(9)]),
        card("seamless_launch", "Seamless Launch", Operation, 1).on_play([PlaceAdvancement(2)]),
        card("manegarm_skunkworks", "Manegarm Skunkworks", Upgrade, 2).unique(),
    ]
}
