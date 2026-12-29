//! What has happened since the player last looked: takings by commodity, troubles, headlines.

use crate::{App, ME};
use rail_core::num::Money;
use rail_core::sim::TickReport;
use rail_core::world::{Event, Game};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

#[derive(Default)]
pub(crate) struct News {
    carried: BTreeMap<u16, (u64, Money)>,
    headlines: Vec<String>,
    breakdowns: u32,
    meets: u32,
    stalled: BTreeSet<u32>,
}

impl News {
    pub(crate) fn take(&mut self, game: &Game, report: TickReport) {
        let mine = |train: u32| {
            game.world()
                .trains
                .get(&train)
                .is_some_and(|t| t.owner == ME)
        };
        for event in report.events {
            match event {
                Event::Delivered {
                    company: ME,
                    resource,
                    units,
                    payout,
                    ..
                } => {
                    let line = self.carried.entry(resource).or_default();
                    line.0 += u64::from(units);
                    line.1 += payout;
                }
                Event::StandoffStarted {
                    priority, shunted, ..
                } => {
                    self.meets += u32::from(mine(priority) || mine(shunted));
                }
                Event::TrainBrokeDown { train, .. } => self.breakdowns += u32::from(mine(train)),
                Event::Stalled { train } => {
                    if mine(train) {
                        self.stalled.insert(train);
                    }
                }
                Event::Milestone { year, title } => self.headlines.push(format!("{year}: {title}")),
                Event::Bankrupt { company } => {
                    let name = game
                        .world()
                        .companies
                        .get(company as usize)
                        .map_or("?", |c| c.name);
                    self.headlines.push(format!("{name} has gone bankrupt"));
                }
                _ => {}
            }
        }
    }

    /// The most recent headline not yet reported.
    pub(crate) fn latest(&self) -> &str {
        self.headlines.last().map_or("", String::as_str)
    }

    /// The news in words; it is then forgotten.
    pub(crate) fn digest(&mut self, app: &App) -> String {
        let mut out = String::new();
        for h in self.headlines.drain(..) {
            let _ = writeln!(out, "** {h}");
        }
        for (res, (units, paid)) in std::mem::take(&mut self.carried) {
            let name = app
                .game()
                .defs()
                .resources
                .get(usize::from(res))
                .map_or("?", |r| r.name);
            let _ = writeln!(out, "   carried {units:>5} {name:<12} {}", app.money(paid));
        }
        if self.meets > 0 {
            let _ = writeln!(
                out,
                "   {} head-on meet(s): type `ideas` to see where and fix it",
                self.meets
            );
        }
        if self.breakdowns > 0 {
            let _ = writeln!(out, "   {} breakdown(s)", self.breakdowns);
        }
        for train in std::mem::take(&mut self.stalled) {
            let _ = writeln!(
                out,
                "   train {train} stalled on a bank: fewer wagons or a stronger engine"
            );
        }
        self.meets = 0;
        self.breakdowns = 0;
        out
    }
}
