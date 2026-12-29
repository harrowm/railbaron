//! The traffic manager's suggestions, numbered so that one word carries any of them out: where
//! trains are getting in each other's way, where goods are piling up, and what is worth carrying.
//! Each carries a five-year estimate; any one can also be tried on a copy of the railway.

use crate::estimate::{Worth, YEARS};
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
/// A trial runs this long, and is judged on its last year, when new traffic has settled down.
const TRIAL_YEARS: u64 = 2;

/// What a year of the railway came to in a trial.
#[derive(Clone, Copy)]
struct Year {
    /// Cash gained over the year, net of loans.
    gain: Money,
    meets: u64,
}

/// One thing the player could do.
#[derive(Clone, Debug)]
pub(crate) enum Offer {
    /// Several improvements to the line at once: curing one jam often only moves it along.
    All(Vec<Offer>),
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
        idea: rail_ai::Idea,
    },
}

impl App {
    /// My single stretches where trains have lately been meeting, worst first: id and meets a year.
    pub(crate) fn jams(&self) -> Vec<(u32, u32)> {
        let w = self.game.world();
        let mut jams: Vec<(u32, u32)> = w
            .congestion
            .keys()
            .filter_map(|&id| {
                let s = w.segments.get(id as usize)?;
                let lately = self.books.meets(&self.game, id);
                (s.owner == ME && lately >= SIDING_AFTER && self.game.twin(id).is_none())
                    .then_some((id, lately))
            })
            .collect();
        jams.sort_by_key(|&(id, n)| (std::cmp::Reverse(n), id));
        jams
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
            let line = format!("{what} near {} ({},{})", self.near_what(at), at.0, at.1);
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
            if next.intro_year > self.game.year() {
                continue;
            }
            let line = format!("enlarge {} to a {}", self.station_name(station), next.name);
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
                "another train {} to {} ({waiting} waiting)",
                self.station_name(a),
                self.station_name(b)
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
                let line = format!("new line, {goods}: {from} to {to} (very rough)");
                (
                    Offer::Service {
                        from,
                        to,
                        goods,
                        idea: i,
                    },
                    line,
                )
            })
            .collect()
    }

    /// Draws up a fresh numbered list, the most profitable first.
    pub(crate) fn ideas(&mut self) -> String {
        let mut all = self.relief();
        let cures: Vec<Offer> = all.iter().map(|(offer, _)| offer.clone()).collect();
        if cures.len() > 1 {
            let line = format!("cure all {} jams and queues listed here", cures.len());
            all.push((Offer::All(cures), line));
        }
        all.extend(self.extra_trains());
        all.extend(self.new_traffic());

        if all.is_empty() {
            self.offers.clear();
            self.listed.clear();
            return "Nothing occurs to anyone just now.".into();
        }
        let mut priced: Vec<(Worth, Offer, String)> = all
            .into_iter()
            .map(|(offer, line)| (self.estimate(&offer), offer, line))
            .collect();
        priced.sort_by_key(|p| (std::cmp::Reverse(p.0.over_the_term()), p.0.cost));
        let mut out =
            format!("Rough estimates of what each makes over {YEARS} years, after costs:\n");
        self.listed.clear();
        for (i, (worth, _, line)) in priced.iter().enumerate() {
            let net = worth.over_the_term();
            let verdict = if net > 0 {
                format!("makes {}", self.money(net))
            } else {
                "not worth it".to_string()
            };
            let price = format!("costs {}, {verdict}", self.money(worth.cost));
            let _ = writeln!(out, "  {:>2}. {line}\n      {price}", i + 1);
            self.listed.push((line.clone(), price));
        }
        out.push_str("`idea <number>` does it; `test <number>` tries it on a copy first (slower).");
        self.offers = priced.into_iter().map(|p| Some(p.1)).collect();
        out
    }

    fn offer(&self, number: i64) -> Result<(usize, Offer), String> {
        let index = usize::try_from(number - 1).map_err(|_| "there is no such idea")?;
        let offer = self
            .offers
            .get(index)
            .ok_or("there is no such idea; type `ideas` for the list")?
            .clone()
            .ok_or("that one is done already; type `ideas` for a fresh list")?;
        Ok((index, offer))
    }

    /// Tries one suggestion on a copy of the game, against a copy left alone.
    pub(crate) fn test_idea(&mut self, number: i64) -> Result<String, String> {
        let (_, offer) = self.offer(number)?;
        let failed = || "that cannot be done just now".to_string();
        let (_, idle) = self.trial(None).ok_or_else(failed)?;
        let (cost, year) = self.trial(Some(&offer)).ok_or_else(failed)?;
        let extra = year.gain - idle.gain;
        let span = Self::days_in(TRIAL_YEARS * rail_core::num::TICKS_PER_YEAR);
        Ok(format!(
            "Tried for {span} days with rivals held still: costs {}, then {} a year, {} over {YEARS} \
             years. Head-on meets {} -> {} a year.",
            self.money(cost),
            self.signed(extra),
            self.signed(extra * YEARS - cost),
            idle.meets,
            year.meets
        ))
    }

    /// Makes a change on a copy of the game, runs it on, and reports what it cost and what the
    /// last year brought in. The game itself is left exactly as it was.
    fn trial(&mut self, offer: Option<&Offer>) -> Option<(Money, Year)> {
        let real = self.game.clone();
        let centre = self.centre;
        let pending = self.pending.take();

        let funds = |app: &App| {
            app.game
                .world()
                .companies
                .first()
                .map_or(0, |c| c.cash - c.loan)
        };
        let meets = |app: &App| -> u64 {
            app.game
                .world()
                .congestion
                .iter()
                .filter(|&(&id, _)| {
                    let s = app.game.world().segments.get(id as usize);
                    s.is_some_and(|s| s.owner == ME)
                })
                .map(|(_, &n)| u64::from(n))
                .sum()
        };
        let before = funds(self);
        let made = offer.is_none_or(|o| self.apply(o).is_ok());
        let result = made.then(|| {
            let cost = before - funds(self);
            let mut year = Year { gain: 0, meets: 0 };
            for _ in 0..TRIAL_YEARS {
                let (cash, count) = (funds(self), meets(self));
                let end = self.game.world().tick + rail_core::num::TICKS_PER_YEAR;
                while self.game.world().tick < end {
                    self.game.step(end);
                }
                year = Year {
                    gain: funds(self) - cash,
                    meets: meets(self).saturating_sub(count),
                };
            }
            (cost, year)
        });

        self.game = real;
        self.centre = centre;
        self.pending = pending;
        result
    }

    /// Carries out a numbered suggestion at once.
    pub(crate) fn take_idea(&mut self, number: i64) -> Result<String, String> {
        let (index, offer) = self.offer(number)?;
        let done = self.apply(&offer)?;
        if let Some(slot) = self.offers.get_mut(index) {
            *slot = None;
        }
        Ok(done)
    }

    fn apply(&mut self, offer: &Offer) -> Result<String, String> {
        let done = match offer.clone() {
            Offer::All(cures) => {
                let mut done = Vec::new();
                for cure in &cures {
                    done.push(self.apply(cure)?);
                }
                done.join("\n")
            }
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
            Offer::Service {
                from, to, goods, ..
            } => {
                let quote = self.quote(&from, &to, Some((&goods, None)), None)?;
                // Priced but beyond the purse: nothing was built.
                if self.pending.is_none() {
                    return Err(quote);
                }
                let built = self.confirm()?;
                format!("{quote}\n{built}").replace(" Type `yes` to build.", "")
            }
        };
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
            self.books.clear(segment, n);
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
