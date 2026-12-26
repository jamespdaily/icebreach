//! Playing a game up to some position by following a script.

use icebreach_engine::{Choice, DecisionKind, Destination, Game, ObjectId};

/// What someone spends a click on.
#[derive(Clone, Copy, Debug)]
pub enum Move {
    Install(&'static str, Destination),
}

/// Makes these moves, whoever's they are, and nothing else that there is to
/// choose. Stops where the next click would be spent. Returns nothing if one of
/// them can't be made.
pub fn follow(game: &mut Game, moves: &[Move]) -> Option<()> {
    let mut moves = moves.iter();
    loop {
        let decision = game.decision()?;
        let choice = if decision.kind == DecisionKind::Action {
            match moves.next() {
                None => return Some(()),
                Some(Move::Install(card, at)) => install(game, card, *at)?,
            }
        } else {
            quiet(&decision.options)
        };
        game.choose(choice).ok()?;
    }
}

/// The option that does the least.
pub fn quiet(options: &[Choice]) -> Choice {
    let calm = [
        Choice::Keep,
        Choice::Pass,
        Choice::Done,
        Choice::GainCredit,
        Choice::EndTurn,
    ];
    let choice = calm.into_iter().find(|choice| options.contains(choice));
    choice.unwrap_or(options[0])
}

/// Installing a card from hand there, if that can be done.
pub fn install(game: &Game, card: &str, at: Destination) -> Option<Choice> {
    offered(game, card, |card| Choice::Install { card, at })
}

/// What this makes of the first copy of a card in hand, if that is on offer.
pub fn offered(game: &Game, card: &str, choice: impl Fn(ObjectId) -> Choice) -> Option<Choice> {
    let decision = game.decision()?;
    let hand = game.view(decision.side).own.hand;
    let mut copies = hand.iter().filter(|c| c.def.id == card);
    copies
        .next()
        .map(|card| choice(card.id))
        .filter(|choice| decision.options.contains(choice))
}
