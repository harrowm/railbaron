//! What places take and make, and what the carrier is paid. The railway neither buys nor sells:
//! it is paid a fare for what it carries, so these are rates for carriage.

use crate::{App, ME};
use rail_core::defs::Category;
use rail_core::pricing;

/// The straight-line run the quoted rates are for.
const QUOTE_M: i64 = 50_000;

/// A kind of goods taken somewhere, and what carrying one unit of it there pays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rate {
    /// The goods.
    pub goods: &'static str,
    /// Pence or cents for one unit carried 50 km.
    pub pay: i64,
    /// The share of the full price now paid, per cent; less than 100 where the place is glutted.
    pub percent: i64,
    /// For a town: about how many units a day it takes before the price hits bottom.
    pub daily: i64,
}

impl App {
    fn rate(&self, res: u16, demand_bp: i64) -> Option<Rate> {
        let defs = self.game.defs();
        let def = defs.resources.get(usize::from(res))?;
        let year = self.game.year();
        let company = self.game.world().companies.get(ME as usize)?;
        let factors = [
            pricing::distance_bp(QUOTE_M, def.category),
            demand_bp,
            pricing::era_bp(year),
            pricing::travel_bp(def.category, year, self.game.region()),
            company.tariff_bp,
        ];
        let pay = pricing::payout(1, def.base_price, factors) * company.handicap.income_bp / 10_000;
        Some(Rate {
            goods: def.name,
            pay,
            percent: demand_bp / 100,
            daily: 0,
        })
    }

    /// What a town buys, the best paying first.
    #[must_use]
    pub fn town_buys(&self, city: usize) -> Vec<Rate> {
        let Some(c) = self.game.world().cities.get(city) else {
            return Vec::new();
        };
        let year = self.game.year();
        let mut rates: Vec<Rate> = (0u16..)
            .zip(&self.game.defs().resources)
            .filter(|(_, r)| {
                r.city_demand
                    && c.pop >= r.town_min_pop
                    && r.intro_year <= year
                    && r.regions.overlaps(self.game.region())
            })
            .filter_map(|(res, def)| {
                let recent = c.saturation.iter().find(|s| s.0 == res).map_or(0, |s| s.1);
                let appetite = pricing::appetite(c.pop, def.town_share_bp);
                let mut rate = self.rate(res, pricing::demand_bp(recent, appetite))?;
                // About what can arrive each day without the price falling to the bottom.
                rate.daily = appetite / 10;
                Some(rate)
            })
            .collect();
        rates.sort_by_key(|r| std::cmp::Reverse(r.pay));
        rates
    }

    /// Works close enough to a town for one station to serve both.
    fn works_near(&self, city: usize) -> Vec<usize> {
        let w = self.game.world();
        let reach = self
            .game
            .defs()
            .station_classes
            .get(1)
            .map_or(1, |c| c.radius);
        let Some(c) = w.cities.get(city) else {
            return Vec::new();
        };
        (0..w.industries.len())
            .filter(|&i| {
                w.industries
                    .get(i)
                    .is_some_and(|n| (n.tx - c.tx).abs() <= reach && (n.ty - c.ty).abs() <= reach)
            })
            .collect()
    }

    /// What a town sends out of itself, with about how many units a day.
    #[must_use]
    pub fn town_sends(&self, city: usize) -> Vec<(&'static str, i64)> {
        let year = self.game.year();
        let defs = self.game.defs();
        let pop = self.game.world().cities.get(city).map_or(0, |c| c.pop);
        defs.resources
            .iter()
            .filter(|r| r.intro_year <= year)
            .filter_map(|r| {
                let per_100k = match r.category {
                    Category::Passenger => defs.rules.pax_per_100k,
                    Category::Mail => defs.rules.mail_per_100k,
                    _ => return None,
                };
                Some((r.name, pop * per_100k / 100_000))
            })
            .collect()
    }

    /// What the farms, mines and works beside a town can send away.
    #[must_use]
    pub fn goods_nearby(&self, city: usize) -> Vec<(&'static str, String)> {
        let mut found = Vec::new();
        for i in self.works_near(city) {
            let name = self.game.world().industries.get(i).map_or("", |n| n.name);
            for goods in self.works_makes(i) {
                found.push((goods, name.to_string()));
            }
        }
        found
    }

    /// What the works beside a town are waiting for: the goods, their rate and who wants them.
    #[must_use]
    pub fn needs_nearby(&self, city: usize) -> Vec<(Rate, String)> {
        let mut found = Vec::new();
        for i in self.works_near(city) {
            let name = self.game.world().industries.get(i).map_or("", |n| n.name);
            for (rate, _) in self.works_needs(i) {
                found.push((rate, name.to_string()));
            }
        }
        found
    }

    /// What a works, mine or farm turns out.
    #[must_use]
    pub fn works_makes(&self, industry: usize) -> Vec<&'static str> {
        self.kind_of(industry)
            .map(|k| k.outputs.iter().map(|&(r, _)| self.goods_name(r)).collect())
            .unwrap_or_default()
    }

    /// What a works takes in, with the units it has room for.
    #[must_use]
    pub fn works_needs(&self, industry: usize) -> Vec<(Rate, u32)> {
        let (Some(kind), Some(n)) = (
            self.kind_of(industry),
            self.game.world().industries.get(industry),
        ) else {
            return Vec::new();
        };
        let cap = kind.storage_cap * u32::from(n.level);
        kind.inputs
            .iter()
            .zip(&n.input)
            .filter_map(|(&(res, _), &have)| {
                Some((self.rate(res, 10_000)?, cap.saturating_sub(have)))
            })
            .collect()
    }

    /// The goods waiting at a station.
    #[must_use]
    pub fn waiting_at(&self, station: u32) -> Vec<(&'static str, u32)> {
        let mut totals = std::collections::BTreeMap::new();
        if let Some(s) = self.game.world().stations.get(station as usize) {
            for b in &s.warehouse {
                *totals.entry(b.res).or_insert(0u32) += b.units;
            }
        }
        totals
            .into_iter()
            .map(|(res, units)| (self.goods_name(res), units))
            .collect()
    }

    fn kind_of(&self, industry: usize) -> Option<&rail_core::defs::IndustryDef> {
        let n = self.game.world().industries.get(industry)?;
        self.game.defs().industries.get(usize::from(n.kind))
    }

    fn goods_name(&self, res: u16) -> &'static str {
        self.game
            .defs()
            .resources
            .get(usize::from(res))
            .map_or("?", |r| r.name)
    }

    /// An amount in pence or cents, with the pennies.
    #[must_use]
    pub fn format_rate(&self, amount: i64) -> String {
        let whole = self.money(amount / 100 * 100);
        format!("{whole}.{:02}", amount % 100)
    }
}
