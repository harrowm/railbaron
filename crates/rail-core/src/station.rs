//! Stations: building and enlarging them, what lies in their catchment, how fast they load, and
//! the warehouse where cargo waits for a train (plan 3.6).

use crate::defs::{ResourceId, StationClassDef};
use crate::num::{BP, Money, TICKS_PER_DAY};
use crate::world::{
    Batch, CompanyId, Game, NOBODY, Node, NodeId, NodeKind, Reject, Station, StationId,
};
use alloc::string::String;
use alloc::vec::Vec;

/// Loading speed in units per tick, scaled by 10 000. A train longer than the platform loads at
/// half speed.
#[must_use]
pub fn load_rate_bp(class: &StationClassDef, resource_load_bp: i64, wagons: usize) -> i64 {
    let rate = i64::from(class.rate).saturating_mul(resource_load_bp.max(0));
    if wagons > usize::from(class.platform_wagons) {
        rate / 2
    } else {
        rate
    }
}

impl Game {
    pub(crate) fn node_for_tile(&mut self, tx: i32, ty: i32) -> NodeId {
        if let Some(&n) = self.w.node_by_tile.get(&(tx, ty)) {
            return n;
        }
        let tile = self.w.terrain.tile_m;
        let id = u32::try_from(self.w.nodes.len()).unwrap_or(u32::MAX);
        self.w.nodes.push(Node {
            x_m: i64::from(tx) * tile + tile / 2,
            y_m: i64::from(ty) * tile + tile / 2,
            elev_m: self.w.terrain.height(tx, ty),
            kind: NodeKind::Plain,
        });
        self.w.node_adj.push(Vec::new());
        self.w.node_by_tile.insert((tx, ty), id);
        id
    }

    /// The station on a tile.
    #[must_use]
    pub fn station_at_tile(&self, tile: (i32, i32)) -> Option<StationId> {
        self.w
            .stations
            .iter()
            .position(|s| s.owner != NOBODY && (s.tx, s.ty) == tile)
            .and_then(|i| u32::try_from(i).ok())
    }

    pub(crate) fn cmd_remove_station(&mut self, c: CompanyId, id: StationId) -> Result<(), Reject> {
        let st = self
            .w
            .stations
            .get(id as usize)
            .ok_or(Reject::NoSuchThing)?;
        if st.owner == NOBODY {
            return Err(Reject::NoSuchThing);
        }
        if st.owner != c {
            return Err(Reject::NotOwner);
        }
        if !st.docked.is_empty() || self.booked(id) {
            return Err(Reject::Busy);
        }
        let (node, class) = (st.node, st.class);
        let salvage = self
            .defs
            .station_classes
            .get(usize::from(class))
            .map_or(0, |d| d.cost / 4);
        for ind in &mut self.w.industries {
            ind.stations.retain(|&s| s != id);
        }
        for city in &mut self.w.cities {
            city.stations.retain(|&s| s != id);
        }
        if let Some(st) = self.w.stations.get_mut(id as usize) {
            st.owner = NOBODY;
            st.warehouse.clear();
            st.industries.clear();
            st.cities.clear();
        }
        if let Some(n) = self.w.nodes.get_mut(node as usize) {
            n.kind = NodeKind::Plain;
        }
        self.earn(c, salvage);
        self.compile_blocks();
        Ok(())
    }

    fn station_price(&self, class: u8) -> Result<Money, Reject> {
        match self.defs.station_classes.get(usize::from(class)) {
            Some(c) if c.intro_year <= self.year() => Ok(c.cost),
            _ => Err(Reject::NotAvailable),
        }
    }

    pub(crate) fn cmd_build_station(
        &mut self,
        c: CompanyId,
        tile: (i32, i32),
        class: u8,
    ) -> Result<(), Reject> {
        let cost = self.station_price(class)?;
        let t = &self.w.terrain;
        if !t.in_bounds(tile.0, tile.1) {
            return Err(Reject::OutOfBounds);
        }
        if t.is_water(tile.0, tile.1) {
            return Err(Reject::Water);
        }
        if let Some(&n) = self.w.node_by_tile.get(&tile) {
            let plain = self
                .w
                .nodes
                .get(n as usize)
                .is_some_and(|nd| nd.kind == NodeKind::Plain);
            let foreign = self.w.node_adj.get(n as usize).is_some_and(|adj| {
                adj.iter().any(|&s| {
                    self.w
                        .segments
                        .get(s as usize)
                        .is_some_and(|sg| sg.owner != c)
                })
            });
            if !plain || foreign {
                return Err(Reject::TileTaken);
            }
        }
        self.spend(c, cost)?;
        let node = self.node_for_tile(tile.0, tile.1);
        let id = u32::try_from(self.w.stations.len()).unwrap_or(u32::MAX);
        let name = self.unique_station_name(tile);
        self.w.stations.push(Station {
            name,
            node,
            tx: tile.0,
            ty: tile.1,
            owner: c,
            class,
            warehouse: Vec::new(),
            docked: Vec::new(),
            industries: Vec::new(),
            cities: Vec::new(),
            visits: 0,
        });
        if let Some(n) = self.w.nodes.get_mut(node as usize) {
            n.kind = NodeKind::Station(id);
        }
        self.link_catchment(id);
        self.compile_blocks();
        Ok(())
    }

