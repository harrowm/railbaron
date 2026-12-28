//! Working the line: moving trains, claiming blocks at signals, choosing a siding, head-on meets
//! on unsignalled track and the watchdog that stops any wait being permanent (plan 5).

use crate::world::{
    Event, Game, LoadMode, Loc, NodeId, NodeKind, SegmentId, StationId, Train, TrainId, TrainState,
};
use alloc::vec::Vec;

/// How often a train with nowhere to go looks again.
const IDLE_RETRY: u64 = 60;
/// Minutes at a platform (loading rules arrive with M4).
const DWELL: u32 = 10;

/// What a train may do at the end of the line it stands on.
enum Entry {
    /// Run onto this segment.
    Clear(SegmentId),
    /// An opposing train is on it and nothing protects the section.
    Meet(SegmentId),
    /// Held at the signal.
    Held,
    /// No track leads there any more.
    NoRoute,
}

impl Game {
    pub(crate) fn run_trains(&mut self) {
        let ids: Vec<TrainId> = self.w.trains.keys().copied().collect();
        for id in ids {
            // The train is lifted out so that the others can be examined while it moves.
            if let Some(mut t) = self.w.trains.remove(&id) {
                self.run_train(id, &mut t);
                self.w.trains.insert(id, t);
            }
        }
    }

    fn run_train(&mut self, id: TrainId, t: &mut Train) {
        match t.state {
            TrainState::Idle => {
                if (self.w.tick + u64::from(id)) % IDLE_RETRY == 0 {
                    self.start(id, t);
                }
            }
            TrainState::Moving => match t.loc {
                Loc::AtNode(n) => self.at_node(id, t, n, false),
                Loc::OnSegment { .. } => self.advance(id, t),
            },
            TrainState::WaitingSignal | TrainState::Yielding => {
                if let Loc::AtNode(n) = t.loc {
                    t.wait_ticks += 1;
                    let force = t.wait_ticks > self.defs.rules.deadlock_ticks;
                    self.at_node(id, t, n, force);
                }
            }
            TrainState::WaitingPlatform => self.arrive(id, t),
            TrainState::Loading { dwell } => {
                let stay = match t.orders.get(t.order_idx).map(|o| o.mode) {
                    Some(LoadMode::WaitTicks(n)) => n.max(DWELL),
                    _ => DWELL,
                };
                if dwell < stay {
                    t.state = TrainState::Loading { dwell: dwell + 1 };
                } else {
                    self.depart(id, t);
                }
            }
            TrainState::Standoff {
                remaining,
                priority,
            } => {
                t.state = if remaining > 1 {
                    TrainState::Standoff {
                        remaining: remaining - 1,
                        priority,
                    }
                } else if priority {
                    TrainState::Moving
                } else {
                    TrainState::Yielding
                };
            }
            TrainState::BrokenDown { remaining } => {
                t.state = if remaining > 1 {
                    TrainState::BrokenDown {
                        remaining: remaining - 1,
                    }
                } else {
                    TrainState::Moving
                };
            }
        }
    }

    fn target(&self, t: &Train) -> Option<(StationId, NodeId)> {
        let order = t.orders.get(t.order_idx)?;
        let st = self.w.stations.get(order.station as usize)?;
        Some((order.station, st.node))
    }

    fn start(&mut self, id: TrainId, t: &mut Train) {
        let (Some((_, goal)), Loc::AtNode(here)) = (self.target(t), t.loc) else {
            return;
        };
        if here == goal {
            self.arrive(id, t);
        } else if let Some(path) = self.find_path(t.owner, here, goal) {
            t.path = path;
            t.state = TrainState::Moving;
        }
    }

    fn at_node(&mut self, id: TrainId, t: &mut Train, node: NodeId, force: bool) {
        if self.target(t).is_some_and(|(_, goal)| goal == node) {
            self.arrive(id, t);
            return;
        }
        let Some(&next) = t.path.first() else {
            t.state = TrainState::Idle;
            return;
        };
        match self.entry(t, node, next, force) {
            Entry::Clear(seg) => self.enter(id, t, seg, node),
            // A train already giving way waits for the other to clear the section.
            Entry::Meet(seg) if force || t.state != TrainState::Yielding => {
                self.meet(id, t, seg, node);
            }
            Entry::Meet(_) => {}
            Entry::Held => {
                t.v_mms = 0;
                if t.state != TrainState::Yielding {
                    t.state = TrainState::WaitingSignal;
                }
            }
            // The line was altered under the train: find the way again.
            Entry::NoRoute => {
                let path = self
                    .target(t)
                    .and_then(|(_, goal)| self.find_path(t.owner, node, goal));
                t.state = if path.is_some() {
                    TrainState::Moving
                } else {
                    TrainState::Idle
                };
                t.path = path.unwrap_or_default();
            }
        }
    }

