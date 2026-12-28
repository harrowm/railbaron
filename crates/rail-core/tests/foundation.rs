//! M1: clock, command gate, save and replay.

mod common;

use rail_core::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use rail_core::replay::{LoadError, LogEntry, SaveGame};
use rail_core::world::{Command, Event, Game, LoadMode, Order, Reject};

fn game() -> Game {
    Game::new(common::defs(), &common::scenario(), 1)
}

#[test]
fn test_definitions_are_consistent() {
    assert!(common::defs().validate().is_empty());
}

#[test]
fn the_calendar_advances_and_headlines_appear() {
    let mut g = game();
    let mut events = Vec::new();
    for _ in 0..TICKS_PER_YEAR {
        events.extend(g.tick().events);
    }
    assert_eq!((g.year(), g.day_of_year()), (1841, 0));
    assert!(events.contains(&Event::NewYear { year: 1841 }));
    assert!(events.contains(&Event::Milestone {
        year: 1841,
        title: "A test headline"
    }));
    for _ in 0..TICKS_PER_DAY {
        g.tick();
    }
    assert_eq!(g.snapshot().day, 1);
}

#[test]
fn refused_commands_change_nothing_and_are_reported() {
    let mut g = game();
    let before = g.state_hash();
    assert_eq!(
        g.submit(0, Command::TakeLoan { amount: -1 }),
        Err(Reject::BadAmount)
    );
    assert_eq!(
        g.submit(0, Command::TakeLoan { amount: i64::MAX }),
        Err(Reject::BadAmount)
    );
    assert_eq!(
        g.submit(0, Command::RepayLoan { amount: 1 }),
        Err(Reject::BadAmount)
    );
    assert_eq!(
        g.submit(0, Command::SetTariff { bp: 1 }),
        Err(Reject::BadAmount)
    );
    assert_eq!(
        g.submit(9, Command::SetTariff { bp: 10_000 }),
        Err(Reject::BadCompany)
    );
    assert_eq!(g.state_hash(), before);
    assert!(g.log().is_empty());
    assert_eq!(g.tick().events.len(), 5);
}

#[test]
fn loans_move_cash_and_debt_together() {
    let mut g = game();
    g.submit(0, Command::TakeLoan { amount: 1_000 }).unwrap();
    g.submit(0, Command::RepayLoan { amount: 400 }).unwrap();
    g.submit(0, Command::SetTariff { bp: 9_000 }).unwrap();
    let c = &g.world().companies[0];
    assert_eq!((c.cash, c.loan, c.tariff_bp), (3_000_600, 600, 9_000));
}

#[test]
fn a_saved_game_replays_to_the_same_state() {
    let mut g = game();
    g.submit(0, Command::TakeLoan { amount: 5_000 }).unwrap();
    for _ in 0..2_000 {
        g.tick();
    }
    g.submit(1, Command::SetTariff { bp: 8_000 }).unwrap();
    for _ in 0..50 {
        g.tick();
    }
    let save = SaveGame::from_text(&g.save("testbed").to_text()).unwrap();
    let r = Game::replay(common::defs(), &common::scenario(), &save).unwrap();
    assert_eq!(r.state_hash(), g.state_hash());
    assert_eq!(r.log(), g.log());
}

#[test]
fn every_command_survives_the_text_format() {
    let orders = vec![
        Order {
            station: 1,
            mode: LoadMode::IfAvailable,
        },
        Order {
            station: 2,
            mode: LoadMode::WaitFull,
        },
        Order {
            station: 3,
            mode: LoadMode::WaitTicks(9),
        },
    ];
    let cmds = [
        Command::BuildTrack {
            from: (1, 2),
            to: (-3, 4),
            tier: 1,
        },
        Command::PlaceSignal { node: 3 },
        Command::BuildSiding { segment: 4 },
        Command::BuildStation {
            tile: (5, 6),
            class: 2,
        },
        Command::UpgradeStation {
            station: 1,
            class: 2,
        },
        Command::BuyTrain {
            station: 0,
            loco: 1,
            wagons: rail_core::defs::WagonClass::ALL.to_vec(),
        },
        Command::SetOrders { train: 7, orders },
        Command::UpgradeTrain {
            train: 7,
            upgrade: 1,
        },
        Command::SellTrain { train: 7 },
        Command::TakeLoan { amount: 10 },
        Command::RepayLoan { amount: 10 },
        Command::SetTariff { bp: 10_000 },
    ];
    let save = SaveGame {
        scenario: "testbed".into(),
        seed: 3,
        tick: 100,
        log: cmds
            .into_iter()
            .map(|cmd| LogEntry {
                tick: 1,
                company: 0,
                cmd,
            })
            .collect(),
    };
    assert_eq!(SaveGame::from_text(&save.to_text()), Ok(save));
}

#[test]
fn damaged_saves_are_refused_without_panicking() {
    assert_eq!(SaveGame::from_text(""), Err(LoadError::Version));
    assert_eq!(
        SaveGame::from_text("railbaron-save 99\n"),
        Err(LoadError::Version)
    );
    assert_eq!(
        SaveGame::from_text("railbaron-save 1\nx\n"),
        Err(LoadError::Line(2))
    );
    for bad in [
        "1 0 nonsense",
        "1 0 track 1",
        "1 0 sell 1 2",
        "1 0 buy 0 0 99",
        "x",
    ] {
        let text = format!("railbaron-save 1\ns 1 1\n{bad}\n");
        assert_eq!(SaveGame::from_text(&text), Err(LoadError::Line(3)), "{bad}");
    }
}

#[test]
fn inconsistent_definitions_are_each_reported() {
    let mut d = common::defs();
    d.industries[0].outputs = vec![(99, 0)];
    d.industries[1].outputs.clear();
    d.industries[2].cycle_ticks = 0;
    d.wagons.swap(0, 1);
    d.wagons.pop();
    d.locos[0].retire_year = 1700;
    d.locos[1].mass_kg = 0;
    d.tiers.clear();
    let errs = d.validate();
    assert_eq!(errs.len(), 10, "{errs:?}");
}

#[test]
fn a_new_world_reflects_its_scenario() {
    let g = Game::new(common::defs(), &common::scenario_with(|x, _| x as i16), 1);
    let t = &g.world().terrain;
    assert_eq!(
        (t.height(3, 0), t.height(-1, 0), t.is_water(99, 99)),
        (3, 0, false)
    );
    assert_eq!(g.world().industries.len(), 4);
    assert_eq!(g.world().industries[1].input.len(), 1);
    assert_eq!(g.end_year(), 1900);
    assert!(g.region().overlaps(g.defs().resources[0].regions));
    let s = g.snapshot();
    assert_eq!((s.tick, s.year, s.trains.len()), (0, 1840, 0));
}
