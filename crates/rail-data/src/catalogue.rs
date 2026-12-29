//! Commodities, wagons, industries, station sizes, track grades, upgrades and rules (plan 3).
//! Money is in pence (England) or cents (USA).

use crate::locos;
use rail_core::defs::{
    Category, Definitions, IndustryDef, Perish, Regions, ResourceDef, Rules, StationClassDef,
    TierDef, UpgradeDef, WagonClass, WagonDef,
};

use Category::{Finished, Intermediate, Mail, Passenger, Raw};
use WagonClass::{Box, Flat, Livestock, MailVan, OpenHopper, Refrigerated, Tank};

const E: Regions = Regions::ENGLAND;
const U: Regions = Regions::USA;
const B: Regions = Regions::BOTH;

/// name, category, pence per tonne per 100 km, wagon, first year, sold to towns, scenarios
type Res = (&'static str, Category, i64, WagonClass, u16, bool, Regions);

#[rustfmt::skip]
const RESOURCES: &[Res] = &[
    ("Passengers", Passenger, 170, WagonClass::Passenger, 1825, true, B),
    ("Mail", Mail, 500, MailVan, 1830, true, B),
    ("Coal", Raw, 160, OpenHopper, 1825, true, B),
    ("Sheep", Raw, 260, Livestock, 1825, false, B),
    ("Wool", Intermediate, 340, Box, 1825, false, B),
    ("Cloth", Finished, 650, Box, 1825, true, B),
    ("Cotton", Raw, 320, Box, 1825, false, B),
    ("Iron ore", Raw, 180, OpenHopper, 1825, false, B),
    ("Steel", Intermediate, 380, Flat, 1825, false, B),
    ("Machinery", Finished, 750, Flat, 1825, true, B),
    ("Timber", Raw, 180, Flat, 1825, false, B),
    ("Lumber", Intermediate, 280, Flat, 1825, false, B),
    ("Furniture", Finished, 650, Box, 1825, true, B),
    ("Grain", Raw, 200, OpenHopper, 1825, false, B),
    ("Flour", Intermediate, 300, Box, 1825, false, B),
    ("Bread", Finished, 520, Box, 1825, true, B),
    ("Milk", Finished, 450, Refrigerated, 1845, true, E),
    ("Beer", Finished, 480, Box, 1825, true, E),
    ("Clay", Raw, 170, OpenHopper, 1825, false, E),
    ("Pottery", Finished, 600, Box, 1825, true, E),
    ("Cattle", Raw, 260, Livestock, 1825, false, U),
    ("Meat", Finished, 600, Refrigerated, 1875, true, U),
    ("Gold ore", Raw, 400, OpenHopper, 1849, false, U),
    ("Bullion", Finished, 1_400, Box, 1849, true, U),
    ("Oil", Raw, 320, Tank, 1860, false, B),
    ("Fuel", Finished, 580, Tank, 1870, true, B),
];

/// What a town wants of a good: the least people it must have, and how hearty the appetite is in
/// hundredths of a per cent of that for passengers. Small towns live on the plain things; finer
/// goods, and the materials of its own workshops, wait for a bigger town.
fn town_want(name: &str) -> Option<(i64, i64)> {
    Some(match name {
        "Passengers" | "Coal" | "Bread" | "Cloth" | "Mail" | "Beer" => (0, 10_000),
        "Milk" | "Meat" | "Fuel" => (20_000, 10_000),
        "Pottery" | "Lumber" | "Flour" => (30_000, 8_000),
        "Furniture" => (40_000, 8_000),
        "Wool" => (80_000, 3_000),
        "Machinery" => (80_000, 6_000),
        "Bullion" => (150_000, 2_000),
        _ => return None,
    })
}

fn resource_id(name: &str) -> u16 {
    // A misspelt name yields an id that `Definitions::validate` rejects.
    (0u16..)
        .zip(RESOURCES)
        .find(|(_, r)| r.0 == name)
        .map_or(u16::MAX, |(i, _)| i)
}

/// name, inputs, output, map letter, first year, scenarios
type Ind = (
    &'static str,
    &'static [&'static str],
    &'static str,
    char,
    u16,
    Regions,
);

