//! The clock and the command gate: the only two ways the world changes (`submit` and `tick`).
//! Accepted commands are logged so that a game can be saved and replayed exactly.

use crate::defs::{Definitions, ScenarioDef};
use crate::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use crate::replay::{LogEntry, SaveGame};
use crate::world::{Command, CompanyId, Event, Game, Reject};
use alloc::string::String;
use alloc::vec::Vec;

/// What happened since the previous report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TickReport {
    /// In the order they happened.
    pub events: Vec<Event>,
}

impl Game {
    /// Validates and applies a command for a company.
    ///
    /// # Errors
    /// The reason the command was refused; a refused command changes nothing.
    pub fn submit(&mut self, company: CompanyId, cmd: Command) -> Result<(), Reject> {
        let result = self
            .check_company(company)
            .and_then(|()| self.apply(company, &cmd));
        match result {
            Ok(()) => self.log.push(LogEntry {
                tick: self.w.tick,
                company,
                cmd,
            }),
            Err(reason) => self.events.push(Event::CommandRejected { company, reason }),
        }
        result
    }

    /// Advances the world by one game minute.
    pub fn tick(&mut self) -> TickReport {
        self.w.tick += 1;
        self.produce();
        self.run_trains();
        if self.w.tick % 60 == 0 {
            self.ship_output();
        }
        if self.w.tick % TICKS_PER_DAY == 0 {
            self.daily();
        }
        if self.w.tick % TICKS_PER_YEAR == 0 {
            self.yearly();
        }
        TickReport {
            events: core::mem::take(&mut self.events),
        }
    }

    /// The accepted commands so far.
    #[must_use]
    pub fn log(&self) -> &[LogEntry] {
        &self.log
    }

    /// The game as a save.
    #[must_use]
    pub fn save(&self, scenario: &str) -> SaveGame {
        SaveGame {
            scenario: String::from(scenario),
            seed: self.seed,
            tick: self.w.tick,
            log: self.log.clone(),
        }
    }

    /// Rebuilds a game by running its log again.
    ///
    /// # Errors
    /// The refusal, if a logged command is no longer accepted (the save is from other rules).
    pub fn replay(defs: Definitions, sc: &ScenarioDef, save: &SaveGame) -> Result<Self, Reject> {
        Self::replay_watched(defs, sc, save, |_, _| {})
    }

    /// As [`Game::replay`], showing every tick to an onlooker, for analysis of a finished game.
    ///
    /// # Errors
    /// As [`Game::replay`].
    pub fn replay_watched(
        defs: Definitions,
        sc: &ScenarioDef,
        save: &SaveGame,
        mut watch: impl FnMut(&Self, TickReport),
    ) -> Result<Self, Reject> {
        let mut g = Self::new(defs, sc, save.seed);
        for e in &save.log {
            while g.w.tick < e.tick {
                let report = g.tick();
                watch(&g, report);
            }
            g.submit(e.company, e.cmd.clone())?;
        }
        while g.w.tick < save.tick {
            let report = g.tick();
            watch(&g, report);
        }
        Ok(g)
    }

    fn check_company(&self, c: CompanyId) -> Result<(), Reject> {
        match self.w.companies.get(c as usize) {
            Some(co) if !co.bankrupt => Ok(()),
            _ => Err(Reject::BadCompany),
        }
    }

    fn apply(&mut self, c: CompanyId, cmd: &Command) -> Result<(), Reject> {
        match cmd {
            Command::BuildTrack { from, to, tier } => self.cmd_build_track(c, *from, *to, *tier),
            Command::PlaceSignal { node } => self.cmd_place_signal(c, *node),
            Command::RelayTrack { segment, tier } => self.cmd_relay_track(c, *segment, *tier),
            Command::RemoveTrack { segment } => self.cmd_remove_track(c, *segment),
            Command::RemoveStation { station } => self.cmd_remove_station(c, *station),
            Command::DoubleTrack { segment } => self.cmd_double_track(c, *segment),
            Command::SetDirection { segment, toward } => {
                self.cmd_set_direction(c, *segment, *toward)
            }
            Command::BuildSiding { segment } => self.cmd_build_siding(c, *segment),
            Command::BuyTrain {
                station,
                loco,
                wagons,
            } => self.cmd_buy_train(c, *station, *loco, wagons),
            Command::SetOrders { train, orders } => self.cmd_set_orders(c, *train, orders),
            Command::UpgradeTrain { train, upgrade } => self.cmd_upgrade_train(c, *train, *upgrade),
            Command::SellTrain { train } => self.cmd_sell_train(c, *train),
            Command::BuildStation { tile, class } => self.cmd_build_station(c, *tile, *class),
            Command::UpgradeStation { station, class } => {
                self.cmd_upgrade_station(c, *station, *class)
            }
            Command::TakeLoan { amount } => self.cmd_take_loan(c, *amount),
            Command::RepayLoan { amount } => self.cmd_repay_loan(c, *amount),
            Command::SetTariff { bp } => self.cmd_set_tariff(c, *bp),
        }
    }

    fn daily(&mut self) {
        self.town_day();
        self.breakdowns();
        self.company_day();
    }

    fn yearly(&mut self) {
        let year = self.year();
        self.events.push(Event::NewYear { year });
        for &(y, title) in &self.milestones {
            if y == year {
                self.events.push(Event::Milestone { year, title });
            }
        }
        self.grow();
        for c in &mut self.w.companies {
            c.income_last = core::mem::take(&mut c.income_year);
            c.spend_last = core::mem::take(&mut c.spend_year);
        }
    }
}
