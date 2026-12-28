//! M3: building, blocks, signals, meets, sidings, deadlock and pathfinding.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

mod common;

use common::{defs, scenario, scenario_with};
use rail_core::defs::{ScenarioDef, WagonClass};
use rail_core::num::TICKS_PER_DAY;
use rail_core::world::{Command, Event, Game, LoadMode, Order, Reject, TrainState};

fn track(from: (i32, i32), to: (i32, i32)) -> Command {
    Command::BuildTrack { from, to, tier: 0 }
}

fn game(sc: &ScenarioDef) -> Game {
    Game::new(defs(), sc, 1)
}

/// Stations at both ends of a single line, x = 2 and x = 26.
fn line() -> Game {
    let mut g = game(&scenario());
    g.submit(0, track((2, 5), (26, 5))).unwrap();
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
    g
}

fn add_train(g: &mut Game, home: u32, stops: &[u32], wagons: usize) -> u32 {
    let id = g.world().next_train;
    let wagons = vec![WagonClass::Box; wagons];
    g.submit(
        0,
        Command::BuyTrain {
            station: home,
            loco: 1,
            wagons,
        },
    )
    .unwrap();
    let orders = stops
        .iter()
        .map(|&station| Order {
            station,
            mode: LoadMode::IfAvailable,
        })
        .collect();
    g.submit(0, Command::SetOrders { train: id, orders })
        .unwrap();
    id
}

/// Runs for some days; returns (arrivals per train id, meets as (priority, shunted)).
fn run(g: &mut Game, days: u64) -> (Vec<u32>, Vec<(u32, u32)>) {
    let mut arrivals = vec![0; 16];
    let mut meets = Vec::new();
    for _ in 0..days * TICKS_PER_DAY {
        for e in g.tick().events {
            match e {
                Event::Arrived { train, .. } => arrivals[train as usize] += 1,
                Event::StandoffStarted {
                    priority, shunted, ..
                } => {
                    meets.push((priority, shunted));
                }
                _ => {}
            }
        }
    }
    (arrivals, meets)
}

#[test]
fn opposing_trains_on_single_track_meet_and_the_heavier_goes_first() {
    let mut g = line();
    let light = add_train(&mut g, 0, &[0, 1], 1);
    let heavy = add_train(&mut g, 1, &[1, 0], 8);
    let (arrivals, meets) = run(&mut g, 5);
    assert!(!meets.is_empty());
    assert_eq!(meets[0], (heavy, light));
    assert!(
        arrivals[light as usize] > 3 && arrivals[heavy as usize] > 3,
        "{arrivals:?}"
    );
    assert!(!g.world().congestion.is_empty());
}

#[test]
fn a_signalled_passing_siding_removes_the_penalty() {
    let mut plain = line();
    let mut looped = line();
    looped
        .submit(0, Command::BuildSiding { segment: 0 })
        .unwrap();
    for g in [&mut plain, &mut looped] {
        add_train(g, 0, &[0, 1], 2);
        add_train(g, 1, &[1, 0], 2);
    }
    let (a, plain_meets) = run(&mut plain, 10);
    let (b, looped_meets) = run(&mut looped, 10);
    assert!(!plain_meets.is_empty());
    assert_eq!(looped_meets, []);
    assert!(a[1] > 0 && b[1] > 100 && b[2] > 100, "{a:?} {b:?}");
}

#[test]
fn a_crowded_junction_never_locks_up() {
    for seed in 0..6 {
        let mut g = game(&scenario());
        for (from, to) in [((2, 5), (14, 5)), ((14, 5), (26, 5)), ((14, 5), (14, 1))] {
            g.submit(0, track(from, to)).unwrap();
        }
        for tile in [(2, 5), (26, 5), (14, 1)] {
            g.submit(0, Command::BuildStation { tile, class: 0 })
                .unwrap();
        }
        if seed % 2 == 0 {
            let junction = g.world().node_by_tile[&(14, 5)];
            g.submit(0, Command::PlaceSignal { node: junction })
                .unwrap();
        }
        if seed % 3 == 0 {
            g.submit(0, Command::BuildSiding { segment: 0 }).unwrap();
        }
        let ids = [
            add_train(&mut g, 0, &[0, 1], 1 + seed % 3),
            add_train(&mut g, 1, &[1, 2], 2),
            add_train(&mut g, 2, &[2, 0], 1 + seed % 2),
        ];
        run(&mut g, 10);
        let (arrivals, _) = run(&mut g, 10);
        for id in ids {
            assert!(
                arrivals[id as usize] > 2,
                "seed {seed} train {id}: {arrivals:?}"
            );
        }
    }
}

