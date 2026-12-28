//! England (with Wales and southern Scotland), 1830 to 1960: compact, crowded and hilly.

use crate::map::{Point, Projection, Range, Town, Works};
use rail_core::defs::{CompanyInit, Handicap, Milestone, Regions, ScenarioDef};

const MAP: Projection = Projection {
    west: -600,
    north: 5_700,
    km_per_deg_lon: 67,
    tile_km: 8,
    width: 68,
    height: 99,
};

#[rustfmt::skip]
const COAST: &[Point] = &[
    (5010, -570), (5070, -410), (5050, -350), (5070, -290), (5055, -240), (5070, -130),
    (5080, -50), (5075, 30), (5110, 135), (5145, 140), (5175, 90), (5195, 150),
    (5295, 175), (5295, 30), (5345, 15), (5410, -10), (5450, -60), (5500, -140),
    (5580, -195), (5600, -230), (5610, -330), (5630, -260), (5720, -180), (5720, -590),
    (5550, -600), (5480, -510), (5490, -340), (5440, -360), (5390, -300), (5345, -310),
    (5340, -460), (5280, -470), (5290, -410), (5240, -410), (5170, -530), (5140, -360),
    (5160, -260), (5120, -300), (5110, -420), (5050, -500),
];

#[rustfmt::skip]
const RANGES: &[Range] = &[
    (5440, -220, 420, 6), (5390, -210, 340, 5), (5335, -185, 320, 4), (5450, -310, 460, 4),
    (5295, -390, 520, 5), (5200, -355, 400, 6), (5680, -450, 650, 10), (5540, -340, 400, 7),
    (5060, -390, 320, 3), (5180, -200, 180, 3),
];

#[rustfmt::skip]
const TOWNS: &[Town] = &[
    ("London", 5151, -13, 1_900), ("Birmingham", 5248, -190, 180), ("Manchester", 5348, -224, 240),
    ("Liverpool", 5341, -298, 200), ("Leeds", 5380, -155, 120), ("Sheffield", 5338, -147, 90),
    ("Newcastle", 5498, -161, 70), ("Glasgow", 5586, -425, 200), ("Edinburgh", 5595, -319, 160),
    ("Cardiff", 5148, -318, 15), ("Bristol", 5145, -259, 100),
];

#[rustfmt::skip]
const WORKS: &[Works] = &[
    ("Colliery", "Wigan Pits", 5355, -263), ("Colliery", "Barnsley Main", 5355, -148),
    ("Colliery", "Durham Pits", 5478, -158), ("Colliery", "Rhondda", 5165, -345),
    ("Colliery", "Cannock", 5269, -201), ("Colliery", "Lanark Pits", 5567, -378),
    ("Sheep farm", "Dales Flocks", 5420, -200), ("Sheep farm", "Cotswold Flocks", 5185, -190),
    ("Wool works", "Bradford Wool", 5379, -175), ("Cloth mill", "Halifax Mills", 5372, -186),
    ("Cotton port", "Liverpool Docks", 5345, -300), ("Cotton mill", "Oldham Mills", 5354, -212),
    ("Iron mine", "Cleveland Ironstone", 5455, -110), ("Iron mine", "Furness Ore", 5415, -320),
    ("Steelworks", "Sheffield Works", 5342, -140), ("Steelworks", "Middlesbrough Works", 5457, -123),
    ("Engineering works", "Birmingham Foundry", 5249, -200),
    ("Forest", "Forest of Dean", 5180, -255), ("Forest", "Kielder", 5523, -258),
    ("Sawmill", "Gloucester Sawmill", 5187, -224), ("Furniture works", "Wycombe Chairs", 5163, -75),
    ("Grain farm", "Fenland Wheat", 5260, 0), ("Grain farm", "Wiltshire Downs", 5125, -185),
    ("Flour mill", "Hull Mills", 5374, -34), ("Bakery", "London Bakeries", 5155, -5),
    ("Dairy", "Cheshire Dairy", 5315, -250), ("Brewery", "Burton Breweries", 5281, -164),
    ("Clay pit", "Cornish Clay", 5042, -480), ("Pottery", "Stoke Potteries", 5300, -218),
    ("Oil wells", "Lothian Shale", 5590, -355), ("Refinery", "Grangemouth", 5601, -372),
];

pub(crate) fn scenario() -> ScenarioDef {
    let company = |name, is_ai, profile| CompanyInit {
        name,
        is_ai,
        profile,
        cash: 30_000_000,
        handicap: Handicap::NONE,
    };
    let milestone = |year, title| Milestone { year, title };
    let mut sc = ScenarioDef {
        name: "england",
        region: Regions::ENGLAND,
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
            company("Your Railway", false, 0),
            company("Stephenson & Co", true, 1),
            company("Hudson's Union", true, 2),
        ],
        milestones: vec![
            milestone(
                1831,
                "The Liverpool and Manchester is carrying all before it",
            ),
            milestone(1845, "Railway Mania: every town wants a line"),
            milestone(1846, "Parliament settles on the standard gauge"),
            milestone(1870, "Steel rails and block signalling arrive"),
            milestone(1889, "Continuous brakes become law for passenger trains"),
            milestone(1923, "The Grouping: the Big Four are formed"),
            milestone(1939, "War: the railways carry all"),
            milestone(1948, "The railways are nationalised"),
            milestone(1955, "The Modernisation Plan sounds the end of steam"),
        ],
    };
    MAP.lay_out(&mut sc, &[COAST], RANGES, |_| 0, TOWNS, WORKS);
    sc
}
