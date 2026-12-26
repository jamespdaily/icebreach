//! Playing a game up to some position by following a script, and opponents that
//! do the same few things whatever happens.

use icebreach_engine::{
    Choice, Counter, DecisionKind, Destination, Game, ObjectId, ServerId, Side, View,
};

use crate::runner::Runner;
use crate::scoreboard::Player;

/// What someone spends a click on.
#[derive(Clone, Copy, Debug)]
pub enum Move {
    Install(&'static str, Destination),
    Play(&'static str),
    /// Advances the first copy of this card. An agenda is scored as soon as it
    /// can be.
    Advance(&'static str),
    Run(ServerId),
    Draw,
    /// Takes credits for the rest of the turn.
    Wait,
}

/// Makes these moves, whoever's they are, and nothing else that there is to
/// choose, but the Corp rezzes ice that is run into. Stops where the next click
/// would be spent. Returns nothing if one of them can't be made.
pub fn follow(game: &mut Game, moves: &[Move]) -> Option<()> {
    let mut moves = moves.iter();
    let mut waiting = None;
    loop {
        let decision = game.decision()?;
        let score = |choice: &Choice| matches!(choice, Choice::Score(_));
        let choice = if decision.kind != DecisionKind::Action {
            let mut options = decision.options.iter().copied();
            options
                .find(score)
                .or_else(|| rez_ice(game))
                .unwrap_or_else(|| quiet(&decision.options))
        } else if waiting == Some(game.turn()) {
            Choice::GainCredit
        } else {
            match moves.next() {
                None => return Some(()),
                Some(Move::Install(card, at)) => install(game, card, *at)?,
                Some(Move::Play(card)) => offered(game, card, Choice::Play)?,
                Some(Move::Advance(card)) => {
                    let view = game.view(Side::Corp);
                    let mut there = view.in_servers().filter_map(|it| it.card.known);
                    Choice::Advance(there.find(|it| it.def.id == *card)?.id)
                }
                Some(Move::Run(server)) => Choice::Run(*server),
                Some(Move::Draw) => Choice::Draw,
                Some(Move::Wait) => {
                    waiting = Some(game.turn());
                    Choice::GainCredit
                }
            }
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

/// Rezzing the ice the Runner has come to, if the Corp is asked about it.
fn rez_ice(game: &Game) -> Option<Choice> {
    let decision = game.decision().filter(|it| it.side == Side::Corp)?;
    let view = game.view(Side::Corp);
    view.run.as_ref()?;
    let ice = |id: ObjectId| {
        let mut there = view.in_servers().filter_map(|it| it.card.known);
        there.any(|it| it.id == id && it.def.is_ice())
    };
    let mut options = decision.options.iter().copied();
    options.find(|choice| matches!(choice, Choice::Rez(id) if ice(*id)))
}

/// An opponent that only takes credits, so that the player can take their time.
pub fn waits(game: &Game) -> Choice {
    let options = game.decision().map(|decision| &decision.options);
    quiet(options.expect("somebody is asked"))
}

/// A Corp that takes credits, and rezzes any ice that is run into.
pub fn rezzes(game: &Game) -> Choice {
    rez_ice(game).unwrap_or_else(|| waits(game))
}

/// A Runner that begins every turn with a run on the remote server that looks
/// most like it holds an agenda, and takes credits after that.
pub fn raids(game: &Game) -> Choice {
    let view = game.view(Side::Runner);
    let asked = game.decision().map(|decision| decision.kind);
    if asked == Some(DecisionKind::Action) && view.own.clicks == 4 {
        return bait(&view).map_or(Choice::GainCredit, Choice::Run);
    }
    // They know how to get through ice.
    let breaks = view.run.as_ref().is_some_and(|run| run.encounter.is_some());
    let answer = breaks.then(|| Runner::default().answer(game)).flatten();
    answer.unwrap_or_else(|| waits(game))
}

/// The remote server with the most advanced card in it. The oldest, if there
/// are several.
fn bait(view: &View) -> Option<ServerId> {
    let remotes = view.servers.iter().rev();
    let remotes = remotes.filter(|server| matches!(server.id, ServerId::Remote(_)));
    let looks = remotes.filter_map(|server| {
        let counters = server.root.iter();
        let most = counters.map(|card| card.counters[Counter::Advancement]);
        Some((most.max()?, server.id))
    });
    looks.max_by_key(|(most, _)| *most).map(|(_, id)| id)
}
