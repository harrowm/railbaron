//! The window's session: commands, the text screen and the clock.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

use rail_gui::Session;
use std::time::Duration;

fn session(level: &str) -> Session {
    Session::new("england", level, 1).unwrap()
}

#[test]
fn commands_and_replies_appear_on_the_text_screen() {
    let mut s = session("level");
    assert!(s.screen.iter().any(|l| l.contains("ideas")));
    s.command("money");
    assert!(s.screen.iter().any(|l| l == "> money"));
    assert!(s.screen.iter().any(|l| l.contains("tariff 100%")));
    assert_eq!(s.history, ["money"]);
    assert_eq!(s.command("  "), "");
    for _ in 0..200 {
        s.command("help");
    }
    assert!(s.screen.len() <= 2_000);
}

#[test]
fn the_clock_runs_on_rising_and_stops_when_left_alone() {
    let mut s = session("rising");
    let start = s.app.game().world().tick;
    assert!(s.frame(Duration::from_secs(1)));
    assert!(s.app.game().world().tick > start);
    // Ninety days at ten seconds a day.
    assert!(!s.frame(Duration::from_secs(901)));
    s.touched();
    assert!(s.frame(Duration::from_secs(1)));
    assert!(!session("level").frame(Duration::from_secs(1)));
}
