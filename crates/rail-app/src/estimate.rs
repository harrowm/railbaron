//! What an improvement is likely to be worth over five years: the extra takings, less what it
//! costs to build and to keep up. A surveyor's sum from the traffic returns, quick and rough.

use crate::advice::Offer;
use crate::{App, ME};
use rail_core::num::{Money, TICKS_PER_DAY, TICKS_PER_YEAR};
use rail_core::world::Train;

pub(crate) const YEARS: i64 = 5;
const BP: i64 = 10_000;

/// A prospect: what it costs now, and what it should add in a year after its running costs.
#[derive(Clone, Copy)]
pub(crate) struct Worth {
    pub cost: Money,
    pub yearly: Money,
}

impl Worth {
    pub(crate) fn over_the_term(self) -> Money {
        self.yearly.saturating_mul(YEARS).saturating_sub(self.cost)
    }
}

impl App {
    fn running_year(&self, loco: u16) -> Money {
        self.game
            .defs()
            .locos
            .get(usize::from(loco))
            .map_or(0, |l| l.running_cost_per_day * 365)
    }

    /// My trains whose road lies over a stretch.
    fn users(&self, segment: u32) -> Vec<u32> {
        let w = self.game.world();
        let Some(s) = w.segments.get(segment as usize) else {
            return Vec::new();
        };
        w.trains
            .iter()
            .filter(|(_, t)| t.owner == ME)
            .filter(|(_, t)| {
                let nodes: Vec<u32> = t
                    .orders
                    .iter()
                    .filter_map(|o| w.stations.get(o.station as usize).map(|st| st.node))
                    .collect();
                let [a, b] = nodes[..] else { return false };
                self.game.find_path(ME, a, b).is_some_and(|path| {
                    path.windows(2)
                        .any(|p| (p[0], p[1]) == (s.a, s.b) || (p[0], p[1]) == (s.b, s.a))
                })
            })
            .map(|(&id, _)| id)
            .collect()
    }

    /// Goods of this train's kind waiting where it loads, in train-loads and basis points.
    fn backlog_bp(&self, t: &Train) -> i64 {
        let w = self.game.world();
        let room: u32 = t
            .wagons
            .iter()
            .filter_map(|x| self.game.defs().wagons.get(x.class.index()))
            .map(|d| d.capacity)
            .sum();
        let waiting: u32 = t
            .orders
            .iter()
            .filter_map(|o| w.stations.get(o.station as usize))
            .flat_map(|st| &st.warehouse)
            .filter(|b| {
                let class = self.game.defs().resources.get(usize::from(b.res));
                class.is_some_and(|r| t.wagons.first().is_some_and(|x| x.class == r.wagon))
            })
            .map(|b| b.units)
            .sum();
        i64::from(waiting) * BP / i64::from(room.max(1))
    }

    /// Curing meets on a stretch: the time the trains get back, spent carrying whatever waits.
    fn jam_gain(&self, segment: u32) -> Money {
        let users = self.users(segment);
        let rules = &self.game.defs().rules;
        // Both trains stand for the length of the delay.
        let lost = i64::from(self.books.meets(&self.game, segment))
            * 2
            * i64::from(rules.standoff_base + 10);
        let time = i64::try_from(TICKS_PER_YEAR).unwrap_or(0)
            * i64::try_from(users.len().max(1)).unwrap_or(1);
        let lost_bp = (lost.saturating_mul(BP) / time.max(1)).min(BP / 2);
        users
            .iter()
            .filter_map(|&id| {
                let t = self.game.world().trains.get(&id)?;
                // With little waiting, an idle quarter of an hour costs little.
                let wanted = self.backlog_bp(t).clamp(BP / 4, BP);
                Some(self.books.earnings(&self.game, id) * lost_bp / (BP - lost_bp) * wanted / BP)
            })
            .sum()
    }

