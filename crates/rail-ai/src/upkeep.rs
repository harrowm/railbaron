//! Looking after what is already built: sidings where trains keep meeting, bigger stations where
//! they queue, extra trains where goods pile up, newer engines, and rates.

use crate::Ai;
use crate::opportunity::MAX_PER_STRETCH;
use rail_core::defs::WagonClass;
use rail_core::num::{Money, TICKS_PER_YEAR};
use rail_core::world::{Command, Game, StationId, Train, TrainState};
use std::collections::{BTreeMap, BTreeSet};

/// Most trains on one route.
const MAX_PER_ROUTE: usize = 2;
/// A train is kept if a year's takings reach this percentage of what it costs to keep.
const KEEP_PCT: i64 = 200;

impl Ai {
    pub(crate) fn ease_congestion(&self, game: &mut Game) {
        let w = game.world();
        let trouble: Vec<u32> =
            w.congestion
                .iter()
                .filter(|&(&id, &n)| {
                    let Some(s) = w.segments.get(id as usize) else {
                        return false;
                    };
                    // A stretch that already has a loop beside it is left alone.
                    let looped = w.segments.iter().any(|o| {
                        o.siding && ((o.a, o.b) == (s.a, s.b) || (o.a, o.b) == (s.b, s.a))
                    });
                    s.owner == self.company
                        && n >= self.profile.siding_after
                        && !s.siding
                        && !looped
                        && s.len_m >= 9_000
                })
                .map(|(&id, _)| id)
                .collect();
        for segment in trouble.into_iter().take(2) {
            if self.spare(game) > 0 {
                // A refusal (a train is on it) is simply tried again next time.
                let _ = game.submit(self.company, Command::BuildSiding { segment });
            }
        }
    }

    /// Doubles a stretch where trains go on meeting and there is money to spend.
    pub(crate) fn widen(&self, game: &mut Game) {
        let w = game.world();
        let worst = w
            .congestion
            .iter()
            .filter(|&(&id, &n)| {
                let mine = w
                    .segments
                    .get(id as usize)
                    .is_some_and(|s| s.owner == self.company);
                mine && n >= self.profile.siding_after * 6 && game.twin(id).is_none()
            })
            .max_by_key(|&(_, &n)| n)
            .map(|(&id, _)| id);
        if let Some(segment) = worst.filter(|_| self.spare(game) > 20_000_000) {
            let _ = game.submit(self.company, Command::DoubleTrack { segment });
        }
    }

    fn spare(&self, game: &Game) -> i64 {
        game.world()
            .companies
            .get(self.company as usize)
            .map_or(0, |c| c.cash - self.profile.reserve)
    }

    pub(crate) fn enlarge_stations(&self, game: &mut Game) {
        let w = game.world();
        let queued = w.trains.values().find_map(|t| {
            let waiting = t.owner == self.company && t.state == TrainState::WaitingPlatform;
            waiting
                .then(|| t.orders.get(t.order_idx).map(|o| o.station))
                .flatten()
        });
        let Some(station) = queued else { return };
        let Some(class) = w.stations.get(station as usize).map(|s| s.class + 1) else {
            return;
        };
        if self.spare(game) > 0 {
            let _ = game.submit(self.company, Command::UpgradeStation { station, class });
        }
    }

