//! Save games and replays. A game is fully described by its seed and the ordered list of accepted
//! commands with the tick each was given on (decision D2), so a save is that log as text.

use crate::defs::WagonClass;
use crate::world::{Command, CompanyId, LoadMode, Order};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;
use core::str::{FromStr, SplitAsciiWhitespace};

/// Version of the save format. Bump when a command's shape or the rules it plays under change.
pub const SAVE_VERSION: u32 = 9;

/// One accepted command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    /// Tick it was given on.
    pub tick: u64,
    /// Who gave it.
    pub company: CompanyId,
    /// What it was.
    pub cmd: Command,
}

/// Everything needed to rebuild a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveGame {
    /// Scenario name.
    pub scenario: String,
    /// Random seed.
    pub seed: u64,
    /// Tick to run on to after the last command.
    pub tick: u64,
    /// Accepted commands in order.
    pub log: Vec<LogEntry>,
}

/// Why a save could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Not a railbaron save, or a version this build does not know.
    Version,
    /// A damaged line (counted from 1).
    Line(usize),
}

impl SaveGame {
    /// Writes the save as text.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        // Writing to a String cannot fail.
        let _ = writeln!(s, "railbaron-save {SAVE_VERSION}");
        let _ = writeln!(s, "{} {} {}", self.scenario, self.seed, self.tick);
        for e in &self.log {
            let _ = write!(s, "{} {} ", e.tick, e.company);
            write_cmd(&mut s, &e.cmd);
            s.push('\n');
        }
        s
    }

    /// Reads a save.
    ///
    /// # Errors
    /// An unknown version, or the number of the first damaged line.
    pub fn from_text(text: &str) -> Result<Self, LoadError> {
        let mut lines = text.lines();
        let head = lines.next().unwrap_or("");
        if head
            .strip_prefix("railbaron-save ")
            .and_then(|v| v.parse().ok())
            != Some(SAVE_VERSION)
        {
            return Err(LoadError::Version);
        }
        let mut meta = lines.next().unwrap_or("").split_ascii_whitespace();
        let scenario = String::from(meta.next().ok_or(LoadError::Line(2))?);
        let seed = num(&mut meta).ok_or(LoadError::Line(2))?;
        let tick = num(&mut meta).ok_or(LoadError::Line(2))?;
        let mut log = Vec::new();
        for (i, line) in lines.enumerate() {
            let mut it = line.split_ascii_whitespace();
            log.push(read_entry(&mut it).ok_or(LoadError::Line(i + 3))?);
        }
        Ok(Self {
            scenario,
            seed,
            tick,
            log,
        })
    }
}

fn num<T: FromStr>(it: &mut SplitAsciiWhitespace<'_>) -> Option<T> {
    it.next()?.parse().ok()
}

fn write_cmd(s: &mut String, cmd: &Command) {
    // Writing to a String cannot fail.
    let _ = match cmd {
        Command::BuildTrack { from, to, tier } => {
            write!(s, "track {} {} {} {} {tier}", from.0, from.1, to.0, to.1)
        }
        Command::PlaceSignal { node } => write!(s, "signal {node}"),
        Command::RelayTrack { segment, tier } => write!(s, "relay {segment} {tier}"),
        Command::RemoveTrack { segment } => write!(s, "rip {segment}"),
        Command::RemoveStation { station } => write!(s, "raze {station}"),
        Command::DoubleTrack { segment } => write!(s, "double {segment}"),
        // A missing end means running both ways.
        Command::SetDirection { segment, toward } => match toward {
            Some(n) => write!(s, "oneway {segment} {n}"),
            None => write!(s, "oneway {segment}"),
        },
        Command::BuildSiding { segment } => write!(s, "siding {segment}"),
        Command::BuildStation { tile, class } => {
            write!(s, "station {} {} {class}", tile.0, tile.1)
        }
        Command::UpgradeStation { station, class } => write!(s, "enlarge {station} {class}"),
        Command::BuyTrain {
            station,
            loco,
            wagons,
        } => {
            let _ = write!(s, "buy {station} {loco}");
            for w in wagons {
                let _ = write!(s, " {}", w.index());
            }
            Ok(())
        }
        Command::SetOrders { train, orders } => {
            let _ = write!(s, "orders {train}");
            for o in orders {
                let mode = match o.mode {
                    LoadMode::IfAvailable => -1,
                    LoadMode::WaitFull => -2,
                    LoadMode::WaitTicks(n) => i64::from(n),
                };
                let _ = write!(s, " {} {mode}", o.station);
            }
            Ok(())
        }
        Command::UpgradeTrain { train, upgrade } => write!(s, "fit {train} {upgrade}"),
        Command::SellTrain { train } => write!(s, "sell {train}"),
        Command::Reform { train, wagons } => {
            let _ = write!(s, "reform {train}");
            for w in wagons {
                let _ = write!(s, " {}", w.index());
            }
            Ok(())
        }
        Command::TakeLoan { amount } => write!(s, "borrow {amount}"),
        Command::RepayLoan { amount } => write!(s, "repay {amount}"),
        Command::SetTariff { bp } => write!(s, "tariff {bp}"),
    };
}