    /// A new line with one train: what one train can carry there and back in a year.
    fn line_worth(&self, idea: &rail_ai::Idea) -> Money {
        // The planner reckons on two trains running flat out with everything to themselves;
        // one train starting out does far less, and less still where we already load the goods.
        let taken = self.game.world().trains.values().any(|t| {
            t.owner == ME
                && t.orders.iter().any(|o| {
                    self.game
                        .world()
                        .stations
                        .get(o.station as usize)
                        .is_some_and(|s| {
                            (s.tx - idea.from.0).abs() <= 1 && (s.ty - idea.from.1).abs() <= 1
                        })
                })
        });
        let share = if taken { BP / 20 } else { BP / 4 };
        idea.yearly * share / BP
    }

    pub(crate) fn estimate(&self, offer: &Offer) -> Worth {
        let w = self.game.world();
        let d = self.game.defs();
        match offer {
            Offer::All(cures) => {
                cures
                    .iter()
                    .map(|c| self.estimate(c))
                    .fold(Worth { cost: 0, yearly: 0 }, |a, b| Worth {
                        cost: a.cost + b.cost,
                        yearly: a.yearly + b.yearly,
                    })
            }
            &Offer::Siding { segment } | &Offer::Double { segment } => {
                let double = matches!(offer, Offer::Double { .. });
                let (len, tier) = w
                    .segments
                    .get(segment as usize)
                    .map_or((0, 0), |s| (s.len_m, s.tier));
                let tier = d.tiers.get(usize::from(tier));
                let per_km = tier.map_or(0, |t| t.cost_per_km);
                let upkeep = tier.map_or(0, |t| t.maint_per_km_year);
                let (cost, laid_m, cured) = if double {
                    (len * per_km / 1_000 * 4 / 5, len, BP)
                } else {
                    let loop_m = len / 3;
                    let cost = loop_m * per_km / 1_000 + 2 * d.rules.signal_cost;
                    (cost, loop_m, BP * 2 / 3)
                };
                Worth {
                    cost,
                    yearly: self.jam_gain(segment) * cured / BP - laid_m * upkeep / 1_000,
                }
            }
            &Offer::Enlarge { station } => {
                let calling: Vec<&u32> = w
                    .trains
                    .iter()
                    .filter(|(_, t)| t.orders.iter().any(|o| o.station == station))
                    .map(|(id, _)| id)
                    .collect();
                let takings: Money = calling
                    .iter()
                    .map(|&&id| self.books.earnings(&self.game, id))
                    .sum();
                let here = w.stations.get(station as usize);
                let next = here.and_then(|s| d.station_classes.get(usize::from(s.class) + 1));
                let now = here.and_then(|s| d.station_classes.get(usize::from(s.class)));
                Worth {
                    cost: next.map_or(0, |c| c.cost),
                    yearly: takings / 20
                        - (next.map_or(0, |c| c.upkeep_year) - now.map_or(0, |c| c.upkeep_year)),
                }
            }
            Offer::Train {
                stops,
                loco,
                wagons,
            } => {
                let alike: Vec<Money> = w
                    .trains
                    .iter()
                    .filter(|(_, t)| {
                        t.owner == ME
                            && t.orders.iter().map(|o| o.station).eq(stops.iter().copied())
                    })
                    .map(|(&id, _)| self.books.earnings(&self.game, id))
                    .collect();
                let average =
                    alike.iter().sum::<Money>() / i64::try_from(alike.len().max(1)).unwrap_or(1);
                Worth {
                    cost: self.game.train_price(*loco, wagons),
                    // The newcomer shares the traffic, so it does less well than those there.
                    yearly: average * 3 / 5 - self.running_year(*loco),
                }
            }
            Offer::Service { idea, .. } => {
                // The planner's engine is the best on sale; its running cost is near enough.
                let loco = w
                    .trains
                    .values()
                    .filter(|t| t.owner == ME)
                    .map(|t| t.loco)
                    .max();
                let running = loco.map_or_else(
                    || d.locos.first().map_or(0, |l| l.running_cost_per_day * 365),
                    |l| self.running_year(l),
                );
                let upkeep = idea.cost / 50;
                Worth {
                    cost: idea.cost,
                    yearly: self.line_worth(idea) - running - upkeep,
                }
            }
        }
    }

    /// The days a trial has run, for the player's information.
    pub(crate) fn days_in(ticks: u64) -> u64 {
        ticks / TICKS_PER_DAY
    }
}
