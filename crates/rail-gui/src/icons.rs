//! A small sign for each kind of goods, drawn here: no picture files.

use eframe::egui::{self, Color32, Pos2, Shape, Stroke, Vec2};

const INK: Color32 = Color32::from_rgb(40, 34, 28);
const PAPER: Color32 = Color32::from_rgb(250, 245, 232);
const CREAM: Color32 = Color32::from_rgb(232, 214, 170);
const BROWN: Color32 = Color32::from_rgb(140, 92, 52);
const GOLD: Color32 = Color32::from_rgb(226, 178, 40);
const STEEL: Color32 = Color32::from_rgb(130, 140, 155);
const RED: Color32 = Color32::from_rgb(180, 50, 45);
const RUST: Color32 = Color32::from_rgb(170, 90, 50);

/// Every kind of goods with a sign of its own.
pub const GOODS: [&str; 27] = [
    "Passengers",
    "Mail",
    "Coal",
    "Sheep",
    "Wool",
    "Cloth",
    "Cotton",
    "Iron ore",
    "Steel",
    "Machinery",
    "Timber",
    "Lumber",
    "Furniture",
    "Grain",
    "Flour",
    "Bread",
    "Milk",
    "Beer",
    "Clay",
    "Pottery",
    "Cattle",
    "Meat",
    "Gold ore",
    "Bullion",
    "Oil",
    "Fuel",
    "?",
];

/// Where the parts of a sign go: offsets are in units of the sign's radius.
struct Pen<'a> {
    painter: &'a egui::Painter,
    at: Pos2,
    r: f32,
}

impl Pen<'_> {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.at + Vec2::new(x, y) * self.r
    }

    fn dot(&self, x: f32, y: f32, size: f32, fill: Color32) {
        self.painter
            .circle(self.p(x, y), size * self.r, fill, Stroke::new(1.0, INK));
    }

    fn slab(&self, x: f32, y: f32, w: f32, h: f32, fill: Color32) {
        let rect = egui::Rect::from_center_size(self.p(x, y), Vec2::new(w, h) * self.r);
        self.painter.rect(
            rect,
            1.0,
            fill,
            Stroke::new(1.0, INK),
            egui::StrokeKind::Middle,
        );
    }

    fn poly(&self, points: &[(f32, f32)], fill: Color32) {
        let points = points.iter().map(|&(x, y)| self.p(x, y)).collect();
        self.painter
            .add(Shape::convex_polygon(points, fill, Stroke::new(1.0, INK)));
    }

    fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, colour: Color32) {
        self.painter.line_segment(
            [self.p(from.0, from.1), self.p(to.0, to.1)],
            Stroke::new(width * self.r, colour),
        );
    }
}

