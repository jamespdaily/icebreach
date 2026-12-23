use icebreach_engine::{Deck, Setup};

/// Who plays whom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Matchup {
    /// The two System Gateway starter decks, which belong to no faction.
    #[default]
    Starter,
    /// Loup against Weyland, each with their starter deck filled up to 40
    /// cards. The decks go over the influence limit, because the engine has
    /// too few cards of either faction yet.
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

fn faction_setup(seed: u64) -> Setup {
    let Setup { corp, runner, .. } = starter_setup(seed, 7);
    let corp = Deck {
        identity: "weyland_consortium_built_to_last".to_owned(),
        ..corp
    }
    .with("send_a_message", 1)
    .with("superconducting_hub", 1)
    .with("regolith_mining_license", 1)
    .with("government_subsidy", 1)
    .with("tithe", 1)
    .with("whitespace", 1);
    let runner = Deck {
        identity: "rene_loup_arcemont_party_animal".to_owned(),
        ..runner
    }
    .with("overclock", 1)
    .with("creative_commission", 1)
    .with("tread_lightly", 1)
    .with("carmen", 1)
    .with("cleaver", 1)
    .with("unity", 1)
    .with("mayfly", 1)
    .with("smartware_distributor", 1)
    .with("red_team", 1)
    .with("telework_contract", 1);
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
