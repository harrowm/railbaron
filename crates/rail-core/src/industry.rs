//! Production: farms, mines and mills turning inputs into outputs, towns sending out passengers
//! and mail, deliveries into both, and their growth or decline with service (plan 3.4).

use crate::defs::{Category, ResourceId};
use crate::num::{BP, Money, mul_bp};
use crate::pricing;
use crate::world::{Batch, CompanyId, Due, Event, Game, IndState, StationId};
use alloc::vec::Vec;

/// Units carried to or from a place in a year that count as being well served.
pub const WELL_SERVED: u32 = 200;
/// Years without any service before an industry shrinks.
const NEGLECT_YEARS: u8 = 3;

impl Game {
    /// A works has finished its batch; it starts the next if there is stock and room.
    pub(crate) fn finish_batch(&mut self, id: u32) {
        let Some(ind) = self.w.industries.get_mut(id as usize) else {
            return;
        };
        let Some(def) = self.defs.industries.get(usize::from(ind.kind)) else {
            return;
        };
        let level = u32::from(ind.level);
        for (stock, &(_, n)) in ind.output.iter_mut().zip(&def.outputs) {
            *stock += n * level;
            ind.produced_total += u64::from(n * level);
        }
        ind.state = IndState::Starved;
        self.start_works(id);
    }

    /// Looks again at every works that is standing idle.
    pub(crate) fn poke_works(&mut self) {
        let count = u32::try_from(self.w.industries.len()).unwrap_or(0);
        for id in 0..count {
            self.start_works(id);
        }
    }

    fn start_works(&mut self, id: u32) {
        let (year, now) = (self.year(), self.w.tick);
        let Some(ind) = self.w.industries.get_mut(id as usize) else {
            return;
        };
        if matches!(ind.state, IndState::Producing(_)) {
            return;
        }
        let Some(def) = self.defs.industries.get(usize::from(ind.kind)) else {
            return;
        };
        if def.intro_year > year {
            return;
        }
        let level = u32::from(ind.level);
        let cap = def.storage_cap * level;
        let room = ind
            .output
            .iter()
            .zip(&def.outputs)
            .all(|(&s, &(_, n))| s + n * level <= cap);
        let fed = ind
            .input
            .iter()
            .zip(&def.inputs)
            .all(|(&s, &(_, n))| s >= n * level);
        ind.state = if !room {
            IndState::OutputBlocked
        } else if fed {
            for (stock, &(_, n)) in ind.input.iter_mut().zip(&def.inputs) {
                *stock -= n * level;
            }
            let done = now + u64::from(def.cycle_ticks.max(1));
            self.w.queue.insert((done, Due::Works(id)));
            IndState::Producing(done)
        } else {
            IndState::Starved
        };
    }

    /// How many of `units` will come to a company's station at its tariff. The odd fraction is
    /// decided by the hour, so that small consignments are thinned as fairly as large ones.
    fn tempted(&self, station: StationId, res: ResourceId, units: u32) -> u32 {
        let tariff = self
            .w
            .stations
            .get(station as usize)
            .and_then(|s| self.w.companies.get(s.owner as usize))
            .map_or(BP, |c| c.tariff_bp);
        let willing = pricing::willing_bp(tariff);
        if willing >= BP {
            return units;
        }
        let hour = i64::try_from(self.w.tick / 60).unwrap_or(0);
        let odd = (hour.wrapping_mul(6_180) + i64::from(res) * 3_819).rem_euclid(BP);
        u32::try_from((i64::from(units) * willing + odd) / BP).unwrap_or(units)
    }

    /// Splits `units` between stations in proportion to their service score; returns what left
    /// the source, whether taken in by a station or sent by road because the rate was too dear.
    fn share_out(&mut self, stations: &[StationId], res: ResourceId, units: u32) -> u32 {
        let scores: Vec<i64> = stations.iter().map(|&s| self.service_score(s)).collect();
        let total: i64 = scores.iter().sum();
        let mut left = units;
        let mut moved = 0;
        for (i, (&st, &score)) in stations.iter().zip(&scores).enumerate() {
            let share = if i + 1 == stations.len() {
                left
            } else {
                let part = i64::from(units) * score / total.max(1);
                u32::try_from(part).unwrap_or(0).min(left)
            };
            left -= share;
            let offered = self.tempted(st, res, share);
            moved += self.store(st, res, offered) + (share - offered);
        }
        moved
    }