#[rustfmt::skip]
const INDUSTRIES: &[Ind] = &[
    ("Colliery", &[], "Coal", 'C', 1825, B),
    ("Sheep farm", &[], "Sheep", 'S', 1825, B),
    ("Wool works", &["Sheep"], "Wool", 'W', 1825, B),
    ("Cloth mill", &["Wool"], "Cloth", 'L', 1825, B),
    ("Cotton port", &[], "Cotton", 'P', 1825, E),
    ("Plantation", &[], "Cotton", 'P', 1825, U),
    ("Cotton mill", &["Cotton"], "Cloth", 'M', 1825, B),
    ("Iron mine", &[], "Iron ore", 'I', 1825, B),
    ("Steelworks", &["Iron ore", "Coal"], "Steel", 'T', 1825, B),
    ("Engineering works", &["Steel"], "Machinery", 'E', 1825, B),
    ("Forest", &[], "Timber", 'F', 1825, B),
    ("Sawmill", &["Timber"], "Lumber", 'A', 1825, B),
    ("Furniture works", &["Lumber"], "Furniture", 'U', 1825, B),
    ("Grain farm", &[], "Grain", 'G', 1825, B),
    ("Flour mill", &["Grain"], "Flour", 'R', 1825, B),
    ("Bakery", &["Flour"], "Bread", 'B', 1825, B),
    ("Dairy", &[], "Milk", 'D', 1845, E),
    ("Brewery", &["Grain"], "Beer", 'H', 1825, E),
    ("Clay pit", &[], "Clay", 'Y', 1825, E),
    ("Pottery", &["Clay", "Coal"], "Pottery", 'Q', 1825, E),
    ("Cattle ranch", &[], "Cattle", 'K', 1825, U),
    ("Meat packers", &["Cattle"], "Meat", 'J', 1875, U),
    ("Gold mine", &[], "Gold ore", 'N', 1849, U),
    ("Mint", &["Gold ore"], "Bullion", 'V', 1849, U),
    ("Oil wells", &[], "Oil", 'O', 1860, B),
    ("Refinery", &["Oil"], "Fuel", 'X', 1870, B),
];

/// Index of an industry kind by name.
pub(crate) fn industry_id(name: &str) -> u16 {
    (0u16..)
        .zip(INDUSTRIES)
        .find(|(_, i)| i.0 == name)
        .map_or(u16::MAX, |(i, _)| i)
}

fn resources(usa: bool) -> Vec<ResourceDef> {
    RESOURCES
        .iter()
        .map(
            |&(name, category, base_price, wagon, intro_year, city_demand, regions)| {
                let perish = match name {
                    "Milk" => Some(Perish {
                        grace_ticks: 480,
                        span_ticks: 960,
                        floor_bp: 2_000,
                    }),
                    "Meat" => Some(Perish {
                        grace_ticks: 2_880,
                        span_ticks: 4_320,
                        floor_bp: 3_000,
                    }),
                    _ => None,
                };
                let load_bp = match wagon {
                    OpenHopper | WagonClass::Passenger => 15_000,
                    Flat | Livestock => 7_000,
                    _ => 10_000,
                };
                ResourceDef {
                    name,
                    category,
                    unit_mass_kg: if category == Passenger { 700 } else { 1_000 },
                    // Long American hauls would otherwise pay far too well.
                    base_price: if usa { base_price * 3 / 5 } else { base_price },
                    wagon,
                    load_bp,
                    perish,
                    intro_year,
                    city_demand: city_demand || town_want(name).is_some(),
                    town_min_pop: town_want(name).map_or(0, |w| w.0),
                    town_share_bp: town_want(name).map_or(10_000, |w| w.1),
                    regions,
                }
            },
        )
        .collect()
}

fn industries() -> Vec<IndustryDef> {
    INDUSTRIES
        .iter()
        .map(
            |&(name, inputs, output, glyph, intro_year, _)| IndustryDef {
                name,
                inputs: inputs
                    .iter()
                    .map(|r| (resource_id(r), 12 / inputs.len() as u32))
                    .collect(),
                outputs: vec![(resource_id(output), 12)],
                cycle_ticks: 360,
                intro_year,
                max_level: 4,
                storage_cap: 120,
                glyph,
            },
        )
        .collect()
}

fn wagons() -> Vec<WagonDef> {
    let wagon = |class, name, tare_kg, capacity, cost| WagonDef {
        class,
        name,
        tare_kg,
        capacity,
        cost,
    };
    vec![
        wagon(OpenHopper, "Open wagon", 3_500, 10, 6_000),
        wagon(Flat, "Flat wagon", 3_000, 10, 6_000),
        wagon(Box, "Van", 4_000, 10, 8_000),
        wagon(Livestock, "Cattle wagon", 4_000, 10, 8_000),
        wagon(Tank, "Tank wagon", 5_000, 10, 12_000),
        wagon(Refrigerated, "Cold van", 6_000, 10, 14_000),
        wagon(WagonClass::Passenger, "Coach", 6_000, 10, 15_000),
        wagon(MailVan, "Mail van", 5_000, 10, 12_000),
    ]
}

