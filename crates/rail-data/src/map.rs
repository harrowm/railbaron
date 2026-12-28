//! Turning latitude and longitude into tiles, with a rough coastline and hill ranges (V4, V6).
//! Angles are in hundredths of a degree, west negative.

use rail_core::defs::{CityInit, IndustryInit, ScenarioDef};

/// A flat projection of a country onto the tile grid.
pub(crate) struct Projection {
    pub west: i32,
    pub north: i32,
    /// Kilometres per degree of longitude at mid latitude.
    pub km_per_deg_lon: i32,
    pub tile_km: i32,
    pub width: i32,
    pub height: i32,
}

/// latitude, longitude
pub(crate) type Point = (i32, i32);
/// latitude, longitude, height in metres, radius in tiles
pub(crate) type Range = (i32, i32, i32, i32);
/// name, latitude, longitude, population in thousands
pub(crate) type Town = (&'static str, i32, i32, i64);
/// kind, name, latitude, longitude
pub(crate) type Works = (&'static str, &'static str, i32, i32);

impl Projection {
    pub(crate) fn tile(&self, (lat, lon): Point) -> (i32, i32) {
        let x = (lon - self.west) * self.km_per_deg_lon / (100 * self.tile_km);
        let y = (self.north - lat) * 111 / (100 * self.tile_km);
        (x.clamp(0, self.width - 1), y.clamp(0, self.height - 1))
    }

    /// Fills in terrain, towns and works. `base` gives the lie of the land under the ranges.
    pub(crate) fn lay_out(
        &self,
        sc: &mut ScenarioDef,
        coast: &[&[Point]],
        ranges: &[Range],
        base: impl Fn(i32) -> i32,
        towns: &[Town],
        works: &[Works],
    ) {
        sc.width = self.width;
        sc.height = self.height;
        sc.tile_m = i64::from(self.tile_km) * 1_000;
        let shores: Vec<Vec<(i32, i32)>> = coast
            .iter()
            .map(|ring| ring.iter().map(|&p| self.tile(p)).collect())
            .collect();
        sc.heights.clear();
        sc.water.clear();
        for y in 0..self.height {
            for x in 0..self.width {
                let land = shores.iter().any(|ring| inside(ring, x, y));
                sc.water.push(!land);
                let hill = ranges
                    .iter()
                    .map(|&(lat, lon, h, r)| {
                        let (cx, cy) = self.tile((lat, lon));
                        let d2 = i64::from((x - cx).pow(2) + (y - cy).pow(2));
                        let d = rail_core::num::isqrt(d2 * 100) as i32;
                        h * (r * 10 - d).max(0) / (r * 10)
                    })
                    .max()
                    .unwrap_or(0);
                let west_edge = self.west + x * 100 * self.tile_km / self.km_per_deg_lon;
                let height = if land { base(west_edge) + hill } else { 0 };
                sc.heights.push(i16::try_from(height).unwrap_or(i16::MAX));
            }
        }
        for &(name, lat, lon, thousands) in towns {
            let (x, y) = self.tile((lat, lon));
            self.dry(sc, x, y);
            sc.cities.push(CityInit {
                name,
                x,
                y,
                pop: thousands * 1_000,
            });
        }
        for &(kind, name, lat, lon) in works {
            let (x, y) = self.tile((lat, lon));
            self.dry(sc, x, y);
            sc.industries.push(IndustryInit {
                kind: crate::catalogue::industry_id(kind),
                name,
                x,
                y,
            });
        }
    }

    /// Towns and works stand on dry land, whatever the rough coastline says.
    fn dry(&self, sc: &mut ScenarioDef, x: i32, y: i32) {
        if let Some(w) = usize::try_from(y * self.width + x)
            .ok()
            .and_then(|i| sc.water.get_mut(i))
        {
            *w = false;
        }
    }
}

/// Even-odd test of a tile against a ring of tile coordinates.
fn inside(ring: &[(i32, i32)], x: i32, y: i32) -> bool {
    let mut odd = false;
    let mut prev = ring.last().copied().unwrap_or((0, 0));
    for &(ax, ay) in ring {
        let (bx, by) = prev;
        if (ay > y) != (by > y) {
            // x < ax + (bx - ax) * (y - ay) / (by - ay), kept in integers.
            let lhs = i64::from(x - ax) * i64::from(by - ay);
            let rhs = i64::from(bx - ax) * i64::from(y - ay);
            if (by > ay && lhs < rhs) || (by < ay && lhs > rhs) {
                odd = !odd;
            }
        }
        prev = (ax, ay);
    }
    odd
}
