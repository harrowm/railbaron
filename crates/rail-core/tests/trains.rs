//! M4: physics, upgrades, fuel, breakdowns and a trade route that pays.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

mod common;

use common::{SHEEP, defs, scenario, scenario_with};
use rail_core::defs::{Definitions, ScenarioDef, WagonClass};
use rail_core::num::TICKS_PER_DAY;
use rail_core::physics::Drive;
use rail_core::world::{Command, Event, Game, LoadMode, Order, Reject};

fn drive(te_n: i64, power_w: i64, mass_kg: i64, grade_bp: i64) -> Drive {
    Drive {
        mass_kg,
        te_n,
        power_w,
        wagons: 10,
        grade_bp,
        roll_n_per_t: 25,
        air_x100: 300,
        limit_mms: 22_000,
    }
}

#[test]
fn a_heavy_train_stalls_where_a_bigger_engine_climbs() {
    assert!(drive(8_000, 15_000, 200_000, 150).stalls());
    let big = drive(120_000, 600_000, 200_000, 150);
    assert!(!big.stalls());
    assert!(big.balancing_speed() > 0);
}

#[test]
fn weight_and_grade_both_cost_speed() {
    let speed = |mass, grade| drive(120_000, 600_000, mass, grade).balancing_speed();
    assert!(speed(200_000, 0) >= speed(600_000, 0));
    assert!(speed(600_000, 0) > speed(600_000, 100));
    assert_eq!(speed(100_000, -200), 22_000);
    assert_eq!(
        drive(1_000, 1_000, 1, 0)
            .scaled(20_000, 5_000, 10_000)
            .power_w,
        2_000
    );
}

#[test]
fn the_integer_model_follows_a_floating_point_reference() {
    for (mass, grade) in [(150_000i64, 0i64), (400_000, 50), (300_000, 100)] {
        let d = drive(120_000, 600_000, mass, grade);
        let mut v = 0.0f64;
        for _ in 0..600 {
            let pull = 120_000f64.min(600_000.0 / v.max(1.0));
            let resist = 25.0 * mass as f64 / 1_000.0
                + 3.0 * 10.0 * v * v
                + mass as f64 * 9.81 * grade as f64 / 10_000.0;
            v = (v + (pull - resist) / mass as f64 * 10.0).clamp(0.0, 22.0);
        }
        let ours = d.balancing_speed() as f64 / 1_000.0;
        assert!(
            (ours - v).abs() <= v * 0.03 + 0.1,
            "mass {mass} grade {grade}: {ours} vs {v}"
        );
    }
}

/// Stations at the farm (x = 2) and the wool mill (x = 10).
fn farm_line(d: Definitions, sc: &ScenarioDef) -> Game {
    let mut g = Game::new(d, sc, 3);
    g.submit(
        0,
        Command::BuildTrack {
            from: (2, 5),
            to: (10, 5),
            tier: 0,
        },
    )
    .unwrap();
    for x in [2, 10] {
        g.submit(
            0,
            Command::BuildStation {
                tile: (x, 5),
                class: 1,
            },
        )
        .unwrap();
    }
    g
}

fn start_train(g: &mut Game, loco: u16, mode: LoadMode) {
    let wagons = vec![WagonClass::Livestock; 3];
    g.submit(
        0,
        Command::BuyTrain {
            station: 0,
            loco,
            wagons,
        },
    )
    .unwrap();
    let orders = vec![
        Order { station: 0, mode },
        Order {
            station: 1,
            mode: LoadMode::IfAvailable,
        },
    ];
    g.submit(0, Command::SetOrders { train: 1, orders })
        .unwrap();
}

fn run(g: &mut Game, days: u64) -> Vec<Event> {
    (0..days * TICKS_PER_DAY)
        .flat_map(|_| g.tick().events)
        .collect()
}

fn arrivals(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Arrived { .. }))
        .count()
}