fn station_classes() -> Vec<StationClassDef> {
    let class = |name, platforms, platform_wagons, rate, storage_cap, radius, cost, intro_year| {
        StationClassDef {
            name,
            platforms,
            platform_wagons,
            rate,
            storage_cap,
            radius,
            cost,
            upkeep_year: cost / 20,
            intro_year,
        }
    };
    vec![
        class("Halt", 1, 6, 1, 200, 1, 200_000, 1825),
        class("Depot", 2, 12, 2, 400, 1, 600_000, 1825),
        class("Terminal", 4, 30, 4, 900, 2, 1_800_000, 1840),
        class("Hub", 8, 60, 8, 2_000, 3, 4_000_000, 1870),
    ]
}

fn upgrades() -> Vec<UpgradeDef> {
    // name, first year, steam only, price, power, fuel, drag, rolling, reliability, brakes
    #[rustfmt::skip]
    let list = [
        ("Continuous brakes", 1870, false, 30_000, 10_000, 10_000, 10_000, 10_000, 0, true),
        ("Improved boiler", 1860, true, 40_000, 10_800, 9_600, 10_000, 10_000, 6, false),
        ("Superheater", 1906, true, 80_000, 12_000, 8_500, 10_000, 10_000, 0, false),
        ("Mechanical stoker", 1915, true, 90_000, 11_500, 10_500, 10_000, 10_000, 0, false),
        ("Roller bearings", 1925, false, 60_000, 10_000, 10_000, 10_000, 7_500, 3, false),
        ("Streamlining", 1934, false, 100_000, 10_000, 10_000, 6_500, 10_000, 0, false),
    ];
    list.iter()
        .map(
            |&(
                name,
                intro_year,
                steam_only,
                cost,
                power_bp,
                fuel_bp,
                drag_bp,
                roll_bp,
                rel,
                brakes,
            )| {
                UpgradeDef {
                    name,
                    intro_year,
                    regions: B,
                    steam_only,
                    cost,
                    power_bp,
                    fuel_bp,
                    drag_bp,
                    roll_bp,
                    reliability_add: rel,
                    brakes,
                }
            },
        )
        .collect()
}

/// Everything a scenario in one region is played with.
#[must_use]
pub fn definitions(region: Regions) -> Definitions {
    // American mileage is cheap and long; British is dear and short.
    let usa = region == U;
    let per_km = |england: i64| if usa { england / 2 } else { england };
    let tier = |name, cost, maint, max_speed_mms, axle_t: i64, intro_year| TierDef {
        name,
        cost_per_km: per_km(cost),
        maint_per_km_year: per_km(maint),
        max_speed_mms,
        max_axle_kg: axle_t * 1_000,
        intro_year,
    };
    Definitions {
        resources: resources(usa),
        wagons: wagons(),
        industries: industries(),
        station_classes: station_classes(),
        tiers: vec![
            tier("Wooden rail", 45_000, 3_000, 7_000, 6, 1825),
            tier("Iron rail", 90_000, 2_000, 22_000, 18, 1825),
            tier("Steel rail", 130_000, 2_000, 50_000, 40, 1870),
        ],
        locos: locos::all(),
        upgrades: upgrades(),
        rules: Rules {
            c_roll_n_per_t: 25,
            c_air_x100: 300,
            downhill_cap_mms: 9_000,
            downhill_grade_bp: 60,
            crawl_mms: 2_000,
            fuel_price_per_gj: 400,
            standoff_base: 60,
            standoff_tonnes_per_tick: 3,
            deadlock_ticks: 720,
            max_grade_bp: if usa { 250 } else { 220 },
            bridge_bp: 40_000,
            tunnel_bp: 60_000,
            earthwork_div: 25,
            max_loan: 60_000_000,
            loan_rate_bp: 500,
            max_bridge_m: if usa { 100_000 } else { 16_000 },
            signal_cost: 30_000,
            bankrupt_days: 180,
            pax_per_100k: 28,
            mail_per_100k: 5,
        },
    }
}
