//! Track building, signal blocks and route finding.
//!
//! Blocks (decision D5): one company's segments meeting at a plain node share a block; signal and
//! station nodes bound blocks. When a block must be clear is decided in `running.rs`.

use crate::num::{BP, Money, isqrt, mul_bp};
use crate::world::{
    BlockId, CompanyId, Game, NOBODY, Node, NodeId, NodeKind, Reject, Segment, SegmentId,
};
use alloc::collections::BinaryHeap;
use alloc::vec::Vec;
use core::cmp::Reverse;

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent.get(x).copied().unwrap_or(x) != x {
        let p = parent.get(x).copied().unwrap_or(x);
        let gp = parent.get(p).copied().unwrap_or(p);
        if let Some(slot) = parent.get_mut(x) {
            *slot = gp;
        }
        x = gp;
    }
    x
}

/// Result of costing a piece of track.
#[derive(Clone, Copy, Debug)]
pub struct TrackEstimate {
    /// Length in metres.
    pub len_m: i64,
    /// Price.
    pub cost: Money,
    /// Grade from start to end, basis points.
    pub grade_bp: i64,
    /// Hills on the way are bored through.
    pub tunnel: bool,
}

impl Game {
    pub(crate) fn tier_ok(&self, tier: u8) -> Result<(), Reject> {
        match self.defs.tiers.get(usize::from(tier)) {
            Some(t) if t.intro_year <= self.year() => Ok(()),
            _ => Err(Reject::NotAvailable),
        }
    }

    /// The rail a company would ordinarily lay today: the second-lightest until steel arrives,
    /// then steel. Lighter rail is a deliberate economy.
    #[must_use]
    pub fn standard_tier(&self) -> u8 {
        let year = self.year();
        (0u8..)
            .zip(&self.defs.tiers)
            .filter(|(_, t)| t.intro_year <= year)
            .map(|(i, _)| i)
            .last()
            .unwrap_or(0)
    }

    fn own_segment(&self, c: CompanyId, seg: SegmentId) -> Result<Segment, Reject> {
        let s = self
            .w
            .segments
            .get(seg as usize)
            .ok_or(Reject::NoSuchThing)?;
        match s.owner {
            o if o == c => Ok(s.clone()),
            NOBODY => Err(Reject::NoSuchThing),
            _ => Err(Reject::NotOwner),
        }
    }

    /// Price of relaying a stretch with a heavier rail.
    #[must_use]
    pub fn relay_cost(&self, seg: SegmentId, tier: u8) -> Option<Money> {
        let s = self.w.segments.get(seg as usize)?;
        let t = self.defs.tiers.get(usize::from(tier))?;
        // The formation is already there, so only the permanent way is paid for.
        Some(s.len_m.saturating_mul(t.cost_per_km) / 1_000 * 3 / 5)
    }

    pub(crate) fn cmd_relay_track(
        &mut self,
        c: CompanyId,
        seg: SegmentId,
        tier: u8,
    ) -> Result<(), Reject> {
        let s = self.own_segment(c, seg)?;
        self.tier_ok(tier)?;
        if tier <= s.tier {
            return Err(Reject::AlreadyDone);
        }
        let cost = self.relay_cost(seg, tier).ok_or(Reject::NoSuchThing)?;
        self.spend(c, cost)?;
        if let Some(s) = self.w.segments.get_mut(seg as usize) {
            s.tier = tier;
        }
        Ok(())
    }

