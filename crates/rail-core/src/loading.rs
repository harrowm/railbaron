//! At the platform: unloading what is wanted here, then taking on what a later stop will buy, at a
//! speed set by the size of the station and the nature of the goods (plan 3.6, 3.8).

use crate::defs::{ResourceId, WagonClass};
use crate::num::{BP, TICKS_PER_DAY};
use crate::station::load_rate_bp;
use crate::world::{Game, LoadMode, StationId, Train};
use alloc::vec::Vec;

/// Shortest stop, ticks.
const MIN_DWELL: u32 = 2;
/// A train told to wait until full gives up after this long.
const MAX_WAIT: u32 = 7 * TICKS_PER_DAY as u32;

impl Game {
    /// One minute at a platform; true when the train is ready to leave.
    pub(crate) fn work_platform(&mut self, t: &mut Train, dwell: u32) -> bool {
        let Some(order) = t.orders.get(t.order_idx).copied() else {
            return true;
        };
        let station = order.station;
        let busy = self.unload(t, station) || self.load(t, station);
        if dwell < MIN_DWELL {
            return false;
        }
        match order.mode {
            LoadMode::IfAvailable => !busy,
            LoadMode::WaitTicks(n) => !busy && dwell >= n,
            LoadMode::WaitFull => {
                dwell >= MAX_WAIT
                    || !busy && t.wagons.iter().all(|w| w.units() >= self.capacity(w.class))
            }
        }
    }

    fn capacity(&self, class: WagonClass) -> u32 {
        self.defs
            .wagons
            .get(class.index())
            .map_or(0, |w| w.capacity)
    }

    /// Whole units the platform can move this minute, carrying fractions over.
    fn budget(&self, t: &mut Train, station: StationId, res: ResourceId) -> u32 {
        let Some(class) = self
            .w
            .stations
            .get(station as usize)
            .and_then(|s| self.defs.station_classes.get(usize::from(s.class)))
        else {
            return 0;
        };
        let load_bp = self
            .defs
            .resources
            .get(usize::from(res))
            .map_or(BP, |r| r.load_bp);
        t.progress = t
            .progress
            .saturating_add(load_rate_bp(class, load_bp, t.wagons.len()));
        let units = t.progress / BP;
        t.progress -= units * BP;
        u32::try_from(units).unwrap_or(u32::MAX)
    }

    /// Moves some cargo off the train; false if nothing aboard is wanted here.
    fn unload(&mut self, t: &mut Train, station: StationId) -> bool {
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
        let units = batch.units.min(self.budget(t, station, batch.res));
        if units == 0 {
            return true;
        }
        let (taken, paid) = self.deliver(t.owner, station, crate::world::Batch { units, ..batch });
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
    fn load(&mut self, t: &mut Train, station: StationId) -> bool {
        let Some(st) = self.w.stations.get(station as usize) else {
            return false;
        };
        let waiting: Vec<ResourceId> = st.warehouse.iter().map(|b| b.res).collect();
        // A wagon carries one commodity: top up a part load before opening an empty one.
        let choose = |empty: bool| {
            t.wagons.iter().enumerate().find_map(|(w, wagon)| {
                let room = self.capacity(wagon.class).saturating_sub(wagon.units());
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
                    fits && same && self.sells_later(t, station, r)
                })?;
                Some((w, res, room))
            })
        };
        let Some((w, res, room)) = choose(false).or_else(|| choose(true)) else {
            return false;
        };
        let units = room.min(self.budget(t, station, res));
        for batch in self.take_cargo(station, res, units) {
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
