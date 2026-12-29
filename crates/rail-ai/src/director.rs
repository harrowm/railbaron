//! Who the rivals are and when each of them thinks.

use rail_core::num::Money;
use rail_core::sim::TickReport;
use rail_core::world::{CompanyId, Event, Game, TrainId};
use std::collections::{BTreeMap, BTreeSet};

/// Temperament of a company.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    /// Cash it will not spend.
    pub reserve: Money,
    /// Least yearly takings, in percent of the outlay, that tempt it to build.
    pub min_return_pct: i64,
    /// Head-on meets on a stretch before it lays a siding.
    pub siding_after: u32,
    /// Tariff it charges where a rival shares its trade, basis points.
    pub contest_tariff_bp: i64,
    /// Whether it borrows to build.
    pub borrows: bool,
}

impl Profile {
    /// Personalities by index: 0 steady, 1 careful engineer, 2 bold financier.
    #[must_use]
    pub const fn by_index(i: u8) -> Self {
        match i {
            1 => Self {
                reserve: 4_000_000,
                min_return_pct: 18,
                siding_after: 2,
                contest_tariff_bp: 9_500,
                borrows: false,
            },
            2 => Self {
                reserve: 1_500_000,
                min_return_pct: 12,
                siding_after: 5,
                contest_tariff_bp: 8_500,
                borrows: true,
            },
            _ => Self {
                reserve: 2_500_000,
                min_return_pct: 15,
                siding_after: 3,
                contest_tariff_bp: 9_000,
                borrows: true,
            },
        }
    }
}

/// A scheme's identity: resource, from tile, to tile.
pub(crate) type SchemeKey = (u16, (i32, i32), (i32, i32));

/// One computer company.
#[derive(Clone, Debug)]
pub struct Ai {
    /// The company it runs.
    pub company: CompanyId,
    /// Temperament.
    pub profile: Profile,
    /// Schemes found to be unbuildable.
    pub(crate) rejected: BTreeSet<SchemeKey>,
    /// Traffics tried that did not pay: resource and the station tiles.
    pub(crate) failed: Vec<SchemeKey>,
    /// Per train, when it was last judged and what it had then earned.
    pub(crate) takings: BTreeMap<TrainId, (u64, Money)>,
    /// When unused track was last cleared away.
    pub(crate) cleared: u64,
}

impl Ai {
    /// A company with the given temperament.
    #[must_use]
    pub fn new(company: CompanyId, profile: Profile) -> Self {
        Self {
            company,
            profile,
            rejected: BTreeSet::new(),
            failed: Vec::new(),
            takings: BTreeMap::new(),
            cleared: 0,
        }
    }

    /// One round of management.
    pub fn think(&mut self, game: &mut Game) {
        if game
            .world()
            .companies
            .get(self.company as usize)
            .is_none_or(|c| c.bankrupt)
        {
            return;
        }
        self.stay_solvent(game);
        self.cull_losers(game);
        self.clear_unused(game);
        self.ease_congestion(game);
        self.widen(game);
        self.enlarge_stations(game);
        self.renew_fleet(game);
        self.set_rates(game);
        self.add_trains(game);
        self.open_route(game);
        self.repay(game);
    }
}

/// All the computer companies of a game.
#[derive(Clone, Debug, Default)]
pub struct Director {
    /// In company order.
    pub ais: Vec<Ai>,
}

impl Director {
    /// Takes charge of every company the scenario marks as computer-run, or of all of them.
    #[must_use]
    pub fn new(game: &Game, everyone: bool) -> Self {
        let ais = (0u32..)
            .zip(&game.world().companies)
            .filter(|(_, c)| everyone || c.is_ai)
            .map(|(id, c)| Ai::new(id, Profile::by_index(c.profile)))
            .collect();
        Self { ais }
    }

    /// Advances the world one minute; a company whose turn has come then acts.
    pub fn tick(&mut self, game: &mut Game) -> TickReport {
        let next = game.world().tick + 1;
        self.step(game, next)
    }

    /// Jumps to the next minute at which anything happens, no further than `limit`.
    pub fn step(&mut self, game: &mut Game, limit: u64) -> TickReport {
        let report = game.step(limit);
        for event in &report.events {
            if let Event::TurnDue { company } = *event {
                if let Some(ai) = self.ais.iter_mut().find(|a| a.company == company) {
                    ai.think(game);
                }
            }
        }
        report
    }
}
