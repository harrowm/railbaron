//! What can be said about one thing on the map, and where the traffic is jamming, for front ends
//! which let the player point at things.

use crate::App;
use rail_core::world::TrainState;
use std::fmt::Write as _;

impl App {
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
            "Train {id}, {owner}\n{engine}, {} wagons, {load} aboard\nearned {}\n{}",
            t.wagons.len(),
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
