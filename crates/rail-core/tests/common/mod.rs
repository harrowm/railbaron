//! A small flat test world: a sheep farm, wool mill, cloth mill and town in a line, plus a colliery.
#![allow(dead_code)]

extern crate alloc;

use alloc::vec;
use rail_core::defs::*;

pub const SHEEP: u16 = 0;
pub const WOOL: u16 = 1;
pub const CLOTH: u16 = 2;
pub const COAL: u16 = 3;
pub const PASSENGERS: u16 = 4;
pub const MILK: u16 = 5;

pub fn defs() -> Definitions {
    let res = |name, category, wagon, price, city_demand, perish| ResourceDef {
        name,
        category,
        unit_mass_kg: 1_000,
        base_price: price,
        wagon,
        load_bp: 10_000,
        perish,
        intro_year: 1800,
        city_demand,
        town_min_pop: 0,
        town_share_bp: 10_000,
        regions: Regions::BOTH,
    };
    let ind = |name, inputs: &[(u16, u32)], outputs: &[(u16, u32)]| IndustryDef {
        name,
        inputs: inputs.to_vec(),
        outputs: outputs.to_vec(),
        cycle_ticks: 120,
        intro_year: 1800,
        max_level: 3,
        storage_cap: 40,
        glyph: 'i',
    };
    let station = |name, platforms, platform_wagons, rate, radius, cost| StationClassDef {
        name,
        platforms,
        platform_wagons,
        rate,
        storage_cap: 100 * u32::from(platforms),
        radius,
        cost,
        upkeep_year: cost / 20,
        intro_year: 1800,
    };
    let loco = |name, mass_kg, te_n, power_w, max_speed_mms, cost| LocoDef {
        name,
        wheels: "0-4-0",
        traction: Traction::Steam,
        regions: Regions::BOTH,
        intro_year: 1800,
        retire_year: 1960,
        mass_kg,
        axle_kg: mass_kg / 5,
        te_n,
        power_w,
        max_speed_mms,
        fuel_cap_mj: 40_000,
        cost,
        running_cost_per_day: 100,
        reliability: 100,
        max_wagons: 20,
    };
    let upgrade = |name, power_bp, fuel_bp, brakes: bool| UpgradeDef {
        name,
        intro_year: 1800,
        regions: Regions::BOTH,
        steam_only: !brakes,
        cost: 10_000,
        power_bp,
        fuel_bp,
        drag_bp: 10_000,
        roll_bp: 10_000,
        reliability_add: 0,
        brakes,
    };
    Definitions {
        resources: vec![
            res(
                "Sheep",
                Category::Raw,
                WagonClass::Livestock,
                400,
                false,
                None,
            ),
            res(
                "Wool",
                Category::Intermediate,
                WagonClass::Box,
                600,
                false,
                None,
            ),
            res(
                "Cloth",
                Category::Finished,
                WagonClass::Box,
                900,
                true,
                None,
            ),
            res(
                "Coal",
                Category::Raw,
                WagonClass::OpenHopper,
                300,
                true,
                None,
            ),
            res(
                "Passengers",
                Category::Passenger,
                WagonClass::Passenger,
                500,
                true,
                None,
            ),
            res(
                "Milk",
                Category::Finished,
                WagonClass::Refrigerated,
                700,
                true,
                Some(Perish {
                    grace_ticks: 600,
                    span_ticks: 1_000,
                    floor_bp: 2_000,
                }),
            ),
        ],
        wagons: WagonClass::ALL
            .iter()
            .map(|&class| WagonDef {
                class,
                name: "wagon",
                tare_kg: 5_000,
                capacity: 10,
                cost: 1_000,
            })
            .collect(),
        industries: vec![
            ind("Sheep farm", &[], &[(SHEEP, 4)]),
            ind("Wool mill", &[(SHEEP, 2)], &[(WOOL, 2)]),
            ind("Cloth mill", &[(WOOL, 2)], &[(CLOTH, 2)]),
            ind("Colliery", &[], &[(COAL, 4)]),
        ],
        station_classes: vec![
            station("Halt", 1, 4, 1, 1, 20_000),
            station("Depot", 2, 8, 2, 2, 50_000),
            station("Terminal", 4, 16, 4, 3, 120_000),
        ],
        tiers: vec![
            TierDef {
                name: "Iron",
                cost_per_km: 2_000,
                maint_per_km_year: 100,
                max_speed_mms: 20_000,
                max_axle_kg: 40_000,
                intro_year: 1800,
            },
            TierDef {
                name: "Steel",
                cost_per_km: 3_000,
                maint_per_km_year: 100,
                max_speed_mms: 45_000,
                max_axle_kg: 40_000,
                intro_year: 1870,
            },
        ],
        locos: vec![
            loco("Pioneer", 12_000, 8_000, 15_000, 13_000, 60_000),
            loco("Consolidation", 80_000, 120_000, 600_000, 22_000, 200_000),
        ],
        upgrades: vec![
            upgrade("Superheater", 12_000, 8_500, false),
            upgrade("Continuous brakes", 10_000, 10_000, true),
        ],
        rules: Rules {
            c_roll_n_per_t: 25,
            c_air_x100: 300,
            downhill_cap_mms: 8_000,
            downhill_grade_bp: 50,
            crawl_mms: 2_000,
            fuel_price_per_gj: 10,
            standoff_base: 60,
            standoff_tonnes_per_tick: 2,
            deadlock_ticks: 720,
            max_grade_bp: 400,
            bridge_bp: 40_000,
            tunnel_bp: 0,
            earthwork_div: 40,
            max_loan: 5_000_000,
            loan_rate_bp: 500,
            max_bridge_m: 20_000,
            signal_cost: 2_000,
            bankrupt_days: 90,
            pax_per_100k: 100,
            mail_per_100k: 0,
        },
    }
}

/// 40 x 10 tiles of 5 km. `height` gives the elevation of each tile.
pub fn scenario_with(height: impl Fn(i32, i32) -> i16) -> ScenarioDef {
    let (width, hgt) = (40, 10);
    let company = |name, is_ai| CompanyInit {
        name,
        is_ai,
        profile: 0,
        cash: 3_000_000,
        handicap: Handicap::NONE,
    };
    let industry = |kind, name, x, y| IndustryInit { kind, name, x, y };
    ScenarioDef {
        name: "testbed",
        region: Regions::ENGLAND,
        start_year: 1840,
        end_year: 1900,
        tile_m: 5_000,
        width,
        height: hgt,
        heights: (0..hgt)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .map(|(x, y)| height(x, y))
            .collect(),
        water: vec![false; (width * hgt) as usize],
        cities: vec![CityInit {
            name: "Weaverton",
            x: 26,
            y: 5,
            pop: 50_000,
        }],
        industries: vec![
            industry(0, "Hill Farm", 2, 5),
            industry(1, "Low Mill", 10, 5),
            industry(2, "High Mill", 18, 5),
            industry(3, "Black Pit", 2, 1),
        ],
        companies: vec![company("Player", false), company("Rival", true)],
        milestones: vec![Milestone {
            year: 1841,
            title: "A test headline",
        }],
    }
}

pub fn scenario() -> ScenarioDef {
    scenario_with(|_, _| 100)
}
