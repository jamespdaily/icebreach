//! How good an opponent is.

use crate::thinker::Effort;

/// How hard the opponent is to beat. They all think ahead just as far, and none
/// sees more than a player could. Weaker ones are wrong more often about which
/// choice is better.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    /// For learning the game.
    Easy,
    /// Makes mistakes that can be made use of.
    Normal,
    /// As good as it gets.
    #[default]
    Hard,
}

impl Level {
    /// All of them, from the weakest.
    pub const ALL: [Self; 3] = [Self::Easy, Self::Normal, Self::Hard];

    /// What it is called in files.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Normal => "normal",
            Self::Hard => "hard",
        }
    }

    /// The level that is called this.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.word() == word)
    }

    /// How hard an opponent like this thinks at the table.
    #[must_use]
    pub fn effort(self) -> Effort {
        let best = Effort::at_the_table();
        let hard = self == Self::Hard;
        Effort {
            misjudges: match self {
                Self::Easy => 0.75,
                Self::Normal => 0.4,
                Self::Hard => 0.0,
            },
            narrows: hard,
            finishes: if hard { best.finishes } else { 0 },
            ..best
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_level_is_wrong_less_than_the_one_before() {
        let wrong = Level::ALL.map(|level| level.effort().misjudges);
        assert!(wrong.is_sorted_by(|a, b| a > b), "{wrong:?}");
        assert_eq!(Level::Hard.effort(), Effort::at_the_table());
        for level in Level::ALL {
            assert_eq!(Level::named(level.word()), Some(level));
        }
    }
}
