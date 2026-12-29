//! Which part of the map is on screen, and what lies under the mouse. Positions are in map tiles,
//! a tile being a square of the surveyed country; screen positions are in points.

use rail_core::world::{Game, NOBODY};

/// Least and most points to a tile.
pub const ZOOM_RANGE: (f32, f32) = (4.0, 80.0);

/// Something on the map that can be pointed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// A town, by its place in the list.
    City(usize),
    /// A works, mine or farm, by its place in the list.
    Industry(usize),
    /// A station, by number.
    Station(u32),
    /// A train, by number.
    Train(u32),
}

/// The part of the map being looked at.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// The tile position at the middle of the screen.
    pub centre: (f32, f32),
    /// Points to a tile.
    pub zoom: f32,
}

impl View {
    /// Looking at `centre`.
    #[must_use]
    pub const fn new(centre: (f32, f32), zoom: f32) -> Self {
        Self { centre, zoom }
    }

    /// Where a tile position falls, on a screen whose middle is `mid`.
    #[must_use]
    pub fn to_screen(&self, mid: (f32, f32), at: (f32, f32)) -> (f32, f32) {
        (
            mid.0 + (at.0 - self.centre.0) * self.zoom,
            mid.1 + (at.1 - self.centre.1) * self.zoom,
        )
    }

    /// The tile position under a point of the screen.
    #[must_use]
    pub fn to_map(&self, mid: (f32, f32), at: (f32, f32)) -> (f32, f32) {
        (
            self.centre.0 + (at.0 - mid.0) / self.zoom,
            self.centre.1 + (at.1 - mid.1) / self.zoom,
        )
    }

    /// Drags the map by so many points.
    pub fn pan(&mut self, by: (f32, f32)) {
        self.centre.0 -= by.0 / self.zoom;
        self.centre.1 -= by.1 / self.zoom;
    }

    /// Enlarges or shrinks about the point `about`, which keeps its place on the screen.
    pub fn zoom_by(&mut self, mid: (f32, f32), about: (f32, f32), factor: f32) {
        let held = self.to_map(mid, about);
        self.zoom = (self.zoom * factor).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        let moved = self.to_map(mid, about);
        self.centre.0 += held.0 - moved.0;
        self.centre.1 += held.1 - moved.1;
    }

    /// Keeps the middle of the screen over the country.
    pub fn keep_on(&mut self, width: i32, height: i32) {
        #[allow(clippy::cast_precision_loss)]
        let (w, h) = (width as f32, height as f32);
        self.centre.0 = self.centre.0.clamp(0.0, w);
        self.centre.1 = self.centre.1.clamp(0.0, h);
    }
}

/// The middle of a tile, as a map position.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn middle_of(tx: i32, ty: i32) -> (f32, f32) {
    (tx as f32 + 0.5, ty as f32 + 0.5)
}

/// A position in metres as a map position.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn from_metres(game: &Game, x_m: i64, y_m: i64) -> (f32, f32) {
    let tile = game.world().terrain.tile_m.max(1) as f32;
    (x_m as f32 / tile, y_m as f32 / tile)
}

/// What is nearest to a map position, if anything is within `reach` tiles. Trains are on top of
/// stations, and stations on top of the towns and works they serve.
#[must_use]
pub fn thing_at(game: &Game, at: (f32, f32), reach: f32) -> Option<Thing> {
    let w = game.world();
    let far = |p: (f32, f32)| (p.0 - at.0).hypot(p.1 - at.1);
    let trains = game
        .snapshot()
        .trains
        .into_iter()
        .map(|t| (far(from_metres(game, t.x_m, t.y_m)), 0, Thing::Train(t.id)));
    let stations = (0u32..)
        .zip(&w.stations)
        .filter(|(_, s)| s.owner != NOBODY)
        .map(|(id, s)| (far(middle_of(s.tx, s.ty)), 1, Thing::Station(id)));
    let cities = w
        .cities
        .iter()
        .enumerate()
        .map(|(i, c)| (far(middle_of(c.tx, c.ty)), 2, Thing::City(i)));
    let industries = w
        .industries
        .iter()
        .enumerate()
        .map(|(i, n)| (far(middle_of(n.tx, n.ty)), 3, Thing::Industry(i)));
    trains
        .chain(stations)
        .chain(cities)
        .chain(industries)
        .filter(|c| c.0 <= reach)
        // Things closer together than a fifth of a tile count as in the same spot.
        .min_by(|a, b| {
            let band = |d: f32| (d * 5.0).floor();
            band(a.0)
                .total_cmp(&band(b.0))
                .then(a.1.cmp(&b.1))
                .then(a.0.total_cmp(&b.0))
        })
        .map(|c| c.2)
}

/// The name shown for a thing.
#[must_use]
pub fn name_of(game: &Game, thing: Thing) -> String {
    let w = game.world();
    match thing {
        Thing::City(i) => w.cities.get(i).map(|c| c.name.to_string()),
        Thing::Industry(i) => w.industries.get(i).map(|n| n.name.to_string()),
        Thing::Station(id) => w.stations.get(id as usize).map(|s| s.name.clone()),
        Thing::Train(id) => Some(format!("Train {id}")),
    }
    .unwrap_or_default()
}
