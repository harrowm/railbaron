//! The map: terrain, track, signals, stations, works, towns and trains, drawn in characters.

use crate::App;
use rail_core::world::{NOBODY, NodeKind, TrainState};

const VIEW_W: i32 = 76;
const VIEW_H: i32 = 26;

#[derive(Clone, Copy)]
struct Cell {
    glyph: char,
    /// ANSI colour code.
    colour: &'static str,
}

/// Colour of each company's line.
const LIVERY: [&str; 4] = ["1;31", "1;35", "1;36", "1;33"];

fn livery(company: u32) -> &'static str {
    LIVERY
        .get(company as usize % LIVERY.len())
        .copied()
        .unwrap_or("0")
}

impl App {
    /// The part of the map around the chosen centre.
    #[must_use]
    pub fn map_view(&self) -> String {
        let (w, t) = (self.game.world(), &self.game.world().terrain);
        let vw = VIEW_W.min(t.w);
        let vh = VIEW_H.min(t.h);
        let left = (self.centre.0 - vw / 2).clamp(0, t.w - vw);
        let top = (self.centre.1 - vh / 2).clamp(0, t.h - vh);
        let mut grid = Vec::new();
        for y in top..top + vh {
            for x in left..left + vw {
                let cell = if t.is_water(x, y) {
                    Cell {
                        glyph: '~',
                        colour: "34",
                    }
                } else if t.height(x, y) > 600 {
                    Cell {
                        glyph: 'A',
                        colour: "37",
                    }
                } else if t.height(x, y) > 180 {
                    Cell {
                        glyph: '^',
                        colour: "33",
                    }
                } else {
                    Cell {
                        glyph: '.',
                        colour: "2;32",
                    }
                };
                grid.push(cell);
            }
        }
        let mut put = |x: i32, y: i32, cell: Cell| {
            if (left..left + vw).contains(&x) && (top..top + vh).contains(&y) {
                if let Some(slot) = usize::try_from((y - top) * vw + x - left)
                    .ok()
                    .and_then(|i| grid.get_mut(i))
                {
                    *slot = cell;
                }
            }
        };
        let tile = t.tile_m.max(1);
        let to_tile = |m: i64| i32::try_from(m / tile).unwrap_or(0);
        for (id, s) in (0u32..).zip(&w.segments).filter(|(_, s)| s.owner != NOBODY) {
            let (Some(a), Some(b)) = (w.nodes.get(s.a as usize), w.nodes.get(s.b as usize)) else {
                continue;
            };
            let (x0, y0, x1, y1) = (
                to_tile(a.x_m),
                to_tile(a.y_m),
                to_tile(b.x_m),
                to_tile(b.y_m),
            );
            let (dx, dy) = (x1 - x0, y1 - y0);
            let glyph = if s.siding || self.game.twin(id).is_some() {
                '='
            } else if dy.abs() * 2 < dx.abs() {
                '-'
            } else if dx.abs() * 2 < dy.abs() {
                '|'
            } else if (dx > 0) == (dy > 0) {
                '\\'
            } else {
                '/'
            };
            let steps = dx.abs().max(dy.abs()).max(1);
            for i in 0..=steps {
                put(
                    x0 + dx * i / steps,
                    y0 + dy * i / steps,
                    Cell {
                        glyph,
                        colour: livery(s.owner),
                    },
                );
            }
        }
        for n in &w.nodes {
            if n.kind == NodeKind::Signal {
                put(
                    to_tile(n.x_m),
                    to_tile(n.y_m),
                    Cell {
                        glyph: '!',
                        colour: "1;32",
                    },
                );
            }
        }
        for i in &w.industries {
            let glyph = self
                .game
                .defs()
                .industries
                .get(usize::from(i.kind))
                .map_or('?', |d| d.glyph);
            put(
                i.tx,
                i.ty,
                Cell {
                    glyph,
                    colour: "1;37",
                },
            );
        }
        for c in &w.cities {
            put(
                c.tx,
                c.ty,
                Cell {
                    glyph: '@',
                    colour: "1;37",
                },
            );
        }
        for s in w.stations.iter().filter(|s| s.owner != NOBODY) {
            put(
                s.tx,
                s.ty,
                Cell {
                    glyph: '#',
                    colour: livery(s.owner),
                },
            );
        }
        for train in self.game.snapshot().trains {
            let glyph = match train.state {
                TrainState::Standoff { .. } | TrainState::BrokenDown { .. } => 'X',
                _ => '*',
            };
            put(
                to_tile(train.x_m),
                to_tile(train.y_m),
                Cell {
                    glyph,
                    colour: livery(train.owner),
                },
            );
        }
        // Where trains keep getting in each other's way.
        for (segment, _) in self.jams().into_iter().take(6) {
            if let Some((x, y)) = self.middle(segment) {
                if (left..left + vw).contains(&x) && (top..top + vh).contains(&y) {
                    let at = usize::try_from((y - top) * vw + x - left).ok();
                    if let Some(slot) = at.and_then(|i| grid.get_mut(i)) {
                        *slot = Cell {
                            glyph: '%',
                            colour: "1;93",
                        };
                    }
                }
            }
        }
        // Town names go beside their marks where the ground is bare.
        for c in &w.cities {
            let (x, y) = (c.tx - left, c.ty - top);
            if !(0..vw).contains(&x) || !(0..vh).contains(&y) {
                continue;
            }
            let start = usize::try_from(y * vw + x + 1).unwrap_or(0);
            let room = usize::try_from(vw - x - 1).unwrap_or(0).min(c.name.len());
            let bare = grid
                .get(start..start + room)
                .is_some_and(|r| r.iter().all(|c| matches!(c.glyph, '.' | '~' | '^')));
            if bare {
                for (slot, ch) in grid.iter_mut().skip(start).take(room).zip(c.name.chars()) {
                    *slot = Cell {
                        glyph: ch,
                        colour: "0;37",
                    };
                }
            }
        }
        self.frame(&grid, left, top, vw)
    }

    fn frame(&self, grid: &[Cell], left: i32, top: i32, vw: i32) -> String {
        let mut out = String::from("     ");
        let mut x = left;
        while x < left + vw {
            if x % 10 == 0 && x + 3 <= left + vw {
                let label = format!("{x:<3}");
                out.push_str(&label);
                x += 3;
            } else {
                out.push(' ');
                x += 1;
            }
        }
        for (row, cells) in grid.chunks(usize::try_from(vw).unwrap_or(1)).enumerate() {
            out.push_str(&format!("\n{:>4} ", top + i32::try_from(row).unwrap_or(0)));
            let mut last = "";
            for c in cells {
                if self.colour && c.colour != last {
                    out.push_str(&format!("\x1b[0;{}m", c.colour));
                    last = c.colour;
                }
                out.push(c.glyph);
            }
            if self.colour {
                out.push_str("\x1b[0m");
            }
        }
        out.push_str("\n     @ town  # station  - | / \\ line  = two tracks  ! signal  * train  X held  % jams   letters: works (`places`)");
        out
    }
}
