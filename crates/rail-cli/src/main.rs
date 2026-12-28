//! Headless runner: every company computer-run, with a balance report and the final state hash.
//! It can also replay a save and check that it reaches the same state.

use rail_ai::Director;
use rail_core::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use rail_core::replay::SaveGame;
use rail_core::world::{Event, Game};
use std::process::ExitCode;

const USAGE: &str = "usage: railbaron-cli [--scenario england|usa] [--years N | --ticks N] \
[--seed N] [--every YEARS] [--routes] [--replay FILE]";

struct Options {
    scenario: String,
    ticks: u64,
    seed: u64,
    every: u64,
    routes: bool,
    replay: Option<String>,
}

fn options() -> Option<Options> {
    let mut o = Options {
        scenario: "england".into(),
        ticks: 10 * TICKS_PER_YEAR,
        seed: 1,
        every: 10,
        routes: false,
        replay: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--scenario" => o.scenario = args.next()?,
            "--ticks" => o.ticks = args.next()?.parse().ok()?,
            "--years" => {
                o.ticks = args
                    .next()?
                    .parse::<u64>()
                    .ok()?
                    .checked_mul(TICKS_PER_YEAR)?
            }
            "--seed" => o.seed = args.next()?.parse().ok()?,
            "--every" => o.every = args.next()?.parse::<u64>().ok()?.max(1),
            "--routes" => o.routes = true,
            "--replay" => o.replay = Some(args.next()?),
            _ => return None,
        }
    }
    Some(o)
}

fn report(g: &Game, delivered: u64, routes: bool) {
    let w = g.world();
    println!("-- {} --  delivered {delivered} units", g.year());
    for (id, c) in (0u32..).zip(&w.companies) {
        let trains = w.trains.values().filter(|t| t.owner == id).count();
        let stations = w.stations.iter().filter(|s| s.owner == id).count();
        println!(
            "  {:<20} cash {:>12} debt {:>11} took {:>11} spent {:>11} trains {trains:>3} \
             stations {stations:>3}{}",
            c.name,
            c.cash / 100,
            c.loan / 100,
            c.income_last / 100,
            c.spend_last / 100,
            if c.bankrupt { "  BANKRUPT" } else { "" }
        );
    }
    if !routes {
        return;
    }
    for (id, t) in &w.trains {
        let stops: Vec<&str> = t
            .orders
            .iter()
            .filter_map(|o| w.stations.get(o.station as usize).map(|s| s.name.as_str()))
            .collect();
        let engine = g
            .defs()
            .locos
            .get(usize::from(t.loco))
            .map_or("?", |l| l.name);
        println!(
            "  train {id:>3} co {} {engine:<18} x{:<2} earned {:>10} {:?} {}",
            t.owner,
            t.wagons.len(),
            t.earned / 100,
            t.state,
            stops.join(" - ")
        );
    }
}

fn run(o: &Options) -> Result<(), String> {
    if let Some(path) = &o.replay {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let save = SaveGame::from_text(&text).map_err(|e| format!("{path}: {e:?}"))?;
        let sc = rail_data::scenario(&save.scenario).ok_or("unknown scenario in save")?;
        let defs = rail_data::definitions_for(&sc);
        let g = Game::replay(defs, &sc, &save).map_err(|e| format!("replay refused: {e:?}"))?;
        println!("state hash {:016x}", g.state_hash());
        return Ok(());
    }
    let mut g = rail_data::new_game(&o.scenario, o.seed).ok_or("unknown scenario")?;
    let mut director = Director::new(&g, true);
    let mut delivered = 0u64;
    let mut meets = 0u64;
    for tick in 1..=o.ticks {
        for e in director.tick(&mut g).events {
            match e {
                Event::Delivered { units, .. } => delivered += u64::from(units),
                Event::StandoffStarted { .. } => meets += 1,
                Event::Bankrupt { company } => {
                    println!(
                        "company {company} failed in {} on day {}",
                        g.year(),
                        tick / TICKS_PER_DAY % 365
                    );
                }
                _ => {}
            }
        }
        if tick % (o.every * TICKS_PER_YEAR) == 0 || tick == o.ticks {
            report(&g, delivered, o.routes);
        }
    }
    let sidings = g.world().segments.iter().filter(|s| s.siding).count();
    println!("head-on meets {meets}, sidings {sidings}");
    println!("state hash {:016x}", g.state_hash());
    Ok(())
}

fn main() -> ExitCode {
    let Some(o) = options() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(&o) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
