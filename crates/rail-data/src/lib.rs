//! The two scenarios: what exists, what it costs, where it lies and when it arrives. The engine
//! knows no commodity, town or engine by name; all of that is here. Figures are rounded and
//! game-balanced; see `docs/verify.md` (V1 to V6).

mod catalogue;
mod england;
mod locos;
mod map;
mod usa;

pub use catalogue::definitions;

use rail_core::defs::{Regions, ScenarioDef};
use rail_core::world::Game;

/// The scenario names `scenario` accepts.
pub const SCENARIOS: [&str; 2] = ["england", "usa"];

/// A scenario by name.
#[must_use]
pub fn scenario(name: &str) -> Option<ScenarioDef> {
    match name {
        "england" => Some(england::scenario()),
        "usa" => Some(usa::scenario()),
        _ => None,
    }
}

/// A new game of a named scenario.
#[must_use]
pub fn new_game(name: &str, seed: u64) -> Option<Game> {
    let sc = scenario(name)?;
    Some(Game::new(definitions(sc.region), &sc, seed))
}

/// The definitions a scenario is played with.
#[must_use]
pub fn definitions_for(sc: &ScenarioDef) -> rail_core::defs::Definitions {
    definitions(if sc.region == Regions::USA {
        Regions::USA
    } else {
        Regions::ENGLAND
    })
}
