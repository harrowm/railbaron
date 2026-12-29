//! The window's session: commands, the text screen and the clock.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

use rail_gui::Session;
use rail_gui::view::{self, Thing, View};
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
fn building_does_not_print_the_text_map() {
    let mut s = session("level");
    s.command("service London Birmingham passengers 4");
    let built = s.command("yes");
    assert!(
        built.contains("in service") && !built.contains("@ town"),
        "{built}"
    );
}

#[test]
fn the_clock_runs_on_rising_and_stops_when_left_alone() {
    let mut s = session("rising");
    let start = s.app.game().world().tick;
    assert!(s.frame(Duration::from_secs(1)));
    assert!(s.app.game().world().tick > start);
    // Five minutes without a touch stops it.
    assert!(!s.frame(Duration::from_secs(301)));
    s.touched();
    assert!(s.frame(Duration::from_secs(1)));
    assert!(!session("level").frame(Duration::from_secs(1)));
}

#[test]
fn zooming_keeps_the_point_under_the_mouse_still() {
    let mut view = View::new((10.0, 20.0), 8.0);
    let (mid, about) = ((400.0, 300.0), (520.0, 210.0));
    let held = view.to_map(mid, about);
    view.zoom_by(mid, about, 2.0);
    let after = view.to_map(mid, about);
    assert!((held.0 - after.0).abs() < 1e-3 && (held.1 - after.1).abs() < 1e-3);
    let back = view.to_screen(mid, after);
    assert!((back.0 - about.0).abs() < 1e-2 && (back.1 - about.1).abs() < 1e-2);
    view.zoom_by(mid, about, 1_000.0);
    assert!(view.zoom <= 80.0);
    view.pan((view.zoom, 0.0));
    view.keep_on(5, 5);
    assert!(view.centre.0 <= 5.0 && view.centre.1 <= 5.0);
}

#[test]
fn pointing_finds_towns_stations_and_trains() {
    let mut s = session("level");
    let town = {
        let c = &s.app.game().world().cities[0];
        (c.tx, c.ty, c.name)
    };
    let at = view::middle_of(town.0, town.1);
    assert_eq!(view::thing_at(s.app.game(), at, 1.0), Some(Thing::City(0)));
    assert_eq!(view::name_of(s.app.game(), Thing::City(0)), town.2);
    assert_eq!(view::thing_at(s.app.game(), (-50.0, -50.0), 1.0), None);
    assert!(s.app.about_place(town.2).contains("inhabitants"));

    s.command("service London Birmingham passengers 4");
    s.command("yes");
    let found = view::thing_at(s.app.game(), station_at(&s, 0), 0.2);
    // The new train stands at its first station and is drawn on top of it.
    assert!(matches!(found, Some(Thing::Train(1) | Thing::Station(0))));
    assert!(s.app.about_station(0).contains("(s0)"));
    assert!(s.app.about_train(1).contains("calls at"));
    assert!(s.app.about_train(99).contains("gone"));
    assert!(s.app.jam_spots().is_empty());
}

fn station_at(s: &Session, id: usize) -> (f32, f32) {
    let st = &s.app.game().world().stations[id];
    view::middle_of(st.tx, st.ty)
}
