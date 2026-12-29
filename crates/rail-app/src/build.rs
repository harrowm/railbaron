//! Laying out a line with its stations and train: a price is quoted first and nothing is built
//! until the player agrees.

use crate::{App, ME, text};
use rail_core::defs::{LocoId, WagonClass};
use rail_core::num::Money;
use rail_core::world::{Command, LoadMode, Order};
use std::fmt::Write as _;

/// Station size a quoted scheme builds.
const DEPOT: u8 = 1;

/// Something quoted and not yet built.
pub(crate) struct Scheme {
    /// Station tiles; `true` where one must be built.
    ends: [((i32, i32), bool); 2],
    /// Pieces of track still to lay.
    legs: Vec<[(i32, i32); 2]>,
    train: Option<(LocoId, Vec<WagonClass>)>,
    tier: u8,
    cost: Money,
}

impl App {
    /// The player's station serving a place, or a free tile for one.
    fn site(&self, at: (i32, i32)) -> Result<((i32, i32), bool), String> {
        let w = self.game.world();
        let near = |a: (i32, i32)| (a.0 - at.0).abs() <= 1 && (a.1 - at.1).abs() <= 1;
        if let Some(s) = w
            .stations
            .iter()
            .find(|s| s.owner == ME && near((s.tx, s.ty)))
        {
            return Ok(((s.tx, s.ty), false));
        }
        let free = |p: &(i32, i32)| {
            w.terrain.in_bounds(p.0, p.1)
                && !w.terrain.is_water(p.0, p.1)
                && self.game.station_at_tile(*p).is_none()
                && w.node_by_tile.get(p).is_none_or(|&n| {
                    w.node_adj.get(n as usize).is_some_and(|adj| {
                        adj.iter()
                            .all(|&s| w.segments.get(s as usize).is_some_and(|s| s.owner == ME))
                    })
                })
        };
        [
            (0, 0),
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
        ]
        .iter()
        .map(|d| (at.0 + d.0, at.1 + d.1))
        .find(free)
        .map(|p| (p, true))
        .ok_or_else(|| "there is no room for a station there".to_string())
    }

    fn laid(&self, p: (i32, i32), q: (i32, i32)) -> bool {
        let w = self.game.world();
        let (Some(&a), Some(&b)) = (w.node_by_tile.get(&p), w.node_by_tile.get(&q)) else {
            return false;
        };
        w.segments
            .iter()
            .any(|s| s.owner == ME && ((s.a, s.b) == (a, b) || (s.a, s.b) == (b, a)))
    }

    /// The newest engine that can be paid for and that the rail will carry.
    fn suggested_loco(&self, tier: u8) -> Option<LocoId> {
        let cash = self.game.world().companies.first().map_or(0, |c| c.cash);
        (0u16..)
            .zip(&self.game.defs().locos)
            .filter(|(id, l)| {
                let bears = self
                    .game
                    .defs()
                    .tiers
                    .get(usize::from(tier))
                    .is_some_and(|t| t.max_axle_kg >= l.axle_kg);
                bears && self.game.loco_on_sale(*id).is_some() && l.cost <= cash / 3
            })
            .max_by_key(|(_, l)| (l.intro_year, l.power_w))
            .map(|(id, _)| id)
    }

