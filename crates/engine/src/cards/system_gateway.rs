use crate::Effect::{Draw, GainCredits, LoseClicks};
use crate::{CardDef, Side};

pub(super) fn cards() -> Vec<CardDef> {
    vec![
        CardDef::identity(
            "the_catalyst_convention_breaker",
            "The Catalyst: Convention Breaker",
            Side::Runner,
            30,
        ),
        CardDef::event("creative_commission", "Creative Commission")
            .cost(1)
            .on_play([GainCredits(5), LoseClicks(1)]),
        CardDef::event("vrcation", "VRcation")
            .cost(1)
            .on_play([Draw(4), LoseClicks(1)]),
        CardDef::event("sure_gamble", "Sure Gamble")
            .cost(5)
            .on_play([GainCredits(9)]),
        CardDef::identity(
            "the_syndicate_profit_over_principle",
            "The Syndicate: Profit over Principle",
            Side::Corp,
            30,
        ),
        CardDef::operation("government_subsidy", "Government Subsidy")
            .cost(10)
            .on_play([GainCredits(15)]),
        CardDef::operation("hedge_fund", "Hedge Fund")
            .cost(5)
            .on_play([GainCredits(9)]),
    ]
}