#[test]
fn a_full_station_holds_the_next_train_outside() {
    let mut g = line();
    g.submit(0, track((2, 5), (2, 1))).unwrap();
    g.submit(
        0,
        Command::BuildStation {
            tile: (2, 1),
            class: 0,
        },
    )
    .unwrap();
    // Both want to stand a long while at a one-platform halt.
    for home in [2, 0] {
        let id = add_train(&mut g, home, &[2, 0], 1);
        let stop = |station| Order {
            station,
            mode: LoadMode::WaitTicks(5_000),
        };
        g.submit(
            0,
            Command::SetOrders {
                train: id,
                orders: vec![stop(2), stop(0)],
            },
        )
        .unwrap();
    }
    let mut waited = false;
    for _ in 0..TICKS_PER_DAY {
        g.tick();
        waited |= g
            .snapshot()
            .trains
            .iter()
            .any(|t| t.state == TrainState::WaitingPlatform);
    }
    assert!(waited);
}

#[test]
fn building_is_priced_by_length_water_and_hills() {
    let mut sc = scenario_with(|x, _| if x >= 30 { 150 } else { 0 });
    sc.water[5 * 40 + 8] = true;
    let g = game(&sc);
    let flat = g.estimate_track((2, 2), (6, 2), 0).unwrap();
    assert_eq!((flat.len_m, flat.cost, flat.grade_bp), (20_000, 40_000, 0));
    assert!(
        g.estimate_track((6, 5), (10, 5), 0).unwrap().cost >= flat.cost * 2,
        "bridge"
    );
    let climb = g.estimate_track((28, 2), (32, 2), 0).unwrap();
    assert!(climb.cost > flat.cost && climb.grade_bp == 75, "{climb:?}");
    assert_eq!(
        g.estimate_track((8, 5), (10, 5), 0).err(),
        Some(Reject::Water)
    );
    assert_eq!(
        g.estimate_track((2, 2), (2, 2), 0).err(),
        Some(Reject::SameTile)
    );
    assert_eq!(
        g.estimate_track((2, 2), (99, 2), 0).err(),
        Some(Reject::OutOfBounds)
    );
    assert_eq!(
        g.estimate_track((2, 2), (6, 2), 1).err(),
        Some(Reject::NotAvailable),
        "steel"
    );
    let cliff = game(&scenario_with(|x, _| if x >= 30 { 900 } else { 0 }));
    assert_eq!(
        cliff.estimate_track((28, 2), (32, 2), 0).err(),
        Some(Reject::TooSteep)
    );
}

#[test]
fn signals_divide_blocks_and_rivals_stay_apart() {
    let mut g = game(&scenario());
    g.submit(0, track((2, 5), (10, 5))).unwrap();
    g.submit(0, track((10, 5), (18, 5))).unwrap();
    assert_eq!(
        g.submit(0, track((10, 5), (2, 5))),
        Err(Reject::AlreadyBuilt)
    );
    assert_eq!(g.world().segments[0].block, g.world().segments[1].block);
    let mid = g.world().node_by_tile[&(10, 5)];
    assert_eq!(
        g.submit(1, Command::PlaceSignal { node: mid }),
        Err(Reject::NotOwner)
    );
    g.submit(0, Command::PlaceSignal { node: mid }).unwrap();
    assert_ne!(g.world().segments[0].block, g.world().segments[1].block);
    assert_eq!(
        g.submit(0, Command::PlaceSignal { node: mid }),
        Err(Reject::TileTaken)
    );
    g.submit(1, track((18, 5), (26, 5))).unwrap();
    assert_ne!(g.world().segments[1].block, g.world().segments[2].block);
    let end = g.world().node_by_tile[&(26, 5)];
    assert!(
        g.find_path(0, g.world().node_by_tile[&(2, 5)], end)
            .is_none(),
        "not our line"
    );
    assert_eq!(
        g.submit(1, Command::BuildSiding { segment: 0 }),
        Err(Reject::NotOwner)
    );
}

#[test]
fn a_route_is_planned_around_hills_and_along_existing_track() {
    let ridge = |x: i32, y: i32| if x == 10 && y != 0 { 900 } else { 0 };
    let g = game(&scenario_with(ridge));
    let route = g.plan_route((2, 5), (18, 5)).unwrap();
    assert_eq!((route[0], route[route.len() - 1]), ((2, 5), (18, 5)));
    assert!(route.iter().any(|p| p.1 == 0), "through the gap: {route:?}");
    assert!(
        route
            .windows(2)
            .all(|w| g.estimate_track(w[0], w[1], 0).is_ok()),
        "{route:?}"
    );
    assert!(g.plan_route((2, 5), (2, 5)).is_none());
}

