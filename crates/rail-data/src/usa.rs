//! The United States, 1830 to 1960: vast, mostly cheap to cross, with mountains in the way.

use crate::map::{Point, Projection, Range, Town, Works};
use rail_core::defs::{CompanyInit, Handicap, Milestone, Regions, ScenarioDef};

const MAP: Projection = Projection {
    west: -12_500,
    north: 4_900,
    km_per_deg_lon: 87,
    tile_km: 50,
    width: 103,
    height: 54,
};

#[rustfmt::skip]
const COAST: &[Point] = &[
    (4900, -12470), (4900, -9500), (4800, -8900), (4650, -8450), (4500, -8300), (4300, -8250),
    (4200, -8300), (4290, -7900), (4400, -7600), (4500, -7450), (4700, -6900), (4470, -6700),
    (4200, -7000), (4050, -7380), (3900, -7490), (3700, -7600), (3520, -7550), (3200, -8100),
    (2510, -8040), (2700, -8250), (3000, -8400), (3000, -9000), (2950, -9400), (2600, -9720),
    (2950, -10100), (3170, -10650), (3130, -11100), (3250, -11470), (3250, -11720),
    (3450, -12050), (3780, -12260), (4200, -12440),
];

#[rustfmt::skip]
const RANGES: &[Range] = &[
    (3550, -8250, 800, 5), (3800, -8000, 700, 5), (4050, -7850, 450, 4), (4350, -7450, 500, 4),
    (4600, -11300, 1_200, 9), (4000, -10650, 1_500, 9), (3600, -10600, 1_100, 8),
    (3900, -12000, 1_300, 6), (4500, -12150, 1_100, 5),
];

/// The plains climb steadily to the Rockies; the basin beyond stands high.
fn lie_of_the_land(lon: i32) -> i32 {
    let west_of_river = (-9_600 - lon).max(0);
    let inland_from_pacific = (lon + 12_300).max(0);
    (west_of_river * 3 / 2)
        .min(1_400)
        .min(inland_from_pacific * 3)
}

#[rustfmt::skip]
const TOWNS: &[Town] = &[
    ("New York", 4071, -7401, 240), ("Boston", 4236, -7106, 90), ("Philadelphia", 3995, -7517, 160),
    ("Baltimore", 3929, -7661, 80), ("Pittsburgh", 4044, -7999, 30), ("Cincinnati", 3910, -8451, 40),
    ("Chicago", 4188, -8763, 30), ("St Louis", 3863, -9020, 30), ("New Orleans", 2995, -9007, 50),
    ("Kansas City", 3910, -9458, 10), ("Omaha", 4126, -9593, 8), ("Denver", 3974, -10499, 8),
    ("San Francisco", 3777, -12242, 20),
];

#[rustfmt::skip]
const WORKS: &[Works] = &[
    ("Colliery", "Anthracite Fields", 4100, -7600), ("Colliery", "West Virginia Coal", 3830, -8130),
    ("Colliery", "Illinois Coal", 3800, -8900), ("Colliery", "Colorado Coal", 3750, -10450),
    ("Sheep farm", "Vermont Flocks", 4400, -7280), ("Sheep farm", "Ohio Flocks", 4020, -8200),
    ("Wool works", "Lowell Wool", 4264, -7131), ("Cloth mill", "Paterson Looms", 4092, -7417),
    ("Plantation", "Mississippi Cotton", 3330, -9090), ("Plantation", "Georgia Cotton", 3250, -8370),
    ("Cotton mill", "Carolina Mills", 3520, -8100),
    ("Iron mine", "Lake Superior Ore", 4650, -8750), ("Iron mine", "Marietta Ore", 3950, -8150),
    ("Steelworks", "Pittsburgh Works", 4040, -7980), ("Engineering works", "Cleveland Works", 4150, -8170),
    ("Forest", "Michigan Pines", 4450, -8470), ("Forest", "Oregon Firs", 4400, -12300),
    ("Sawmill", "Saginaw Mills", 4342, -8395), ("Furniture works", "Grand Rapids", 4296, -8567),
    ("Grain farm", "Kansas Wheat", 3850, -9800), ("Grain farm", "Iowa Fields", 4200, -9350),
    ("Flour mill", "St Louis Mills", 3870, -9050), ("Bakery", "Chicago Bakeries", 4180, -8770),
    ("Cattle ranch", "Texas Longhorns", 3300, -9800), ("Cattle ranch", "Nebraska Range", 4120, -10100),
    ("Meat packers", "Union Stock Yards", 4182, -8765),
    ("Gold mine", "Sierra Diggings", 3900, -12090), ("Mint", "San Francisco Mint", 3780, -12240),
    ("Oil wells", "Titusville", 4163, -7967), ("Refinery", "Ohio Refinery", 4120, -8150),
];

pub(crate) fn scenario() -> ScenarioDef {
    let company = |name, is_ai, profile| CompanyInit {
        name,
        is_ai,
        profile,
        cash: 40_000_000,
        handicap: Handicap::NONE,
    };
    let milestone = |year, title| Milestone { year, title };
    let mut sc = ScenarioDef {
        name: "usa",
        region: Regions::USA,
        start_year: 1830,
        end_year: 1960,
        tile_m: 0,
        width: 0,
        height: 0,
        heights: Vec::new(),
        water: Vec::new(),
        cities: Vec::new(),
        industries: Vec::new(),
        companies: vec![
            company("Your Railroad", false, 0),
            company("Vanderbilt Lines", true, 1),
            company("Hill & Huntington", true, 2),
        ],
        milestones: vec![
            milestone(1831, "The Baltimore and Ohio is open for business"),
            milestone(1861, "Civil War: the army wants every wagon"),
            milestone(1862, "The Pacific Railway Act is signed"),
            milestone(
                1869,
                "The golden spike joins the coasts; the air brake appears",
            ),
            milestone(1883, "Standard time zones are adopted"),
            milestone(1920, "The age of super-power steam"),
            milestone(1941, "War traffic floods the lines"),
            milestone(1946, "Diesels sweep the old order aside"),
        ],
    };
    MAP.lay_out(&mut sc, &[COAST], RANGES, lie_of_the_land, TOWNS, WORKS);
    sc
}
