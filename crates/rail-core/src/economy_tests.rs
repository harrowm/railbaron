//! M2: the commodity chain, worked by hand with no trains.

use crate::defs::Definitions;
use crate::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use crate::station::load_rate_bp;
use crate::testbed::{self, CLOTH, PASSENGERS, SHEEP, WOOL};
use crate::world::{Command, Event, Game, IndState, Reject};

fn with_stations(defs: Definitions) -> Game {
    let mut g = Game::new(defs, &testbed::scenario(), 1);
    for x in [2, 10, 18, 26] {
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

/// Stands in for a train: carries everything wanted from one station to another.
fn haul(g: &mut Game, from: u32, to: u32, res: u16) -> i64 {
    let room = g.wanted(to, res, from);
    g.take_cargo(from, res, room.min(100))
        .into_iter()
        .map(|b| g.deliver(0, to, b, crate::num::BP).1)
        .sum()
}

#[test]
fn sheep_become_wool_become_cloth_for_the_town() {
    let mut g = with_stations(testbed::defs());
    let books = |g: &Game| {
        let c = &g.world().companies[0];
        (c.cash, c.spend_year)
    };
    let (cash, spent) = books(&g);
    let (mut sold, mut paid) = (0, 0);
    for tick in 0..5 * TICKS_PER_DAY {
        for e in g.tick().events {
            if let Event::Delivered {
                resource, units, ..
            } = e
            {
                sold += if resource == CLOTH { units } else { 0 };
            }
        }
        if tick % 60 == 0 {
            paid += haul(&mut g, 0, 1, SHEEP);
            paid += haul(&mut g, 1, 2, WOOL);
            paid += haul(&mut g, 2, 3, CLOTH);
        }
    }
    assert!(sold > 100, "cloth sold: {sold}");
    // Station upkeep is charged meanwhile.
    let (cash_now, spent_now) = books(&g);
    assert_eq!(cash_now, cash + paid - (spent_now - spent));
}

#[test]
fn a_mill_without_wool_is_starved_and_a_full_works_blocks() {
    let mut g = with_stations(testbed::defs());
    for _ in 0..30 * TICKS_PER_DAY {
        g.tick();
    }
    let w = g.world();
    assert_eq!(w.industries[1].state, IndState::Starved);
    assert_eq!(w.industries[0].state, IndState::OutputBlocked);
    let held: u32 = w.stations[0].warehouse.iter().map(|b| b.units).sum();
    assert_eq!(held, 200, "the warehouse is capped");
}

#[test]
fn every_input_of_a_recipe_is_needed() {
    let mut d = testbed::defs();
    d.industries[1].inputs = alloc::vec![(SHEEP, 2), (testbed::COAL, 1)];
    let mut g = with_stations(d);
    for tick in 0..TICKS_PER_DAY {
        g.tick();
        if tick % 60 == 0 {
            haul(&mut g, 0, 1, SHEEP);
        }
    }
    assert_eq!(g.world().industries[1].state, IndState::Starved);
    assert_eq!(g.world().industries[1].produced_total, 0);
}

#[test]
fn bigger_stations_load_faster_and_long_trains_overhang() {
    let d = testbed::defs();
    let [halt, depot, terminal] = [0, 1, 2].map(|i| &d.station_classes[i]);
    assert!(load_rate_bp(halt, 10_000, 4) < load_rate_bp(depot, 10_000, 4));
    assert!(load_rate_bp(depot, 10_000, 4) < load_rate_bp(terminal, 10_000, 4));
    assert_eq!(
        load_rate_bp(halt, 10_000, 5),
        load_rate_bp(halt, 10_000, 4) / 2
    );
    assert_eq!(
        load_rate_bp(depot, 5_000, 1),
        load_rate_bp(depot, 10_000, 1) / 2
    );
}

#[test]
fn station_commands_are_checked() {
    let mut g = with_stations(testbed::defs());
    let build = |tile, class| Command::BuildStation { tile, class };
    assert_eq!(g.submit(0, build((2, 5), 0)), Err(Reject::TileTaken));
    assert_eq!(g.submit(0, build((99, 5), 0)), Err(Reject::OutOfBounds));
    assert_eq!(g.submit(0, build((5, 5), 9)), Err(Reject::NotAvailable));
    let grow = |station, class| Command::UpgradeStation { station, class };
    assert_eq!(g.submit(1, grow(0, 2)), Err(Reject::NotOwner));
    assert_eq!(g.submit(0, grow(0, 1)), Err(Reject::AlreadyDone));
    assert_eq!(g.submit(0, grow(77, 2)), Err(Reject::NoSuchThing));
    g.submit(0, grow(0, 2)).unwrap();
    assert_eq!(g.station_at_tile((2, 5)), Some(0));
    assert_eq!(g.world().stations[0].name, "Hill Farm");
    assert_eq!(g.world().stations[0].industries, [0]);
    g.submit(0, build((3, 5), 0)).unwrap();
    assert_eq!(g.world().stations[4].name, "Hill Farm 2");
}

#[test]
fn passengers_travel_to_another_town_only() {
    let mut g = with_stations(testbed::defs());
    for _ in 0..TICKS_PER_DAY {
        g.tick();
    }
    assert!(
        g.world().stations[3]
            .warehouse
            .iter()
            .any(|b| b.res == PASSENGERS)
    );
    assert_eq!(g.wanted(3, PASSENGERS, 3), 0);
    assert_eq!(g.wanted(3, PASSENGERS, 0), u32::MAX);
    g.submit(
        0,
        Command::BuildStation {
            tile: (27, 5),
            class: 0,
        },
    )
    .unwrap();
    assert_eq!(g.wanted(3, PASSENGERS, 4), 0, "same town");
}

#[test]
fn service_brings_growth_and_neglect_decline() {
    let mut g = with_stations(testbed::defs());
    let pop = g.world().cities[0].pop;
    for tick in 0..TICKS_PER_YEAR {
        g.tick();
        if tick % TICKS_PER_DAY == 0 {
            haul(&mut g, 0, 1, SHEEP);
        }
    }
    assert_eq!(g.world().industries[1].level, 2);
    assert!(g.world().cities[0].pop > pop);
    for _ in 0..4 * TICKS_PER_YEAR {
        g.tick();
    }
    assert_eq!(g.world().industries[1].level, 1);
}
