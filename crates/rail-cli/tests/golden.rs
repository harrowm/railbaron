//! Determinism oracle: state hashes that must be identical on every platform CI runs on. A change
//! here means a rule changed; regenerate deliberately with `UPDATE_GOLDEN=1` and say why.
// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

#[path = "../../rail-core/tests/common/mod.rs"]
mod common;

use rail_core::num::TICKS_PER_YEAR;
use rail_core::world::{Command, Game};
use std::path::Path;

fn check(name: &str, hash: u64) {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    let actual = format!("{hash:016x}\n");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&file, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&file).unwrap_or_default();
    // Windows checkouts may convert line endings.
    assert_eq!(expected.trim(), actual.trim(), "{name}");
}

#[test]
fn a_year_on_the_testbed() {
    let mut g = Game::new(common::defs(), &common::scenario(), 7);
    g.submit(0, Command::TakeLoan { amount: 10_000 }).unwrap();
    for _ in 0..TICKS_PER_YEAR {
        g.tick();
    }
    check("testbed.hash", g.state_hash());
}
