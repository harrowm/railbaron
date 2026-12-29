//! At the platform: unloading what is wanted here, then taking on what a later stop will buy, at a
//! speed set by the size of the station and the nature of the goods (plan 3.6, 3.8).

use crate::defs::{ResourceId, WagonClass};
use crate::num::{BP, TICKS_PER_DAY, mul_bp};
use crate::station::load_rate_bp;
use crate::world::{CompanyId, Game, LoadMode, StationId, Train};
use alloc::vec::Vec;

/// Shortest stop, ticks.
const MIN_DWELL: u32 = 2;
/// A train told to wait until full gives up after this long.
const MAX_WAIT: u32 = 7 * TICKS_PER_DAY as u32;

impl Game {
    /// The work of `minutes` at a platform; true when the train is ready to leave.
    pub(crate) fn work_platform(&mut self, t: &mut Train, dwell: u32, minutes: u32) -> bool {
        let Some(order) = t.orders.get(t.order_idx).copied() else {
            return true;
        };
        let station = order.station;
        // Keep on until the time is used up or there is nothing left to move.
        let mut spare = minutes;
        let mut busy = false;
        while self.unload(t, station, &mut spare) || self.load(t, station, &mut spare) {
            busy = true;
            if spare == 0 {
                break;
            }
        }
        if dwell < MIN_DWELL {
            return false;
        }
        match order.mode {
            LoadMode::IfAvailable => !busy,
            LoadMode::WaitTicks(n) => !busy && dwell >= n,
            LoadMode::WaitFull => {
                dwell >= MAX_WAIT
                    || !busy
                        && t.wagons
                            .iter()
                            .all(|w| w.units() >= self.fill(t.owner, w.class))
            }
        }
    }

    /// How much of a wagon a company can fill: a dear tariff leaves it part empty.
    fn fill(&self, company: CompanyId, class: WagonClass) -> u32 {
        let capacity = self
            .defs
            .wagons
            .get(class.index())
            .map_or(0, |w| w.capacity);
        let tariff = self
            .w
            .companies
            .get(company as usize)
            .map_or(BP, |c| c.tariff_bp);
        let willing = i64::from(capacity) * crate::pricing::willing_bp(tariff);
        u32::try_from((willing + BP - 1) / BP).unwrap_or(capacity)
    }

    /// Loading speed for a commodity here, units per minute in basis points.
    fn rate(&self, t: &Train, station: StationId, res: ResourceId) -> i64 {
        let Some(class) = self
            .w
            .stations
            .get(station as usize)
            .and_then(|s| self.defs.station_classes.get(usize::from(s.class)))
        else {
            return 1;
        };
        let load_bp = self
            .defs
            .resources
            .get(usize::from(res))
            .map_or(BP, |r| r.load_bp);
        load_rate_bp(class, load_bp, t.wagons.len()).max(1)
    }

    /// Whole units that can be moved in the time left, at most `wanted`. The time they take comes
    /// off `spare`; a fraction of a unit is carried over in the train's progress.
    fn budget(
        &self,
        t: &mut Train,
        station: StationId,
        res: ResourceId,
        wanted: u32,
        spare: &mut u32,
    ) -> u32 {
        let rate = self.rate(t, station, res);
        let have = t
            .progress
            .saturating_add(rate.saturating_mul(i64::from(*spare)));
        let units = u32::try_from(have / BP).unwrap_or(u32::MAX).min(wanted);
        let cost = i64::from(units) * BP;
        if units < wanted {
            // Out of time: keep the part unit for next visit.
            t.progress = have - cost;
            *spare = 0;
        } else {
            let used = ((cost - t.progress).max(0) + rate - 1) / rate;
            let used = u32::try_from(used).unwrap_or(u32::MAX).min(*spare);
            t.progress = (t.progress + rate * i64::from(used) - cost).max(0);
            *spare -= used;
        }
        units
    }

    /// Moves some cargo off the train; false if nothing aboard is wanted here.
    fn unload(&mut self, t: &mut Train, station: StationId, spare: &mut u32) -> bool {
        let found = t.wagons.iter().enumerate().find_map(|(w, wagon)| {
            let b = wagon
                .cargo
                .iter()
                .position(|b| self.wanted(station, b.res, b.origin) > 0)?;
            Some((w, b))
        });
        let Some((w, b)) = found else { return false };
        let Some(batch) = t.wagons.get(w).and_then(|x| x.cargo.get(b)).copied() else {
            return false;
        };
        let units = self.budget(t, station, batch.res, batch.units, spare);
        if units == 0 {
            return true;
        }
        let fare = self.fare_bp(t, station, batch);
        let (taken, paid) = self.deliver(
            t.owner,
            station,
            crate::world::Batch { units, ..batch },
            fare,
        );
        t.earned = t.earned.saturating_add(paid);
        if let Some(wagon) = t.wagons.get_mut(w) {
            if let Some(held) = wagon.cargo.get_mut(b) {
                held.units = held.units.saturating_sub(taken);
            }
            wagon.cargo.retain(|c| c.units > 0);
        }
        true
    }