#[test]
fn trains_and_orders_are_checked() {
    let mut g = line();
    let buy = |station, loco, n| Command::BuyTrain {
        station,
        loco,
        wagons: vec![WagonClass::Box; n],
    };
    assert_eq!(g.submit(1, buy(0, 0, 1)), Err(Reject::NotOwner));
    assert_eq!(g.submit(0, buy(9, 0, 1)), Err(Reject::NoSuchThing));
    assert_eq!(g.submit(0, buy(0, 9, 1)), Err(Reject::NotAvailable));
    assert_eq!(g.submit(0, buy(0, 0, 0)), Err(Reject::BadConsist));
    assert_eq!(g.submit(0, buy(0, 0, 99)), Err(Reject::BadConsist));
    let cash = g.world().companies[0].cash;
    g.submit(0, buy(0, 0, 2)).unwrap();
    assert_eq!(g.world().companies[0].cash, cash - 62_000);
    g.submit(
        0,
        Command::BuildStation {
            tile: (30, 1),
            class: 0,
        },
    )
    .unwrap();
    let stop = |station| Order {
        station,
        mode: LoadMode::IfAvailable,
    };
    let order = |orders| Command::SetOrders { train: 1, orders };
    assert_eq!(g.submit(0, order(vec![stop(0)])), Err(Reject::BadOrders));
    assert_eq!(
        g.submit(0, order(vec![stop(0), stop(2)])),
        Err(Reject::BadOrders),
        "no track"
    );
    assert_eq!(
        g.submit(1, order(vec![stop(0), stop(1)])),
        Err(Reject::NotOwner)
    );
    g.submit(0, order(vec![stop(0), stop(1)])).unwrap();
    for _ in 0..200 {
        g.tick();
    }
    g.submit(0, Command::SellTrain { train: 1 }).unwrap();
    assert!(g.world().trains.is_empty());
    assert!(g.world().block_count.iter().all(|&n| n == 0));
    assert!(g.world().on_seg.iter().all(Vec::is_empty));
}

#[test]
fn rail_can_be_relaid_and_pulled_up_and_stations_closed() {
    let mut sc = scenario();
    sc.start_year = 1880;
    let mut g = game(&sc);
    g.submit(0, track((2, 5), (26, 5))).unwrap();
    for x in [2, 26] {
        let build = Command::BuildStation {
            tile: (x, 5),
            class: 1,
        };
        g.submit(0, build).unwrap();
    }
    assert_eq!(g.standard_tier(), 1);
    let relay = |segment, tier| Command::RelayTrack { segment, tier };
    assert_eq!(g.submit(0, relay(0, 0)), Err(Reject::AlreadyDone));
    assert_eq!(g.submit(0, relay(0, 9)), Err(Reject::NotAvailable));
    assert_eq!(g.submit(0, relay(9, 1)), Err(Reject::NoSuchThing));
    assert_eq!(g.submit(1, relay(0, 1)), Err(Reject::NotOwner));
    g.submit(0, relay(0, 1)).unwrap();
    assert_eq!(g.world().segments[0].tier, 1);

    let id = add_train(&mut g, 0, &[0, 1], 2);
    let rip = Command::RemoveTrack { segment: 0 };
    let raze = |station| Command::RemoveStation { station };
    assert_eq!(g.submit(0, raze(1)), Err(Reject::Busy));
    assert_eq!(g.submit(0, rip.clone()), Err(Reject::Busy));
    g.submit(0, Command::SellTrain { train: id }).unwrap();
    let cash = g.world().companies[0].cash;
    g.submit(0, rip.clone()).unwrap();
    g.submit(0, raze(1)).unwrap();
    assert!(g.world().companies[0].cash > cash);
    assert_eq!(g.submit(0, rip), Err(Reject::NoSuchThing));
    assert_eq!(g.submit(0, raze(1)), Err(Reject::NoSuchThing));
    assert_eq!(g.submit(1, raze(0)), Err(Reject::NotOwner));
    assert_eq!(g.station_at_tile((26, 5)), None);

    // The pulled-up line can be laid again, and the whole history replays.
    g.submit(0, track((2, 5), (26, 5))).unwrap();
    let save = g.save("test");
    let text = save.to_text();
    let loaded = rail_core::replay::SaveGame::from_text(&text).unwrap();
    let again = Game::replay(defs(), &sc, &loaded).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
}

