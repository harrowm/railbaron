//! Working the line: moving trains, claiming blocks at signals, choosing a siding, head-on meets
//! on unsignalled track and the watchdog that stops any wait being permanent (plan 5).

use crate::num::{SUBSTEP_S, SUBSTEPS, mul_bp};

use crate::physics::Drive;
use crate::world::{
    Due, Event, Game, Loc, NodeId, NodeKind, SegmentId, StationId, Train, TrainId, TrainState,
    along,
};
use alloc::vec::Vec;

/// How often a train with nowhere to go looks again.
const IDLE_RETRY: u64 = 60;
/// How often a loading train moves goods.
const LOAD_STEP: u64 = 10;
/// A wake time that never comes: something else must wake the train.
const NEVER: u64 = u64::MAX;

/// What a train may do at the end of the line it stands on.
enum Entry {
    /// Run onto this segment.
    Clear(SegmentId),
    /// An opposing train is on it and nothing protects the section.
    Meet(SegmentId),
    /// Held at the signal, or until the given tick behind a train that has just left.
    Held(Option<u64>),
    /// No track leads there any more.
    NoRoute,
}

/// A run over one segment, worked out before the train sets off.
struct Run {
    ticks: u64,
    exit_v: i64,
    work_j: i64,
    stalled: bool,
}

impl Game {
    /// Attends to a train whose time has come.
    pub(crate) fn attend(&mut self, id: TrainId) {
        // The train is lifted out so that the others can be examined while it moves.
        if let Some(mut t) = self.w.trains.remove(&id) {
            t.wake = NEVER;
            let next = self.run_train(id, &mut t);
            t.wake = next;
            if next != NEVER {
                self.w.queue.insert((next, Due::Train(id)));
            }
            self.w.trains.insert(id, t);
        }
    }

    /// Brings a train's next attention forward (or sets it).
    pub(crate) fn wake_at(&mut self, id: TrainId, at: u64) {
        if let Some(t) = self.w.trains.get_mut(&id) {
            self.w.queue.remove(&(t.wake, Due::Train(id)));
            t.wake = at;
            self.w.queue.insert((at, Due::Train(id)));
        }
    }

    /// Something has cleared: held trains look again next minute.
    pub(crate) fn wake_blocked(&mut self) {
        let next = self.w.tick + 1;
        while let Some(id) = self.w.blocked.pop_first() {
            self.wake_at(id, next);
        }
    }

    /// Does what is due and returns when to look again.
    fn run_train(&mut self, id: TrainId, t: &mut Train) -> u64 {
        let now = self.w.tick;
        match t.state {
            TrainState::Idle => {
                self.start(id, t);
            }
            TrainState::Moving => match t.loc {
                Loc::AtNode(n) => self.at_node(id, t, n, false),
                Loc::OnSegment { arrive, .. } if arrive > now => return arrive,
                Loc::OnSegment { .. } => self.reach_end(id, t),
            },
            TrainState::WaitingSignal | TrainState::Yielding => {
                if let Loc::AtNode(n) = t.loc {
                    let held = now.saturating_sub(t.waiting_since);
                    let force =
                        t.waiting_since > 0 && held > u64::from(self.defs.rules.deadlock_ticks);
                    self.at_node(id, t, n, force);
                }
            }
            TrainState::WaitingPlatform => self.arrive(id, t),
            TrainState::Loading { since, worked } => {
                let dwell = u32::try_from(now - since).unwrap_or(u32::MAX);
                let minutes = u32::try_from(now - worked).unwrap_or(u32::MAX);
                if self.work_platform(t, dwell, minutes) {
                    self.depart(id, t);
                } else {
                    t.state = TrainState::Loading { since, worked: now };
                }
            }
            TrainState::Standoff { until, priority } => {
                if until <= now {
                    t.state = if priority {
                        TrainState::Moving
                    } else {
                        TrainState::Yielding
                    };
                    if !priority {
                        t.waiting_since = now;
                    }
                }
            }
            TrainState::BrokenDown { until } => {
                if until <= now {
                    t.state = TrainState::Moving;
                }
            }
        }
        self.next_look(id, t)
    }

