//! Headless runner: every company computer-run, with a balance report and the final state hash.
//! It can also replay a save and check that it reaches the same state.

mod analysis;

use rail_ai::{Director, Profile};
use rail_core::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use rail_core::replay::SaveGame;
use rail_core::world::{Event, Game};
use std::process::ExitCode;

const USAGE: &str = "usage: railbaron-cli [--scenario england|usa] [--years N | --ticks N] \
[--level NAME] [--seed N] [--every YEARS] [--routes] [--seeds N] [--save FILE] [--replay FILE [--analyse OUT]]";

struct Options {
    scenario: String,
    ticks: u64,
    seed: u64,
    every: u64,
    routes: bool,
    level: String,
    seeds: u64,
    replay: Option<String>,
    analyse: Option<String>,
    save: Option<String>,
}

fn options() -> Option<Options> {
    let mut o = Options {
        scenario: "england".into(),
        ticks: 10 * TICKS_PER_YEAR,
        seed: 1,
        every: 10,
        routes: false,
        level: "rising".into(),
        seeds: 0,
        replay: None,
        analyse: None,
        save: None,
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
            "--level" => o.level = args.next()?,
            "--seeds" => o.seeds = args.next()?.parse().ok()?,
            "--replay" => o.replay = Some(args.next()?),
            "--analyse" => o.analyse = Some(args.next()?),
            "--save" => o.save = Some(args.next()?),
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
        let g = if let Some(out) = &o.analyse {
            let (g, lines) = analysis::analyse(defs, &sc, &save)?;
            std::fs::write(out, lines).map_err(|e| format!("{out}: {e}"))?;
            g
        } else {
            Game::replay(defs, &sc, &save).map_err(|e| format!("replay refused: {e:?}"))?
        };
        println!("state hash {:016x}", g.state_hash());
        return Ok(());
    }
    let key = format!("{}@{}", o.scenario, o.level);
    if o.seeds > 0 {
        return balance(o, &key);
    }
    let mut g = rail_data::new_game(&key, o.seed).ok_or("unknown scenario or level")?;
    let mut director = Director::new(&g, true);
    let mut delivered = 0u64;
    let mut meets = 0u64;
    let mut next_report = (o.every * TICKS_PER_YEAR).min(o.ticks);
    while g.world().tick < o.ticks {
        let events = director.step(&mut g, next_report).events;
        let tick = g.world().tick;
        for e in events {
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
        if tick == next_report {
            report(&g, delivered, o.routes);
            next_report = (next_report + o.every * TICKS_PER_YEAR).min(o.ticks);
        }
    }
    let sidings = g.world().segments.iter().filter(|s| s.siding).count();
    println!("head-on meets {meets}, sidings {sidings}");
    println!("state hash {:016x}", g.state_hash());
    if let Some(path) = &o.save {
        std::fs::write(path, g.save(&key).to_text()).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}

/// How one seed turned out.
struct Outcome {
    seed: u64,
    worth: i64,
    rivals: i64,
    takings: i64,
    trains: usize,
    bust: bool,
}

fn outcome(key: &str, ticks: u64, seed: u64) -> Option<Outcome> {
    let mut g = rail_data::new_game(key, seed)?;
    let mut director = Director::new(&g, true);
    // Seeds take turns at the three temperaments, so that no one style of play decides it.
    if let (Some(me), Ok(style)) = (director.ais.first_mut(), u8::try_from(seed % 3)) {
        me.profile = Profile::by_index(style);
    }
    while g.world().tick < ticks {
        director.step(&mut g, ticks);
    }
    let w = g.world();
    let others: Vec<i64> = (1u32..)
        .zip(w.companies.iter().skip(1))
        .map(|(id, _)| g.net_worth(id) / 100)
        .collect();
    let me = w.companies.first()?;
    Some(Outcome {
        seed,
        worth: g.net_worth(0) / 100,
        rivals: others.iter().sum::<i64>() / i64::try_from(others.len().max(1)).unwrap_or(1),
        takings: me.income_last / 100,
        trains: w.trains.values().filter(|t| t.owner == 0).count(),
        bust: me.bankrupt,
    })
}

/// The balance test: a computer stands in for the player over many seeds, and the table shows
/// how the player's seat fares on these terms compared with the rivals.
fn balance(o: &Options, key: &str) -> Result<(), String> {
    let seeds: Vec<u64> = (o.seed..o.seed.saturating_add(o.seeds)).collect();
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let mut results = Vec::new();
    for batch in seeds.chunks(threads) {
        std::thread::scope(|scope| {
            let running: Vec<_> = batch
                .iter()
                .map(|&seed| scope.spawn(move || outcome(key, o.ticks, seed)))
                .collect();
            results.extend(running.into_iter().filter_map(|t| t.join().ok().flatten()));
        });
    }
    if results.len() != seeds.len() {
        return Err("unknown scenario or level".into());
    }
    println!("{key}, {} years", o.ticks / TICKS_PER_YEAR);
    println!("seed  player-worth  rival-worth  takings-last-year  trains");
    for r in &results {
        println!(
            "{:>4}  {:>12}  {:>11}  {:>17}  {:>6}{}",
            r.seed,
            r.worth,
            r.rivals,
            r.takings,
            r.trains,
            if r.bust { "  BANKRUPT" } else { "" }
        );
    }
    let n = results.len();
    let mean = |f: fn(&Outcome) -> i64| {
        results.iter().map(f).sum::<i64>() / i64::try_from(n.max(1)).unwrap_or(1)
    };
    println!(
        "mean: player {} rivals {}; bankrupt {}/{n}, ahead of rivals {}/{n}",
        mean(|r| r.worth),
        mean(|r| r.rivals),
        results.iter().filter(|r| r.bust).count(),
        results
            .iter()
            .filter(|r| !r.bust && r.worth > r.rivals)
            .count(),
    );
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
