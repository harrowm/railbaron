//! What can be said about one thing on the map, and where the traffic is jamming, for front ends
//! which let the player point at things.

use crate::App;
use rail_core::world::TrainState;
use std::fmt::Write as _;

impl App {
    /// True while a quoted scheme waits for `yes`.
    #[must_use]
    pub const fn awaiting(&self) -> bool {
        self.pending.is_some()
    }

    /// Drops a quoted scheme without building it.
    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// Towns and works, in alphabetical order.
    #[must_use]
    pub fn place_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.all_places().into_iter().map(|p| p.0).collect();
        names.sort();
        names
    }

    /// The goods which exist in this country by now.
    #[must_use]
    pub fn goods_names(&self) -> Vec<&'static str> {
        let year = self.game.year();
        self.game
            .defs()
            .resources
            .iter()
            .filter(|r| r.regions.overlaps(self.game.region()) && r.intro_year <= year)
            .map(|r| r.name)
            .collect()
    }

    /// The improvements which can be fitted to an engine, numbered as `fit` wants them.
    #[must_use]
    pub fn upgrade_names(&self) -> Vec<(usize, &'static str)> {
        let year = self.game.year();
        self.game
            .defs()
            .upgrades
            .iter()
            .enumerate()
            .filter(|(_, u)| u.intro_year <= year && u.regions.overlaps(self.game.region()))
            .map(|(i, u)| (i, u.name))
            .collect()
    }

    /// What a train is made up of, as goods it could carry and how many wagons of each.
    #[must_use]
    pub fn train_load(&self, id: u32) -> Vec<(&'static str, u32)> {
        let Some(t) = self.game.world().trains.get(&id) else {
            return Vec::new();
        };
        let names = self.goods_names();
        let defs = self.game.defs();
        let mut load: Vec<(rail_core::defs::WagonClass, &'static str, u32)> = Vec::new();
        for w in &t.wagons {
            if let Some(entry) = load.iter_mut().find(|e| e.0 == w.class) {
                entry.2 += 1;
                continue;
            }
            // What is aboard, if anything, else the first goods that wagon can take.
            let aboard = w
                .cargo
                .first()
                .and_then(|b| defs.resources.get(usize::from(b.res)))
                .map(|r| r.name);
            let name = aboard.or_else(|| {
                defs.resources
                    .iter()
                    .find(|r| r.wagon == w.class && names.contains(&r.name))
                    .map(|r| r.name)
            });
            load.push((w.class, name.unwrap_or("Coal"), 1));
        }
        load.into_iter().map(|(_, name, n)| (name, n)).collect()
    }

    /// The last list of ideas: the number to ask for, what it is, what it is worth, and whether
    /// it has been done.
    #[must_use]
    pub fn idea_list(&self) -> Vec<(usize, &str, &str, bool)> {
        self.listed
            .iter()
            .zip(&self.offers)
            .enumerate()
            .map(|(i, ((what, worth), offer))| {
                (i + 1, what.as_str(), worth.as_str(), offer.is_none())
            })
            .collect()
    }

    /// The accounts, as `money` shows them.
    #[must_use]
    pub fn accounts_text(&self) -> String {
        self.accounts()
    }

    /// The engines on sale, as `locos` shows them.
    #[must_use]
    pub fn engines_text(&self) -> String {
        self.locos()
    }

    /// Where trains keep meeting one another on the player's single line, in metres east and
    /// south; the worst first.
    #[must_use]
    pub fn jam_spots(&self) -> Vec<(i64, i64)> {
        let w = self.game.world();
        self.jams()
            .into_iter()
            .take(6)
            .filter_map(|(id, _)| {
                let s = w.segments.get(id as usize)?;
                let (a, b) = (w.nodes.get(s.a as usize)?, w.nodes.get(s.b as usize)?);
                Some(((a.x_m + b.x_m) / 2, (a.y_m + b.y_m) / 2))
            })
            .collect()
    }

    /// A town or works by name: what is there and the stations serving it.
    #[must_use]
    pub fn about_place(&self, name: &str) -> String {
        self.info(name).unwrap_or_else(|e| e)
    }

    /// A station: whose it is, how big, and the goods waiting.
    #[must_use]
    pub fn about_station(&self, id: u32) -> String {
        let w = self.game.world();
        let Some(s) = w.stations.get(id as usize) else {
            return String::new();
        };
        let owner = w.companies.get(s.owner as usize).map_or("?", |c| c.name);
        let class = self
            .game
            .defs()
            .station_classes
            .get(usize::from(s.class))
            .map_or("?", |c| c.name);
        let mut out = format!("{} (s{id})\n{class}, {owner}", s.name);
        let mut waiting = std::collections::BTreeMap::new();
        for b in &s.warehouse {
            *waiting.entry(b.res).or_insert(0u32) += b.units;
        }
        if waiting.is_empty() {
            out.push_str("\nNothing is waiting.");
        }
        for (res, units) in waiting {
            let _ = write!(out, "\nwaiting: {units} {}", self.resource_name(res));
        }
        out
    }

    /// A train: its engine, load, takings, calls and what it is doing.
    #[must_use]
    pub fn about_train(&self, id: u32) -> String {
        let w = self.game.world();
        let Some(t) = w.trains.get(&id) else {
            return "That train has gone.".into();
        };
        let owner = w.companies.get(t.owner as usize).map_or("?", |c| c.name);
        let engine = self
            .game
            .defs()
            .locos
            .get(usize::from(t.loco))
            .map_or("?", |l| l.name);
        let load: u32 = t.wagons.iter().map(rail_core::world::Wagon::units).sum();
        let mut out = format!(
            "Train {id}, {owner}\n{engine}, {load} aboard\n{}\nearned {}\n{}",
            self.describe(&t.wagons.iter().map(|w| w.class).collect::<Vec<_>>()),
            self.money(t.earned),
            doing(t.state, t.v_mms),
        );
        for o in &t.orders {
            if let Some(s) = w.stations.get(o.station as usize) {
                let _ = write!(out, "\ncalls at {}", s.name);
            }
        }
        out
    }
}

/// A train's state in words.
pub(crate) fn doing(state: TrainState, v_mms: i64) -> String {
    match state {
        TrainState::Moving => format!("running at {} mph", v_mms * 9 / 4_023),
        TrainState::Loading { .. } => "at the platform".into(),
        TrainState::WaitingSignal => "held at a signal".into(),
        TrainState::WaitingPlatform => "waiting for a platform".into(),
        TrainState::Standoff { .. } | TrainState::Yielding => "stuck in a head-on meet".into(),
        TrainState::BrokenDown { .. } => "broken down".into(),
        TrainState::Idle => "idle".into(),
    }
}
