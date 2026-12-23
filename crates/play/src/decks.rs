use icebreach_engine::{Deck, Setup};

/// Who plays whom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Matchup {
    /// The two System Gateway starter decks, which belong to no faction.
    #[default]
    Starter,
    /// Loup against Weyland, each with a 40-card deck of their own that keeps
    /// to the rules for building one.
    AnarchAgainstWeyland,
}

impl Matchup {
    /// The decks, and the points that win a game between them.
    pub fn setup(self, seed: u64) -> Setup {
        match self {
            Self::Starter => starter_setup(seed, POINTS_TO_WIN),
            Self::AnarchAgainstWeyland => faction_setup(seed),
        }
    }
}

/// Each deck spends at most its identity's 15 influence, which the comments
/// count. The Corp's has the 18 agenda points that 40 cards call for [1.4.6a].
fn faction_setup(seed: u64) -> Setup {
    let corp = Deck::new("weyland_consortium_built_to_last")
        .with("above_the_law", 1)
        .with("offworld_office", 3)
        .with("send_a_message", 3)
        .with("superconducting_hub", 1)
        .with("clearinghouse", 2)
        .with("nico_campaign", 2) // 4
        .with("regolith_mining_license", 3)
        .with("ballista", 2)
        .with("bran_1_0", 2) // 4
        .with("palisade", 3)
        .with("pharos", 2)
        .with("ping", 2) // 4
        .with("tithe", 2)
        .with("whitespace", 2)
        .with("government_subsidy", 2)
        .with("hedge_fund", 3)
        .with("retribution", 2)
        .with("seamless_launch", 1) // 2
        .with("malapert_data_vault", 2);
    let runner = Deck::new("rene_loup_arcemont_party_animal")
        .with("jailbreak", 3)
        .with("overclock", 2)
        .with("sure_gamble", 3)
        .with("tread_lightly", 1) // 1
        .with("wildcat_strike", 3)
        .with("carnivore", 2)
        .with("docklands_pass", 1) // 2
        .with("botulus", 2)
        .with("buzzsaw", 2)
        .with("carmen", 2) // 4
        .with("cleaver", 3)
        .with("fermenter", 3)
        .with("leech", 2)
        .with("mayfly", 2)
        .with("cookbook", 2)
        .with("red_team", 1) // 2
        .with("smartware_distributor", 2)
        .with("telework_contract", 2) // 4
        .with("verbal_plasticity", 2);
    Setup {
        seed,
        points_to_win: 7,
        corp,
        runner,
    }
}

/// Points that win a game between the starter decks.
pub const POINTS_TO_WIN: u32 = 6;

/// The two System Gateway starter decks.
pub fn starter_setup(seed: u64, points_to_win: u32) -> Setup {
    let corp = Deck::new("the_syndicate_profit_over_principle")
        .with("offworld_office", 3)
        .with("send_a_message", 2)
        .with("superconducting_hub", 2)
        .with("nico_campaign", 2)
        .with("regolith_mining_license", 2)
        .with("urtica_cipher", 2)
        .with("bran_1_0", 2)
        .with("diviner", 2)
        .with("karuna", 2)
        .with("palisade", 3)
        .with("tithe", 2)
        .with("whitespace", 2)
        .with("government_subsidy", 2)
        .with("hedge_fund", 3)
        .with("seamless_launch", 2)
        .with("manegarm_skunkworks", 1);
    let runner = Deck::new("the_catalyst_convention_breaker")
        .with("creative_commission", 2)
        .with("jailbreak", 3)
        .with("overclock", 2)
        .with("sure_gamble", 3)
        .with("tread_lightly", 2)
        .with("vrcation", 2)
        .with("docklands_pass", 1)
        .with("pennyshaver", 1)
        .with("carmen", 2)
        .with("cleaver", 2)
        .with("mayfly", 2)
        .with("unity", 2)
        .with("red_team", 1)
        .with("smartware_distributor", 2)
        .with("telework_contract", 2)
        .with("verbal_plasticity", 1);
    Setup {
        seed,
        points_to_win,
        corp,
        runner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icebreach_engine::{CardType, cards};

    #[test]
    fn the_faction_decks_are_legal_apart_from_influence_which_nothing_checks_yet() {
        let Setup { corp, runner, .. } = faction_setup(1);
        for deck in [&corp, &runner] {
            let size: usize = deck.cards.iter().map(|(_, copies)| copies).sum();
            assert_eq!(size, 40, "{}", deck.identity);
            assert!(deck.cards.iter().all(|(_, copies)| *copies <= 3));
        }
        let points = |(card, copies): &(String, usize)| match cards::find(card)
            .expect("a real card")
            .card_type
        {
            CardType::Agenda { points, .. } => points as usize * copies,
            _ => 0,
        };
        assert_eq!(corp.cards.iter().map(points).sum::<usize>(), 18);
    }
}
