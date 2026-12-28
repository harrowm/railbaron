//! Difficulty, named for the gradient a line has to climb. Only the player's terms and the pace of
//! the rivals change: the rivals are never given money or takings the player could not have.

use rail_core::defs::{Handicap, ScenarioDef};
use rail_core::num::mul_bp;

/// Every level, easiest first.
pub const LEVELS: [Level; 4] = [Level::Level, Level::Rising, Level::Steep, Level::Summit];

/// How hard the game is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Easy.
    Level,
    /// The standard game.
    Rising,
    /// Hard.
    Steep,
    /// Expert.
    Summit,
}

impl Level {
    /// The word used to choose it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Level => "level",
            Self::Rising => "rising",
            Self::Steep => "steep",
            Self::Summit => "summit",
        }
    }

    /// The level of this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        LEVELS.into_iter().find(|l| l.name() == name)
    }

    /// Starting cash (basis points of the standard), the player's terms, and the rivals' pace.
    fn terms(self) -> (i64, Handicap, u16) {
        let terms = |income_bp, cost_bp, interest_bp, credit_bp| Handicap {
            income_bp,
            cost_bp,
            interest_bp,
            credit_bp,
            think_days: 0,
        };
        match self {
            Self::Level => (20_000, terms(12_500, 8_000, 6_000, 15_000), 30),
            Self::Rising => (10_000, terms(10_000, 10_000, 10_000, 10_000), 10),
            Self::Steep => (7_500, terms(8_000, 13_000, 14_000, 8_000), 7),
            Self::Summit => (6_000, terms(6_500, 16_000, 18_000, 6_000), 4),
        }
    }

    /// Sets a scenario to this level.
    pub(crate) fn apply(self, sc: &mut ScenarioDef) {
        let (cash_bp, player, pace) = self.terms();
        for c in &mut sc.companies {
            if c.is_ai {
                c.handicap.think_days = pace;
            } else {
                c.cash = mul_bp(c.cash, cash_bp);
                c.handicap = player;
            }
        }
    }
}
