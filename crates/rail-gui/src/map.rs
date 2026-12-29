//! Draws the country: land, water and hills, the track in each company's colour, and small signs
//! for towns, works, stations, signals and trains. The signs are drawn here; there are no pictures
//! loaded from files.

use crate::view::{Thing, View, from_metres, middle_of, thing_at};
use crate::{hover, icons};
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};
use rail_app::App;
use rail_core::world::{Game, NOBODY, NodeKind, TrainState};
use std::collections::BTreeMap;

/// The colours of the companies, the player's first.
pub const LIVERY: [Color32; 4] = [
    Color32::from_rgb(200, 30, 30),
    Color32::from_rgb(30, 70, 200),
    Color32::from_rgb(140, 40, 160),
    Color32::from_rgb(20, 130, 130),
];

pub fn livery(owner: u32) -> Color32 {
    LIVERY[owner as usize % LIVERY.len()]
}

const INK: Color32 = Color32::from_rgb(40, 34, 28);
const PAPER: Color32 = Color32::from_rgb(250, 245, 232);

/// The map widget's lasting state.
pub struct Map {
    pub view: View,
    /// The land, one pixel to a tile, made when first drawn.
    ground: Option<egui::TextureHandle>,
    pub show_jams: bool,
    pub show_names: bool,
    /// Where the map was last drawn.
    pub rect: egui::Rect,
}

/// A click: the thing clicked, if it was on one, and the map position.
pub type Pointed = Option<(Option<Thing>, (f32, f32))>;

impl Map {
    pub fn new(game: &Game) -> Self {
        let w = game.world();
        let centre = w
            .cities
            .get(2)
            .map_or((0.0, 0.0), |c| middle_of(c.tx, c.ty));
        Self {
            view: View::new(centre, 14.0),
            ground: None,
            show_jams: true,
            show_names: true,
            rect: egui::Rect::NOTHING,
        }
    }

    /// Forgets the land, after another game has been loaded.
    pub fn reset(&mut self, game: &Game) {
        let (jams, names) = (self.show_jams, self.show_names);
        *self = Self::new(game);
        (self.show_jams, self.show_names) = (jams, names);
    }

    /// Zooms about the middle of the view.
    pub fn zoom(&mut self, factor: f32) {
        self.view.zoom_by((0.0, 0.0), (0.0, 0.0), factor);
    }

    fn ground(&mut self, ctx: &egui::Context, game: &Game) -> egui::TextureId {
        self.ground
            .get_or_insert_with(|| {
                let t = &game.world().terrain;
                let size = [
                    usize::try_from(t.w).unwrap_or(1).max(1),
                    usize::try_from(t.h).unwrap_or(1).max(1),
                ];
                let mut rgba = Vec::with_capacity(size[0] * size[1] * 4);
                for y in 0..t.h {
                    for x in 0..t.w {
                        let c = if t.is_water(x, y) {
                            [150, 190, 220, 255]
                        } else if t.height(x, y) > 600 {
                            [168, 140, 112, 255]
                        } else if t.height(x, y) > 180 {
                            [196, 190, 140, 255]
                        } else {
                            [188, 212, 160, 255]
                        };
                        rgba.extend_from_slice(&c);
                    }
                }
                let image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
                ctx.load_texture("ground", image, egui::TextureOptions::NEAREST)
            })
            .id()
    }