    pub(crate) fn cmd_remove_track(&mut self, c: CompanyId, seg: SegmentId) -> Result<(), Reject> {
        let s = self.own_segment(c, seg)?;
        if self
            .w
            .on_seg
            .get(seg as usize)
            .is_some_and(|v| !v.is_empty())
        {
            return Err(Reject::Busy);
        }
        // A station may not be cut off while trains are booked to it.
        for n in [s.a, s.b] {
            if let Some(NodeKind::Station(st)) = self.w.nodes.get(n as usize).map(|n| n.kind) {
                let last = self.w.node_adj.get(n as usize).is_none_or(|a| a.len() <= 1);
                if last && self.booked(st) {
                    return Err(Reject::Busy);
                }
            }
        }
        let salvage = self
            .defs
            .tiers
            .get(usize::from(s.tier))
            .map_or(0, |t| s.len_m.saturating_mul(t.cost_per_km) / 1_000 / 5);
        for n in [s.a, s.b] {
            if let Some(adj) = self.w.node_adj.get_mut(n as usize) {
                adj.retain(|&x| x != seg);
                let bare = adj.is_empty();
                if let Some(node) = self.w.nodes.get_mut(n as usize) {
                    if bare && node.kind == NodeKind::Signal {
                        node.kind = NodeKind::Plain;
                    }
                }
            }
        }
        if let Some(s) = self.w.segments.get_mut(seg as usize) {
            s.owner = NOBODY;
        }
        self.earn(c, salvage);
        self.compile_blocks();
        Ok(())
    }

    /// True if any train is booked to call at a station.
    pub(crate) fn booked(&self, station: u32) -> bool {
        self.w
            .trains
            .values()
            .any(|t| t.orders.iter().any(|o| o.station == station))
    }

    /// Prices a straight run of track between two tiles, or says why it cannot be built.
    ///
    /// # Errors
    /// Out of bounds, water at an end, same tile, too steep, or the tier is not available.
    pub fn estimate_track(
        &self,
        from: (i32, i32),
        to: (i32, i32),
        tier: u8,
    ) -> Result<TrackEstimate, Reject> {
        self.tier_ok(tier)?;
        let t = &self.w.terrain;
        if !t.in_bounds(from.0, from.1) || !t.in_bounds(to.0, to.1) {
            return Err(Reject::OutOfBounds);
        }
        if t.is_water(from.0, from.1) || t.is_water(to.0, to.1) {
            return Err(Reject::Water);
        }
        if from == to {
            return Err(Reject::SameTile);
        }
        let tdef = self
            .defs
            .tiers
            .get(usize::from(tier))
            .ok_or(Reject::NotAvailable)?;
        let rules = &self.defs.rules;
        let tile = t.tile_m;
        let dx = i64::from(to.0 - from.0) * tile;
        let dy = i64::from(to.1 - from.1) * tile;
        let len_m = isqrt(dx * dx + dy * dy).max(1);
        let n = (len_m / (tile / 2).max(1)).max(1);
        let step_len = len_m / n;
        let mut water = 0i64;
        let mut span = 0i64;
        let mut ascent = 0i64;
        let mut bored = false;
        let mut last_tile = from;
        let mut last_h = t.height(from.0, from.1);
        for i in 0..=n {
            let px = i64::from(from.0) * tile + tile / 2 + dx * i / n;
            let py = i64::from(from.1) * tile + tile / 2 + dy * i / n;
            let tx = i32::try_from(px / tile).unwrap_or(0);
            let ty = i32::try_from(py / tile).unwrap_or(0);
            if t.is_water(tx, ty) {
                water += 1;
                span += step_len;
                if span > rules.max_bridge_m {
                    return Err(Reject::Water);
                }
            } else {
                span = 0;
            }
            if (tx, ty) != last_tile {
                let h = t.height(tx, ty);
                let dh = (h - last_h).abs();
                ascent += dh;
                bored |= dh * BP / tile > rules.max_grade_bp;
                last_tile = (tx, ty);
                last_h = h;
            }
        }
        let base = len_m * tdef.cost_per_km / 1000;
        let bridge = mul_bp(water * step_len * tdef.cost_per_km / 1000, rules.bridge_bp);
        let earth = ascent * tdef.cost_per_km / rules.earthwork_div.max(1);
        let rise = t.height(to.0, to.1) - t.height(from.0, from.1);
        let grade_bp = rise * BP / len_m;
        if bored && (rules.tunnel_bp <= 0 || grade_bp.abs() > rules.max_grade_bp) {
            return Err(Reject::TooSteep);
        }
        // A tunnel runs evenly from mouth to mouth, so there is no earthwork to pay for.
        let cost = if bored {
            mul_bp(base, rules.tunnel_bp) + bridge
        } else {
            base + bridge + earth
        };
        Ok(TrackEstimate {
            len_m,
            cost,
            grade_bp,
            tunnel: bored,
        })
    }

