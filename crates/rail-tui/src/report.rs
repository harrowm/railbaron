//! The ledgers and lists: places, stations, trains, accounts, rivals and engines for sale.

use crate::{App, ME};
use rail_core::world::TrainState;
use std::fmt::Write as _;

impl App {
    fn resource_name(&self, id: u16) -> &'static str {
        self.game
            .defs()
            .resources
            .get(usize::from(id))
            .map_or("?", |r| r.name)
    }

    fn name_at(&self, tile: (i32, i32)) -> String {
        self.all_places()
            .into_iter()
            .find(|p| p.1 == tile)
            .map_or_else(String::new, |p| p.0)
    }

    pub(crate) fn ideas(&self) -> String {
        let means = self
            .game
            .world()
            .companies
            .first()
            .map_or(0, |c| c.cash + self.game.credit_limit(ME) - c.loan);
        let mut ideas = rail_ai::ideas(&self.game, ME, 200);
        ideas.retain(|i| i.cost <= means);
        ideas.truncate(10);
        if ideas.is_empty() {
            return "No untried traffic occurs to anyone just now.".into();
        }
        let mut out = String::from("Traffic worth carrying (rough figures):\n");
        for i in ideas {
            let goods = self.resource_name(i.resource);
            let (from, to) = (self.name_at(i.from), self.name_at(i.to));
            let _ = writeln!(
                out,
                "  service \"{from}\" \"{to}\" {:<14} cost about {:>9}, takes about {:>8} a year",
                format!("\"{goods}\""),
                self.money(i.cost),
                self.money(i.yearly),
            );
        }
        out
    }

    /// What a works makes and needs.
    fn trade(&self, kind: u16) -> String {
        let Some(d) = self.game.defs().industries.get(usize::from(kind)) else {
            return String::new();
        };
        let names = |list: &[(u16, u32)]| {
            list.iter()
                .map(|&(r, _)| self.resource_name(r))
                .collect::<Vec<_>>()
                .join(" + ")
        };
        let needs = if d.inputs.is_empty() {
            String::new()
        } else {
            format!("{} -> ", names(&d.inputs))
        };
        let later = if d.intro_year > self.game.year() {
            format!(" (from {})", d.intro_year)
        } else {
            String::new()
        };
        format!(
            "{} {}: {needs}{}{later}",
            d.glyph,
            d.name,
            names(&d.outputs)
        )
    }

    pub(crate) fn places(&self, word: Option<&str>) -> String {
        let w = self.game.world();
        let word = word.unwrap_or("").to_lowercase();
        let mut out = String::new();
        let mut add = |line: String| {
            if line.to_lowercase().contains(&word) {
                let _ = writeln!(out, "{line}");
            }
        };
        for c in &w.cities {
            add(format!(
                "{:<22} ({:>3},{:>2})  @ town of {}",
                c.name, c.tx, c.ty, c.pop
            ));
        }
        for i in &w.industries {
            add(format!(
                "{:<22} ({:>3},{:>2})  {}",
                i.name,
                i.tx,
                i.ty,
                self.trade(i.kind)
            ));
        }
        if out.is_empty() {
            out = "Nothing matches.".into();
        }
        out
    }

    pub(crate) fn info(&self, name: &str) -> Result<String, String> {
        let (name, tile) = self.place(name)?;
        let w = self.game.world();
        let mut out = format!("{name} at ({},{})\n", tile.0, tile.1);
        for i in w.industries.iter().filter(|i| (i.tx, i.ty) == tile) {
            let _ = writeln!(
                out,
                "  {}, level {}, made {} so far, {:?}",
                self.trade(i.kind),
                i.level,
                i.produced_total,
                i.state
            );
        }
        for c in w.cities.iter().filter(|c| (c.tx, c.ty) == tile) {
            let _ = writeln!(
                out,
                "  {} inhabitants; buys finished goods, coal and fuel; sends passengers and mail",
                c.pop
            );
        }
        for (id, s) in (0u32..).zip(&w.stations) {
            if (s.tx - tile.0).abs() <= 1 && (s.ty - tile.1).abs() <= 1 {
                let owner = w.companies.get(s.owner as usize).map_or("?", |c| c.name);
                let _ = writeln!(
                    out,
                    "  station s{id} {} ({owner}){}",
                    s.name,
                    self.waiting(id)
                );
            }
        }
        Ok(out)
    }

    fn waiting(&self, station: u32) -> String {
        let mut totals = std::collections::BTreeMap::new();
        if let Some(s) = self.game.world().stations.get(station as usize) {
            for b in &s.warehouse {
                *totals.entry(b.res).or_insert(0u32) += b.units;
            }
        }
        let list: Vec<String> = totals
            .into_iter()
            .map(|(r, n)| format!("{n} {}", self.resource_name(r)))
            .collect();
        if list.is_empty() {
            String::new()
        } else {
            format!(", waiting: {}", list.join(", "))
        }
    }

    pub(crate) fn stations(&self) -> String {
        let mut out = String::new();
        for (id, s) in (0u32..).zip(&self.game.world().stations) {
            if s.owner != ME {
                continue;
            }
            let class = self
                .game
                .defs()
                .station_classes
                .get(usize::from(s.class))
                .map_or("?", |c| c.name);
            let _ = writeln!(
                out,
                "  s{id:<3} {:<24} {class:<9} ({},{}){}",
                s.name,
                s.tx,
                s.ty,
                self.waiting(id)
            );
        }
        if out.is_empty() {
            "You have no stations yet.".into()
        } else {
            out
        }
    }

    pub(crate) fn trains(&self) -> String {
        let w = self.game.world();
        let mut out = String::new();
        for (id, t) in w.trains.iter().filter(|(_, t)| t.owner == ME) {
            let engine = self
                .game
                .defs()
                .locos
                .get(usize::from(t.loco))
                .map_or("?", |l| l.name);
            let load: u32 = t.wagons.iter().map(rail_core::world::Wagon::units).sum();
            let stops: Vec<&str> = t
                .orders
                .iter()
                .filter_map(|o| w.stations.get(o.station as usize).map(|s| s.name.as_str()))
                .collect();
            let state = match t.state {
                TrainState::Moving => format!("running at {} mph", t.v_mms * 9 / 4_023),
                TrainState::Loading { .. } => "at the platform".into(),
                TrainState::WaitingSignal => "held at a signal".into(),
                TrainState::WaitingPlatform => "waiting for a platform".into(),
                TrainState::Standoff { .. } | TrainState::Yielding => {
                    "stuck in a head-on meet".into()
                }
                TrainState::BrokenDown { .. } => "broken down".into(),
                TrainState::Idle => "idle".into(),
            };
            let _ = writeln!(
                out,
                "  train {id:<3} {engine:<18} {} wagons, {load:>3} aboard, earned {:>9}  {state}\n            {}",
                t.wagons.len(),
                self.money(t.earned),
                stops.join(" <-> ")
            );
        }
        if out.is_empty() {
            "You have no trains yet.".into()
        } else {
            out
        }
    }

    pub(crate) fn accounts(&self) -> String {
        let Some(c) = self.game.world().companies.first() else {
            return String::new();
        };
        format!(
            "{}\n  cash {}   debt {} (limit {})   tariff {}%\n  this year: took {}, spent {}\n  \
             last year: took {}, spent {}\n  line and station upkeep {} a year   net worth {}",
            c.name,
            self.money(c.cash),
            self.money(c.loan),
            self.money(self.game.credit_limit(ME)),
            c.tariff_bp / 100,
            self.money(c.income_year),
            self.money(c.spend_year),
            self.money(c.income_last),
            self.money(c.spend_last),
            self.money(self.game.upkeep_year(ME)),
            self.money(self.game.net_worth(ME)),
        )
    }

    pub(crate) fn rivals(&self) -> String {
        let w = self.game.world();
        let mut out = String::new();
        for (id, c) in (0u32..).zip(&w.companies) {
            let trains = w.trains.values().filter(|t| t.owner == id).count();
            let stations = w.stations.iter().filter(|s| s.owner == id).count();
            let _ = writeln!(
                out,
                "  {:<22} worth {:>10}  cash {:>10}  trains {trains:>3}  stations {stations:>3}{}",
                c.name,
                self.money(self.game.net_worth(id)),
                self.money(c.cash),
                if c.bankrupt { "  BANKRUPT" } else { "" }
            );
        }
        out
    }

    pub(crate) fn locos(&self) -> String {
        let mut out = String::from("Engines on sale:\n");
        for (id, l) in (0u16..).zip(&self.game.defs().locos) {
            if self.game.loco_on_sale(id).is_some() {
                let _ = writeln!(
                    out,
                    "  {id:>2} {:<20} {:<8} {:>5} kW {:>3} mph, up to {:>3} wagons, {:>8}, {} a day",
                    l.name,
                    l.wheels,
                    l.power_w / 1_000,
                    l.max_speed_mms * 9 / 4_023,
                    l.max_wagons,
                    self.money(l.cost),
                    self.money(l.running_cost_per_day),
                );
            }
        }
        out.push_str("Upgrades (`fit <train#> <n>`):\n");
        for (id, u) in (0u8..).zip(&self.game.defs().upgrades) {
            if u.intro_year <= self.game.year() {
                let _ = writeln!(out, "  {id:>2} {:<20} {}", u.name, self.money(u.cost));
            }
        }
        out
    }
}
