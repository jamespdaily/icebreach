use icebreach_engine::{Choice, DecisionKind, Deck, Destination, Game, ServerId, Setup, Side};

/// The deal where the script below leads to a turn worth playing.
const SEED: u64 = 81_423;

/// The turn the player takes over on, counted across both players.
const PLAYER_TURN: u32 = 6;

/// The two starter decks, a few turns in. The Corp will score next turn, and
/// the next agenda wins.
pub fn start() -> Game {
    play_to_the_turn(SEED).expect("the scenario's seed follows its script")
}

pub(crate) fn play_to_the_turn(seed: u64) -> Option<Game> {
    let (mut game, _) = Game::new(starter_setup(seed)).ok()?;
    loop {
        let decision = game.decision()?;
        let view = game.view(decision.side);
        if decision.kind != DecisionKind::Action {
            let calm = [Choice::Keep, Choice::Pass, Choice::Done];
            let choice = calm.into_iter().find(|c| decision.options.contains(c));
            game.choose(choice.unwrap_or(decision.options[0])).ok()?;
            continue;
        }
        if view.turn == PLAYER_TURN {
            return Some(game);
        }
        let choice = match decision.side {
            Side::Corp => corp_action(&game, view.turn, view.own.clicks)?,
            Side::Runner => runner_action(&game),
        };
        game.choose(choice).ok()?;
    }
}

/// Brân 1.0 behind Karunā, and an agenda one advancement short.
fn corp_action(game: &Game, turn: u32, clicks: u32) -> Option<Choice> {
    let remote = Destination::Server(ServerId::Remote(1));
    let advance = |game: &Game| {
        let options = &game.decision()?.options;
        options
            .iter()
            .copied()
            .find(|c| matches!(c, Choice::Advance(_)))
    };
    match (turn, clicks) {
        (1 | 3, 3) => play(game, "hedge_fund"),
        (1, 2) => install(game, "bran_1_0", Destination::NewRemote),
        (1, 1) => install(game, "karuna", remote),
        (3, 2) => install(game, "offworld_office", remote),
        (3, 1) | (5, 2 | 3) => advance(game),
        _ => Some(Choice::GainCredit),
    }
}

/// Sets up without running, as a careful beginner might.
fn runner_action(game: &Game) -> Choice {
    let hand = game.view(Side::Runner).own.hand;
    play(game, "sure_gamble")
        .or_else(|| install(game, "cleaver", Destination::Rig))
        .or_else(|| install(game, "telework_contract", Destination::Rig))
        .or_else(|| (hand.len() < 5).then_some(Choice::Draw))
        .unwrap_or(Choice::GainCredit)
}

fn play(game: &Game, card: &str) -> Option<Choice> {
    offered(game, card, Choice::Play)
}

fn install(game: &Game, card: &str, at: Destination) -> Option<Choice> {
    offered(game, card, |card| Choice::Install { card, at })
}

fn offered(
    game: &Game,
    card: &str,
    choice: impl Fn(icebreach_engine::ObjectId) -> Choice,
) -> Option<Choice> {
    let decision = game.decision()?;
    let hand = game.view(decision.side).own.hand;
    let mut copies = hand.iter().filter(|c| c.def.id == card);
    copies
        .next()
        .map(|card| choice(card.id))
        .filter(|choice| decision.options.contains(choice))
}

fn starter_setup(seed: u64) -> Setup {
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
        // The next agenda wins, whoever gets it.
        points_to_win: 1,
        corp,
        runner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icebreach_engine::{Card, CardType};

    /// Lists the deals the script can follow, for choosing [`SEED`].
    #[test]
    #[ignore = "a tool, not a check"]
    fn list_seeds() {
        let mut found = 0;
        for seed in 1..100_000 {
            let Some(game) = play_to_the_turn(seed) else {
                continue;
            };
            let view = game.view(Side::Runner);
            let names = |cards: Vec<&'static str>| cards.join(" ");
            let hand: Vec<_> = view.own.hand.iter().map(|c| c.def.id).collect();
            let rig: Vec<_> = view
                .rig
                .iter()
                .filter_map(|c| c.card.known)
                .map(|c| c.def.id)
                .collect();
            let corp = game.view(Side::Corp).own.hand;
            let agenda = |c: &Card| matches!(c.def.card_type, CardType::Agenda { .. });
            let wanted = rig.contains(&"cleaver")
                && hand.contains(&"carmen")
                && hand.contains(&"overclock")
                && !hand.contains(&"tread_lightly")
                && hand.len() == 5
                && !corp.iter().any(agenda);
            if !wanted {
                continue;
            }
            println!(
                "{seed}: you {}, corp {} | {} | {}",
                view.own.credits,
                view.opponent.credits,
                names(rig),
                names(hand)
            );
            found += 1;
            if found == 60 {
                break;
            }
        }
    }
}