    pub(crate) fn push_segment(&mut self, seg: Segment) -> SegmentId {
        let id = u32::try_from(self.w.segments.len()).unwrap_or(u32::MAX);
        if let Some(adj) = self.w.node_adj.get_mut(seg.a as usize) {
            adj.push(id);
        }
        if let Some(adj) = self.w.node_adj.get_mut(seg.b as usize) {
            adj.push(id);
        }
        self.w.segments.push(seg);
        self.w.on_seg.push(Vec::new());
        id
    }

    pub(crate) fn cmd_build_track(
        &mut self,
        c: CompanyId,
        from: (i32, i32),
        to: (i32, i32),
        tier: u8,
    ) -> Result<(), Reject> {
        let est = self.estimate_track(from, to, tier)?;
        if let (Some(&a), Some(&b)) = (self.w.node_by_tile.get(&from), self.w.node_by_tile.get(&to))
        {
            let dup = self.w.node_adj.get(a as usize).is_some_and(|adj| {
                adj.iter().any(|&s| {
                    self.w.segments.get(s as usize).is_some_and(|sg| {
                        !sg.siding
                            && sg.owner == c
                            && ((sg.a == a && sg.b == b) || (sg.a == b && sg.b == a))
                    })
                })
            });
            if dup {
                return Err(Reject::AlreadyBuilt);
            }
        }
        self.spend(c, est.cost)?;
        let a = self.node_for_tile(from.0, from.1);
        let b = self.node_for_tile(to.0, to.1);
        self.push_segment(Segment {
            a,
            b,
            len_m: est.len_m,
            grade_bp: est.grade_bp,
            tier,
            dir: 0,
            siding: false,
            owner: c,
            block: 0,
        });
        self.compile_blocks();
        Ok(())
    }

    /// Another of the owner's tracks between the same two points.
    #[must_use]
    pub fn twin(&self, seg: SegmentId) -> Option<SegmentId> {
        let s = self.w.segments.get(seg as usize)?;
        self.w
            .node_adj
            .get(s.a as usize)?
            .iter()
            .copied()
            .find(|&o| {
                o != seg
                    && self.w.segments.get(o as usize).is_some_and(|x| {
                        x.owner == s.owner && [(s.a, s.b), (s.b, s.a)].contains(&(x.a, x.b))
                    })
            })
    }

    pub(crate) fn cmd_double_track(&mut self, c: CompanyId, seg: SegmentId) -> Result<(), Reject> {
        let s = self.own_segment(c, seg)?;
        if self.twin(seg).is_some() {
            return Err(Reject::AlreadyBuilt);
        }
        if self
            .w
            .on_seg
            .get(seg as usize)
            .is_some_and(|v| !v.is_empty())
        {
            return Err(Reject::Busy);
        }
        let per_km = self
            .defs
            .tiers
            .get(usize::from(s.tier))
            .map_or(0, |t| t.cost_per_km);
        self.spend(c, s.len_m.saturating_mul(per_km) / 1_000 * 4 / 5)?;
        if let Some(orig) = self.w.segments.get_mut(seg as usize) {
            orig.dir = 1;
        }
        self.push_segment(Segment { dir: -1, ..s });
        self.compile_blocks();
        Ok(())
    }

    pub(crate) fn cmd_set_direction(
        &mut self,
        c: CompanyId,
        seg: SegmentId,
        toward: Option<NodeId>,
    ) -> Result<(), Reject> {
        let s = self.own_segment(c, seg)?;
        let dir = match toward {
            None => 0,
            Some(n) if n == s.b => 1,
            Some(n) if n == s.a => -1,
            Some(_) => return Err(Reject::NoSuchThing),
        };
        if self
            .w
            .on_seg
            .get(seg as usize)
            .is_some_and(|v| !v.is_empty())
        {
            return Err(Reject::Busy);
        }
        if let Some(s) = self.w.segments.get_mut(seg as usize) {
            s.dir = dir;
        }
        self.compile_blocks();
        Ok(())
    }

