//! The traffic office's returns: what each train has been earning and where trains have been
//! meeting, over the last twelve months. Estimates of what an improvement is worth rest on these.

use crate::ME;
use rail_core::num::{Money, TICKS_PER_YEAR};
use rail_core::world::Game;
use std::collections::{BTreeMap, VecDeque};

const MONTH: u64 = TICKS_PER_YEAR / 12;

struct Return {
    tick: u64,
    earned: BTreeMap<u32, Money>,
    meets: BTreeMap<u32, u32>,
}

#[derive(Default)]
pub(crate) struct Books {
    returns: VecDeque<Return>,
}

impl Books {
    /// Takes a return if a month has passed since the last.
    pub(crate) fn note(&mut self, game: &Game) {
        let w = game.world();
        if self
            .returns
            .back()
            .is_some_and(|r| w.tick < r.tick.saturating_add(MONTH))
        {
            return;
        }
        self.returns.push_back(Return {
            tick: w.tick,
            earned: w
                .trains
                .iter()
                .filter(|(_, t)| t.owner == ME)
                .map(|(&id, t)| (id, t.earned))
                .collect(),
            meets: w.congestion.clone(),
        });
        while self.returns.len() > 13 {
            self.returns.pop_front();
        }
    }

    fn yearly(amount: i64, since: u64, now: u64) -> i64 {
        // A very short record would exaggerate: count it as a quarter at least.
        let span = now.saturating_sub(since).max(TICKS_PER_YEAR / 4);
        let span = i64::try_from(span).unwrap_or(i64::MAX);
        amount.saturating_mul(i64::try_from(TICKS_PER_YEAR).unwrap_or(0)) / span
    }

    /// A train's takings a year, going by its recent record.
    pub(crate) fn earnings(&self, game: &Game, train: u32) -> Money {
        let w = game.world();
        let Some(now) = w.trains.get(&train) else {
            return 0;
        };
        self.returns
            .iter()
            .find_map(|r| Some((r.tick, *r.earned.get(&train)?)))
            .map_or(0, |(since, then)| {
                Self::yearly(now.earned - then, since, w.tick)
            })
    }

    /// Head-on meets a year on a stretch.
    pub(crate) fn meets(&self, game: &Game, segment: u32) -> u32 {
        let w = game.world();
        let now = w.congestion.get(&segment).copied().unwrap_or(0);
        let Some(first) = self.returns.front() else {
            return 0;
        };
        let then = first.meets.get(&segment).copied().unwrap_or(0);
        let n = Self::yearly(i64::from(now.saturating_sub(then)), first.tick, w.tick);
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// Starts a stretch's count afresh, after it has been rebuilt.
    pub(crate) fn clear(&mut self, segment: u32, count: u32) {
        for r in &mut self.returns {
            r.meets.insert(segment, count);
        }
    }
}