    /// Buys a second (third, fourth) train where a loading point is overflowing.
    pub(crate) fn add_trains(&self, game: &mut Game) {
        let busy = self.traffic(game);
        let w = game.world();
        let mut routes: BTreeMap<(u32, u32, usize), Vec<u32>> = BTreeMap::new();
        for (&id, t) in &w.trains {
            if let (true, [a, b]) = (t.owner == self.company, t.orders.as_slice()) {
                let class = t.wagons.first().map_or(0, |x| x.class.index());
                routes
                    .entry((a.station, b.station, class))
                    .or_default()
                    .push(id);
            }
        }
        let busy = routes.into_iter().find_map(|((a, b, class), ids)| {
            let first = w.trains.get(ids.first()?)?;
            let wagon = WagonClass::ALL.get(class).copied()?;
            let cap = game.defs().wagons.get(class).map_or(10, |d| d.capacity);
            let load = cap * u32::try_from(first.wagons.len()).ok()?;
            let waiting: u32 = w
                .stations
                .get(a as usize)?
                .warehouse
                .iter()
                .filter(|x| {
                    game.defs()
                        .resources
                        .get(usize::from(x.res))
                        .is_some_and(|r| r.wagon == wagon)
                })
                .map(|x| x.units)
                .sum();
            let room = self
                .path_between(game, a, b)
                .iter()
                .all(|n| busy.get(n).is_none_or(|&t| t < MAX_PER_STRETCH));
            (room && waiting > load * 2 && ids.len() < MAX_PER_ROUTE && first.earned > 0).then(
                || {
                    (
                        [a, b],
                        first.wagons.iter().map(|x| x.class).collect::<Vec<_>>(),
                    )
                },
            )
        });
        let Some((stops, wagons)) = busy else { return };
        if let Some(loco) = self.pick_loco(game, self.spare(game) / 2) {
            self.put_on_train(game, stops, loco, wagons);
        }
    }

    /// Replaces one engine that is out of date, when its train is standing empty.
    pub(crate) fn renew_fleet(&self, game: &mut Game) {
        let w = game.world();
        let d = game.defs();
        let year = game.year();
        let budget = self.spare(game) / 2;
        let stale = w.trains.iter().find_map(|(&id, t)| {
            let old = d.locos.get(usize::from(t.loco))?;
            let empty = t.wagons.iter().all(|x| x.units() == 0);
            let [a, b] = t.orders.as_slice() else {
                return None;
            };
            let new = self.pick_loco(game, budget)?;
            let better = d.locos.get(usize::from(new))?;
            let worth = old.retire_year < year && better.intro_year > old.intro_year
                || better.power_w > old.power_w * 2;
            let standing = matches!(t.state, TrainState::Loading { .. });
            (t.owner == self.company && empty && standing && worth).then(|| {
                (
                    id,
                    new,
                    [a.station, b.station],
                    t.wagons.iter().map(|x| x.class).collect::<Vec<_>>(),
                )
            })
        });
        let Some((train, loco, stops, mut wagons)) = stale else {
            return;
        };
        let most = d
            .locos
            .get(usize::from(loco))
            .map_or(1, |l| usize::from(l.max_wagons));
        wagons.truncate(most);
        if game
            .submit(self.company, Command::SellTrain { train })
            .is_ok()
        {
            self.put_on_train(game, stops, loco, wagons);
        }
    }

    /// Cuts rates where a rival's station draws on the same works or town.
    pub(crate) fn set_rates(&self, game: &mut Game) {
        let w = game.world();
        let rival = |ids: &[u32]| {
            let owned = |mine: bool| {
                ids.iter().any(|&s| {
                    w.stations
                        .get(s as usize)
                        .is_some_and(|s| (s.owner == self.company) == mine)
                })
            };
            owned(true) && owned(false)
        };
        let contested = w.industries.iter().any(|i| rival(&i.stations))
            || w.cities.iter().any(|c| rival(&c.stations));
        let bp = if contested {
            self.profile.contest_tariff_bp
        } else {
            10_000
        };
        if w.companies
            .get(self.company as usize)
            .is_some_and(|c| c.tariff_bp != bp)
        {
            let _ = game.submit(self.company, Command::SetTariff { bp });
        }
    }

    /// Borrows to cover an overdraft rather than drift into bankruptcy.
    pub(crate) fn stay_solvent(&self, game: &mut Game) {
        let Some(c) = game.world().companies.get(self.company as usize) else {
            return;
        };
        let room = game.credit_limit(self.company) - c.loan;
        let amount = (1_000_000 - c.cash).min(room);
        if c.cash < 0 && amount > 0 {
            let _ = game.submit(self.company, Command::TakeLoan { amount });
        }
    }

    pub(crate) fn repay(&self, game: &mut Game) {
        let Some(c) = game.world().companies.get(self.company as usize) else {
            return;
        };
        let amount = c.loan.min(c.cash - self.profile.reserve * 3);
        if amount > 0 {
            let _ = game.submit(self.company, Command::RepayLoan { amount });
        }
    }