    pub(crate) fn cmd_place_signal(&mut self, c: CompanyId, node: NodeId) -> Result<(), Reject> {
        let n = self.w.nodes.get(node as usize).ok_or(Reject::NoSuchThing)?;
        if n.kind != NodeKind::Plain {
            return Err(Reject::TileTaken);
        }
        let own = self.w.node_adj.get(node as usize).is_some_and(|adj| {
            adj.iter().any(|&s| {
                self.w
                    .segments
                    .get(s as usize)
                    .is_some_and(|sg| sg.owner == c)
            })
        });
        if !own {
            return Err(Reject::NotOwner);
        }
        let cost = self.defs.rules.signal_cost;
        self.spend(c, cost)?;
        if let Some(n) = self.w.nodes.get_mut(node as usize) {
            n.kind = NodeKind::Signal;
        }
        self.compile_blocks();
        Ok(())
    }

    pub(crate) fn cmd_build_siding(&mut self, c: CompanyId, seg: SegmentId) -> Result<(), Reject> {
        let s = self
            .w
            .segments
            .get(seg as usize)
            .ok_or(Reject::NoSuchThing)?
            .clone();
        if s.owner != c {
            return Err(Reject::NotOwner);
        }
        if s.len_m < 3_000 {
            return Err(Reject::TooShort);
        }
        if self.twin(seg).is_some() {
            return Err(Reject::AlreadyBuilt);
        }
        if self
            .w
            .on_seg
            .get(seg as usize)
            .is_some_and(|v| !v.is_empty())
        {
            return Err(Reject::Busy);
        }
        let tdef = self
            .defs
            .tiers
            .get(usize::from(s.tier))
            .ok_or(Reject::NotAvailable)?;
        let third = s.len_m / 3;
        let cost = third * tdef.cost_per_km / 1000 + 2 * self.defs.rules.signal_cost;
        self.spend(c, cost)?;
        let (na, nb) = (
            self.w
                .nodes
                .get(s.a as usize)
                .ok_or(Reject::NoSuchThing)?
                .clone(),
            self.w
                .nodes
                .get(s.b as usize)
                .ok_or(Reject::NoSuchThing)?
                .clone(),
        );
        let lerp = |p: i64, q: i64, k: i64| p + (q - p) * k / 3;
        let mut new_nodes = [0u32; 2];
        for (i, k) in [1i64, 2].into_iter().enumerate() {
            let id = u32::try_from(self.w.nodes.len()).unwrap_or(u32::MAX);
            self.w.nodes.push(Node {
                x_m: lerp(na.x_m, nb.x_m, k),
                y_m: lerp(na.y_m, nb.y_m, k),
                elev_m: lerp(na.elev_m, nb.elev_m, k),
                kind: NodeKind::Signal,
            });
            self.w.node_adj.push(Vec::new());
            if let Some(slot) = new_nodes.get_mut(i) {
                *slot = id;
            }
        }
        let [n1, n2] = new_nodes;
        // The original segment becomes the first third, a -> n1.
        if let Some(orig) = self.w.segments.get_mut(seg as usize) {
            orig.b = n1;
            orig.len_m = third;
        }
        if let Some(adj) = self.w.node_adj.get_mut(s.b as usize) {
            adj.retain(|&x| x != seg);
        }
        if let Some(adj) = self.w.node_adj.get_mut(n1 as usize) {
            adj.push(seg);
        }
        let mk = |a: NodeId, b: NodeId, len_m: i64, siding: bool| Segment {
            a,
            b,
            len_m,
            grade_bp: s.grade_bp,
            tier: s.tier,
            siding,
            dir: s.dir,
            owner: c,
            block: 0,
        };
        let mid = s.len_m - 2 * third;
        self.push_segment(mk(n1, n2, mid, false));
        self.push_segment(mk(n1, n2, mid, true));
        self.push_segment(mk(n2, s.b, third, false));
        self.compile_blocks();
        Ok(())
    }

    /// True if a train could run through a node from one segment to the other, in either order.
    /// The up and down lines of a double track never do.
    fn continues(&self, node: usize, x: u32, y: u32) -> bool {
        let (Some(x), Some(y)) = (
            self.w.segments.get(x as usize),
            self.w.segments.get(y as usize),
        ) else {
            return false;
        };
        if x.dir == 0 || y.dir == 0 {
            return true;
        }
        let arrives = |s: &Segment| (s.dir == 1) == (s.b as usize == node);
        let parallel = [(x.a, x.b), (x.b, x.a)].contains(&(y.a, y.b));
        arrives(x) != arrives(y) && !parallel
    }