    /// An opposing train on a segment, for a train about to run from `from`.
    fn opposing(&self, seg: SegmentId, from: NodeId) -> Option<TrainId> {
        let forward = self.w.segments.get(seg as usize)?.a == from;
        self.w
            .on_seg
            .get(seg as usize)?
            .iter()
            .copied()
            .find(|other| {
                matches!(self.w.trains.get(other).map(|t| t.loc),
                Some(Loc::OnSegment { forward: f, .. }) if f != forward)
            })
    }

    /// Whether entering this segment from `from` needs the block to be empty: always past a
    /// signal, and when leaving a station into a section that has signals.
    fn needs_block(&self, seg: SegmentId, from: NodeId) -> bool {
        let block = self
            .w
            .segments
            .get(seg as usize)
            .map_or(0, |s| s.block as usize);
        match self.w.nodes.get(from as usize).map(|n| n.kind) {
            Some(NodeKind::Signal) => true,
            Some(NodeKind::Station(_)) => {
                self.w.block_signalled.get(block).copied().unwrap_or(false)
            }
            _ => false,
        }
    }

    fn entry(&self, t: &Train, from: NodeId, to: NodeId, force: bool) -> Entry {
        let mut ways: Vec<(bool, SegmentId)> = self
            .w
            .node_adj
            .get(from as usize)
            .into_iter()
            .flatten()
            .filter_map(|&id| {
                let s = self.w.segments.get(id as usize)?;
                let joins = (s.a == from && s.b == to) || (s.a == to && s.b == from);
                (joins && s.owner == t.owner).then_some((s.siding, id))
            })
            .collect();
        // The main line first, then any loop.
        ways.sort_unstable();
        let Some(&(_, first)) = ways.first() else {
            return Entry::NoRoute;
        };
        let free = |&&(_, seg): &&(bool, SegmentId)| {
            let block = self
                .w
                .segments
                .get(seg as usize)
                .map_or(0, |s| s.block as usize);
            let occupied = self.w.block_count.get(block).copied().unwrap_or(0) > 0;
            !(occupied && self.needs_block(seg, from)) && self.opposing(seg, from).is_none()
        };
        if let Some(&(_, seg)) = ways.iter().find(free) {
            return Entry::Clear(seg);
        }
        if let Some(&(_, seg)) = ways.iter().find(|&&(_, seg)| !self.needs_block(seg, from)) {
            return Entry::Meet(seg);
        }
        if !force {
            Entry::Held
        } else if self.opposing(first, from).is_some() {
            Entry::Meet(first)
        } else {
            Entry::Clear(first)
        }
    }

    fn enter(&mut self, id: TrainId, t: &mut Train, seg: SegmentId, from: NodeId) {
        let Some(s) = self.w.segments.get(seg as usize) else {
            return;
        };
        t.loc = Loc::OnSegment {
            seg,
            forward: s.a == from,
            pos_mm: 0,
        };
        t.state = TrainState::Moving;
        t.wait_ticks = 0;
        let block = s.block as usize;
        if let Some(v) = self.w.on_seg.get_mut(seg as usize) {
            v.push(id);
        }
        if let Some(n) = self.w.block_count.get_mut(block) {
            *n += 1;
        }
    }

    pub(crate) fn release(&mut self, seg: SegmentId, id: TrainId) {
        let Some(v) = self.w.on_seg.get_mut(seg as usize) else {
            return;
        };
        let before = v.len();
        v.retain(|&x| x != id);
        if v.len() < before {
            let block = self
                .w
                .segments
                .get(seg as usize)
                .map_or(0, |s| s.block as usize);
            if let Some(n) = self.w.block_count.get_mut(block) {
                *n = n.saturating_sub(1);
            }
        }
    }