    /// True if a later stop on the schedule would buy this from here.
    fn sells_later(&self, t: &Train, here: StationId, res: ResourceId) -> bool {
        t.orders
            .iter()
            .any(|o| o.station != here && self.wanted(o.station, res, here) > 0)
    }

    /// Moves some cargo from the warehouse aboard; false if there is nothing to take.
    fn load(&mut self, t: &mut Train, station: StationId, spare: &mut u32) -> bool {
        let Some(st) = self.w.stations.get(station as usize) else {
            return false;
        };
        // Each commodity once, oldest first, and only those some later stop will buy.
        let mut waiting: Vec<ResourceId> = Vec::new();
        for b in &st.warehouse {
            if !waiting.contains(&b.res) {
                waiting.push(b.res);
            }
        }
        waiting.retain(|&r| self.sells_later(t, station, r));
        // A wagon carries one commodity: top up a part load before opening an empty one.
        let choose = |empty: bool| {
            t.wagons.iter().enumerate().find_map(|(w, wagon)| {
                let room = self
                    .fill(t.owner, wagon.class)
                    .saturating_sub(wagon.units());
                if room == 0 || wagon.cargo.is_empty() != empty {
                    return None;
                }
                let res = waiting.iter().copied().find(|&r| {
                    let fits = self
                        .defs
                        .resources
                        .get(usize::from(r))
                        .is_some_and(|d| d.wagon == wagon.class);
                    let same = wagon.cargo.first().is_none_or(|c| c.res == r);
                    fits && same
                })?;
                Some((w, res, room))
            })
        };
        let Some((w, res, room)) = choose(false).or_else(|| choose(true)) else {
            return false;
        };
        let held: u32 = self.w.stations.get(station as usize).map_or(0, |s| {
            s.warehouse
                .iter()
                .filter(|b| b.res == res)
                .map(|b| b.units)
                .sum()
        });
        let units = self.budget(t, station, res, room.min(held), spare);
        let now = self.w.tick;
        for mut batch in self.take_cargo(station, res, units) {
            batch.boarded = now;
            self.credit_pickup(station, res, batch.units);
            if let Some(wagon) = t.wagons.get_mut(w) {
                match wagon.cargo.iter_mut().find(|c| c.origin == batch.origin) {
                    Some(c) => c.units += batch.units,
                    None => wagon.cargo.push(batch),
                }
            }
        }
        true
    }

    /// How the make-up of the train and the speed of the journey change what is paid.
    fn fare_bp(&self, t: &Train, to: StationId, batch: crate::world::Batch) -> i64 {
        let Some(category) = self
            .defs
            .resources
            .get(usize::from(batch.res))
            .map(|r| r.category)
        else {
            return BP;
        };
        let goods_wagons = t
            .wagons
            .iter()
            .any(|w| !matches!(w.class, WagonClass::Passenger | WagonClass::MailVan));
        let tile = self.w.terrain.tile_m;
        let distance = match (
            self.w.stations.get(to as usize),
            self.w.stations.get(batch.origin as usize),
        ) {
            (Some(a), Some(b)) => {
                let dx = i64::from(a.tx - b.tx) * tile;
                let dy = i64::from(a.ty - b.ty) * tile;
                crate::num::isqrt(dx * dx + dy * dy)
            }
            _ => 0,
        };
        let aboard = self.w.tick.saturating_sub(batch.boarded);
        mul_bp(
            crate::pricing::mixed_bp(category, goods_wagons),
            crate::pricing::speed_bp(category, distance, aboard, self.year()),
        )
    }

    /// Works whose goods are carried away count as served.
    fn credit_pickup(&mut self, station: StationId, res: ResourceId, units: u32) {
        let Some(st) = self.w.stations.get(station as usize) else {
            return;
        };
        for &i in &st.industries {
            let Some(ind) = self.w.industries.get_mut(i as usize) else {
                continue;
            };
            let makes = self
                .defs
                .industries
                .get(usize::from(ind.kind))
                .is_some_and(|k| k.outputs.iter().any(|o| o.0 == res));
            if makes {
                ind.served = ind.served.saturating_add(units);
            }
        }
    }
}