    /// Draws the map in all the room left and reports clicks.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &App,
        jams: &[(i64, i64)],
        selected: Option<Thing>,
    ) -> Pointed {
        let game = app.game();
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        self.rect = rect;
        let mid = (rect.center().x, rect.center().y);
        if response.dragged() {
            let d = response.drag_delta();
            self.view.pan((d.x, d.y));
        }
        if let Some(mouse) = response.hover_pos() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = pinch * (scroll / 200.0).exp();
            if (factor - 1.0).abs() > 1e-4 {
                self.view.zoom_by(mid, (mouse.x, mouse.y), factor);
            }
        }
        let terrain = &game.world().terrain;
        self.view.keep_on(terrain.w, terrain.h);
        let ground = self.ground(ui.ctx(), game);
        let view = self.view;
        let screen = |p: (f32, f32)| {
            let (x, y) = view.to_screen(mid, p);
            Pos2::new(x, y)
        };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(130, 165, 195));
        #[allow(clippy::cast_precision_loss)]
        let country = egui::Rect::from_min_max(
            screen((0.0, 0.0)),
            screen((terrain.w as f32, terrain.h as f32)),
        );
        painter.image(
            ground,
            country,
            egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        // Signs grow with the zoom, but stay legible far out and modest close in.
        let s = (view.zoom * 0.45).clamp(3.5, 13.0);
        track(&painter, game, view.zoom, &screen);
        let w = game.world();
        // Names are written last, so that nothing covers them.
        let mut names = Vec::new();
        // Where each sign for goods was drawn, to name it under the mouse.
        let mut signs = Vec::new();
        for (i, n) in w.industries.iter().enumerate() {
            let trade = game
                .defs()
                .industries
                .get(usize::from(n.kind))
                .map_or("", |d| d.name);
            let at = screen(middle_of(n.tx, n.ty));
            works(&painter, at, s, trade);
            // What it turns out, beside it.
            if view.zoom >= 9.0 {
                for goods in app.works_makes(i) {
                    let r = (s * 0.8).clamp(6.0, 11.0);
                    let by = at + Vec2::new(s + r, -s * 0.8);
                    signs.push((
                        egui::Rect::from_center_size(by, Vec2::splat(r * 2.0)),
                        goods,
                    ));
                }
            }
            if view.zoom >= 24.0 {
                names.push((at + Vec2::new(0.0, s + 2.0), n.name));
            }
            ring_if(&painter, selected == Some(Thing::Industry(i)), at, s);
        }
        for (i, c) in w.cities.iter().enumerate() {
            let at = screen(middle_of(c.tx, c.ty));
            town(&painter, at, s, c.pop);
            if view.zoom >= 9.0 || c.pop >= 100_000 {
                names.push((at + Vec2::new(0.0, s + 2.0), c.name));
            }
            ring_if(&painter, selected == Some(Thing::City(i)), at, s);
        }
        // Signals only matter, and only fit, close in.
        for n in w
            .nodes
            .iter()
            .filter(|n| view.zoom >= 26.0 && n.kind == NodeKind::Signal)
        {
            let at = screen(from_metres(game, n.x_m, n.y_m));
            painter.line_segment([at, at - Vec2::new(0.0, s)], Stroke::new(1.5, INK));
            painter.circle_filled(
                at - Vec2::new(0.0, s),
                s * 0.3,
                Color32::from_rgb(30, 160, 60),
            );
        }
        for (id, st) in (0u32..)
            .zip(&w.stations)
            .filter(|(_, st)| st.owner != NOBODY)
        {
            let at = screen(middle_of(st.tx, st.ty));
            station(&painter, at, s, livery(st.owner));
            ring_if(&painter, selected == Some(Thing::Station(id)), at, s);
        }
        for t in game.snapshot().trains {
            let at = screen(from_metres(game, t.x_m, t.y_m));
            let stuck = matches!(
                t.state,
                TrainState::Standoff { .. } | TrainState::BrokenDown { .. }
            );
            // A train standing at a station is drawn small and above it, so both can be seen.
            let docked = matches!(
                t.state,
                TrainState::Loading { .. } | TrainState::WaitingPlatform | TrainState::Idle
            );
            let (at, size) = if docked {
                (at - Vec2::new(0.0, s * 1.3), s * 0.7)
            } else {
                (at, s)
            };
            train(&painter, at, size, livery(t.owner), stuck);
            ring_if(&painter, selected == Some(Thing::Train(t.id)), at, size);
        }
        for &(sign, goods) in &signs {
            icons::draw(&painter, sign.center(), sign.width() / 2.0, goods);
        }
        for (at, name) in names.into_iter().filter(|_| self.show_names) {
            label(&painter, at, name);
        }
        for &(x, y) in jams.iter().filter(|_| self.show_jams) {
            let at = screen(from_metres(game, x, y));
            painter.circle(
                at,
                s * 1.6,
                Color32::from_rgba_unmultiplied(230, 60, 0, 60),
                Stroke::new(2.0, Color32::from_rgb(230, 60, 0)),
            );
        }
        let reach = (s + 3.0) / view.zoom;
        let under = |p: Pos2| view.to_map(mid, (p.x, p.y));
        if let Some(mouse) = response.hover_pos() {
            if let Some(&(_, goods)) = signs.iter().find(|(r, _)| r.contains(mouse)) {
                response.clone().on_hover_text_at_pointer(goods);
            } else if let Some(thing) = thing_at(game, under(mouse), reach) {
                response
                    .clone()
                    .on_hover_ui_at_pointer(|ui| hover::show(ui, app, thing));
            }
        }
        response
            .clicked()
            .then(|| response.interact_pointer_pos())
            .flatten()
            .map(under)
            .map(|p| (thing_at(game, p, reach), p))
    }
}

