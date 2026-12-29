//! A railway company's money: what it may borrow, repay and charge for carriage, the standing
//! costs of its line and stations, interest, and bankruptcy (plan 3.9).

use crate::num::{DAYS_PER_YEAR, Money, mul_bp};
use crate::world::{Company, CompanyId, Event, Game, NodeId, Reject, Segment, StationId};
use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// Lowest freight tariff, basis points.
pub const TARIFF_MIN_BP: i64 = 5_000;
/// Highest freight tariff, basis points.
pub const TARIFF_MAX_BP: i64 = 15_000;

impl Game {
    fn company_mut(&mut self, c: CompanyId) -> Result<&mut Company, Reject> {
        self.w
            .companies
            .get_mut(c as usize)
            .ok_or(Reject::BadCompany)
    }

    /// Takes money that is owed whether or not the company has it (running costs, fuel, upkeep).
    pub(crate) fn charge(&mut self, c: CompanyId, amount: Money) {
        if let Ok(co) = self.company_mut(c) {
            co.cash = co.cash.saturating_sub(amount);
            co.spend_year = co.spend_year.saturating_add(amount);
        }
    }

    /// Pays for something the company chooses to buy.
    pub(crate) fn spend(&mut self, c: CompanyId, amount: Money) -> Result<(), Reject> {
        let co = self.company_mut(c)?;
        if amount < 0 || co.cash < amount {
            return Err(Reject::CannotAfford);
        }
        co.cash -= amount;
        co.spend_year = co.spend_year.saturating_add(amount);
        Ok(())
    }

    pub(crate) fn earn(&mut self, c: CompanyId, amount: Money) {
        if let Ok(co) = self.company_mut(c) {
            co.cash = co.cash.saturating_add(amount);
            co.income_year = co.income_year.saturating_add(amount);
        }
    }

    pub(crate) fn cmd_take_loan(&mut self, c: CompanyId, amount: Money) -> Result<(), Reject> {
        let max = self.credit_limit(c);
        let co = self.company_mut(c)?;
        if amount <= 0 || co.loan.saturating_add(amount) > max {
            return Err(Reject::BadAmount);
        }
        co.loan += amount;
        co.cash = co.cash.saturating_add(amount);
        Ok(())
    }

    /// The most a company may owe.
    #[must_use]
    pub fn credit_limit(&self, c: CompanyId) -> Money {
        let terms = self
            .w
            .companies
            .get(c as usize)
            .map_or(0, |co| co.handicap.credit_bp);
        mul_bp(self.defs.rules.max_loan, terms)
    }

    pub(crate) fn cmd_repay_loan(&mut self, c: CompanyId, amount: Money) -> Result<(), Reject> {
        let co = self.company_mut(c)?;
        if amount <= 0 || amount > co.loan {
            return Err(Reject::BadAmount);
        }
        if amount > co.cash {
            return Err(Reject::CannotAfford);
        }
        co.loan -= amount;
        co.cash -= amount;
        Ok(())
    }

    pub(crate) fn cmd_set_tariff(&mut self, c: CompanyId, bp: i64) -> Result<(), Reject> {
        if !(TARIFF_MIN_BP..=TARIFF_MAX_BP).contains(&bp) {
            return Err(Reject::BadAmount);
        }
        self.company_mut(c)?.tariff_bp = bp;
        Ok(())
    }

    /// What a company pays each year to keep its line and stations, before any interest.
    #[must_use]
    pub fn upkeep_year(&self, c: CompanyId) -> Money {
        let track: Money = self
            .w
            .segments
            .iter()
            .filter(|s| s.owner == c)
            .map(|s| {
                let rate = self
                    .defs
                    .tiers
                    .get(usize::from(s.tier))
                    .map_or(0, |t| t.maint_per_km_year);
                s.len_m.saturating_mul(rate) / 1_000
            })
            .fold(0, Money::saturating_add);
        self.w
            .stations
            .iter()
            .filter(|s| s.owner == c)
            .map(|s| {
                self.defs
                    .station_classes
                    .get(usize::from(s.class))
                    .map_or(0, |k| k.upkeep_year)
            })
            .fold(track, Money::saturating_add)
    }

    /// The stretches, as pairs of nodes (lower first), on a company's way between two stations.
    #[must_use]
    pub fn legs_between(
        &self,
        c: CompanyId,
        from: StationId,
        to: StationId,
    ) -> Vec<(NodeId, NodeId)> {
        let node = |s: StationId| self.w.stations.get(s as usize).map(|s| s.node);
        let (Some(mut at), Some(end)) = (node(from), node(to)) else {
            return Vec::new();
        };
        let path = self.find_path(c, at, end).unwrap_or_default();
        path.into_iter()
            .map(|next| {
                let leg = (at.min(next), at.max(next));
                at = next;
                leg
            })
            .collect()
    }

