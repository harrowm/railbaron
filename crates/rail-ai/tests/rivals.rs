//! M7: the computer companies build, earn, survive and ease their own congestion.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

#[path = "../../rail-core/tests/common/mod.rs"]
mod common;

use rail_ai::{Ai, Director, Profile};
use rail_core::defs::WagonClass;
use rail_core::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use rail_core::world::{Command, Event, Game, LoadMode, Order};

fn play(name: &str, years: u64) -> (Game, usize) {
    let mut g = rail_data::new_game(name, 11).unwrap();
    let mut director = Director::new(&g, true);
    let mut deliveries = 0;
    for _ in 0..years * TICKS_PER_YEAR {
        let events = director.tick(&mut g).events;
        deliveries += events
            .iter()
            .filter(|e| matches!(e, Event::Delivered { .. }))
            .count();
    }
    (g, deliveries)
}

#[test]
fn rivals_build_networks_and_make_money_in_both_countries() {
    for name in rail_data::SCENARIOS {
        let (g, deliveries) = play(name, 8);
        let w = g.world();
        assert!(deliveries > 100, "{name}: {deliveries}");
        assert!(w.trains.len() >= 3, "{name}: {} trains", w.trains.len());
        assert!(
            w.companies.iter().all(|c| !c.bankrupt),
            "{name}: {:?}",
            w.companies
        );
        // A year's spending includes building, so it may exceed takings while a company expands.
        assert!(
            w.companies.iter().all(|c| c.income_last > 0),
            "{name}: {:?}",
            w.companies
        );
    }
}

#[test]
fn only_the_computer_companies_are_directed_and_runs_repeat() {
    let g = rail_data::new_game("england", 3).unwrap();
    assert_eq!(Director::new(&g, false).ais.len(), 2);
    assert_eq!(
        play("england", 1).0.state_hash(),
        play("england", 1).0.state_hash()
    );
}

#[test]
fn repeated_meets_get_a_siding() {
    let mut g = Game::new(common::defs(), &common::scenario(), 1);
    g.submit(
        0,
        Command::BuildTrack {
            from: (2, 5),
            to: (26, 5),
            tier: 0,
        },
    )
    .unwrap();
    for x in [2, 26] {
        g.submit(
            0,
            Command::BuildStation {
                tile: (x, 5),
                class: 1,
            },
        )
        .unwrap();
    }
    for (train, stops) in [(1, [0, 1]), (2, [1, 0])] {
        let wagons = vec![WagonClass::Box; 2];
        g.submit(
            0,
            Command::BuyTrain {
                station: stops[0],
                loco: 1,
                wagons,
            },
        )
        .unwrap();
        let orders = stops
            .map(|station| Order {
                station,
                mode: LoadMode::IfAvailable,
            })
            .to_vec();
        g.submit(0, Command::SetOrders { train, orders }).unwrap();
    }
    let mut ai = Ai::new(
        0,
        Profile {
            siding_after: 1,
            reserve: 0,
            ..Profile::by_index(0)
        },
    );
    // A siding cannot be laid while a train is on the stretch, so keep looking.
    for tick in 0..20 * TICKS_PER_DAY {
        g.tick();
        if tick % 37 == 0 {
            ai.think(&mut g);
        }
    }
    assert!(g.world().segments.iter().any(|s| s.siding));
}

/// The balance guard: the same computer sitting in the player's seat does better on the easiest
/// terms than on the hardest, in both countries.
#[test]
fn the_easiest_level_pays_better_than_the_hardest() {
    for place in rail_data::SCENARIOS {
        let worth = |level: &str| {
            let mut g = rail_data::new_game(&format!("{place}@{level}"), 1).unwrap();
            let mut director = rail_ai::Director::new(&g, true);
            for _ in 0..3 * rail_core::num::TICKS_PER_YEAR {
                director.tick(&mut g);
            }
            g.net_worth(0)
        };
        let (easy, hard) = (worth("level"), worth("summit"));
        assert!(easy > hard, "{place}: {easy} against {hard}");
    }
}

/// A player who builds nothing is left behind: within ten years, on every level and in both
/// countries, no more than one rival is still worth less than the money the player started with.
#[test]
fn an_idle_player_is_beaten_on_every_level() {
    for place in rail_data::SCENARIOS {
        for level in ["level", "rising", "steep", "summit"] {
            let mut g = rail_data::new_game(&format!("{place}@{level}"), 1).unwrap();
            let mut director = Director::new(&g, false);
            let end = 10 * TICKS_PER_YEAR;
            while g.world().tick < end {
                director.step(&mut g, end);
            }
            let idle = g.net_worth(0);
            let behind: Vec<(&str, i64)> = (0u32..)
                .zip(&g.world().companies)
                .skip(1)
                .map(|(id, c)| (c.name, g.net_worth(id)))
                .filter(|&(_, worth)| worth <= idle)
                .collect();
            assert!(
                behind.len() <= 1,
                "{place} {level}: the idle player, worth {idle}, is ahead of {behind:?}"
            );
        }
    }
}