fn track(painter: &egui::Painter, game: &Game, zoom: f32, screen: &impl Fn((f32, f32)) -> Pos2) {
    let w = game.world();
    let width = (zoom * 0.12).clamp(1.5, 4.0);
    let owned = || (0u32..).zip(&w.segments).filter(|(_, s)| s.owner != NOBODY);
    // Companies often survey the same ground; their lines are then drawn side by side.
    let mut sharing: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    for (_, s) in owned() {
        let owners = sharing.entry((s.a.min(s.b), s.a.max(s.b))).or_default();
        if !owners.contains(&s.owner) {
            owners.push(s.owner);
            owners.sort_unstable();
        }
    }
    for (id, s) in owned() {
        let (low, high) = (s.a.min(s.b), s.a.max(s.b));
        let (Some(a), Some(b)) = (w.nodes.get(low as usize), w.nodes.get(high as usize)) else {
            continue;
        };
        let mut ends = [
            screen(from_metres(game, a.x_m, a.y_m)),
            screen(from_metres(game, b.x_m, b.y_m)),
        ];
        if let Some(owners) = sharing.get(&(low, high)) {
            #[allow(clippy::cast_precision_loss)]
            let (place, of) = (
                owners.iter().position(|&o| o == s.owner).unwrap_or(0) as f32,
                owners.len() as f32,
            );
            let along = (ends[1] - ends[0]).normalized();
            let aside = Vec2::new(-along.y, along.x) * (place - (of - 1.0) / 2.0) * width * 1.3;
            ends = [ends[0] + aside, ends[1] + aside];
        }
        if s.siding || game.twin(id).is_some() {
            // Two lines side by side.
            painter.line_segment(ends, Stroke::new(width * 2.6, livery(s.owner)));
            painter.line_segment(ends, Stroke::new(width * 0.8, PAPER));
        } else {
            painter.line_segment(ends, Stroke::new(width, livery(s.owner)));
        }
    }
}

fn ring_if(painter: &egui::Painter, wanted: bool, at: Pos2, s: f32) {
    if wanted {
        painter.circle_stroke(
            at,
            s * 1.5,
            Stroke::new(2.5, Color32::from_rgb(255, 200, 0)),
        );
    }
}

fn label(painter: &egui::Painter, top: Pos2, text: &str) {
    let font = egui::FontId::proportional(12.0);
    for (by, colour) in [(Vec2::new(1.0, 1.0), PAPER), (Vec2::ZERO, INK)] {
        painter.text(
            top + by,
            egui::Align2::CENTER_TOP,
            text,
            font.clone(),
            colour,
        );
    }
}

fn block(painter: &egui::Painter, centre: Pos2, size: Vec2, fill: Color32) {
    painter.rect_filled(egui::Rect::from_center_size(centre, size), 0.0, fill);
}

fn polygon(painter: &egui::Painter, points: Vec<Pos2>, fill: Color32) {
    painter.add(egui::Shape::convex_polygon(
        points,
        fill,
        Stroke::new(1.0, INK),
    ));
}

/// A house: walls and a pitched roof.
fn house(painter: &egui::Painter, at: Pos2, s: f32, wall: Color32, roof: Color32) {
    block(
        painter,
        at + Vec2::new(0.0, s * 0.3),
        Vec2::new(s, s * 0.7),
        wall,
    );
    polygon(
        painter,
        vec![
            at + Vec2::new(-s * 0.65, 0.0),
            at + Vec2::new(0.0, -s * 0.65),
            at + Vec2::new(s * 0.65, 0.0),
        ],
        roof,
    );
}

/// A village is one house, a town two, a city three with a spire.
fn town(painter: &egui::Painter, at: Pos2, s: f32, people: i64) {
    let wall = Color32::from_rgb(235, 225, 205);
    let roof = Color32::from_rgb(120, 70, 50);
    if people >= 100_000 {
        polygon(
            painter,
            vec![
                at + Vec2::new(-s * 0.2, 0.0),
                at + Vec2::new(0.0, -s * 1.6),
                at + Vec2::new(s * 0.2, 0.0),
            ],
            INK,
        );
        house(painter, at + Vec2::new(-s * 0.7, 0.0), s * 0.9, wall, roof);
        house(painter, at + Vec2::new(s * 0.7, 0.0), s * 0.9, wall, roof);
        house(painter, at + Vec2::new(0.0, s * 0.3), s, wall, roof);
    } else if people >= 30_000 {
        house(painter, at + Vec2::new(-s * 0.45, 0.0), s * 0.9, wall, roof);
        house(
            painter,
            at + Vec2::new(s * 0.45, s * 0.2),
            s * 0.9,
            wall,
            roof,
        );
    } else {
        house(painter, at, s, wall, roof);
    }
}