    pub(crate) fn cmd_upgrade_station(
        &mut self,
        c: CompanyId,
        station: StationId,
        class: u8,
    ) -> Result<(), Reject> {
        let st = self
            .w
            .stations
            .get(station as usize)
            .ok_or(Reject::NoSuchThing)?;
        if st.owner != c {
            return Err(Reject::NotOwner);
        }
        if class <= st.class {
            return Err(Reject::AlreadyDone);
        }
        let cost = self.station_price(class)?;
        self.spend(c, cost)?;
        if let Some(st) = self.w.stations.get_mut(station as usize) {
            st.class = class;
        }
        self.link_catchment(station);
        Ok(())
    }

    /// Records which industries and cities a station serves, on both sides.
    fn link_catchment(&mut self, id: StationId) {
        let Some(st) = self.w.stations.get(id as usize) else {
            return;
        };
        let r = self
            .defs
            .station_classes
            .get(usize::from(st.class))
            .map_or(1, |c| c.radius);
        let (sx, sy) = (st.tx, st.ty);
        let near = |x: i32, y: i32| (x - sx).abs() <= r && (y - sy).abs() <= r;
        let mut inds = Vec::new();
        for (k, ind) in (0u32..).zip(self.w.industries.iter_mut()) {
            if near(ind.tx, ind.ty) {
                inds.push(k);
                if !ind.stations.contains(&id) {
                    ind.stations.push(id);
                }
            }
        }
        let mut cits = Vec::new();
        for (k, city) in (0u32..).zip(self.w.cities.iter_mut()) {
            if near(city.tx, city.ty) {
                cits.push(k);
                if !city.stations.contains(&id) {
                    city.stations.push(id);
                }
            }
        }
        if let Some(st) = self.w.stations.get_mut(id as usize) {
            st.industries = inds;
            st.cities = cits;
        }
    }

    /// Named after the nearest town or works, else its grid reference.
    fn unique_station_name(&self, tile: (i32, i32)) -> String {
        let dist = |x: i32, y: i32| (x - tile.0).abs().max((y - tile.1).abs());
        let city = self
            .w
            .cities
            .iter()
            .map(|c| (dist(c.tx, c.ty), c.name))
            .min_by_key(|p| p.0);
        let ind = self
            .w
            .industries
            .iter()
            .map(|i| (dist(i.tx, i.ty), i.name))
            .min_by_key(|p| p.0);
        // Whichever is nearer lends its name; a town wins a tie.
        let base = match (city.filter(|c| c.0 <= 3), ind.filter(|i| i.0 <= 3)) {
            (Some(c), Some(i)) if i.0 < c.0 => String::from(i.1),
            (Some(c), _) => String::from(c.1),
            (None, Some(i)) => String::from(i.1),
            (None, None) => alloc::format!("Halt {},{}", tile.0, tile.1),
        };
        let mut name = base.clone();
        let mut k = 2;
        while self.w.stations.iter().any(|s| s.name == name) {
            name = alloc::format!("{base} {k}");
            k += 1;
        }
        name
    }

    /// Pull on passengers and freight compared with rival stations (plan 3.6).
    #[must_use]
    pub fn service_score(&self, station: StationId) -> i64 {
        let Some(s) = self.w.stations.get(station as usize) else {
            return 0;
        };
        let tariff = self
            .w
            .companies
            .get(s.owner as usize)
            .map_or(BP, |c| c.tariff_bp);
        ((i64::from(s.class) + 1) * 1_000 + s.visits * 100 - (tariff - BP) / 5).max(1)
    }

    /// Puts cargo in a warehouse, up to its limit; returns the units taken in.
    pub(crate) fn store(&mut self, station: StationId, res: ResourceId, units: u32) -> u32 {
        let now = self.w.tick;
        let Some(st) = self.w.stations.get_mut(station as usize) else {
            return 0;
        };
        let cap = self
            .defs
            .station_classes
            .get(usize::from(st.class))
            .map_or(0, |c| c.storage_cap);
        let held: u32 = st
            .warehouse
            .iter()
            .filter(|b| b.res == res)
            .map(|b| b.units)
            .sum();
        let taken = units.min(cap.saturating_sub(held));
        if taken == 0 {
            return 0;
        }
        match st.warehouse.iter_mut().rev().find(|b| b.res == res) {
            Some(b) if now.saturating_sub(b.born) < TICKS_PER_DAY => b.units += taken,
            _ => st.warehouse.push(Batch {
                boarded: 0,
                res,
                units: taken,
                origin: station,
                born: now,
            }),
        }
        taken
    }

    /// Removes up to `max` units of a resource from a warehouse, oldest first.
    pub(crate) fn take_cargo(
        &mut self,
        station: StationId,
        res: ResourceId,
        max: u32,
    ) -> Vec<Batch> {
        let mut out = Vec::new();
        let Some(st) = self.w.stations.get_mut(station as usize) else {
            return out;
        };
        let mut want = max;
        for b in st.warehouse.iter_mut().filter(|b| b.res == res) {
            let n = b.units.min(want);
            if n > 0 {
                b.units -= n;
                want -= n;
                out.push(Batch { units: n, ..*b });
            }
        }
        st.warehouse.retain(|b| b.units > 0);
        out
    }
}
