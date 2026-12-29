//! Finding and building the best new route: who produces what, who wants it, what the line would
//! cost and what it might earn.

use crate::Ai;
use rail_core::defs::{Category, LocoId, WagonClass};
use rail_core::num::{BP, Money, isqrt};
use rail_core::pricing;
use rail_core::world::{Command, Game, LoadMode, Order, StationId};
use std::collections::BTreeMap;

/// Schemes examined in detail each time.
const SHORT_LIST: usize = 6;
/// Trains a single line can carry before meets swamp it.
pub(crate) const MAX_PER_STRETCH: u32 = 3;

#[derive(Clone, Copy)]
struct Scheme {
    res: u16,
    from: (i32, i32),
    to: (i32, i32),
    /// Units a day on offer.
    supply: i64,
    /// Expected takings in a year.
    yearly: Money,
    /// Rough cost, for ranking.
    rough_cost: Money,
    /// What its trains would cost to keep at work for a year.
    pub(crate) running: Money,
}

impl Ai {
    pub(crate) fn open_route(&mut self, game: &mut Game) {
        let mut schemes = self.schemes(game);
        let Some(budget) = self.budget(game) else {
            return;
        };
        schemes.retain(|s| s.rough_cost <= budget);
        let Some(budget) = self.budget(game) else {
            return;
        };
        schemes.retain(|s| s.rough_cost <= budget);
        schemes.sort_by_key(|s| {
            // Takings less the cost of the money and of keeping a train at work.
            let net = s.yearly - s.rough_cost / 20 - s.running;
            let ret = i128::from(net) * 1_000 / i128::from(s.rough_cost.max(1));
            (-ret, s.res, s.from, s.to)
        });
        // Nothing that cannot pay for its trains, fuel and capital with a margin to spare.
        schemes.retain(|s| s.yearly > s.running * 3 / 2 + s.rough_cost / 10);
        // A railway carries people: while fewer than a third of the trains do, a passenger
        // route that pays goes to the front of the queue.
        if self.wants_passengers(game) {
            schemes.sort_by_key(|s| !is_passengers(game, s.res));
        }
        for s in schemes.into_iter().take(SHORT_LIST) {
            if self.try_build(game, s) {
                return;
            }
        }
    }

    fn wants_passengers(&self, game: &Game) -> bool {
        let coach = WagonClass::Passenger;
        let mine = game
            .world()
            .trains
            .values()
            .filter(|t| t.owner == self.company);
        let (all, carrying) = mine.fold((0, 0), |(all, carrying), t| {
            let people = t.wagons.iter().any(|w| w.class == coach);
            (all + 1, carrying + usize::from(people))
        });
        carrying * 3 <= all
    }

    /// What could be laid out on a new scheme, borrowing included.
    fn budget(&self, game: &Game) -> Option<Money> {
        let co = game.world().companies.get(self.company as usize)?;
        let limit = game.credit_limit(self.company) / 2;
        let headroom = if self.profile.borrows {
            (limit - co.loan).max(0)
        } else {
            0
        };
        let budget = (co.cash - self.profile.reserve).saturating_add(headroom);
        (budget > 0).then_some(budget)
    }

