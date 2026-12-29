//! The clock and the command gate: the only two ways the world changes (`submit` and `tick`).
//! Accepted commands are logged so that a game can be saved and replayed exactly.

use crate::defs::{Definitions, ScenarioDef};
use crate::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use crate::replay::{LogEntry, SaveGame};
use crate::world::{Command, CompanyId, Due, Event, Game, Reject, TURN_DAYS};
use alloc::string::String;
use alloc::vec::Vec;

/// How often works send their goods to the stations.
const MINUTES_PER_DESPATCH: u64 = 60;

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
            Ok(()) => {
                // Anything built or changed may let a held train through or a works start.
                self.wake_blocked();
                self.poke_works();
                self.log.push(LogEntry {
                    tick: self.w.tick,
                    company,
                    cmd,
                });
            }
            Err(reason) => self.events.push(Event::CommandRejected { company, reason }),
        }
        result
    }

    /// Advances the world by one game minute.
    pub fn tick(&mut self) -> TickReport {
        self.step(self.w.tick + 1)
    }

    /// Jumps to the next minute at which anything is due, but no further than `limit`, and does
    /// everything due then.
    pub fn step(&mut self, limit: u64) -> TickReport {
        let next = self.w.queue.first().map_or(limit, |e| e.0);
        self.w.tick = next.clamp(self.w.tick, limit.max(self.w.tick));
        while let Some(&(at, due)) = self.w.queue.first() {
            if at > self.w.tick {
                break;
            }
            self.w.queue.pop_first();
            self.happen(due);
        }
        TickReport {
            events: core::mem::take(&mut self.events),
        }
    }

    fn happen(&mut self, due: Due) {
        match due {
            Due::Works(id) => self.finish_batch(id),
            Due::Train(id) => self.attend(id),
            Due::Despatch => {
                self.ship_output();
                self.poke_works();
                self.schedule(MINUTES_PER_DESPATCH, Due::Despatch);
            }
            Due::Day => {
                self.daily();
                self.schedule(TICKS_PER_DAY, Due::Day);
            }
            Due::Year => {
                self.yearly();
                self.schedule(TICKS_PER_YEAR, Due::Year);
            }
            Due::Turn(company) => {
                let days = self
                    .w
                    .companies
                    .get(company as usize)
                    .map_or(0, |c| u64::from(c.handicap.think_days));
                let days = if days == 0 { TURN_DAYS } else { days };
                self.events.push(Event::TurnDue { company });
                self.schedule(days * TICKS_PER_DAY, due);
            }
        }
    }

    fn schedule(&mut self, after: u64, due: Due) {
        self.w.queue.insert((self.w.tick + after.max(1), due));
    }

    /// Puts the regular business of the calendar in the queue at the start of a game.
    pub(crate) fn schedule_calendar(&mut self) {
        self.schedule(MINUTES_PER_DESPATCH, Due::Despatch);
        self.schedule(TICKS_PER_DAY, Due::Day);
        self.schedule(TICKS_PER_YEAR, Due::Year);
        // Turns are staggered so that no two companies act in the same minute.
        for company in 0..u32::try_from(self.w.companies.len()).unwrap_or(0) {
            self.schedule(
                (u64::from(company) + 1) * TICKS_PER_DAY + 1,
                Due::Turn(company),
            );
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
                let report = g.step(e.tick);
                watch(&g, report);
            }
            g.submit(e.company, e.cmd.clone())?;
        }
        while g.w.tick < save.tick {
            let report = g.step(save.tick);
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
            Command::Reform { train, wagons } => self.cmd_reform(c, *train, wagons),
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
