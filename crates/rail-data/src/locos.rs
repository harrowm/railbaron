//! Motive power of both countries. Masses, pull, power, speeds, dates and prices are rounded
//! approximations from general railway knowledge *(verify)*: see V1 and V2.

use Traction::{Diesel, Steam};
use rail_core::defs::{LocoDef, Regions, Traction};

/// name, wheels, traction, first year, last year, tonnes, axle tonnes, kN, kW, m/s, fuel GJ, price, per day,
/// reliability, most wagons
type Row = (
    &'static str,
    &'static str,
    Traction,
    u16,
    u16,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    u8,
);

#[rustfmt::skip]
const ENGLAND: &[Row] = &[
    ("Rocket type", "0-2-2", Steam, 1829, 1842, 8, 3, 4, 18, 13, 3, 60_000, 150, 80, 4),
    ("Samson type", "0-6-0", Steam, 1831, 1855, 16, 5, 14, 55, 9, 5, 100_000, 220, 82, 8),
    ("Jenny Lind", "2-2-2", Steam, 1847, 1870, 34, 10, 24, 220, 27, 10, 160_000, 350, 86, 8),
    ("DX goods", "0-6-0", Steam, 1855, 1895, 45, 12, 60, 300, 17, 15, 220_000, 450, 90, 18),
    ("Victorian express", "2-4-0", Steam, 1866, 1900, 55, 14, 55, 450, 30, 20, 280_000, 550, 90, 14),
    ("T9 express", "4-4-0", Steam, 1899, 1950, 80, 17, 80, 700, 36, 35, 400_000, 700, 92, 16),
    ("28xx heavy goods", "2-8-0", Steam, 1903, 1960, 115, 18, 155, 850, 20, 50, 550_000, 900, 94, 50),
    ("A3 Pacific", "4-6-2", Steam, 1928, 1960, 160, 22, 145, 1_300, 42, 70, 850_000, 1_200, 92, 24),
    ("A4 streamliner", "4-6-2", Steam, 1935, 1960, 170, 22, 158, 1_600, 50, 75, 1_000_000, 1_400, 91, 24),
    ("WD Austerity", "2-8-0", Steam, 1943, 1960, 128, 16, 150, 900, 20, 55, 450_000, 900, 88, 50),
    ("Britannia", "4-6-2", Steam, 1951, 1960, 150, 20, 143, 1_500, 42, 70, 900_000, 1_100, 94, 30),
    ("Diesel shunter", "0-6-0", Diesel, 1953, 1960, 50, 17, 155, 260, 7, 40, 500_000, 500, 96, 40),
    ("Type 4 diesel", "1Co-Co1", Diesel, 1958, 1960, 135, 19, 230, 1_450, 40, 120, 1_600_000, 1_200, 90, 40),
];

#[rustfmt::skip]
const USA: &[Row] = &[
    ("John Bull type", "0-4-0", Steam, 1830, 1848, 11, 5, 8, 25, 11, 4, 80_000, 170, 78, 5),
    ("American", "4-4-0", Steam, 1840, 1900, 42, 13, 42, 320, 27, 30, 220_000, 400, 88, 14),
    ("Mogul", "2-6-0", Steam, 1860, 1905, 58, 15, 80, 420, 20, 45, 280_000, 500, 89, 24),
    ("Consolidation", "2-8-0", Steam, 1866, 1930, 85, 16, 130, 650, 18, 60, 380_000, 650, 91, 40),
    ("Pacific", "4-6-2", Steam, 1902, 1955, 200, 27, 180, 1_500, 40, 100, 800_000, 1_100, 92, 30),
    ("Mikado", "2-8-2", Steam, 1911, 1955, 230, 27, 260, 1_900, 28, 130, 850_000, 1_300, 93, 60),
    ("Hudson", "4-6-4", Steam, 1927, 1955, 290, 29, 195, 2_800, 48, 160, 1_300_000, 1_700, 93, 32),
    ("Cab Forward", "4-8-8-2", Steam, 1928, 1958, 460, 30, 550, 3_600, 27, 250, 2_000_000, 2_800, 90, 90),
    ("Big Boy", "4-8-8-4", Steam, 1941, 1959, 540, 31, 600, 4_500, 36, 300, 2_600_000, 3_200, 91, 110),
    ("FT road diesel", "B-B", Diesel, 1939, 1954, 105, 27, 260, 1_000, 40, 150, 1_400_000, 900, 94, 40),
    ("E8 passenger diesel", "A1A-A1A", Diesel, 1949, 1960, 145, 27, 250, 1_700, 50, 180, 1_900_000, 1_200, 95, 24),
    ("F7 road diesel", "B-B", Diesel, 1949, 1960, 115, 26, 290, 1_120, 45, 170, 1_500_000, 900, 96, 70),
];

pub(crate) fn all() -> Vec<LocoDef> {
    let lists = [(ENGLAND, Regions::ENGLAND), (USA, Regions::USA)];
    lists
        .iter()
        .flat_map(|&(rows, regions)| rows.iter().map(move |r| (r, regions)))
        .map(
            |(
                &(
                    name,
                    wheels,
                    traction,
                    intro,
                    retire,
                    t,
                    axle,
                    kn,
                    kw,
                    ms,
                    gj,
                    cost,
                    day,
                    rel,
                    max,
                ),
                regions,
            )| {
                LocoDef {
                    name,
                    wheels,
                    traction,
                    regions,
                    intro_year: intro,
                    retire_year: retire,
                    mass_kg: t * 1_000,
                    axle_kg: axle * 1_000,
                    te_n: kn * 1_000,
                    power_w: kw * 1_000,
                    max_speed_mms: ms * 1_000,
                    fuel_cap_mj: gj * 1_000,
                    cost,
                    running_cost_per_day: day,
                    reliability: rel,
                    max_wagons: max,
                }
            },
        )
        .collect()
}