    /// Every pairing of a source with a buyer that is not already worked by this company.
    fn schemes(&self, game: &Game) -> Vec<Scheme> {
        let (w, d) = (game.world(), game.defs());
        let year = game.year();
        let mut sources: Vec<(u16, (i32, i32), i64)> = Vec::new();
        for ind in &w.industries {
            let Some(kind) = d.industries.get(usize::from(ind.kind)) else {
                continue;
            };
            // A mill with nothing coming in offers nothing yet.
            let working = kind.inputs.is_empty() || ind.produced_total > 0;
            if kind.intro_year > year || !working {
                continue;
            }
            for &(res, n) in &kind.outputs {
                let per_day = i64::from(n * u32::from(ind.level)) * 1_440
                    / i64::from(kind.cycle_ticks.max(1));
                sources.push((res, (ind.tx, ind.ty), per_day));
            }
        }
        let people = (0u16..)
            .zip(&d.resources)
            .find(|(_, r)| r.category == Category::Passenger);
        if let Some((res, _)) = people {
            for c in &w.cities {
                sources.push((res, (c.tx, c.ty), c.pop * d.rules.pax_per_100k / 100_000));
            }
        }

        // How much the engine of the day can pull, and how fast it gets about in metres a
        // minute: early engines make long runs poor business.
        let engine = self
            .pick_loco(game, Money::MAX / 4)
            .and_then(|i| d.locos.get(usize::from(i)));
        let load = engine.map_or(20, |l| {
            i64::from(l.max_wagons).min(l.te_n / 1_750).clamp(1, 12) * 10
        });
        // Two engines' wages and repairs for a year, with a quarter again for fuel.
        let running = engine.map_or(0, |l| l.running_cost_per_day * 365 * 5 / 2);
        let pace = engine.map_or(300, |l| l.max_speed_mms * 36 / 1_000).max(1);

        let mut out = Vec::new();
        for (res, from, supply) in sources {
            let Some(def) = d.resources.get(usize::from(res)) else {
                continue;
            };
            // Where it could go, how sure the sale is, and how much a day is wanted there.
            let mut buyers: Vec<((i32, i32), i64, i64)> = Vec::new();
            for ind in &w.industries {
                let kind = d.industries.get(usize::from(ind.kind));
                if kind.is_some_and(|k| k.intro_year <= year && k.inputs.iter().any(|i| i.0 == res))
                {
                    // A works only keeps buying while its own goods are carried away.
                    buyers.push(((ind.tx, ind.ty), 7_000, i64::MAX));
                }
            }
            if def.city_demand {
                let towns = w.cities.iter().filter(|c| c.pop >= def.town_min_pop);
                buyers.extend(towns.map(|c| {
                    let daily = pricing::appetite(c.pop, def.town_share_bp) / 5;
                    ((c.tx, c.ty), BP, daily.max(1))
                }));
            }
            for (to, weight, wanted) in buyers {
                let tried = self.failed.iter().any(|&(r, a, b)| {
                    r == res
                        && (near(a, from, 1) && near(b, to, 1)
                            || near(b, from, 1) && near(a, to, 1))
                });
                if tried
                    || self.rejected.contains(&(res, from, to))
                    || self.already_runs(game, res, from, to)
                {
                    continue;
                }
                let dx = i64::from(to.0 - from.0) * w.terrain.tile_m;
                let dy = i64::from(to.1 - from.1) * w.terrain.tile_m;
                let dist = isqrt(dx * dx + dy * dy);
                if dist < w.terrain.tile_m * 3 {
                    continue;
                }
                // A town can only absorb so much, and two modest trains can shift only so much:
                // a long run means few round trips.
                let round_trip_min = dist.saturating_mul(2) / pace + 240;
                let per_train = load * 1_440 / round_trip_min.max(1);
                let carried = supply.min(120).min(per_train * 2).min(wanted).max(1);
                let per_day = carried.saturating_mul(def.base_price)
                    * pricing::distance_bp(dist, def.category)
                    / BP;
                let mut yearly = per_day * 365 * weight / BP * pricing::era_bp(year) / BP
                    * pricing::travel_bp(def.category, year, game.region())
                    / BP;
                // People travel both ways, so a passenger train earns on the return as well.
                if def.category == Category::Passenger {
                    yearly = yearly * 13 / 10;
                }
                if self.holds_stock(game, res, from) {
                    yearly = yearly * 3 / 2;
                }
                let tier = d
                    .tiers
                    .get(usize::from(game.standard_tier()))
                    .map_or(0, |t| t.cost_per_km);
                let stations = d.station_classes.get(1).map_or(0, |c| c.cost * 2);
                let rough_cost = dist / 1_000 * tier * 6 / 5 + stations + 500_000;
                out.push(Scheme {
                    res,
                    from,
                    to,
                    supply: carried,
                    yearly,
                    rough_cost,
                    running,
                });
            }
        }
        out
    }

    /// True if goods from a place are already piling up at one of our stations.
    fn holds_stock(&self, game: &Game, res: u16, at: (i32, i32)) -> bool {
        game.world().stations.iter().any(|s| {
            s.owner == self.company
                && near((s.tx, s.ty), at, 1)
                && s.warehouse.iter().any(|b| b.res == res)
        })
    }