    /// Groups segments into signal blocks and rebuilds the occupancy counts.
    pub(crate) fn compile_blocks(&mut self) {
        let n = self.w.segments.len();
        let mut parent: Vec<usize> = (0..n).collect();
        for (ni, node) in self.w.nodes.iter().enumerate() {
            if node.kind != NodeKind::Plain {
                continue;
            }
            let Some(adj) = self.w.node_adj.get(ni) else {
                continue;
            };
            let owner = |s: u32| self.w.segments.get(s as usize).map(|sg| sg.owner);
            for (k, &first) in adj.iter().enumerate() {
                for &other in adj.iter().skip(k + 1) {
                    if owner(first) != owner(other) || !self.continues(ni, first, other) {
                        continue;
                    }
                    let ra = find(&mut parent, first as usize);
                    let rb = find(&mut parent, other as usize);
                    if ra != rb {
                        if let Some(slot) = parent.get_mut(ra.max(rb)) {
                            *slot = ra.min(rb);
                        }
                    }
                }
            }
        }
        let mut ids: Vec<Option<BlockId>> = alloc::vec![None; n];
        let mut next: BlockId = 0;
        for i in 0..n {
            let r = find(&mut parent, i);
            let id = match ids.get(r).copied().flatten() {
                Some(id) => id,
                None => {
                    let id = next;
                    next += 1;
                    if let Some(slot) = ids.get_mut(r) {
                        *slot = Some(id);
                    }
                    id
                }
            };
            if let Some(s) = self.w.segments.get_mut(i) {
                s.block = id;
            }
        }
        self.w.block_count = alloc::vec![0; next as usize];
        self.w.block_signalled = alloc::vec![false; next as usize];
        for s in &self.w.segments {
            let signal = [s.a, s.b].iter().any(|&n| {
                self.w
                    .nodes
                    .get(n as usize)
                    .is_some_and(|n| n.kind == NodeKind::Signal)
            });
            if let Some(flag) = self.w.block_signalled.get_mut(s.block as usize) {
                *flag |= signal;
            }
        }
        for (si, trains) in self.w.on_seg.iter().enumerate() {
            let blk = self.w.segments.get(si).map_or(0, |s| s.block as usize);
            if let Some(c) = self.w.block_count.get_mut(blk) {
                *c += u32::try_from(trains.len()).unwrap_or(0);
            }
        }
    }

    /// Shortest way over a company's track by travel effort, as the nodes to visit after `from`.
    #[must_use]
    pub fn find_path(&self, company: CompanyId, from: NodeId, to: NodeId) -> Option<Vec<NodeId>> {
        self.find_path_for(company, from, to, 0)
    }

    /// True if the rail of a segment will bear an axle of this weight.
    pub(crate) fn bears(&self, s: &Segment, axle_kg: i64) -> bool {
        self.defs
            .tiers
            .get(usize::from(s.tier))
            .is_some_and(|t| t.max_axle_kg >= axle_kg)
    }

    /// As [`Game::find_path`], using only rail that will bear the given axle load.
    #[must_use]
    pub fn find_path_for(
        &self,
        company: CompanyId,
        from: NodeId,
        to: NodeId,
        axle_kg: i64,
    ) -> Option<Vec<NodeId>> {
        let n = self.w.nodes.len();
        if from as usize >= n || to as usize >= n {
            return None;
        }
        let mut best: Vec<(i64, NodeId)> = alloc::vec![(i64::MAX, 0); n];
        let mut heap = BinaryHeap::new();
        *best.get_mut(from as usize)? = (0, from);
        heap.push(Reverse((0i64, from)));
        while let Some(Reverse((d, u))) = heap.pop() {
            if u == to {
                break;
            }
            if best.get(u as usize).is_none_or(|b| d > b.0) {
                continue;
            }
            for &sid in self.w.node_adj.get(u as usize).into_iter().flatten() {
                let Some(s) = self.w.segments.get(sid as usize) else {
                    continue;
                };
                if s.owner != company || !self.bears(s, axle_kg) || !s.runs_from(u) {
                    continue;
                }
                let v = if s.a == u { s.b } else { s.a };
                let nd = d + s.len_m + s.grade_bp.abs() * s.len_m / 500;
                if let Some(b) = best.get_mut(v as usize).filter(|b| nd < b.0) {
                    *b = (nd, u);
                    heap.push(Reverse((nd, v)));
                }
            }
        }
        if best.get(to as usize)?.0 == i64::MAX {
            return None;
        }
        let mut path = Vec::new();
        let mut cur = to;
        while cur != from {
            path.push(cur);
            cur = best.get(cur as usize)?.1;
        }
        path.reverse();
        Some(path)
    }

