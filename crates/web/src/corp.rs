use icebreach_engine::{Choice, DecisionKind, Game, Side};

/// Answers for the Corp: score if possible, rez what it can, and keep
/// advancing. The real opponent comes later.
pub fn answer(game: &Game) -> Option<Choice> {
    let decision = game.decision().filter(|d| d.side == Side::Corp)?;
    let pick = |wanted: fn(&Choice) -> bool| decision.options.iter().copied().find(wanted);
    let score = || pick(|c| matches!(c, Choice::Score(_)));
    let rez = || pick(|c| matches!(c, Choice::Rez(_)));
    let advance = || pick(|c| matches!(c, Choice::Advance(_)));
    let choice = match decision.kind {
        DecisionKind::Action => advance().or_else(|| pick(|c| *c == Choice::GainCredit)),
        DecisionKind::Window => score()
            .or_else(rez)
            .or_else(|| pick(|c| *c == Choice::Pass)),
        _ => pick(|c| *c != Choice::Pass),
    };
    choice.or_else(|| decision.options.first().copied())
}