    /// Hourly: finished goods leave the works for the stations in reach.
    pub(crate) fn ship_output(&mut self) {
        for i in 0..self.w.industries.len() {
            let Some(ind) = self.w.industries.get(i) else {
                continue;
            };
            if ind.stations.is_empty() {
                continue;
            }
            let Some(def) = self.defs.industries.get(usize::from(ind.kind)) else {
                continue;
            };
            let stations = ind.stations.clone();
            let stock: Vec<(usize, ResourceId, u32)> = ind
                .output
                .iter()
                .zip(&def.outputs)
                .enumerate()
                .filter(|&(_, (&s, _))| s > 0)
                .map(|(k, (&s, &(r, _)))| (k, r, s))
                .collect();
            for (k, res, units) in stock {
                let moved = self.share_out(&stations, res, units);
                if let Some(s) = self
                    .w
                    .industries
                    .get_mut(i)
                    .and_then(|x| x.output.get_mut(k))
                {
                    *s -= moved;
                }
            }
        }
    }

    /// Daily: towns send people and letters to their stations, and appetites recover.
    pub(crate) fn town_day(&mut self) {
        let year = self.year();
        for i in 0..self.w.cities.len() {
            let Some(city) = self.w.cities.get_mut(i) else {
                continue;
            };
            for (_, recent) in &mut city.saturation {
                *recent -= (*recent + 9) / 10;
            }
            if city.stations.is_empty() {
                continue;
            }
            let (pop, stations) = (city.pop, city.stations.clone());
            let rules = &self.defs.rules;
            let rates = [
                (Category::Passenger, rules.pax_per_100k),
                (Category::Mail, rules.mail_per_100k),
            ];
            for (category, per_100k) in rates {
                let found = (0u16..).zip(&self.defs.resources).find(|(_, r)| {
                    r.category == category
                        && r.intro_year <= year
                        && r.regions.overlaps(self.region)
                });
                if let Some((res, _)) = found {
                    let units = u32::try_from(pop * per_100k / 100_000).unwrap_or(0);
                    self.share_out(&stations, res, units);
                }
            }
        }
        for s in &mut self.w.stations {
            s.visits -= (s.visits + 9) / 10;
        }
    }

    /// Units of a resource that the works and towns around a station will take now. Cargo is
    /// never bought back where it was loaded, and passengers must travel to another town.
    #[must_use]
    pub fn wanted(&self, station: StationId, res: ResourceId, origin: StationId) -> u32 {
        let (Some(st), Some(def)) = (
            self.w.stations.get(station as usize),
            self.defs.resources.get(usize::from(res)),
        ) else {
            return 0;
        };
        if station == origin {
            return 0;
        }
        let mut units = 0u32;
        for &i in &st.industries {
            let Some(ind) = self.w.industries.get(i as usize) else {
                continue;
            };
            let Some(kind) = self.defs.industries.get(usize::from(ind.kind)) else {
                continue;
            };
            let level = u32::from(ind.level);
            for (&have, &(r, _)) in ind.input.iter().zip(&kind.inputs) {
                if r == res {
                    units = units.saturating_add((kind.storage_cap * level).saturating_sub(have));
                }
            }
        }
        if def.city_demand {
            let travels = matches!(def.category, Category::Passenger | Category::Mail);
            let from = self.w.stations.get(origin as usize);
            let other_town = |c: &u32| !travels || from.is_none_or(|o| !o.cities.contains(c));
            let big_enough = |c: &u32| {
                let town = self.w.cities.get(*c as usize);
                town.is_some_and(|t| t.pop >= def.town_min_pop)
            };
            if st.cities.iter().any(|c| other_town(c) && big_enough(c)) {
                return u32::MAX;
            }
        }
        units
    }