#[test]
fn an_engine_too_heavy_for_the_rail_is_refused_until_it_is_relaid() {
    let mut d = defs();
    d.tiers[0].max_axle_kg = 10_000;
    let mut sc = scenario();
    sc.start_year = 1880;
    let mut g = Game::new(d, &sc, 1);
    g.submit(0, track((2, 5), (26, 5))).unwrap();
    for x in [2, 26] {
        let build = Command::BuildStation {
            tile: (x, 5),
            class: 1,
        };
        g.submit(0, build).unwrap();
    }
    let buy = Command::BuyTrain {
        station: 0,
        loco: 1,
        wagons: vec![WagonClass::Box],
    };
    g.submit(0, buy).unwrap();
    let orders = [0, 1].map(|station| Order {
        station,
        mode: LoadMode::IfAvailable,
    });
    let set = Command::SetOrders {
        train: 1,
        orders: orders.to_vec(),
    };
    assert_eq!(g.submit(0, set.clone()), Err(Reject::TooHeavy));
    let relay = Command::RelayTrack {
        segment: 0,
        tier: 1,
    };
    g.submit(0, relay).unwrap();
    g.submit(0, set).unwrap();
}

/// Two stations and `n` trains shuttling between them for a while.
fn shuttle(g: &mut Game, n: usize) -> (Vec<u32>, Vec<(u32, u32)>) {
    for _ in 0..n {
        add_train(g, 0, &[0, 1], 2);
        run(g, 1);
    }
    run(g, 20)
}

#[test]
fn double_track_ends_head_on_meets() {
    let mut g = line();
    g.submit(0, Command::DoubleTrack { segment: 0 }).unwrap();
    assert_eq!(g.twin(0), Some(1));
    assert_ne!(g.world().segments[0].block, g.world().segments[1].block);
    assert_eq!(
        g.submit(0, Command::DoubleTrack { segment: 0 }),
        Err(Reject::AlreadyBuilt)
    );
    assert_eq!(
        g.submit(0, Command::BuildSiding { segment: 0 }),
        Err(Reject::AlreadyBuilt)
    );
    let (arrivals, meets) = shuttle(&mut g, 3);
    assert_eq!(meets, []);
    assert!(arrivals.len() > 6);
}

#[test]
fn a_one_way_line_cannot_be_worked_both_ways() {
    let mut g = line();
    let end = g.world().segments[0].b;
    let one = |toward| Command::SetDirection { segment: 0, toward };
    assert_eq!(g.submit(0, one(Some(999))), Err(Reject::NoSuchThing));
    g.submit(0, one(Some(end))).unwrap();
    let start = g.world().segments[0].a;
    assert!(g.find_path(0, start, end).is_some());
    assert!(g.find_path(0, end, start).is_none());
    let save = g.save("test").to_text();
    let loaded = rail_core::replay::SaveGame::from_text(&save).unwrap();
    let again = Game::replay(defs(), &scenario(), &loaded).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
    g.submit(0, one(None)).unwrap();
    assert!(g.find_path(0, end, start).is_some());
}

#[test]
fn a_following_train_never_overtakes_on_the_line() {
    let mut g = line();
    let first = add_train(&mut g, 0, &[0, 1], 6);
    for _ in 0..200 {
        g.tick();
    }
    let second = add_train(&mut g, 0, &[0, 1], 1);
    let (mut before, mut together) = (None, 0);
    for _ in 0..600 {
        g.tick();
        let at = |id| match g.world().trains[&id].loc {
            rail_core::world::Loc::OnSegment {
                seg,
                forward: true,
                depart,
                arrive,
            } => {
                let now = g.world().tick;
                let done = now.saturating_sub(depart) * 1_000_000 / (arrive - depart).max(1);
                Some((seg, done))
            }
            _ => None,
        };
        let now = match (at(first), at(second)) {
            (Some(a), Some(b)) if a.0 == b.0 => Some(a.1 > b.1),
            _ => None,
        };
        if let (Some(was), Some(is)) = (before, now) {
            together += 1;
            assert_eq!(was, is, "one train passed through the other");
        }
        before = now;
    }
    assert!(together > 0);
}

#[test]
fn hills_are_tunnelled_when_the_rules_allow_and_the_ends_are_level() {
    // A wall of hill between two low places.
    let sc = scenario_with(|x, _| if (10..14).contains(&x) { 600 } else { 0 });
    let g = Game::new(defs(), &sc, 1);
    assert_eq!(
        g.estimate_track((2, 5), (26, 5), 0).map(|e| e.tunnel),
        Err(Reject::TooSteep)
    );
    let mut d = defs();
    d.rules.tunnel_bp = 50_000;
    let g = Game::new(d, &sc, 1);
    let bored = g.estimate_track((2, 5), (26, 5), 0).unwrap();
    assert!(bored.tunnel);
    let flat = g.estimate_track((2, 5), (9, 5), 0).unwrap();
    assert!(bored.cost > flat.cost * 8);
}