    /// Once a year, takes off any train that did not earn enough against what it costs to keep
    /// (engine, and its share of the line and stations), and remembers not to try that traffic
    /// again.
    pub(crate) fn cull_losers(&mut self, game: &mut Game) {
        let now = game.world().tick;
        let costs = self.keep_costs(game);
        let mut losers = Vec::new();
        for (&id, t) in &game.world().trains {
            if t.owner != self.company {
                continue;
            }
            let (since, then) = *self.takings.entry(id).or_insert((now, t.earned));
            if now - since < TICKS_PER_YEAR {
                continue;
            }
            let cost = costs.get(&id).copied().unwrap_or(0);
            if t.earned - then < cost.saturating_mul(KEEP_PCT) / 100 {
                losers.push(id);
            }
            self.takings.insert(id, (now, t.earned));
        }
        for train in losers {
            self.abandon(game, train);
            let _ = game.submit(self.company, Command::SellTrain { train });
        }
        self.takings
            .retain(|id, _| game.world().trains.contains_key(id));
    }

    /// The stretches a train runs over between its stops, as pairs of nodes.
    fn route(&self, game: &Game, t: &Train) -> BTreeSet<(u32, u32)> {
        let w = game.world();
        let node = |s: StationId| w.stations.get(s as usize).map(|s| s.node);
        let mut legs = BTreeSet::new();
        for (i, order) in t.orders.iter().enumerate() {
            let next = t.orders.get((i + 1) % t.orders.len());
            let (Some(mut from), Some(to)) =
                (node(order.station), next.and_then(|o| node(o.station)))
            else {
                continue;
            };
            for step in game.find_path(self.company, from, to).unwrap_or_default() {
                legs.insert((from.min(step), from.max(step)));
                from = step;
            }
        }
        legs
    }

    /// What each of our trains costs a year: its running, and its share of the maintenance of
    /// every stretch and station it uses, split among the trains using them.
    fn keep_costs(&self, game: &Game) -> BTreeMap<u32, Money> {
        let w = game.world();
        let d = game.defs();
        let ours = || w.trains.iter().filter(|(_, t)| t.owner == self.company);
        let mut costs = BTreeMap::new();
        let mut legs: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
        let mut calls: BTreeMap<StationId, Vec<u32>> = BTreeMap::new();
        for (&id, t) in ours() {
            let engine = d.locos.get(usize::from(t.loco));
            costs.insert(id, engine.map_or(0, |l| l.running_cost_per_day * 365));
            for leg in self.route(game, t) {
                legs.entry(leg).or_default().push(id);
            }
            let stops: BTreeSet<StationId> = t.orders.iter().map(|o| o.station).collect();
            for stop in stops {
                calls.entry(stop).or_default().push(id);
            }
        }
        let mut share = |users: &[u32], upkeep: Money| {
            let each = upkeep / i64::try_from(users.len().max(1)).unwrap_or(1);
            for id in users {
                if let Some(c) = costs.get_mut(id) {
                    *c = c.saturating_add(each);
                }
            }
        };
        for s in w.segments.iter().filter(|s| s.owner == self.company) {
            if let Some(users) = legs.get(&(s.a.min(s.b), s.a.max(s.b))) {
                let rate = d
                    .tiers
                    .get(usize::from(s.tier))
                    .map_or(0, |t| t.maint_per_km_year);
                share(users, s.len_m.saturating_mul(rate) / 1_000);
            }
        }
        for (stop, users) in &calls {
            let class = w.stations.get(*stop as usize).map(|s| usize::from(s.class));
            let upkeep = class.and_then(|c| d.station_classes.get(c));
            share(users, upkeep.map_or(0, |k| k.upkeep_year));
        }
        costs
    }