    pub(crate) fn quote(
        &mut self,
        from: &str,
        to: &str,
        train: Option<(&str, Option<i64>)>,
        rail: Option<&str>,
    ) -> Result<String, String> {
        let tier = match rail {
            Some(name) => self.rail(name)?,
            None => self.game.standard_tier(),
        };
        let (from_name, from_tile) = self.place(from)?;
        let (to_name, to_tile) = self.place(to)?;
        let ends = [self.site(from_tile)?, self.site(to_tile)?];
        if ends[0].0 == ends[1].0 {
            return Err("those two share one station".into());
        }
        let route = self
            .game
            .plan_route(ends[0].0, ends[1].0)
            .ok_or("no practicable route lies between them")?;
        let mut legs = Vec::new();
        let (mut track, mut metres) = (0, 0);
        for leg in route.windows(2) {
            let [p, q] = [leg[0], leg[1]];
            if self.laid(p, q) {
                continue;
            }
            let e = self
                .game
                .estimate_track(p, q, tier)
                .map_err(text::refusal)?;
            track += e.cost;
            metres += e.len_m;
            legs.push([p, q]);
        }
        let new_stations = ends.iter().filter(|e| e.1).count();
        let station_cost = self
            .game
            .defs()
            .station_classes
            .get(usize::from(DEPOT))
            .map_or(0, |c| c.cost);
        let stations = station_cost * i64::try_from(new_stations).unwrap_or(0);
        let mut out = format!(
            "{from_name} to {to_name}: {} km of new line {}, {new_stations} new depot(s) {}",
            metres / 1_000,
            self.money(track),
            self.money(stations)
        );
        let mut cost = track + stations;
        let consist = match train {
            None => None,
            Some((goods, wagons)) => {
                let loco = self
                    .suggested_loco(tier)
                    .ok_or("no engine is within your means")?;
                let consist = self.consist(goods, wagons.unwrap_or(4))?;
                let engine = self
                    .game
                    .defs()
                    .locos
                    .get(usize::from(loco))
                    .ok_or("no engine")?;
                let most = usize::from(engine.max_wagons.max(1));
                if consist.len() > most {
                    return Err(format!("the {} takes at most {most} wagons", engine.name));
                }
                let price = self.game.train_price(loco, &consist);
                let _ = write!(
                    out,
                    ", {} with {} {}",
                    engine.name,
                    self.describe(&consist),
                    self.money(price)
                );
                if mixes(&consist) {
                    out.push_str(" (passengers pay a quarter less with goods wagons on)");
                }
                cost += price;
                Some((loco, consist))
            }
        };
        let cash = self.game.world().companies.first().map_or(0, |c| c.cash);
        let _ = write!(
            out,
            "\nTotal {} (you have {}).",
            self.money(cost),
            self.money(cash)
        );
        if cost > cash {
            let _ = write!(
                out,
                " Borrow at least {} first, then ask again.",
                (cost - cash) / 100 + 1
            );
            self.pending = None;
        } else {
            out.push_str(" Type `yes` to build.");
            self.pending = Some(Scheme {
                ends,
                legs,
                train: consist,
                tier,
                cost,
            });
        }
        Ok(out)
    }

    pub(crate) fn confirm(&mut self) -> Result<String, String> {
        let s = self
            .pending
            .take()
            .ok_or("there is nothing waiting for a yes")?;
        let cash = self.game.world().companies.first().map_or(0, |c| c.cash);
        if s.cost > cash {
            return Err("you can no longer afford it".into());
        }
        for (tile, new) in s.ends {
            if new {
                self.send(Command::BuildStation { tile, class: DEPOT }, "")?;
            }
        }
        for [from, to] in s.legs {
            let tier = s.tier;
            self.send(Command::BuildTrack { from, to, tier }, "")?;
        }
        let ids = s.ends.map(|e| self.game.station_at_tile(e.0).unwrap_or(0));
        self.centre = s.ends[0].0;
        // Say what the stations are called: a crowded town may lend its name to someone else.
        let named = ids.map(|id| {
            self.game
                .world()
                .stations
                .get(id as usize)
                .map_or_else(String::new, |st| format!("{} (s{id})", st.name))
        });
        let mut out = format!("Built: {} and {}.", named[0], named[1]);
        if let Some((loco, wagons)) = s.train {
            let train = self.game.world().next_train;
            self.send(
                Command::BuyTrain {
                    station: ids[0],
                    loco,
                    wagons,
                },
                "",
            )?;
            let orders = vec![
                Order {
                    station: ids[0],
                    mode: LoadMode::WaitTicks(240),
                },
                Order {
                    station: ids[1],
                    mode: LoadMode::IfAvailable,
                },
            ];
            self.send(Command::SetOrders { train, orders }, "")?;
            let _ = write!(out, " Train {train} is in service.");
        }
        Ok(if self.pictures {
            format!("{}\n{out}", self.map_view())
        } else {
            out
        })
    }