    /// Two trains meet head on. Both lose time; the heavier (or older) goes on and the other is
    /// set back to where it joined the section (decision D6).
    fn meet(&mut self, id: TrainId, t: &mut Train, seg: SegmentId, from: NodeId) {
        let Some(other_id) = self.opposing(seg, from) else {
            return;
        };
        let Some(mut other) = self.w.trains.remove(&other_id) else {
            return;
        };
        let mine = self.train_mass_kg(t);
        let theirs = self.train_mass_kg(&other);
        let i_win = mine > theirs || (mine == theirs && id < other_id);
        let lighter_t = mine.min(theirs) / 1_000;
        let extra = lighter_t / self.defs.rules.standoff_tonnes_per_tick.max(1);
        let penalty = self
            .defs
            .rules
            .standoff_base
            .saturating_add(u32::try_from(extra).unwrap_or(u32::MAX));
        let block = self.w.segments.get(seg as usize).map_or(0, |s| s.block);
        *self.w.congestion.entry(seg).or_insert(0) += 1;

        let stand = |priority| TrainState::Standoff {
            remaining: penalty.max(1),
            priority,
        };
        if i_win {
            // Set the other train back, then run on.
            if let Loc::OnSegment {
                seg: s, forward, ..
            } = other.loc
            {
                self.release(s, other_id);
                if let Some(sg) = self.w.segments.get(s as usize) {
                    other.loc = Loc::AtNode(if forward { sg.a } else { sg.b });
                }
            }
            self.enter(id, t, seg, from);
        }
        t.state = stand(i_win);
        other.state = stand(!i_win);
        t.v_mms = 0;
        other.v_mms = 0;
        self.w.trains.insert(other_id, other);
        let (priority, shunted) = if i_win {
            (id, other_id)
        } else {
            (other_id, id)
        };
        self.events.push(Event::StandoffStarted {
            block,
            priority,
            shunted,
            penalty,
        });
    }

    /// Speed the train may make on a segment (constant until the physics of M4).
    fn line_speed(&self, t: &Train, seg: SegmentId) -> i64 {
        let engine = self
            .defs
            .locos
            .get(usize::from(t.loco))
            .map_or(0, |l| l.max_speed_mms);
        let track = self
            .w
            .segments
            .get(seg as usize)
            .and_then(|s| self.defs.tiers.get(usize::from(s.tier)))
            .map_or(0, |tier| tier.max_speed_mms);
        engine.min(track)
    }

    fn advance(&mut self, id: TrainId, t: &mut Train) {
        let Loc::OnSegment {
            seg,
            forward,
            pos_mm,
        } = t.loc
        else {
            return;
        };
        let Some(s) = self.w.segments.get(seg as usize) else {
            return;
        };
        let (len_mm, end) = (s.len_m * 1_000, if forward { s.b } else { s.a });
        t.v_mms = self.line_speed(t, seg);
        let pos = pos_mm.saturating_add(t.v_mms * 60);
        if pos < len_mm {
            t.loc = Loc::OnSegment {
                seg,
                forward,
                pos_mm: pos,
            };
            return;
        }
        self.release(seg, id);
        t.loc = Loc::AtNode(end);
        if t.path.first() == Some(&end) {
            t.path.remove(0);
        }
    }

    fn arrive(&mut self, id: TrainId, t: &mut Train) {
        let Some((station, _)) = self.target(t) else {
            return;
        };
        t.v_mms = 0;
        t.path.clear();
        let Some(st) = self.w.stations.get_mut(station as usize) else {
            return;
        };
        let platforms = self
            .defs
            .station_classes
            .get(usize::from(st.class))
            .map_or(1, |c| c.platforms);
        if st.docked.len() >= usize::from(platforms) {
            t.state = TrainState::WaitingPlatform;
            return;
        }
        st.docked.push(id);
        st.visits += 1;
        t.state = TrainState::Loading { dwell: 0 };
        self.events.push(Event::Arrived { train: id, station });
    }

    fn depart(&mut self, id: TrainId, t: &mut Train) {
        self.leave_platform(id);
        t.order_idx = (t.order_idx + 1) % t.orders.len().max(1);
        t.state = TrainState::Idle;
        t.path.clear();
        self.start(id, t);
    }
}
