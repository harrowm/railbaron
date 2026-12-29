//! The fleet: buying and selling engines and wagons and giving them their schedules (plan 3.8).

use crate::defs::{LocoDef, LocoId, Traction, UpgradeId, WagonClass};
use crate::num::{BP, Money, mul_bp};
use crate::world::{
    CompanyId, Due, Game, Loc, Order, Reject, StationId, Train, TrainId, TrainState, Wagon,
};
use alloc::vec::Vec;

/// Multipliers from a train's upgrades (10 000 = no change).
#[derive(Clone, Copy, Debug)]
pub struct Fitted {
    /// Power.
    pub power_bp: i64,
    /// Fuel burnt per unit of work.
    pub fuel_bp: i64,
    /// Air drag.
    pub drag_bp: i64,
    /// Rolling resistance.
    pub roll_bp: i64,
    /// Reliability points added.
    pub reliability_add: i64,
    /// Continuous brakes fitted.
    pub brakes: bool,
}

impl Default for Fitted {
    fn default() -> Self {
        Self {
            power_bp: BP,
            fuel_bp: BP,
            drag_bp: BP,
            roll_bp: BP,
            reliability_add: 0,
            brakes: false,
        }
    }
}

/// Longest schedule a train may be given.
pub const MAX_ORDERS: usize = 16;

impl Game {
    /// Mass of a train with its load, kg.
    #[must_use]
    pub fn train_mass_kg(&self, t: &Train) -> i64 {
        let engine = self
            .defs
            .locos
            .get(usize::from(t.loco))
            .map_or(0, |l| l.mass_kg);
        t.wagons.iter().fold(engine, |mass, w| {
            let tare = self
                .defs
                .wagons
                .get(w.class.index())
                .map_or(0, |d| d.tare_kg);
            let load: i64 = w
                .cargo
                .iter()
                .map(|b| {
                    let unit = self
                        .defs
                        .resources
                        .get(usize::from(b.res))
                        .map_or(0, |r| r.unit_mass_kg);
                    unit.saturating_mul(i64::from(b.units))
                })
                .sum();
            mass.saturating_add(tare).saturating_add(load)
        })
    }

    /// The locomotive type, if it can be bought this year in this scenario.
    #[must_use]
    pub fn loco_on_sale(&self, id: LocoId) -> Option<&LocoDef> {
        let year = self.year();
        self.defs.locos.get(usize::from(id)).filter(|l| {
            l.intro_year <= year && year <= l.retire_year && l.regions.overlaps(self.region)
        })
    }

    /// Price of an engine with its wagons.
    #[must_use]
    pub fn train_price(&self, loco: LocoId, wagons: &[WagonClass]) -> Money {
        let engine = self.defs.locos.get(usize::from(loco)).map_or(0, |l| l.cost);
        wagons.iter().fold(engine, |p, w| {
            p.saturating_add(self.defs.wagons.get(w.index()).map_or(0, |d| d.cost))
        })
    }

    pub(crate) fn cmd_buy_train(
        &mut self,
        c: CompanyId,
        station: StationId,
        loco: LocoId,
        wagons: &[WagonClass],
    ) -> Result<(), Reject> {
        let st = self
            .w
            .stations
            .get(station as usize)
            .ok_or(Reject::NoSuchThing)?;
        if st.owner != c {
            return Err(Reject::NotOwner);
        }
        let node = st.node;
        let def = self.loco_on_sale(loco).ok_or(Reject::NotAvailable)?;
        if wagons.is_empty() || wagons.len() > usize::from(def.max_wagons) {
            return Err(Reject::BadConsist);
        }
        let fuel_mj = def.fuel_cap_mj;
        self.spend(c, self.train_price(loco, wagons))?;
        let id = self.w.next_train;
        self.w.next_train += 1;
        self.w.trains.insert(
            id,
            Train {
                owner: c,
                loco,
                upgrades: 0,
                wagons: wagons
                    .iter()
                    .map(|&class| Wagon {
                        class,
                        cargo: Vec::new(),
                    })
                    .collect(),
                orders: Vec::new(),
                order_idx: 0,
                state: TrainState::Idle,
                loc: Loc::AtNode(node),
                path: Vec::new(),
                v_mms: 0,
                fuel_mj,
                waiting_since: 0,
                wake: 0,
                earned: 0,
                progress: 0,
            },
        );
        self.wake_at(id, self.w.tick + 1);
        Ok(())
    }

    /// Couples and uncouples wagons. New ones are paid for; ones taken off are sold for half,
    /// and anything left in them is lost.
    pub(crate) fn cmd_reform(
        &mut self,
        c: CompanyId,
        id: TrainId,
        wanted: &[WagonClass],
    ) -> Result<(), Reject> {
        let t = self.own_train(c, id)?;
        let most = self
            .defs
            .locos
            .get(usize::from(t.loco))
            .map_or(0, |l| usize::from(l.max_wagons));
        if wanted.is_empty() || wanted.len() > most {
            return Err(Reject::BadConsist);
        }
        let price = |w: WagonClass| self.defs.wagons.get(w.index()).map_or(0, |d| d.cost);
        let mut spare = t.wagons.clone();
        let mut bill: Money = 0;
        let made_up: Vec<Wagon> = wanted
            .iter()
            .map(|&class| match spare.iter().position(|w| w.class == class) {
                Some(i) => spare.remove(i),
                None => {
                    bill = bill.saturating_add(price(class));
                    Wagon {
                        class,
                        cargo: Vec::new(),
                    }
                }
            })
            .collect();
        let back = spare
            .iter()
            .fold(0, |sum: Money, w| sum.saturating_add(price(w.class) / 2));
        if back > bill {
            self.earn(c, back - bill);
        } else {
            self.spend(c, bill - back)?;
        }
        if let Some(t) = self.w.trains.get_mut(&id) {
            t.wagons = made_up;
        }
        Ok(())
    }