    pub(crate) fn signal_or_siding(
        &mut self,
        siding: bool,
        tile: (i32, i32),
    ) -> Result<String, String> {
        let w = self.game.world();
        if siding {
            let at = |n: u32| w.nodes.get(n as usize).map(|n| (n.x_m, n.y_m));
            let size = w.terrain.tile_m;
            let want = (
                i64::from(tile.0) * size + size / 2,
                i64::from(tile.1) * size + size / 2,
            );
            // The longest of my stretches whose middle is nearest the spot.
            let segment = (0u32..)
                .zip(&w.segments)
                .filter(|(_, s)| s.owner == ME && !s.siding && s.len_m >= 3_000)
                .filter_map(|(id, s)| {
                    let (a, b) = (at(s.a)?, at(s.b)?);
                    let mid = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
                    Some(((mid.0 - want.0).abs() + (mid.1 - want.1).abs(), id))
                })
                .min()
                .map(|(_, id)| id)
                .ok_or("you have no line to put a siding on")?;
            self.send(
                Command::BuildSiding { segment },
                "A passing siding is laid, with signals.",
            )
        } else {
            let node = w
                .node_by_tile
                .get(&tile)
                .copied()
                .ok_or("no track point is there")?;
            self.send(Command::PlaceSignal { node }, "Signal set.")
        }
    }

    pub(crate) fn enlarge(&mut self, name: &str) -> Result<String, String> {
        let station = self.station(name)?;
        let class = self
            .game
            .world()
            .stations
            .get(station as usize)
            .map_or(0, |s| s.class)
            + 1;
        self.send(
            Command::UpgradeStation { station, class },
            "The station is enlarged.",
        )
    }

    /// The wagons for a load written as `goods` or `goods:n,goods:n`. A lone kind without a
    /// number gets `default` wagons; in a list each gets two.
    fn consist(&self, load: &str, default: i64) -> Result<Vec<WagonClass>, String> {
        let parts: Vec<&str> = load.split(',').filter(|p| !p.trim().is_empty()).collect();
        let mut wagons = Vec::new();
        for part in &parts {
            let (goods, count) = match part.split_once(':') {
                Some((goods, n)) => (
                    goods,
                    n.trim()
                        .parse::<i64>()
                        .map_err(|_| format!("`{part}` needs a number of wagons"))?,
                ),
                None => (*part, if parts.len() == 1 { default } else { 2 }),
            };
            let res = self.goods(goods.trim())?;
            let class = self
                .game
                .defs()
                .resources
                .get(usize::from(res))
                .ok_or("unknown goods")?
                .wagon;
            let count = usize::try_from(count.clamp(1, 60)).unwrap_or(1);
            wagons.extend(std::iter::repeat_n(class, count));
        }
        if wagons.is_empty() {
            return Err("say what the train is to carry".into());
        }
        Ok(wagons)
    }

    /// Wagons counted by kind: "3 x Coach, 1 x Mail van".
    pub(crate) fn describe(&self, wagons: &[WagonClass]) -> String {
        let mut counts: Vec<(WagonClass, usize)> = Vec::new();
        for &class in wagons {
            match counts.iter_mut().find(|c| c.0 == class) {
                Some(c) => c.1 += 1,
                None => counts.push((class, 1)),
            }
        }
        let parts: Vec<String> = counts
            .iter()
            .map(|&(class, n)| {
                let name = self
                    .game
                    .defs()
                    .wagons
                    .get(class.index())
                    .map_or("wagon", |w| w.name);
                format!("{n} x {name}")
            })
            .collect();
        parts.join(", ")
    }

    /// Changes what one of the player's trains is made up of.
    pub(crate) fn couple(&mut self, train: i64, load: &str) -> Result<String, String> {
        let train: u32 = crate::small(train)?;
        let wagons = self.consist(load, 4)?;
        let before = self.game.world().companies.first().map_or(0, |c| c.cash);
        let what = self.describe(&wagons);
        let note = if mixes(&wagons) {
            " Passengers pay a quarter less with goods wagons on."
        } else {
            ""
        };
        self.send(Command::Reform { train, wagons }, "")?;
        let after = self.game.world().companies.first().map_or(0, |c| c.cash);
        let money = if after > before {
            format!("returning {}", self.money(after - before))
        } else {
            format!("for {}", self.money(before - after))
        };
        Ok(format!("Train {train} is now {what}, {money}.{note}"))
    }