/// Mines have a headframe, farms a barn in a field, forests a tree, ports an anchor, and works
/// a chimney.
fn works(painter: &egui::Painter, at: Pos2, s: f32, trade: &str) {
    match trade {
        "Colliery" | "Iron mine" | "Clay pit" | "Gold mine" | "Oil wells" => {
            let fill = match trade {
                "Colliery" | "Oil wells" => Color32::from_rgb(45, 45, 45),
                "Iron mine" => Color32::from_rgb(150, 80, 50),
                "Clay pit" => Color32::from_rgb(190, 130, 90),
                _ => Color32::from_rgb(220, 180, 40),
            };
            polygon(
                painter,
                vec![
                    at + Vec2::new(-s * 0.9, s * 0.7),
                    at + Vec2::new(0.0, -s * 0.9),
                    at + Vec2::new(s * 0.9, s * 0.7),
                ],
                fill,
            );
            painter.circle(
                at + Vec2::new(0.0, -s * 0.8),
                s * 0.3,
                PAPER,
                Stroke::new(1.0, INK),
            );
        }
        "Sheep farm" | "Grain farm" | "Dairy" | "Cattle ranch" | "Plantation" => {
            let field = match trade {
                "Grain farm" => Color32::from_rgb(230, 200, 80),
                "Plantation" => Color32::from_rgb(225, 235, 215),
                _ => Color32::from_rgb(120, 170, 80),
            };
            painter.circle(at, s, field, Stroke::new(1.0, INK));
            house(painter, at, s * 0.8, Color32::from_rgb(160, 60, 40), INK);
        }
        "Forest" => {
            block(
                painter,
                at + Vec2::new(0.0, s * 0.6),
                Vec2::new(s * 0.3, s * 0.6),
                INK,
            );
            polygon(
                painter,
                vec![
                    at + Vec2::new(-s * 0.8, s * 0.4),
                    at + Vec2::new(0.0, -s),
                    at + Vec2::new(s * 0.8, s * 0.4),
                ],
                Color32::from_rgb(40, 110, 60),
            );
        }
        "Cotton port" => {
            let pen = Stroke::new(2.0, INK);
            painter.circle_stroke(at - Vec2::new(0.0, s * 0.7), s * 0.25, pen);
            painter.line_segment(
                [at - Vec2::new(0.0, s * 0.5), at + Vec2::new(0.0, s * 0.8)],
                pen,
            );
            painter.line_segment(
                [
                    at - Vec2::new(s * 0.5, s * 0.2),
                    at + Vec2::new(s * 0.5, -s * 0.2),
                ],
                pen,
            );
            for side in [-1.0, 1.0] {
                painter.line_segment(
                    [
                        at + Vec2::new(0.0, s * 0.8),
                        at + Vec2::new(side * s * 0.8, s * 0.2),
                    ],
                    pen,
                );
            }
        }
        _ => {
            let wall = Color32::from_rgb(150, 140, 135);
            block(
                painter,
                at + Vec2::new(0.0, s * 0.2),
                Vec2::new(s * 1.6, s * 0.9),
                wall,
            );
            block(
                painter,
                at + Vec2::new(s * 0.45, -s * 0.6),
                Vec2::new(s * 0.35, s * 0.9),
                INK,
            );
            painter.circle_filled(
                at + Vec2::new(s * 0.7, -s * 1.3),
                s * 0.25,
                Color32::from_rgb(210, 210, 210),
            );
        }
    }
}

/// A platform roof in the company's colour.
fn station(painter: &egui::Painter, at: Pos2, s: f32, colour: Color32) {
    let base =
        egui::Rect::from_center_size(at + Vec2::new(0.0, s * 0.25), Vec2::new(s * 1.9, s * 0.9));
    painter.rect(
        base,
        1.0,
        PAPER,
        Stroke::new(2.0, colour),
        egui::StrokeKind::Middle,
    );
    polygon(
        painter,
        vec![
            at + Vec2::new(-s * 1.1, -s * 0.2),
            at + Vec2::new(0.0, -s * 0.9),
            at + Vec2::new(s * 1.1, -s * 0.2),
        ],
        colour,
    );
}

/// An engine seen from the side: boiler, cab, chimney and wheels. A stuck train is ringed.
fn train(painter: &egui::Painter, at: Pos2, s: f32, colour: Color32, stuck: bool) {
    let s = s * 0.9;
    if stuck {
        painter.circle(
            at,
            s * 1.4,
            Color32::from_rgb(255, 220, 0),
            Stroke::new(1.5, INK),
        );
    }
    block(
        painter,
        at + Vec2::new(s * 0.2, 0.0),
        Vec2::new(s * 1.4, s * 0.7),
        colour,
    );
    block(
        painter,
        at + Vec2::new(-s * 0.7, -s * 0.25),
        Vec2::new(s * 0.7, s * 1.2),
        colour,
    );
    block(
        painter,
        at + Vec2::new(s * 0.6, -s * 0.6),
        Vec2::new(s * 0.3, s * 0.5),
        INK,
    );
    for x in [-0.6, 0.1, 0.7] {
        painter.circle_filled(at + Vec2::new(s * x, s * 0.5), s * 0.28, INK);
    }
}