    /// Plans a route over the tile grid for new track: the corner tiles, reusing existing track
    /// where it helps. Returns the tiles to join with straight pieces, start and end included.
    #[must_use]
    pub fn plan_route(&self, from: (i32, i32), to: (i32, i32)) -> Option<Vec<(i32, i32)>> {
        let t = &self.w.terrain;
        if !t.in_bounds(from.0, from.1) || !t.in_bounds(to.0, to.1) || from == to {
            return None;
        }
        let w = usize::try_from(t.w).ok()?;
        let h = usize::try_from(t.h).ok()?;
        let idx = |x: i32, y: i32| {
            usize::try_from(y)
                .ok()
                .map(|y| y * w + usize::try_from(x).unwrap_or(0))
        };
        let mut dist = alloc::vec![i64::MAX; w * h];
        let mut prev = alloc::vec![usize::MAX; w * h];
        let mut heap = BinaryHeap::new();
        let start = idx(from.0, from.1)?;
        let goal = idx(to.0, to.1)?;
        *dist.get_mut(start)? = 0;
        heap.push(Reverse((0i64, start)));
        let max_grade = self.defs.rules.max_grade_bp;
        while let Some(Reverse((d, u))) = heap.pop() {
            if dist.get(u).is_none_or(|&best| d > best) {
                continue;
            }
            if u == goal {
                break;
            }
            let ux = i32::try_from(u % w).ok()?;
            let uy = i32::try_from(u / w).ok()?;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (vx, vy) = (ux + dx, uy + dy);
                    if !t.in_bounds(vx, vy) {
                        continue;
                    }
                    let Some(v) = idx(vx, vy) else { continue };
                    let dh = (t.height(vx, vy) - t.height(ux, uy)).abs();
                    let gbp = dh * BP / t.tile_m.max(1);
                    if gbp > max_grade {
                        continue;
                    }
                    let mut step = if dx != 0 && dy != 0 { 14 } else { 10 };
                    if self.w.node_by_tile.contains_key(&(vx, vy)) {
                        step = step * 2 / 5;
                    }
                    if t.is_water(vx, vy) {
                        step += 150;
                    }
                    step += gbp / 4;
                    let nd = d + step;
                    if let (Some(best), Some(back)) = (dist.get_mut(v), prev.get_mut(v)) {
                        if nd >= *best {
                            continue;
                        }
                        *best = nd;
                        *back = u;
                        heap.push(Reverse((nd, v)));
                    }
                }
            }
        }
        if *dist.get(goal)? == i64::MAX {
            return None;
        }
        let mut tiles = Vec::new();
        let mut cur = goal;
        loop {
            tiles.push((i32::try_from(cur % w).ok()?, i32::try_from(cur / w).ok()?));
            if cur == start {
                break;
            }
            cur = *prev.get(cur)?;
        }
        tiles.reverse();
        // Keep corners and tiles that already hold a node.
        let mut out = Vec::new();
        for (i, &p) in tiles.iter().enumerate() {
            let keep = i == 0
                || i + 1 == tiles.len()
                || self.w.node_by_tile.contains_key(&p)
                || tiles
                    .get(i - 1)
                    .zip(tiles.get(i + 1))
                    .is_some_and(|(a, b)| (p.0 - a.0, p.1 - a.1) != (b.0 - p.0, b.1 - p.1));
            if keep {
                out.push(p);
            }
        }
        Some(out)
    }
}
