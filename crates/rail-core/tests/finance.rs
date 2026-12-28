//! M5: standing costs, interest, bankruptcy, tariffs, and a long multi-company run.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

mod common;

use common::{defs, scenario};
use rail_core::defs::WagonClass;
use rail_core::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use rail_core::world::{Command, Event, Game, LoadMode, Order, Reject};

/// A company's own line between two stations with one train on it.
fn route(g: &mut Game, company: u32, from: (i32, i32), to: (i32, i32), wagon: WagonClass) {
    let first = u32::try_from(g.world().stations.len()).unwrap();
    let train = g.world().next_train;
    g.submit(company, Command::BuildTrack { from, to, tier: 0 })
        .unwrap();
    for tile in [from, to] {
        g.submit(company, Command::BuildStation { tile, class: 1 })
            .unwrap();
    }
    let wagons = vec![wagon; 3];
    g.submit(
        company,
        Command::BuyTrain {
            station: first,
            loco: 1,
            wagons,
        },
    )
    .unwrap();
    let orders = [first, first + 1]
        .map(|station| Order {
            station,
            mode: LoadMode::IfAvailable,
        })
        .to_vec();
    g.submit(company, Command::SetOrders { train, orders })
        .unwrap();
}

fn two_companies() -> Game {
    let mut g = Game::new(defs(), &scenario(), 5);
    route(&mut g, 0, (2, 5), (10, 5), WagonClass::Livestock);
    route(&mut g, 1, (10, 4), (18, 4), WagonClass::Box);
    g
}

#[test]
fn twenty_years_of_two_companies_stay_sound_and_the_books_balance() {
    let mut g = two_companies();
    let mut last = [g.world().companies[0].cash, g.world().companies[1].cash];
    // The building costs of the first year are already on the books.
    let mut carried = [0, 1].map(|i| g.world().companies[i].spend_year);
    for year in 0..20 {
        for _ in 0..TICKS_PER_YEAR {
            g.tick();
        }
        for (i, c) in g.world().companies.iter().enumerate() {
            let books = c.income_last - c.spend_last + carried[i];
            assert_eq!(c.cash - last[i], books, "company {i} year {year}");
            assert!(!c.bankrupt);
            assert!(c.cash.abs() < 1_000_000_000);
            last[i] = c.cash;
            carried[i] = 0;
        }
    }
    assert!(
        g.world()
            .industries
            .iter()
            .all(|i| (1..=3).contains(&i.level))
    );
    assert!(g.world().cities[0].pop > 50_000);
}

#[test]
fn upkeep_and_interest_are_charged() {
    let mut g = Game::new(defs(), &scenario(), 1);
    g.submit(
        0,
        Command::BuildTrack {
            from: (2, 5),
            to: (10, 5),
            tier: 0,
        },
    )
    .unwrap();
    g.submit(
        0,
        Command::BuildStation {
            tile: (2, 5),
            class: 1,
        },
    )
    .unwrap();
    assert_eq!(g.upkeep_year(0), 40 * 100 + 2_500);
    g.submit(0, Command::TakeLoan { amount: 1_000_000 })
        .unwrap();
    let cash = g.world().companies[0].cash;
    for _ in 0..TICKS_PER_DAY {
        g.tick();
    }
    assert_eq!(
        cash - g.world().companies[0].cash,
        6_500 / 365 + 50_000 / 365
    );
}

#[test]
fn a_company_that_cannot_pay_fails_and_loses_its_trains() {
    let mut d = defs();
    d.locos[1].running_cost_per_day = 100_000;
    let mut g = Game::new(d, &scenario(), 5);
    route(&mut g, 0, (2, 5), (10, 5), WagonClass::Livestock);
    let mut failed = false;
    for _ in 0..200 * TICKS_PER_DAY {
        failed |= g.tick().events.contains(&Event::Bankrupt { company: 0 });
    }
    assert!(failed && g.world().companies[0].bankrupt);
    assert!(g.world().trains.is_empty());
    assert!(g.world().industries.iter().all(|i| i.stations.is_empty()));
    assert_eq!(
        g.submit(0, Command::SetTariff { bp: 9_000 }),
        Err(Reject::BadCompany)
    );
}

#[test]
fn a_cheaper_tariff_wins_more_of_a_shared_works() {
    let mut g = Game::new(defs(), &scenario(), 1);
    g.submit(
        0,
        Command::BuildStation {
            tile: (2, 4),
            class: 1,
        },
    )
    .unwrap();
    g.submit(
        1,
        Command::BuildStation {
            tile: (2, 6),
            class: 1,
        },
    )
    .unwrap();
    g.submit(1, Command::SetTariff { bp: 5_000 }).unwrap();
    assert!(g.service_score(1) > g.service_score(0));
    for _ in 0..TICKS_PER_DAY {
        g.tick();
    }
    let held = |s: usize| {
        g.world().stations[s]
            .warehouse
            .iter()
            .map(|b| b.units)
            .sum::<u32>()
    };
    assert!(held(1) > held(0), "{} {}", held(0), held(1));
}