    pub(crate) fn buy(
        &mut self,
        station: &str,
        loco: i64,
        count: i64,
        goods: &str,
    ) -> Result<String, String> {
        let station = self.station(station)?;
        let wagons = self.consist(goods, count)?;
        let loco = crate::small(loco)?;
        let train = self.game.world().next_train;
        self.send(
            Command::BuyTrain {
                station,
                loco,
                wagons,
            },
            "",
        )?;
        Ok(format!(
            "Train {train} bought. Give it `orders {train} <station> <station>`."
        ))
    }

    pub(crate) fn orders(&mut self, train: i64, args: &[&str]) -> Result<String, String> {
        let train = crate::small(train)?;
        let full = args.last() == Some(&"full");
        let names = if full { &args[..args.len() - 1] } else { args };
        let mut orders = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let mode = if full && i == 0 {
                LoadMode::WaitFull
            } else {
                LoadMode::IfAvailable
            };
            orders.push(Order {
                station: self.station(name)?,
                mode,
            });
        }
        self.send(Command::SetOrders { train, orders }, "Orders given.")
    }

    /// A grade of rail by name: wooden, iron or steel.
    pub(crate) fn rail(&self, name: &str) -> Result<u8, String> {
        let list: Vec<(String, u8)> = (0u8..)
            .zip(&self.game.defs().tiers)
            .map(|(i, t)| (t.name.to_string(), i))
            .collect();
        text::find(name, &list).map(|f| f.1)
    }

    /// My stretches of line along the way between two of my stations.
    fn stretches(&self, from: &str, to: &str) -> Result<Vec<u32>, String> {
        let (a, b) = (self.station(from)?, self.station(to)?);
        let w = self.game.world();
        let node = |s: u32| w.stations.get(s as usize).map(|s| s.node);
        let (Some(a), Some(b)) = (node(a), node(b)) else {
            return Err("no such station".into());
        };
        let path = self
            .game
            .find_path(ME, a, b)
            .ok_or("your line does not join those")?;
        let mut here = a;
        let mut out = Vec::new();
        for next in path {
            out.extend(
                (0u32..)
                    .zip(&w.segments)
                    .filter(|(_, s)| {
                        s.owner == ME && [(here, next), (next, here)].contains(&(s.a, s.b))
                    })
                    .map(|(id, _)| id),
            );
            here = next;
        }
        Ok(out)
    }

    /// Relays the line between two stations, or all of it, with heavier rail.
    pub(crate) fn relay(&mut self, rail: &str, ends: &[&str]) -> Result<String, String> {
        let tier = self.rail(rail)?;
        let chosen = match ends {
            [] => (0u32..)
                .zip(&self.game.world().segments)
                .filter(|(_, s)| s.owner == ME)
                .map(|(id, _)| id)
                .collect(),
            [from, to] => self.stretches(from, to)?,
            _ => return Err("relay <rail> [station station]".into()),
        };
        let wanted: Vec<u32> = chosen
            .into_iter()
            .filter(|&id| {
                self.game
                    .world()
                    .segments
                    .get(id as usize)
                    .is_some_and(|s| s.tier < tier)
            })
            .collect();
        if wanted.is_empty() {
            return Err("that line is already as good".into());
        }
        let cost: Money = wanted
            .iter()
            .filter_map(|&id| self.game.relay_cost(id, tier))
            .sum();
        if cost > self.game.world().companies.first().map_or(0, |c| c.cash) {
            return Err(format!("relaying would cost {}", self.money(cost)));
        }
        for &segment in &wanted {
            self.send(Command::RelayTrack { segment, tier }, "")?;
        }
        Ok(format!(
            "{} stretch(es) relaid for {}.",
            wanted.len(),
            self.money(cost)
        ))
    }

    /// Pulls up the line between two stations, or closes a station.
    pub(crate) fn demolish(&mut self, args: &[&str]) -> Result<String, String> {
        match args {
            ["station", name] => {
                let station = self.station(name)?;
                self.send(Command::RemoveStation { station }, "The station is gone.")
            }
            ["line", from, to] => {
                let all = self.stretches(from, to)?;
                let mut gone = 0;
                for segment in all {
                    self.send(Command::RemoveTrack { segment }, "")?;
                    gone += 1;
                }
                Ok(format!("{gone} stretch(es) pulled up."))
            }
            _ => Err("demolish station <name> | demolish line <station> <station>".into()),
        }
    }

    /// Builds one station near a place.
    pub(crate) fn found(&mut self, place: &str, size: Option<&str>) -> Result<String, String> {
        let (_, at) = self.place(place)?;
        let (tile, new) = self.site(at)?;
        if !new {
            return Err("you already have a station there".into());
        }
        let classes: Vec<(String, u8)> = (0u8..)
            .zip(&self.game.defs().station_classes)
            .map(|(i, c)| (c.name.to_string(), i))
            .collect();
        let class = match size {
            Some(name) => text::find(name, &classes)?.1,
            None => DEPOT,
        };
        self.send(
            Command::BuildStation { tile, class },
            "The station is open.",
        )
    }

    /// Lays a second track all the way between two stations.
    pub(crate) fn double(&mut self, from: &str, to: &str) -> Result<String, String> {
        let wanted: Vec<u32> = self
            .stretches(from, to)?
            .into_iter()
            .filter(|&id| self.game.twin(id).is_none())
            .collect();
        if wanted.is_empty() {
            return Err("it is double all the way already".into());
        }
        let before = self.game.world().companies.first().map_or(0, |c| c.cash);
        for &segment in &wanted {
            self.send(Command::DoubleTrack { segment }, "")?;
        }
        let after = self.game.world().companies.first().map_or(0, |c| c.cash);
        Ok(format!(
            "{} stretch(es) doubled for {}.",
            wanted.len(),
            self.money(before - after)
        ))
    }

    /// Where there are two tracks on the way, gives each its own direction.
    pub(crate) fn one_way(&mut self, from: &str, to: &str) -> Result<String, String> {
        let mut here = {
            let station = self.station(from)?;
            let w = self.game.world();
            w.stations.get(station as usize).map_or(0, |s| s.node)
        };
        let mut set = Vec::new();
        for id in self.stretches(from, to)? {
            let Some(s) = self.game.world().segments.get(id as usize) else {
                continue;
            };
            // Both tracks of a pair come up; deal with each pair once.
            if s.a != here && s.b != here {
                continue;
            }
            let next = if s.a == here { s.b } else { s.a };
            if let Some(other) = self.game.twin(id) {
                set.push((id, next));
                set.push((other, here));
            }
            here = next;
        }
        if set.is_empty() {
            return Err("there is only one track: `siding` or `double` first".into());
        }
        for &(segment, toward) in &set {
            let toward = Some(toward);
            self.send(Command::SetDirection { segment, toward }, "")?;
        }
        Ok(format!(
            "{} track(s) signalled for one direction.",
            set.len()
        ))
    }

    /// One straight piece of line between two points, bored through hills if need be.
    pub(crate) fn lay(
        &mut self,
        from: (i32, i32),
        to: (i32, i32),
        rail: Option<&str>,
    ) -> Result<String, String> {
        let tier = match rail {
            Some(name) => self.rail(name)?,
            None => self.game.standard_tier(),
        };
        let e = self
            .game
            .estimate_track(from, to, tier)
            .map_err(text::refusal)?;
        self.send(Command::BuildTrack { from, to, tier }, "")?;
        Ok(format!(
            "{} km laid{} for {}.",
            e.len_m / 1_000,
            if e.tunnel { " in tunnel" } else { "" },
            self.money(e.cost)
        ))
    }
}

/// True if a train carries passengers and goods together.
fn mixes(wagons: &[WagonClass]) -> bool {
    let coaches = wagons.contains(&WagonClass::Passenger);
    coaches
        && wagons
            .iter()
            .any(|w| !matches!(w, WagonClass::Passenger | WagonClass::MailVan))
}