    /// Sells a batch at a station; returns the units taken and the payment made to the carrier.
    pub(crate) fn deliver(
        &mut self,
        company: CompanyId,
        station: StationId,
        batch: Batch,
        // What the train it came on does to the fare.
        fare_bp: i64,
    ) -> (u32, Money) {
        let units = batch
            .units
            .min(self.wanted(station, batch.res, batch.origin));
        let Some(def) = self.defs.resources.get(usize::from(batch.res)) else {
            return (0, 0);
        };
        let (base_price, perish) = (def.base_price, def.perish);
        let share = def.town_share_bp;
        let (Some(st), Some(from)) = (
            self.w.stations.get(station as usize),
            self.w.stations.get(batch.origin as usize),
        ) else {
            return (0, 0);
        };
        if units == 0 {
            return (0, 0);
        }
        let tile = self.w.terrain.tile_m;
        let dx = i64::from(st.tx - from.tx) * tile;
        let dy = i64::from(st.ty - from.ty) * tile;
        let distance = crate::num::isqrt(dx * dx + dy * dy);
        let (inds, cities) = (st.industries.clone(), st.cities.clone());

        // Feed the works first; anything left is bought by the town.
        let mut left = units;
        for i in inds {
            let Some(ind) = self.w.industries.get_mut(i as usize) else {
                continue;
            };
            let Some(kind) = self.defs.industries.get(usize::from(ind.kind)) else {
                continue;
            };
            let cap = kind.storage_cap * u32::from(ind.level);
            for (have, &(r, _)) in ind.input.iter_mut().zip(&kind.inputs) {
                if r == batch.res {
                    let n = left.min(cap.saturating_sub(*have));
                    *have += n;
                    left -= n;
                    ind.served = ind.served.saturating_add(n);
                }
            }
        }
        let mut demand = BP;
        if left > 0 {
            if let Some(city) = cities
                .first()
                .and_then(|&c| self.w.cities.get_mut(c as usize))
            {
                city.served = city.served.saturating_add(left);
                let pop = city.pop;
                let slot = city.saturation.iter().position(|s| s.0 == batch.res);
                let slot = slot.unwrap_or_else(|| {
                    city.saturation.push((batch.res, 0));
                    city.saturation.len() - 1
                });
                if let Some((_, recent)) = city.saturation.get_mut(slot) {
                    demand = pricing::demand_bp(*recent, pricing::appetite(pop, share));
                    *recent = recent.saturating_add(i64::from(left));
                }
            }
        }
        let category = self
            .defs
            .resources
            .get(usize::from(batch.res))
            .map_or(crate::defs::Category::Finished, |r| r.category);
        let age = self.w.tick.saturating_sub(batch.born);
        let tariff = self
            .w
            .companies
            .get(company as usize)
            .map_or(BP, |c| c.tariff_bp);
        let factors = [
            pricing::distance_bp(distance, category),
            pricing::blended_bp(units - left, left, demand),
            pricing::freshness_bp(perish, age),
            mul_bp(
                pricing::era_bp(self.year()),
                pricing::travel_bp(category, self.year(), self.region),
            ),
            tariff,
        ];
        let terms = self
            .w
            .companies
            .get(company as usize)
            .map_or(BP, |c| c.handicap.income_bp);
        let paid = mul_bp(
            mul_bp(pricing::payout(units, base_price, factors), terms),
            fare_bp,
        );
        self.earn(company, paid);
        self.events.push(Event::Delivered {
            company,
            station,
            resource: batch.res,
            units,
            payout: paid,
        });
        (units, paid)
    }

    /// Yearly: served works and towns grow, neglected works shrink.
    pub(crate) fn grow(&mut self) {
        for (id, ind) in (0u32..).zip(self.w.industries.iter_mut()) {
            let max = self
                .defs
                .industries
                .get(usize::from(ind.kind))
                .map_or(1, |d| d.max_level);
            let before = ind.level;
            if ind.served >= WELL_SERVED {
                ind.level = (ind.level + 1).min(max);
            }
            ind.idle_years = if ind.served == 0 {
                ind.idle_years.saturating_add(1)
            } else {
                0
            };
            if ind.idle_years >= NEGLECT_YEARS {
                ind.level = ind.level.saturating_sub(1).max(1);
                ind.idle_years = 0;
            }
            ind.served = 0;
            if ind.level != before {
                self.events.push(Event::IndustryLevel {
                    industry: id,
                    level: ind.level,
                });
            }
        }
        for city in &mut self.w.cities {
            let rate = if city.served >= WELL_SERVED { 150 } else { 30 };
            city.pop = city.pop.saturating_add(mul_bp(city.pop, rate));
            city.served = 0;
        }
    }
}