/// Draws the sign for `goods` on a round plate of radius `r`.
pub fn draw(painter: &egui::Painter, at: Pos2, r: f32, goods: &str) {
    painter.circle(at, r, PAPER, Stroke::new(1.0, INK));
    let pen = Pen {
        painter,
        at,
        r: r * 0.8,
    };
    match goods {
        "Passengers" => {
            pen.dot(0.0, -0.45, 0.32, INK);
            pen.poly(
                &[(-0.6, 0.75), (-0.3, -0.05), (0.3, -0.05), (0.6, 0.75)],
                INK,
            );
        }
        "Mail" => {
            pen.slab(0.0, 0.05, 1.5, 1.0, CREAM);
            pen.line((-0.75, -0.45), (0.0, 0.15), 0.12, INK);
            pen.line((0.75, -0.45), (0.0, 0.15), 0.12, INK);
        }
        "Coal" => {
            for (x, y) in [(-0.4, 0.3), (0.4, 0.3), (0.0, -0.3)] {
                pen.dot(x, y, 0.42, INK);
            }
        }
        "Sheep" => {
            for (x, y) in [(-0.35, 0.0), (0.05, -0.2), (0.2, 0.15)] {
                pen.dot(x, y, 0.42, Color32::WHITE);
            }
            pen.dot(0.62, -0.15, 0.25, INK);
        }
        "Wool" => {
            pen.dot(0.0, 0.0, 0.7, CREAM);
            pen.line((-0.55, -0.35), (0.55, 0.35), 0.12, BROWN);
            pen.line((-0.6, 0.15), (0.3, 0.6), 0.12, BROWN);
            pen.line((-0.2, -0.62), (0.62, -0.1), 0.12, BROWN);
        }
        "Cloth" => {
            pen.slab(0.0, 0.0, 1.4, 1.0, RED);
            for x in [-0.35, 0.1, 0.55] {
                pen.line((x, -0.45), (x, 0.45), 0.14, PAPER);
            }
        }
        "Cotton" => {
            pen.line((0.0, 0.8), (0.0, 0.0), 0.18, BROWN);
            for (x, y) in [(-0.35, 0.0), (0.35, 0.0), (0.0, -0.4)] {
                pen.dot(x, y, 0.38, Color32::WHITE);
            }
        }
        "Iron ore" => pen.poly(
            &[
                (-0.75, 0.55),
                (-0.5, -0.3),
                (0.1, -0.65),
                (0.7, -0.1),
                (0.55, 0.55),
            ],
            RUST,
        ),
        "Steel" => {
            pen.slab(0.0, -0.55, 1.3, 0.3, STEEL);
            pen.slab(0.0, 0.0, 0.3, 0.9, STEEL);
            pen.slab(0.0, 0.55, 1.3, 0.3, STEEL);
        }
        "Machinery" => {
            for k in 0..8 {
                #[allow(clippy::cast_precision_loss)]
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                pen.line((0.0, 0.0), (a.cos() * 0.82, a.sin() * 0.82), 0.3, INK);
            }
            pen.dot(0.0, 0.0, 0.52, STEEL);
            pen.dot(0.0, 0.0, 0.18, PAPER);
        }
        "Timber" => {
            for (x, y) in [(-0.38, 0.28), (0.38, 0.28), (0.0, -0.36)] {
                pen.dot(x, y, 0.38, BROWN);
                pen.dot(x, y, 0.15, CREAM);
            }
        }
        "Lumber" => {
            for y in [-0.45, 0.0, 0.45] {
                pen.slab(0.0, y, 1.5, 0.35, CREAM);
            }
        }
        "Furniture" => {
            pen.slab(-0.45, -0.1, 0.25, 1.4, BROWN);
            pen.slab(0.1, 0.1, 1.0, 0.25, BROWN);
            pen.slab(0.45, 0.45, 0.22, 0.6, BROWN);
        }
        "Grain" => {
            pen.line((0.0, 0.8), (0.0, -0.3), 0.14, BROWN);
            for (x, y) in [
                (0.0, -0.6),
                (-0.3, -0.3),
                (0.3, -0.3),
                (-0.3, 0.1),
                (0.3, 0.1),
            ] {
                pen.dot(x, y, 0.22, GOLD);
            }
        }
        "Flour" => {
            pen.poly(
                &[(-0.65, 0.7), (-0.45, -0.3), (0.45, -0.3), (0.65, 0.7)],
                CREAM,
            );
            pen.poly(
                &[(-0.35, -0.3), (-0.5, -0.7), (0.5, -0.7), (0.35, -0.3)],
                CREAM,
            );
            pen.line((-0.4, -0.3), (0.4, -0.3), 0.16, INK);
        }
        "Bread" => {
            pen.poly(
                &[
                    (-0.8, 0.4),
                    (-0.7, -0.15),
                    (-0.3, -0.45),
                    (0.3, -0.45),
                    (0.7, -0.15),
                    (0.8, 0.4),
                ],
                Color32::from_rgb(200, 140, 70),
            );
            for x in [-0.3, 0.05, 0.4] {
                pen.line((x - 0.1, -0.3), (x + 0.1, 0.0), 0.12, CREAM);
            }
        }
        "Milk" => {
            pen.poly(
                &[(-0.5, 0.75), (-0.5, -0.1), (0.5, -0.1), (0.5, 0.75)],
                STEEL,
            );
            pen.poly(
                &[(-0.5, -0.1), (-0.25, -0.5), (0.25, -0.5), (0.5, -0.1)],
                STEEL,
            );
            pen.slab(0.0, -0.65, 0.7, 0.22, STEEL);
        }
        "Beer" => {
            pen.poly(
                &[
                    (-0.5, -0.7),
                    (0.5, -0.7),
                    (0.7, 0.0),
                    (0.5, 0.7),
                    (-0.5, 0.7),
                    (-0.7, 0.0),
                ],
                BROWN,
            );
            pen.line((-0.62, -0.3), (0.62, -0.3), 0.14, INK);
            pen.line((-0.62, 0.3), (0.62, 0.3), 0.14, INK);
        }
        "Clay" => pen.poly(
            &[
                (-0.8, 0.5),
                (-0.35, -0.25),
                (0.0, -0.45),
                (0.35, -0.25),
                (0.8, 0.5),
            ],
            Color32::from_rgb(205, 120, 70),
        ),
        "Pottery" => {
            pen.dot(0.0, 0.25, 0.55, Color32::from_rgb(60, 110, 170));
            pen.slab(0.0, -0.45, 0.5, 0.45, Color32::from_rgb(60, 110, 170));
            pen.line((0.25, -0.55), (0.75, -0.1), 0.16, INK);
            pen.line((0.75, -0.1), (0.45, 0.25), 0.16, INK);
        }
        "Cattle" => {
            pen.line((-0.8, -0.65), (-0.35, -0.2), 0.18, INK);
            pen.line((0.8, -0.65), (0.35, -0.2), 0.18, INK);
            pen.poly(
                &[(-0.55, -0.3), (0.55, -0.3), (0.3, 0.7), (-0.3, 0.7)],
                BROWN,
            );
            pen.dot(-0.2, 0.0, 0.1, PAPER);
            pen.dot(0.2, 0.0, 0.1, PAPER);
        }
        "Meat" => {
            pen.line((0.2, -0.2), (0.7, -0.7), 0.22, CREAM);
            pen.dot(0.72, -0.72, 0.17, PAPER);
            pen.dot(-0.15, 0.15, 0.6, Color32::from_rgb(215, 105, 110));
        }
        "Gold ore" => {
            for (x, y) in [(-0.38, 0.3), (0.4, 0.25), (0.0, -0.32)] {
                pen.dot(x, y, 0.38, GOLD);
            }
        }
        "Bullion" => {
            for (x, y) in [(-0.4, 0.4), (0.4, 0.4), (0.0, -0.15)] {
                pen.poly(
                    &[
                        (x - 0.38, y + 0.25),
                        (x - 0.22, y - 0.2),
                        (x + 0.22, y - 0.2),
                        (x + 0.38, y + 0.25),
                    ],
                    GOLD,
                );
            }
        }
        "Oil" => {
            pen.poly(&[(-0.45, 0.15), (0.0, -0.85), (0.45, 0.15)], INK);
            pen.dot(0.0, 0.3, 0.48, INK);
        }
        "Fuel" => {
            pen.slab(0.0, 0.15, 1.1, 1.2, RED);
            pen.slab(-0.2, -0.6, 0.4, 0.3, RED);
            pen.line((-0.45, -0.25), (0.45, 0.55), 0.14, PAPER);
        }
        _ => {
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                "?",
                egui::FontId::proportional(r * 1.4),
                INK,
            );
        }
    }
}

/// The sign as a piece of a row of text.
pub fn show(ui: &mut egui::Ui, goods: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
    draw(ui.painter(), rect.center(), 9.0, goods);
}