    /// The stretches a company's trains run over and the stations they call at.
    #[must_use]
    pub fn line_in_use(&self, c: CompanyId) -> (BTreeSet<(NodeId, NodeId)>, BTreeSet<StationId>) {
        let mut runs = BTreeSet::new();
        let mut calls = BTreeSet::new();
        for t in self.w.trains.values().filter(|t| t.owner == c) {
            for (i, order) in t.orders.iter().enumerate() {
                calls.insert(order.station);
                if let Some(next) = t.orders.get((i + 1) % t.orders.len()) {
                    runs.insert((order.station, next.station));
                }
            }
        }
        let used = runs
            .into_iter()
            .flat_map(|(from, to)| self.legs_between(c, from, to))
            .collect();
        (used, calls)
    }

    /// What pulling up a stretch of track brings in.
    pub(crate) fn track_salvage(&self, s: &Segment) -> Money {
        self.defs
            .tiers
            .get(usize::from(s.tier))
            .map_or(0, |t| s.len_m.saturating_mul(t.cost_per_km) / 1_000 / 5)
    }

    /// What closing a station of this class brings in.
    pub(crate) fn station_salvage(&self, class: u8) -> Money {
        self.defs
            .station_classes
            .get(usize::from(class))
            .map_or(0, |d| d.cost / 4)
    }

    /// Cash less debt, plus what the line and stations in use cost to provide, what idle ones
    /// would fetch if pulled up, and the fleet at half, being second hand. This is the score of
    /// the game.
    #[must_use]
    pub fn net_worth(&self, c: CompanyId) -> Money {
        let Some(co) = self.w.companies.get(c as usize) else {
            return 0;
        };
        let (used, called) = self.line_in_use(c);
        let track = self.w.segments.iter().filter(|s| s.owner == c).map(|s| {
            if !used.contains(&(s.a.min(s.b), s.a.max(s.b))) {
                return self.track_salvage(s);
            }
            let per_km = self
                .defs
                .tiers
                .get(usize::from(s.tier))
                .map_or(0, |t| t.cost_per_km);
            s.len_m.saturating_mul(per_km) / 1_000
        });
        let owned = (0u32..).zip(&self.w.stations).filter(|(_, s)| s.owner == c);
        let stations = owned.map(|(id, s)| {
            if !called.contains(&id) {
                return self.station_salvage(s.class);
            }
            self.defs
                .station_classes
                .get(usize::from(s.class))
                .map_or(0, |k| k.cost)
        });
        let fleet = self.w.trains.values().filter(|t| t.owner == c).map(|t| {
            let classes: alloc::vec::Vec<_> = t.wagons.iter().map(|w| w.class).collect();
            self.train_price(t.loco, &classes) / 2
        });
        track
            .chain(stations)
            .chain(fleet)
            .fold(co.cash.saturating_sub(co.loan), Money::saturating_add)
    }

    /// Wages, oil and repairs for every engine a company has at work.
    fn running_costs(&self, c: CompanyId) -> Money {
        self.w
            .trains
            .values()
            .filter(|t| t.owner == c && !t.orders.is_empty())
            .map(|t| {
                self.defs
                    .locos
                    .get(usize::from(t.loco))
                    .map_or(0, |l| l.running_cost_per_day)
            })
            .fold(0, Money::saturating_add)
    }

    /// Daily: standing charges and interest fall due, and insolvent companies fail.
    pub(crate) fn company_day(&mut self) {
        let days = i64::try_from(DAYS_PER_YEAR).unwrap_or(365);
        for i in 0..self.w.companies.len() {
            let c = u32::try_from(i).unwrap_or(u32::MAX);
            let Some(co) = self.w.companies.get(i) else {
                continue;
            };
            if co.bankrupt {
                continue;
            }
            let terms = co.handicap;
            let interest = mul_bp(
                mul_bp(co.loan, self.defs.rules.loan_rate_bp),
                terms.interest_bp,
            ) / days;
            let works = (self.upkeep_year(c) / days).saturating_add(self.running_costs(c));
            let due = mul_bp(works, terms.cost_bp).saturating_add(interest);
            self.charge(c, due);
            let limit = self.defs.rules.bankrupt_days;
            let Some(co) = self.w.companies.get_mut(i) else {
                continue;
            };
            co.negative_days = if co.cash < 0 { co.negative_days + 1 } else { 0 };
            if co.negative_days > limit {
                co.bankrupt = true;
                self.wind_up(c);
            }
        }
    }

    /// A failed company's trains are sold for scrap and its stations stop taking traffic.
    fn wind_up(&mut self, c: CompanyId) {
        let trains: alloc::vec::Vec<u32> = self
            .w
            .trains
            .iter()
            .filter(|(_, t)| t.owner == c)
            .map(|(&id, _)| id)
            .collect();
        for id in trains {
            self.remove_train(id);
        }
        let stations = &self.w.stations;
        let theirs = |id: &u32| stations.get(*id as usize).is_some_and(|s| s.owner == c);
        for ind in &mut self.w.industries {
            ind.stations.retain(|id| !theirs(id));
        }
        for city in &mut self.w.cities {
            city.stations.retain(|id| !theirs(id));
        }
        self.events.push(Event::Bankrupt { company: c });
    }
}