    /// When a train in its present state next needs attention.
    fn next_look(&mut self, id: TrainId, t: &Train) -> u64 {
        let now = self.w.tick;
        match t.state {
            TrainState::Idle => now + IDLE_RETRY,
            TrainState::Moving => match t.loc {
                Loc::OnSegment { arrive, .. } => arrive.max(now + 1),
                Loc::AtNode(_) => now + 1,
            },
            TrainState::WaitingSignal | TrainState::Yielding => {
                self.w.blocked.insert(id);
                // The watchdog: however long the wait, it is looked at again after this.
                let patience = u64::from(self.defs.rules.deadlock_ticks) + 1;
                (t.waiting_since + patience).max(now + 1)
            }
            TrainState::WaitingPlatform => {
                self.w.blocked.insert(id);
                NEVER
            }
            TrainState::Loading { .. } => now + LOAD_STEP,
            TrainState::Standoff { until, .. } | TrainState::BrokenDown { until } => {
                until.max(now + 1)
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
        } else if let Some(path) = self.find_path_for(t.owner, here, goal, self.axle(t)) {
            t.path = path;
            t.state = TrainState::Moving;
            self.at_node(id, t, here, false);
        }
    }

    fn hold(&self, t: &mut Train) {
        t.v_mms = 0;
        if t.waiting_since == 0 {
            t.waiting_since = self.w.tick.max(1);
        }
        if t.state != TrainState::Yielding {
            t.state = TrainState::WaitingSignal;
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
            Entry::Clear(seg) => self.enter(id, t, seg, node, self.w.tick),
            // A train already giving way waits for the other to clear the section.
            Entry::Meet(seg) if force || t.state != TrainState::Yielding => {
                self.meet(id, t, seg, node);
            }
            Entry::Meet(_) => self.hold(t),
            Entry::Held(clear) => {
                self.hold(t);
                if let Some(at) = clear {
                    // Only following a train just gone: try again as soon as it is clear.
                    t.state = TrainState::Moving;
                    t.wake = at;
                }
            }
            // The line was altered under the train: find the way again.
            Entry::NoRoute => {
                let path = self
                    .target(t)
                    .and_then(|(_, goal)| self.find_path_for(t.owner, node, goal, self.axle(t)));
                t.state = if path.is_some() {
                    TrainState::Moving
                } else {
                    TrainState::Idle
                };
                t.path = path.unwrap_or_default();
            }
        }
    }

    fn axle(&self, t: &Train) -> i64 {
        self.defs
            .locos
            .get(usize::from(t.loco))
            .map_or(0, |l| l.axle_kg)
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

    /// Room a train takes up on the line: itself and a braking margin.
    fn headway_mm(&self, t: &Train) -> i64 {
        200_000 + 10_000 * i64::try_from(t.wagons.len()).unwrap_or(0)
    }

    /// When the last train to leave this way will have drawn clear, if it has not yet.
    fn just_left(&self, seg: SegmentId, from: NodeId) -> Option<u64> {
        let s = self.w.segments.get(seg as usize)?;
        let (forward, len_mm) = (s.a == from, (s.len_m * 1_000).max(1));
        self.w
            .on_seg
            .get(seg as usize)?
            .iter()
            .filter_map(|id| {
                let o = self.w.trains.get(id)?;
                let Loc::OnSegment {
                    forward: f,
                    depart,
                    arrive,
                    ..
                } = o.loc
                else {
                    return None;
                };
                let room = self.headway_mm(o).min(len_mm);
                if f != forward || along(len_mm, depart, arrive, self.w.tick) >= room {
                    return None;
                }
                let whole = i128::from(arrive.saturating_sub(depart));
                let need = whole * i128::from(room) / i128::from(len_mm);
                Some(depart + u64::try_from(need).unwrap_or(0) + 1)
            })
            .max()
    }

    /// The earliest a train may reach the far end behind those already going that way, with the
    /// speed of the one immediately ahead.
    fn behind(&self, seg: SegmentId, forward: bool, len_mm: i64) -> Option<(u64, i64)> {
        self.w
            .on_seg
            .get(seg as usize)?
            .iter()
            .filter_map(|id| {
                let o = self.w.trains.get(id)?;
                match o.loc {
                    Loc::OnSegment {
                        forward: f,
                        depart,
                        arrive,
                        ..
                    } if f == forward => {
                        let whole = i128::from(arrive.saturating_sub(depart).max(1));
                        let gap = whole * i128::from(self.headway_mm(o).min(len_mm))
                            / i128::from(len_mm.max(1));
                        Some((arrive + u64::try_from(gap).unwrap_or(0) + 1, o.v_mms))
                    }
                    _ => None,
                }
            })
            .max()
    }

    /// Fastest a train can take the turn from one stretch into the next.
    fn curve_limit(&self, from: NodeId, at: NodeId, next: NodeId) -> Option<i64> {
        let xy = |n: NodeId| self.w.nodes.get(n as usize).map(|n| (n.x_m, n.y_m));
        let ((ax, ay), (bx, by), (cx, cy)) = (xy(from)?, xy(at)?, xy(next)?);
        let (ux, uy) = (i128::from(bx - ax), i128::from(by - ay));
        let (vx, vy) = (i128::from(cx - bx), i128::from(cy - by));
        let dot = ux * vx + uy * vy;
        // Four times the squared cosine compares the angle without roots.
        let square = dot * dot * 4;
        let norm = (ux * ux + uy * uy) * (vx * vx + vy * vy);
        if dot <= 0 {
            Some(8_000)
        } else if square < norm * 2 {
            Some(12_000)
        } else if square < norm * 3 {
            Some(20_000)
        } else {
            None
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
                (joins && s.owner == t.owner && s.runs_from(from) && self.bears(s, self.axle(t)))
                    .then_some((s.siding, id))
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
            !(occupied && self.needs_block(seg, from))
                && self.opposing(seg, from).is_none()
                && self.just_left(seg, from).is_none()
        };
        if let Some(&(_, seg)) = ways.iter().find(free) {
            return Entry::Clear(seg);
        }
        // Unprotected and only blocked by a train coming the other way: they meet.
        if let Some(&(_, seg)) = ways
            .iter()
            .find(|&&(_, seg)| !self.needs_block(seg, from) && self.opposing(seg, from).is_some())
        {
            return Entry::Meet(seg);
        }
        if !force {
            // With no block or oncoming train in the way, only the gap is being waited for.
            let following = ways.iter().find_map(|&(_, seg)| {
                let block = self.w.segments.get(seg as usize)?.block as usize;
                let occupied = self.w.block_count.get(block).copied().unwrap_or(0) > 0;
                let shut = occupied && self.needs_block(seg, from);
                (!shut && self.opposing(seg, from).is_none())
                    .then(|| self.just_left(seg, from))
                    .flatten()
            });
            Entry::Held(following)
        } else if self.opposing(first, from).is_some() {
            Entry::Meet(first)
        } else {
            Entry::Clear(first)
        }
    }

    /// Sets a train running along a segment from `from`, leaving at `depart`, and works out when
    /// it will get to the other end.
    fn enter(&mut self, id: TrainId, t: &mut Train, seg: SegmentId, from: NodeId, depart: u64) {
        let Some(s) = self.w.segments.get(seg as usize) else {
            return;
        };
        let (forward, len_mm, block) = (s.a == from, (s.len_m * 1_000).max(1), s.block as usize);
        let Some(run) = self.plan_run(t, seg, forward, len_mm) else {
            return;
        };
        let mut arrive = depart + run.ticks;
        t.v_mms = run.exit_v;
        if let Some((earliest, their_v)) = self.behind(seg, forward, len_mm) {
            if earliest > arrive {
                arrive = earliest;
                t.v_mms = t.v_mms.min(their_v);
            }
        }
        if run.stalled {
            self.events.push(Event::Stalled { train: id });
        }
        t.fuel_mj = (t.fuel_mj - run.work_j / 1_000_000).max(0);
        t.loc = Loc::OnSegment {
            seg,
            forward,
            depart,
            arrive,
        };
        t.state = TrainState::Moving;
        t.waiting_since = 0;
        self.w.blocked.remove(&id);
        if let Some(v) = self.w.on_seg.get_mut(seg as usize) {
            v.push(id);
        }
        if let Some(n) = self.w.block_count.get_mut(block) {
            *n += 1;
        }
    }

    /// Runs the physics over a segment. Once the speed settles the rest is simple division.
    fn plan_run(&self, t: &Train, seg: SegmentId, forward: bool, len_mm: i64) -> Option<Run> {
        let mut drive = self.drive(t, seg, forward)?;
        // Work left in the bunker; once it is done the train can only crawl.
        let fuel_j = t.fuel_mj.saturating_mul(1_000_000);
        let fuel_bp = self.fitted(t).fuel_bp;
        let crawl = (self.defs.rules.crawl_mms / 4).max(1);
        let (mut v, mut pos, mut ticks, mut work_j) = (t.v_mms, 0i64, 0u64, 0i64);
        let mut stalled = false;
        while pos < len_mm {
            if work_j >= fuel_j {
                drive.limit_mms = drive.limit_mms.min(self.defs.rules.crawl_mms);
            }
            let before = v;
            let mut pulled = 0;
            for _ in 0..SUBSTEPS {
                let (mut next, pull) = drive.step(v);
                if next == 0 {
                    // Banked up the hill at a crawl so that no train is stranded for ever.
                    stalled |= v == 0 && drive.stalls();
                    next = crawl;
                }
                v = next;
                pulled = pull;
                pos = pos.saturating_add(v * SUBSTEP_S);
                work_j = work_j.saturating_add(mul_bp(pull * (v * SUBSTEP_S / 1_000), fuel_bp));
            }
            ticks += 1;
            if v == before && pos < len_mm {
                let minute = (v * SUBSTEP_S * SUBSTEPS).max(1);
                let each = mul_bp(pulled * (minute / 1_000), fuel_bp);
                let mut rest = (len_mm - pos + minute - 1) / minute;
                // Skip to the end, or to where the fuel gives out.
                if each > 0 && work_j < fuel_j {
                    rest = rest.min((fuel_j - work_j + each - 1) / each);
                }
                ticks += u64::try_from(rest).unwrap_or(0);
                pos = pos.saturating_add(minute.saturating_mul(rest));
                work_j = work_j.saturating_add(each.saturating_mul(rest));
            }
        }
        Some(Run {
            ticks: ticks.max(1),
            exit_v: v,
            work_j,
            stalled,
        })
    }

    /// Holds a train where it is on the line for a while; those behind are held back with it.
    fn delay(&mut self, id: TrainId, t: &mut Train, by: u64) {
        let Loc::OnSegment {
            seg,
            forward,
            depart,
            arrive,
        } = t.loc
        else {
            return;
        };
        t.loc = Loc::OnSegment {
            seg,
            forward,
            depart: depart + by,
            arrive: arrive + by,
        };
        let followers: Vec<TrainId> = self.w.on_seg.get(seg as usize).cloned().unwrap_or_default();
        for other in followers {
            let Some(o) = self.w.trains.get_mut(&other) else {
                continue;
            };
            if let Loc::OnSegment {
                forward: f,
                arrive: a,
                depart: d,
                ..
            } = o.loc
            {
                if other != id && f == forward && a > arrive {
                    o.loc = Loc::OnSegment {
                        seg,
                        forward,
                        depart: d + by,
                        arrive: a + by,
                    };
                }
            }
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
            self.wake_blocked();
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

        let by = u64::from(penalty.max(1));
        let until = self.w.tick + by;
        let stand = |priority| TrainState::Standoff { until, priority };
        other.v_mms = 0;
        if i_win {
            // Set the other train back; this one sets off when the delay is over.
            if let Loc::OnSegment {
                seg: s, forward, ..
            } = other.loc
            {
                self.release(s, other_id);
                if let Some(sg) = self.w.segments.get(s as usize) {
                    other.loc = Loc::AtNode(if forward { sg.a } else { sg.b });
                }
            }
            t.v_mms = 0;
            self.enter(id, t, seg, from, until);
        } else {
            t.v_mms = 0;
            self.delay(other_id, &mut other, by);
        }
        t.state = stand(i_win);
        other.state = stand(!i_win);
        self.w.queue.remove(&(other.wake, Due::Train(other_id)));
        other.wake = until;
        self.w.queue.insert((until, Due::Train(other_id)));
        self.w.blocked.remove(&other_id);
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

    /// The forces on a train on a segment, run in the given direction.
    #[must_use]
    pub fn drive(&self, t: &Train, seg: SegmentId, forward: bool) -> Option<Drive> {
        let s = self.w.segments.get(seg as usize)?;
        let loco = self.defs.locos.get(usize::from(t.loco))?;
        let tier = self.defs.tiers.get(usize::from(s.tier))?;
        let rules = &self.defs.rules;
        let fitted = self.fitted(t);
        let grade_bp = if forward { s.grade_bp } else { -s.grade_bp };
        let mut limit = loco.max_speed_mms.min(tier.max_speed_mms);
        if grade_bp < -rules.downhill_grade_bp && !fitted.brakes {
            limit = limit.min(rules.downhill_cap_mms);
        }
        if t.fuel_mj <= 0 {
            limit = limit.min(rules.crawl_mms);
        }
        let drive = Drive {
            mass_kg: self.train_mass_kg(t),
            te_n: loco.te_n,
            power_w: loco.power_w,
            wagons: i64::try_from(t.wagons.len()).unwrap_or(0),
            grade_bp,
            roll_n_per_t: rules.c_roll_n_per_t,
            air_x100: rules.c_air_x100,
            limit_mms: limit,
        };
        Some(drive.scaled(fitted.power_bp, fitted.roll_bp, fitted.drag_bp))
    }

    /// The train has got to the end of its segment: off it, and on to whatever comes next.
    fn reach_end(&mut self, id: TrainId, t: &mut Train) {
        let Loc::OnSegment { seg, forward, .. } = t.loc else {
            return;
        };
        let Some(s) = self.w.segments.get(seg as usize) else {
            return;
        };
        let (start, end) = if forward { (s.a, s.b) } else { (s.b, s.a) };
        self.release(seg, id);
        t.loc = Loc::AtNode(end);
        if t.path.first() == Some(&end) {
            t.path.remove(0);
        }
        if let Some(limit) = t
            .path
            .first()
            .and_then(|&next| self.curve_limit(start, end, next))
        {
            t.v_mms = t.v_mms.min(limit);
        }
        self.at_node(id, t, end, false);
    }

    /// Fills the bunker and tank at a station and charges for it.
    fn refuel(&mut self, t: &mut Train) {
        let cap = self
            .defs
            .locos
            .get(usize::from(t.loco))
            .map_or(0, |l| l.fuel_cap_mj);
        let added = (cap - t.fuel_mj).max(0);
        t.fuel_mj = cap;
        let price = added.saturating_mul(self.defs.rules.fuel_price_per_gj) / 1_000;
        self.charge(t.owner, price);
    }

    /// Daily: unreliable engines may fail on the road.
    pub(crate) fn breakdowns(&mut self) {
        let mut at_risk = Vec::new();
        for (&id, t) in &self.w.trains {
            if t.state == TrainState::Moving {
                let base = self
                    .defs
                    .locos
                    .get(usize::from(t.loco))
                    .map_or(100, |l| l.reliability);
                let risk = (100 - base - self.fitted(t).reliability_add).max(0);
                at_risk.push((id, u64::try_from(risk).unwrap_or(0) * 5));
            }
        }
        for (id, risk) in at_risk {
            if self.rng.below(10_000) >= risk {
                continue;
            }
            let ticks = 120 + u32::try_from(self.rng.below(480)).unwrap_or(0);
            if let Some(mut t) = self.w.trains.remove(&id) {
                let until = self.w.tick + u64::from(ticks);
                self.delay(id, &mut t, u64::from(ticks));
                t.state = TrainState::BrokenDown { until };
                self.w.queue.remove(&(t.wake, Due::Train(id)));
                t.wake = until;
                self.w.queue.insert((until, Due::Train(id)));
                self.w.trains.insert(id, t);
                self.events.push(Event::TrainBrokeDown { train: id, ticks });
            }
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
        t.progress = 0;
        t.waiting_since = 0;
        self.w.blocked.remove(&id);
        let now = self.w.tick;
        t.state = TrainState::Loading {
            since: now,
            worked: now,
        };
        self.refuel(t);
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