    fn own_train(&self, c: CompanyId, id: TrainId) -> Result<&Train, Reject> {
        let t = self.w.trains.get(&id).ok_or(Reject::NoSuchThing)?;
        if t.owner != c {
            return Err(Reject::NotOwner);
        }
        Ok(t)
    }

    pub(crate) fn cmd_set_orders(
        &mut self,
        c: CompanyId,
        id: TrainId,
        orders: &[Order],
    ) -> Result<(), Reject> {
        let t = self.own_train(c, id)?;
        if !(2..=MAX_ORDERS).contains(&orders.len()) {
            return Err(Reject::BadOrders);
        }
        // Every stop must be ours and reachable from the one before, starting where the train is.
        let mut from = match t.loc {
            Loc::AtNode(n) => n,
            Loc::OnSegment { seg, forward, .. } => {
                let s = self.w.segments.get(seg as usize).ok_or(Reject::BadOrders)?;
                if forward { s.b } else { s.a }
            }
        };
        let axle = self
            .defs
            .locos
            .get(usize::from(t.loco))
            .map_or(0, |l| l.axle_kg);
        for o in orders.iter().chain(orders.first()) {
            let st = self
                .w
                .stations
                .get(o.station as usize)
                .ok_or(Reject::BadOrders)?;
            if st.owner != c || self.find_path(c, from, st.node).is_none() {
                return Err(Reject::BadOrders);
            }
            if self.find_path_for(c, from, st.node, axle).is_none() {
                return Err(Reject::TooHeavy);
            }
            from = st.node;
        }
        self.leave_platform(id);
        if let Some(t) = self.w.trains.get_mut(&id) {
            t.orders = orders.to_vec();
            t.order_idx = 0;
            t.path.clear();
            t.waiting_since = 0;
            let halted = matches!(
                t.state,
                TrainState::Standoff { .. } | TrainState::BrokenDown { .. }
            );
            // A train between junctions runs on and takes up the new orders when it gets there.
            if !halted {
                if matches!(t.loc, Loc::OnSegment { .. }) {
                    t.state = TrainState::Moving;
                } else {
                    t.state = TrainState::Idle;
                    t.wake = 0;
                }
            }
        }
        if let Some(t) = self.w.trains.get(&id) {
            if matches!(t.state, TrainState::Idle) {
                self.wake_at(id, self.w.tick + 1);
            }
        }
        Ok(())
    }

    pub(crate) fn cmd_sell_train(&mut self, c: CompanyId, id: TrainId) -> Result<(), Reject> {
        let t = self.own_train(c, id)?;
        let classes: Vec<WagonClass> = t.wagons.iter().map(|w| w.class).collect();
        let refund = self.train_price(t.loco, &classes) / 2;
        self.remove_train(id);
        self.earn(c, refund);
        Ok(())
    }

    pub(crate) fn cmd_upgrade_train(
        &mut self,
        c: CompanyId,
        id: TrainId,
        upgrade: UpgradeId,
    ) -> Result<(), Reject> {
        let t = self.own_train(c, id)?;
        let up = self
            .defs
            .upgrades
            .get(usize::from(upgrade))
            .ok_or(Reject::NoSuchThing)?;
        let steam =
            self.defs.locos.get(usize::from(t.loco)).map(|l| l.traction) == Some(Traction::Steam);
        if up.intro_year > self.year()
            || !up.regions.overlaps(self.region)
            || up.steam_only && !steam
        {
            return Err(Reject::NotAvailable);
        }
        let bit = 1u32
            .checked_shl(u32::from(upgrade))
            .ok_or(Reject::NoSuchThing)?;
        if t.upgrades & bit != 0 {
            return Err(Reject::AlreadyDone);
        }
        self.spend(c, up.cost)?;
        if let Some(t) = self.w.trains.get_mut(&id) {
            t.upgrades |= bit;
        }
        Ok(())
    }

    /// The combined effect of the upgrades fitted to a train.
    #[must_use]
    pub fn fitted(&self, t: &Train) -> Fitted {
        let mut f = Fitted::default();
        for (i, up) in (0u32..32).zip(&self.defs.upgrades) {
            if t.upgrades & (1 << i) != 0 {
                f.power_bp = mul_bp(f.power_bp, up.power_bp);
                f.fuel_bp = mul_bp(f.fuel_bp, up.fuel_bp);
                f.drag_bp = mul_bp(f.drag_bp, up.drag_bp);
                f.roll_bp = mul_bp(f.roll_bp, up.roll_bp);
                f.reliability_add += up.reliability_add;
                f.brakes |= up.brakes;
            }
        }
        f
    }

    pub(crate) fn leave_platform(&mut self, id: TrainId) {
        let mut left = false;
        for s in &mut self.w.stations {
            let before = s.docked.len();
            s.docked.retain(|&t| t != id);
            left |= s.docked.len() < before;
        }
        if left {
            self.wake_blocked();
        }
    }

    /// Takes a train off the railway altogether.
    pub(crate) fn remove_train(&mut self, id: TrainId) {
        self.leave_platform(id);
        if let Some(Loc::OnSegment { seg, .. }) = self.w.trains.get(&id).map(|t| t.loc) {
            self.release(seg, id);
        }
        if let Some(t) = self.w.trains.remove(&id) {
            self.w.queue.remove(&(t.wake, Due::Train(id)));
        }
        self.w.blocked.remove(&id);
        self.wake_blocked();
    }
}