    /// Once a year, pulls up track no train runs over and closes stations no train calls at, so
    /// that nothing is maintained for nothing.
    pub(crate) fn clear_unused(&mut self, game: &mut Game) {
        let now = game.world().tick;
        if now - self.cleared < TICKS_PER_YEAR {
            return;
        }
        self.cleared = now;
        let w = game.world();
        let mut used = BTreeSet::new();
        let mut called = BTreeSet::new();
        for t in w.trains.values().filter(|t| t.owner == self.company) {
            used.extend(self.route(game, t));
            called.extend(t.orders.iter().map(|o| o.station));
        }
        let spare: Vec<u32> = (0u32..)
            .zip(&w.segments)
            .filter(|(_, s)| {
                s.owner == self.company && !used.contains(&(s.a.min(s.b), s.a.max(s.b)))
            })
            .map(|(id, _)| id)
            .collect();
        let shut: Vec<StationId> = (0u32..)
            .zip(&w.stations)
            .filter(|(id, s)| s.owner == self.company && !called.contains(id))
            .map(|(id, _)| id)
            .collect();
        for segment in spare {
            let _ = game.submit(self.company, Command::RemoveTrack { segment });
        }
        for station in shut {
            let _ = game.submit(self.company, Command::RemoveStation { station });
        }
    }

    /// Records a failed traffic so that it is not reopened.
    fn abandon(&mut self, game: &Game, train: u32) {
        let w = game.world();
        let Some(t) = w.trains.get(&train) else {
            return;
        };
        let ends: Vec<(i32, i32)> = t
            .orders
            .iter()
            .filter_map(|o| w.stations.get(o.station as usize).map(|s| (s.tx, s.ty)))
            .collect();
        let Some(class) = t.wagons.first().map(|x| x.class) else {
            return;
        };
        if let [a, b] = ends.as_slice() {
            for (res, def) in (0u16..).zip(&game.defs().resources) {
                if def.wagon == class {
                    self.failed.push((res, *a, *b));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Director, Profile};
    use rail_core::world::{LoadMode, Order};

    fn owned(game: &Game) -> (usize, usize) {
        let w = game.world();
        let track = w.segments.iter().filter(|s| s.owner == 1).count();
        let stations = w.stations.iter().filter(|s| s.owner == 1).count();
        (track, stations)
    }

    #[test]
    fn a_line_nobody_uses_is_pulled_up_and_a_used_one_is_kept() {
        let mut game = rail_data::new_game("england", 5).unwrap();
        let mut ai = Ai::new(1, Profile::by_index(0));
        // A line with a train, and a second with stations but nothing running on it.
        for (from, to) in [((31, 48), (37, 44)), ((28, 47), (29, 47))] {
            for tile in [from, to] {
                game.submit(1, Command::BuildStation { tile, class: 1 })
                    .unwrap();
            }
            game.submit(1, Command::BuildTrack { from, to, tier: 0 })
                .unwrap();
        }
        let stop = |tile| game.station_at_tile(tile).unwrap();
        let (a, b) = (stop((31, 48)), stop((37, 44)));
        let engine = ai.pick_loco(&game, 1_000_000).unwrap();
        let train = game.world().next_train;
        let buy = Command::BuyTrain {
            station: a,
            loco: engine,
            wagons: vec![WagonClass::Box],
        };
        game.submit(1, buy).unwrap();
        let orders = [a, b].map(|station| Order {
            station,
            mode: LoadMode::IfAvailable,
        });
        let orders = orders.to_vec();
        game.submit(1, Command::SetOrders { train, orders })
            .unwrap();
        let before = owned(&game);
        // The train bears its share of the line and both its stations.
        let cost = ai.keep_costs(&game)[&train];
        let engine_alone = game.defs().locos[usize::from(engine)].running_cost_per_day * 365;
        assert!(cost > engine_alone, "{cost} against {engine_alone}");

        // Too soon: nothing is touched in the first year.
        ai.clear_unused(&mut game);
        assert_eq!(owned(&game), before);
        let mut idle = Director::default();
        while game.world().tick < TICKS_PER_YEAR {
            idle.step(&mut game, TICKS_PER_YEAR);
        }
        ai.clear_unused(&mut game);
        let after = owned(&game);
        assert_eq!(after.1, 2);
        assert!(after.0 < before.0 && after.0 > 0, "{before:?} {after:?}");
    }
}