    fn already_runs(&self, game: &Game, res: u16, from: (i32, i32), to: (i32, i32)) -> bool {
        let w = game.world();
        let Some(def) = game.defs().resources.get(usize::from(res)) else {
            return false;
        };
        w.trains
            .values()
            .filter(|t| t.owner == self.company)
            .any(|t| {
                let carries = t.wagons.iter().any(|x| x.class == def.wagon);
                let calls = |tile| {
                    t.orders.iter().any(|o| {
                        w.stations
                            .get(o.station as usize)
                            .is_some_and(|s| near((s.tx, s.ty), tile, 1))
                    })
                };
                carries && calls(from) && calls(to)
            })
    }

    /// Our station serving a place, or the free tile where one could go.
    fn station_site(&self, game: &Game, at: (i32, i32)) -> Result<StationId, Option<(i32, i32)>> {
        let w = game.world();
        for (id, s) in (0u32..).zip(&w.stations) {
            if s.owner == self.company && near((s.tx, s.ty), at, 1) {
                return Ok(id);
            }
        }
        let free = |p: &(i32, i32)| {
            w.terrain.in_bounds(p.0, p.1)
                && !w.terrain.is_water(p.0, p.1)
                && game.station_at_tile(*p).is_none()
                && w.node_by_tile.get(p).is_none_or(|&n| {
                    w.node_adj.get(n as usize).is_some_and(|adj| {
                        adj.iter().all(|&s| {
                            w.segments
                                .get(s as usize)
                                .is_some_and(|s| s.owner == self.company)
                        })
                    })
                })
        };
        let around = [
            (0, 0),
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
        ];
        Err(around.iter().map(|d| (at.0 + d.0, at.1 + d.1)).find(free))
    }

    /// The engine giving the most power for the money among those on sale.
    pub(crate) fn pick_loco(&self, game: &Game, budget: Money) -> Option<LocoId> {
        (0u16..)
            .zip(&game.defs().locos)
            .filter(|(id, l)| {
                let bears = game
                    .defs()
                    .tiers
                    .get(usize::from(game.standard_tier()))
                    .is_some_and(|t| t.max_axle_kg >= l.axle_kg);
                bears && game.loco_on_sale(*id).is_some() && l.cost <= budget
            })
            .max_by_key(|(_, l)| {
                // Power counts for more than price, or nothing but the smallest would be bought.
                let score = isqrt(l.power_w) * l.power_w / l.cost.max(1);
                (score, l.power_w)
            })
            .map(|(id, _)| id)
    }

    fn try_build(&mut self, game: &mut Game, s: Scheme) -> bool {
        let c = self.company;
        let Some(co) = game.world().companies.get(c as usize) else {
            return false;
        };
        let cash = co.cash;
        let Some(budget) = self.budget(game) else {
            return false;
        };
        let (a, b) = (
            self.station_site(game, s.from),
            self.station_site(game, s.to),
        );
        if a == Err(None) || b == Err(None) || a.is_ok() && a == b {
            return false;
        }
        let tile_of = |site: Result<StationId, Option<(i32, i32)>>, game: &Game| match site {
            Ok(id) => game
                .world()
                .stations
                .get(id as usize)
                .map(|st| (st.tx, st.ty)),
            Err(tile) => tile,
        };
        let (Some(from), Some(to)) = (tile_of(a, game), tile_of(b, game)) else {
            return false;
        };
        let class = 1u8;
        let station_cost = game
            .defs()
            .station_classes
            .get(usize::from(class))
            .map_or(0, |d| d.cost);
        let new_stations = i64::from(a.is_err()) + i64::from(b.is_err());

        let Some(route) = game.plan_route(from, to) else {
            self.rejected.insert((s.res, s.from, s.to));
            return false;
        };
        let tier = game.standard_tier();
        if self.crowded(game, &route) {
            return false;
        }
        let mut track_cost: Money = 0;
        for leg in route.windows(2) {
            let [p, q] = [leg[0], leg[1]];
            if self.owns_leg(game, p, q) {
                continue;
            }
            match game.estimate_track(p, q, tier) {
                Ok(e) => track_cost = track_cost.saturating_add(e.cost),
                Err(_) => {
                    self.rejected.insert((s.res, s.from, s.to));
                    return false;
                }
            }
        }
        let Some(loco) = self.pick_loco(game, budget / 3) else {
            return false;
        };
        let wagons = self.consist(game, loco, s.res, s.supply);
        let outlay = track_cost + station_cost * new_stations + game.train_price(loco, &wagons);
        if outlay > budget || s.yearly * 100 < outlay * self.profile.min_return_pct {
            return false;
        }
        let shortfall = outlay - (cash - self.profile.reserve);
        if shortfall > 0
            && game
                .submit(c, Command::TakeLoan { amount: shortfall })
                .is_err()
        {
            return false;
        }

        let mut ids = [0u32; 2];
        for (slot, site) in ids.iter_mut().zip([a, b]) {
            *slot = match site {
                Ok(id) => id,
                Err(Some(tile)) => {
                    if game
                        .submit(c, Command::BuildStation { tile, class })
                        .is_err()
                    {
                        return false;
                    }
                    game.station_at_tile(tile).unwrap_or(0)
                }
                Err(None) => return false,
            };
        }
        for leg in route.windows(2) {
            let [from, to] = [leg[0], leg[1]];
            if !self.owns_leg(game, from, to)
                && game
                    .submit(c, Command::BuildTrack { from, to, tier })
                    .is_err()
            {
                return false;
            }
        }
        self.put_on_train(game, ids, loco, wagons)
    }