#[test]
fn a_trade_route_earns_money_end_to_end() {
    let mut g = farm_line(defs(), &scenario());
    start_train(&mut g, 1, LoadMode::WaitFull);
    let cash = g.world().companies[0].cash;
    let events = run(&mut g, 20);
    let sheep: u32 = events
        .iter()
        .filter_map(|e| match e {
            Event::Delivered {
                resource: SHEEP,
                units,
                ..
            } => Some(*units),
            _ => None,
        })
        .sum();
    assert!(sheep >= 60, "{sheep}");
    assert!(
        g.world().companies[0].cash > cash,
        "running costs outran takings"
    );
    assert!(g.world().trains[&1].earned > 0);
    assert!(
        g.world().industries[1].produced_total > 0,
        "the mill was fed"
    );
}

#[test]
fn a_waiting_train_leaves_full() {
    let mut g = farm_line(defs(), &scenario());
    start_train(&mut g, 1, LoadMode::WaitFull);
    let filled = (0..20 * TICKS_PER_DAY).any(|_| {
        g.tick();
        g.snapshot().trains[0].load == 30
    });
    assert!(filled);
}

#[test]
fn an_empty_bunker_means_a_crawl() {
    let trips = |fuel| {
        let mut d = defs();
        d.locos[1].fuel_cap_mj = fuel;
        let mut g = farm_line(d, &scenario());
        start_train(&mut g, 1, LoadMode::IfAvailable);
        arrivals(&run(&mut g, 10))
    };
    let (short, long) = (trips(100), trips(40_000));
    assert!(short * 3 < long, "{short} {long}");
}

#[test]
fn brakes_lift_the_downhill_limit() {
    let sc = scenario_with(|x, _| 500 - 40 * (x as i16).clamp(0, 12));
    let trips = |brakes: bool| {
        let mut g = farm_line(defs(), &sc);
        start_train(&mut g, 1, LoadMode::IfAvailable);
        if brakes {
            g.submit(
                0,
                Command::UpgradeTrain {
                    train: 1,
                    upgrade: 1,
                },
            )
            .unwrap();
        }
        arrivals(&run(&mut g, 10))
    };
    let (with, without) = (trips(true), trips(false));
    assert!(with > without, "{with} {without}");
}

#[test]
fn a_weak_engine_stalls_on_a_bank_but_still_gets_there() {
    let sc = scenario_with(|x, _| 100 * (x as i16).clamp(0, 12));
    let mut g = farm_line(defs(), &sc);
    start_train(&mut g, 0, LoadMode::IfAvailable);
    let events = run(&mut g, 30);
    assert!(events.iter().any(|e| matches!(e, Event::Stalled { .. })));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Arrived { station: 1, .. }))
    );
}

#[test]
fn unreliable_engines_break_down_and_recover() {
    let mut d = defs();
    d.locos[1].reliability = 0;
    let mut g = farm_line(d, &scenario());
    start_train(&mut g, 1, LoadMode::IfAvailable);
    let events = run(&mut g, 200);
    let first = events
        .iter()
        .position(|e| matches!(e, Event::TrainBrokeDown { .. }))
        .unwrap();
    assert!(arrivals(&events[first..]) > 0);
}

#[test]
fn upgrades_are_checked() {
    let mut g = farm_line(defs(), &scenario());
    start_train(&mut g, 1, LoadMode::IfAvailable);
    let fit = |train, upgrade| Command::UpgradeTrain { train, upgrade };
    assert_eq!(g.submit(1, fit(1, 0)), Err(Reject::NotOwner));
    assert_eq!(g.submit(0, fit(9, 0)), Err(Reject::NoSuchThing));
    assert_eq!(g.submit(0, fit(1, 9)), Err(Reject::NoSuchThing));
    g.submit(0, fit(1, 0)).unwrap();
    assert_eq!(g.submit(0, fit(1, 0)), Err(Reject::AlreadyDone));
    let f = g.fitted(&g.world().trains[&1]);
    assert_eq!((f.power_bp, f.fuel_bp, f.brakes), (12_000, 8_500, false));
}
