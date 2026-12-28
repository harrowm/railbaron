//! The traffic manager's suggestions, numbered so that one word carries any of them out: where
//! trains are getting in each other's way, where goods are piling up, and what is worth carrying.

use crate::{App, ME};
use rail_core::defs::{LocoId, WagonClass};
use rail_core::num::Money;
use rail_core::world::{Command, LoadMode, Order, Reject, TrainState};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Recent head-on meets on a stretch before it is worth a passing siding, and a second track.
const SIDING_AFTER: u32 = 3;
const DOUBLE_AFTER: u32 = 30;
/// Hours to wait for a train to clear a stretch that is to be rebuilt.
const PATIENCE_HOURS: u64 = 72;

/// One thing the player could do.
#[derive(Clone, Debug)]
pub(crate) enum Offer {
    Siding {
        segment: u32,
    },
    Double {
        segment: u32,
    },
    Enlarge {
        station: u32,
    },
    Train {
        stops: [u32; 2],
        loco: LocoId,
        wagons: Vec<WagonClass>,
    },
    Service {
        from: String,
        to: String,
        goods: String,
    },
}

impl App {
    /// My single stretches where trains have lately been meeting, worst first: id and count.
    pub(crate) fn jams(&self) -> Vec<(u32, u32)> {
        let w = self.game.world();
        let mut jams: Vec<(u32, u32)> = w
            .congestion
            .iter()
            .filter_map(|(&id, &n)| {
                let s = w.segments.get(id as usize)?;
                let lately = n.saturating_sub(self.marks.get(&id).copied().unwrap_or(0));
                (s.owner == ME && lately >= SIDING_AFTER && self.game.twin(id).is_none())
                    .then_some((id, lately))
            })
            .collect();
        jams.sort_by_key(|&(id, n)| (std::cmp::Reverse(n), id));
        jams
    }

    /// Forgets meets older than a year or two, so that a cured stretch drops off the list.
    pub(crate) fn mark_year(&mut self) {
        self.marks = std::mem::take(&mut self.last_marks);
        self.last_marks = self.game.world().congestion.clone();
    }

    /// The tile in the middle of a stretch.
    pub(crate) fn middle(&self, segment: u32) -> Option<(i32, i32)> {
        let w = self.game.world();
        let s = w.segments.get(segment as usize)?;
        let (a, b) = (w.nodes.get(s.a as usize)?, w.nodes.get(s.b as usize)?);
        let size = w.terrain.tile_m.max(1);
        Some((
            i32::try_from((a.x_m + b.x_m) / 2 / size).ok()?,
            i32::try_from((a.y_m + b.y_m) / 2 / size).ok()?,
        ))
    }

    fn near_what(&self, tile: (i32, i32)) -> String {
        self.all_places()
            .into_iter()
            .min_by_key(|(_, at)| (at.0 - tile.0).pow(2) + (at.1 - tile.1).pow(2))
            .map_or_else(String::new, |p| p.0)
    }

    fn station_name(&self, id: u32) -> &str {
        self.game
            .world()
            .stations
            .get(id as usize)
            .map_or("?", |s| s.name.as_str())
    }

    fn track_price(&self, segment: u32, double: bool) -> Money {
        let w = self.game.world();
        let Some(s) = w.segments.get(segment as usize) else {
            return 0;
        };
        let per_km = self
            .game
            .defs()
            .tiers
            .get(usize::from(s.tier))
            .map_or(0, |t| t.cost_per_km);
        if double {
            s.len_m * per_km / 1_000 * 4 / 5
        } else {
            s.len_m / 3 * per_km / 1_000 + 2 * self.game.defs().rules.signal_cost
        }
    }

    /// Congested track and full stations.
    fn relief(&self) -> Vec<(Offer, String)> {
        let mut out = Vec::new();
        for (segment, meets) in self.jams().into_iter().take(4) {
            let Some(at) = self.middle(segment) else {
                continue;
            };
            let double = meets >= DOUBLE_AFTER;
            let (offer, what) = if double {
                (Offer::Double { segment }, "second track")
            } else {
                (Offer::Siding { segment }, "passing siding")
            };
            let line = format!(
                "{what} near {} ({},{}): {meets} head-on meets lately, about {}",
                self.near_what(at),
                at.0,
                at.1,
                self.money(self.track_price(segment, double))
            );
            out.push((offer, line));
        }
        let w = self.game.world();
        let queued: BTreeSet<u32> = w
            .trains
            .values()
            .filter(|t| t.owner == ME && t.state == TrainState::WaitingPlatform)
            .filter_map(|t| t.orders.get(t.order_idx).map(|o| o.station))
            .collect();
        for station in queued {
            let Some(class) = w.stations.get(station as usize).map(|s| s.class) else {
                continue;
            };
            let Some(next) = self.game.defs().station_classes.get(usize::from(class) + 1) else {
                continue;
            };
            let line = format!(
                "enlarge {} to a {}: trains queue outside, {}",
                self.station_name(station),
                next.name,
                self.money(next.cost)
            );
            out.push((Offer::Enlarge { station }, line));
        }
        out
    }