    /// Relays any stretch on the way that is too light for an engine about to work it.
    fn strengthen(&self, game: &mut Game, stops: [StationId; 2], loco: LocoId) {
        let c = self.company;
        let Some(axle) = game.defs().locos.get(usize::from(loco)).map(|l| l.axle_kg) else {
            return;
        };
        let tier = game.standard_tier();
        let w = game.world();
        let node = |s: StationId| w.stations.get(s as usize).map(|s| s.node);
        let (Some(a), Some(b)) = (node(stops[0]), node(stops[1])) else {
            return;
        };
        if game.find_path_for(c, a, b, axle).is_some() {
            return;
        }
        let mut from = a;
        let mut weak = Vec::new();
        for next in game.find_path(c, a, b).unwrap_or_default() {
            for (id, s) in (0u32..).zip(&w.segments) {
                let joins = (s.a, s.b) == (from, next) || (s.a, s.b) == (next, from);
                let light = game
                    .defs()
                    .tiers
                    .get(usize::from(s.tier))
                    .is_some_and(|t| t.max_axle_kg < axle);
                if s.owner == c && joins && light {
                    weak.push(id);
                }
            }
            from = next;
        }
        for segment in weak {
            // If the money runs out the orders are refused and the engine waits.
            if game
                .submit(c, Command::RelayTrack { segment, tier })
                .is_err()
            {
                return;
            }
        }
    }

    /// True if a route would pass through a place that already has all the trains it can take.
    fn crowded(&self, game: &Game, route: &[(i32, i32)]) -> bool {
        let busy = self.traffic(game);
        // Its two ends may be shared more freely: trains stand there off the running line.
        let inner = route.get(1..route.len().saturating_sub(1)).unwrap_or(&[]);
        inner.iter().any(|tile| {
            let node = game.world().node_by_tile.get(tile);
            node.is_some_and(|n| busy.get(n).is_some_and(|&t| t >= MAX_PER_STRETCH))
        })
    }

    /// How many of our trains pass through each node of the line. Nodes are used rather than
    /// stretches because sidings split the stretches.
    pub(crate) fn traffic(&self, game: &Game) -> BTreeMap<u32, u32> {
        let w = game.world();
        let mut busy = BTreeMap::new();
        for t in w.trains.values().filter(|t| t.owner == self.company) {
            let [a, b] = t.orders.as_slice() else {
                continue;
            };
            for node in self.path_between(game, a.station, b.station) {
                *busy.entry(node).or_insert(0) += 1;
            }
        }
        busy
    }

