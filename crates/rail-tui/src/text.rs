//! Words in and words out: splitting the command line, naming places and stations, money and
//! refusals in plain English.

use crate::App;
use rail_core::defs::Regions;
use rail_core::num::Money;
use rail_core::world::Reject;

/// Splits a line into words, keeping quoted names together.
pub(crate) fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

pub(crate) fn refusal(r: Reject) -> String {
    let why = match r {
        Reject::BadCompany => "your company has failed",
        Reject::NotAvailable => "that is not available yet, or here",
        Reject::OutOfBounds => "that is off the map",
        Reject::Water => "there is too much water in the way",
        Reject::SameTile => "both ends are the same place",
        Reject::TooSteep => "the ground is too steep",
        Reject::AlreadyBuilt => "that track is already there",
        Reject::CannotAfford => "you cannot afford it",
        Reject::NoSuchThing => "there is no such thing",
        Reject::NotOwner => "that belongs to another company",
        Reject::TileTaken => "something is already there",
        Reject::Busy => "a train is in the way; try again shortly",
        Reject::TooShort => "that stretch is too short",
        Reject::BadConsist => "that engine cannot take that many wagons",
        Reject::BadOrders => "those stops are not all yours and joined by your track",
        Reject::BadAmount => "that amount is not allowed",
        Reject::AlreadyDone => "that has been done already",
        Reject::TooHeavy => "that engine is too heavy for the rail on the way; `relay` it first",
    };
    format!("Refused: {why}.")
}

/// The best match for a name: exact, then the start of it, then any part of it.
pub(crate) fn find<T: Clone>(wanted: &str, list: &[(String, T)]) -> Result<(String, T), String> {
    let w = wanted.to_lowercase();
    let tiers: [&dyn Fn(&str) -> bool; 3] =
        [&|n| n == w, &|n| n.starts_with(&w), &|n| n.contains(&w)];
    for matches in tiers {
        let hits: Vec<&(String, T)> = list
            .iter()
            .filter(|(n, _)| matches(&n.to_lowercase()))
            .collect();
        match hits.as_slice() {
            [] => {}
            [one] => return Ok((*one).clone()),
            many => {
                let names: Vec<&str> = many.iter().map(|h| h.0.as_str()).collect();
                return Err(format!("`{wanted}` could be: {}", names.join(", ")));
            }
        }
    }
    Err(format!("nothing is called `{wanted}`"))
}

impl App {
    pub(crate) fn money(&self, pence: Money) -> String {
        let sign = if self.game.region() == Regions::USA {
            '$'
        } else {
            '£'
        };
        let whole = pence / 100;
        let digits = whole.unsigned_abs().to_string();
        let mut grouped = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(c);
        }
        format!("{}{sign}{grouped}", if pence < 0 { "-" } else { "" })
    }

    pub(crate) fn signed(&self, pence: Money) -> String {
        format!("{}{}", if pence >= 0 { "+" } else { "" }, self.money(pence))
    }

    /// Every town and works with its tile.
    pub(crate) fn all_places(&self) -> Vec<(String, (i32, i32))> {
        let w = self.game.world();
        let towns = w.cities.iter().map(|c| (c.name.to_string(), (c.tx, c.ty)));
        let works = w
            .industries
            .iter()
            .map(|i| (i.name.to_string(), (i.tx, i.ty)));
        towns.chain(works).collect()
    }

    /// A town, works or station by name.
    pub(crate) fn place(&self, name: &str) -> Result<(String, (i32, i32)), String> {
        let mut list = self.all_places();
        for s in &self.game.world().stations {
            if !list.iter().any(|p| p.0 == s.name) {
                list.push((s.name.clone(), (s.tx, s.ty)));
            }
        }
        find(name, &list)
    }

    /// A station by number (`s2`) or name.
    pub(crate) fn station(&self, name: &str) -> Result<u32, String> {
        let stations = &self.game.world().stations;
        if let Some(id) = name.strip_prefix('s').and_then(|n| n.parse::<u32>().ok()) {
            if (id as usize) < stations.len() {
                return Ok(id);
            }
        }
        let list: Vec<(String, u32)> = (0u32..)
            .zip(stations)
            .filter(|(_, s)| s.owner == crate::ME)
            .map(|(id, s)| (s.name.clone(), id))
            .collect();
        find(name, &list).map(|f| f.1)
    }

    /// A commodity by name.
    pub(crate) fn goods(&self, name: &str) -> Result<u16, String> {
        let list: Vec<(String, u16)> = (0u16..)
            .zip(&self.game.defs().resources)
            .filter(|(_, r)| r.regions.overlaps(self.game.region()))
            .map(|(id, r)| (r.name.to_string(), id))
            .collect();
        find(name, &list).map(|f| f.1)
    }
}
