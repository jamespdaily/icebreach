//! Plays many games between the simple players and prints one line for each.
//! A change that should not alter how the game plays must not alter these.

use icebreach_engine::{Game, Side};
use icebreach_play::scoreboard::Player;
use icebreach_play::{Matchup, Runner, Scripted};

fn main() {
    let games = std::env::args().nth(1);
    let games = games.and_then(|games| games.parse().ok()).unwrap_or(100);
    for matchup in [Matchup::Starter, Matchup::AnarchAgainstWeyland] {
        for (kind, runner) in Runner::kinds().into_iter().enumerate() {
            for seed in 1..=games {
                let (mut game, _) = Game::new(matchup.setup(seed)).expect("the decks are legal");
                let mut runner = runner.clone();
                let mut events = 0;
                while let Some(decision) = game.decision() {
                    let choice = match decision.side {
                        Side::Corp => Scripted.answer(&game),
                        Side::Runner => runner.answer(&game),
                    };
                    let choice = choice.expect("a player answers its own decisions");
                    for event in game.choose(choice).expect("players make legal choices") {
                        events += 1;
                        runner.saw(&event.seen_by(Side::Runner));
                    }
                }
                let view = game.view(Side::Corp);
                println!(
                    "{matchup:?} {kind} {seed}: {:?} after {} choices, {events} events, turn {}, \
                     {} and {} credits",
                    game.outcome(),
                    game.choices_made(),
                    game.turn(),
                    view.own.credits,
                    view.opponent.credits,
                );
            }
        }
    }
}