    /// The nodes strictly between two stations.
    pub(crate) fn path_between(&self, game: &Game, a: StationId, b: StationId) -> Vec<u32> {
        let w = game.world();
        let node = |s: StationId| w.stations.get(s as usize).map(|s| s.node);
        let (Some(a), Some(b)) = (node(a), node(b)) else {
            return Vec::new();
        };
        let mut path = game.find_path(self.company, a, b).unwrap_or_default();
        path.pop();
        path
    }

    fn owns_leg(&self, game: &Game, p: (i32, i32), q: (i32, i32)) -> bool {
        let w = game.world();
        let (Some(&a), Some(&b)) = (w.node_by_tile.get(&p), w.node_by_tile.get(&q)) else {
            return false;
        };
        w.segments
            .iter()
            .any(|s| s.owner == self.company && ((s.a, s.b) == (a, b) || (s.a, s.b) == (b, a)))
    }

    /// Enough wagons for about two days' supply, within what the engine can take up a bank.
    fn consist(&self, game: &Game, loco: LocoId, res: u16, supply: i64) -> Vec<WagonClass> {
        let d = game.defs();
        let class = d
            .resources
            .get(usize::from(res))
            .map_or(WagonClass::Box, |r| r.wagon);
        let cap = d
            .wagons
            .get(class.index())
            .map_or(10, |w| i64::from(w.capacity));
        let engine = d.locos.get(usize::from(loco));
        let most = engine.map_or(2, |l| i64::from(l.max_wagons));
        // Each loaded wagon is about 14 t; keep a margin for a 1 in 100 grade.
        let haul = engine.map_or(2, |l| l.te_n / (14 * 125));
        let n = (supply / cap.max(1) + 1).min(most).min(haul).clamp(1, 12);
        vec![class; usize::try_from(n).unwrap_or(1)]
    }

    pub(crate) fn put_on_train(
        &self,
        game: &mut Game,
        stops: [StationId; 2],
        loco: LocoId,
        wagons: Vec<WagonClass>,
    ) -> bool {
        let c = self.company;
        let id = game.world().next_train;
        if game
            .submit(
                c,
                Command::BuyTrain {
                    station: stops[0],
                    loco,
                    wagons,
                },
            )
            .is_err()
        {
            return false;
        }
        self.strengthen(game, stops, loco);
        let orders = vec![
            Order {
                station: stops[0],
                mode: LoadMode::WaitTicks(240),
            },
            Order {
                station: stops[1],
                mode: LoadMode::IfAvailable,
            },
        ];
        game.submit(c, Command::SetOrders { train: id, orders })
            .is_ok()
    }
}

fn is_passengers(game: &Game, res: u16) -> bool {
    game.defs()
        .resources
        .get(usize::from(res))
        .is_some_and(|r| r.category == Category::Passenger)
}

/// True if two tiles are within `r` of each other.
pub(crate) fn near(a: (i32, i32), b: (i32, i32), r: i32) -> bool {
    (a.0 - b.0).abs() <= r && (a.1 - b.1).abs() <= r
}

/// A traffic worth carrying, for a player looking for something to do.
#[derive(Clone, Copy, Debug)]
pub struct Idea {
    /// Commodity.
    pub resource: u16,
    /// Source tile.
    pub from: (i32, i32),
    /// Buyer tile.
    pub to: (i32, i32),
    /// Rough yearly takings.
    pub yearly: Money,
    /// Rough outlay.
    pub cost: Money,
}

/// The most promising traffics this company does not yet carry, best return first, at most one
/// for each source.
#[must_use]
pub fn ideas(game: &Game, company: u32, count: usize) -> Vec<Idea> {
    let ai = Ai::new(company, crate::Profile::by_index(0));
    let mut schemes = ai.schemes(game);
    schemes.sort_by_key(|s| {
        let ret = i128::from(s.yearly) * 1_000 / i128::from(s.rough_cost.max(1));
        (-ret, s.res, s.from, s.to)
    });
    let mut seen = std::collections::BTreeSet::new();
    schemes
        .into_iter()
        .filter(|s| seen.insert((s.res, s.from)))
        .take(count)
        .map(|s| Idea {
            resource: s.res,
            from: s.from,
            to: s.to,
            yearly: s.yearly,
            cost: s.rough_cost,
        })
        .collect()
}