    /// Routes where more is waiting than the trains can take away.
    fn extra_trains(&self) -> Vec<(Offer, String)> {
        let w = self.game.world();
        let mut routes: BTreeMap<(u32, u32, usize), (usize, u32)> = BTreeMap::new();
        for (&id, t) in w.trains.iter().filter(|(_, t)| t.owner == ME) {
            if let [a, b] = t.orders.as_slice() {
                let class = t.wagons.first().map_or(0, |x| x.class.index());
                let route = routes
                    .entry((a.station, b.station, class))
                    .or_insert((0, id));
                route.0 += 1;
            }
        }
        let mut out = Vec::new();
        for ((a, b, class), (count, id)) in routes {
            let Some(t) = w.trains.get(&id) else { continue };
            let room: u32 = t
                .wagons
                .iter()
                .filter_map(|x| self.game.defs().wagons.get(x.class.index()))
                .map(|d| d.capacity)
                .sum();
            let Some(station) = w.stations.get(a as usize) else {
                continue;
            };
            let waiting: u32 = station
                .warehouse
                .iter()
                .filter(|x| {
                    self.game
                        .defs()
                        .resources
                        .get(usize::from(x.res))
                        .is_some_and(|r| r.wagon.index() == class)
                })
                .map(|x| x.units)
                .sum();
            if waiting <= room * 2 || count >= 3 {
                continue;
            }
            let wagons: Vec<WagonClass> = t.wagons.iter().map(|x| x.class).collect();
            let line = format!(
                "another train {} to {}: {waiting} waiting, {}",
                self.station_name(a),
                self.station_name(b),
                self.money(self.game.train_price(t.loco, &wagons))
            );
            let offer = Offer::Train {
                stops: [a, b],
                loco: t.loco,
                wagons,
            };
            out.push((offer, line));
        }
        out.truncate(4);
        out
    }

    fn new_traffic(&self) -> Vec<(Offer, String)> {
        let means = self
            .game
            .world()
            .companies
            .first()
            .map_or(0, |c| c.cash + self.game.credit_limit(ME) - c.loan);
        let mut ideas = rail_ai::ideas(&self.game, ME, 200);
        ideas.retain(|i| i.cost <= means);
        ideas
            .into_iter()
            .take(8)
            .map(|i| {
                let goods = self.resource_name(i.resource).to_string();
                let (from, to) = (self.name_at(i.from), self.name_at(i.to));
                let line = format!(
                    "{goods}: {from} to {to}, cost about {}, takes about {} a year",
                    self.money(i.cost),
                    self.money(i.yearly)
                );
                (Offer::Service { from, to, goods }, line)
            })
            .collect()
    }

    /// Draws up a fresh numbered list.
    pub(crate) fn ideas(&mut self) -> String {
        let mut all = self.relief();
        let fixes = all.len();
        all.extend(self.extra_trains());
        let running = all.len();
        all.extend(self.new_traffic());
        if all.is_empty() {
            self.offers.clear();
            return "Nothing occurs to anyone just now.".into();
        }
        let mut out = String::new();
        for (i, (_, line)) in all.iter().enumerate() {
            let heading = match i {
                0 if fixes > 0 => "Congestion (marked % on the map):\n",
                i if i == fixes && running > fixes => "Busy routes:\n",
                i if i == running => "New traffic (rough figures):\n",
                _ => "",
            };
            let _ = writeln!(out, "{heading}  {:>2}. {line}", i + 1);
        }
        out.push_str("Type `idea <number>` to do it.");
        self.offers = all.into_iter().map(|(offer, _)| Some(offer)).collect();
        out
    }

    /// Carries out a numbered suggestion at once.
    pub(crate) fn take_idea(&mut self, number: i64) -> Result<String, String> {
        let index = usize::try_from(number - 1).map_err(|_| "there is no such idea")?;
        let offer = self
            .offers
            .get(index)
            .ok_or("there is no such idea; type `ideas` for the list")?
            .clone()
            .ok_or("that one is done already; type `ideas` for a fresh list")?;
        let done = match offer {
            Offer::Siding { segment } => self.rebuild(
                Command::BuildSiding { segment },
                segment,
                "A passing siding is laid.",
            )?,
            Offer::Double { segment } => self.rebuild(
                Command::DoubleTrack { segment },
                segment,
                "The second track is laid.",
            )?,
            Offer::Enlarge { station } => {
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
                )?
            }
            Offer::Train {
                stops,
                loco,
                wagons,
            } => {
                let train = self.game.world().next_train;
                let buy = Command::BuyTrain {
                    station: stops[0],
                    loco,
                    wagons,
                };
                self.send(buy, "")?;
                let orders = vec![
                    Order {
                        station: stops[0],
                        mode: LoadMode::WaitTicks(240),
                    },
                    Order {
                        station: stops[1],
                        mode: LoadMode::IfAvailable,
                    },
                ];
                self.send(Command::SetOrders { train, orders }, "")?;
                format!("Train {train} is in service.")
            }
            Offer::Service { from, to, goods } => {
                let quote = self.quote(&from, &to, Some((&goods, None)), None)?;
                if self.pending.is_none() {
                    return Ok(quote);
                }
                let built = self.confirm()?;
                format!("{quote}\n{built}").replace(" Type `yes` to build.", "")
            }
        };
        if let Some(slot) = self.offers.get_mut(index) {
            *slot = None;
        }
        Ok(done)
    }

    /// Rebuilds a stretch of line, waiting for any train on it to get clear.
    fn rebuild(&mut self, cmd: Command, segment: u32, done: &str) -> Result<String, String> {
        let mut hours = 0;
        loop {
            match self.game.submit(ME, cmd.clone()) {
                Ok(()) => break,
                Err(Reject::Busy) if hours < PATIENCE_HOURS => {
                    self.advance(rail_core::num::TICKS_PER_DAY / 24);
                    hours += 1;
                }
                Err(e) => return Err(crate::text::refusal(e)),
            }
        }
        // The old count no longer says anything about this stretch.
        let count = self.game.world().congestion.get(&segment).copied();
        if let Some(n) = count {
            self.marks.insert(segment, n);
            self.last_marks.insert(segment, n);
        }
        if hours > 0 {
            Ok(format!(
                "{done} (The gangs waited {hours} hour(s) for the line to clear.)"
            ))
        } else {
            Ok(done.to_string())
        }
    }
}