fn read_entry(it: &mut SplitAsciiWhitespace<'_>) -> Option<LogEntry> {
    let tick = num(it)?;
    let company = num(it)?;
    let cmd = match it.next()? {
        "track" => Command::BuildTrack {
            from: (num(it)?, num(it)?),
            to: (num(it)?, num(it)?),
            tier: num(it)?,
        },
        "signal" => Command::PlaceSignal { node: num(it)? },
        "relay" => Command::RelayTrack {
            segment: num(it)?,
            tier: num(it)?,
        },
        "rip" => Command::RemoveTrack { segment: num(it)? },
        "raze" => Command::RemoveStation { station: num(it)? },
        "double" => Command::DoubleTrack { segment: num(it)? },
        "oneway" => Command::SetDirection {
            segment: num(it)?,
            toward: match it.next() {
                Some(n) => Some(n.parse().ok()?),
                None => None,
            },
        },
        "siding" => Command::BuildSiding { segment: num(it)? },
        "station" => Command::BuildStation {
            tile: (num(it)?, num(it)?),
            class: num(it)?,
        },
        "enlarge" => Command::UpgradeStation {
            station: num(it)?,
            class: num(it)?,
        },
        "buy" => {
            let station = num(it)?;
            let loco = num(it)?;
            let mut wagons = Vec::new();
            for w in it.by_ref() {
                wagons.push(*WagonClass::ALL.get(w.parse::<usize>().ok()?)?);
            }
            Command::BuyTrain {
                station,
                loco,
                wagons,
            }
        }
        "reform" => {
            let train = num(it)?;
            let mut wagons = Vec::new();
            for w in it.by_ref() {
                wagons.push(*WagonClass::ALL.get(w.parse::<usize>().ok()?)?);
            }
            Command::Reform { train, wagons }
        }
        "orders" => {
            let train = num(it)?;
            let mut orders = Vec::new();
            while let Some(st) = it.next() {
                let station = st.parse().ok()?;
                let mode = match num::<i64>(it)? {
                    -1 => LoadMode::IfAvailable,
                    -2 => LoadMode::WaitFull,
                    n => LoadMode::WaitTicks(u32::try_from(n).ok()?),
                };
                orders.push(Order { station, mode });
            }
            Command::SetOrders { train, orders }
        }
        "fit" => Command::UpgradeTrain {
            train: num(it)?,
            upgrade: num(it)?,
        },
        "sell" => Command::SellTrain { train: num(it)? },
        "borrow" => Command::TakeLoan { amount: num(it)? },
        "repay" => Command::RepayLoan { amount: num(it)? },
        "tariff" => Command::SetTariff { bp: num(it)? },
        _ => return None,
    };
    if it.next().is_some() {
        return None;
    }
    Some(LogEntry { tick, company, cmd })
}
