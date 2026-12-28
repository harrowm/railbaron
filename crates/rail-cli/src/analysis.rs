//! Turns a logged game into one JSON object per line, for analysis in other tools: every command
//! given, what each company carried and earned each year, and its books, stations and trains at
//! every year end. The save remains the record; this is worked out by replaying it.

use rail_core::defs::{Definitions, ScenarioDef};
use rail_core::replay::SaveGame;
use rail_core::sim::TickReport;
use rail_core::world::{Event, Game, NOBODY};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// A JSON string.
fn text(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Default)]
struct Book {
    /// Company and commodity to units and takings since the last year end.
    carried: BTreeMap<(u32, u16), (u64, i64)>,
    lines: String,
}

impl Book {
    fn see(&mut self, g: &Game, report: TickReport) {
        let mut year_end = false;
        for event in report.events {
            match event {
                Event::Delivered {
                    company,
                    resource,
                    units,
                    payout,
                    ..
                } => {
                    let line = self.carried.entry((company, resource)).or_default();
                    line.0 += u64::from(units);
                    line.1 += payout;
                }
                Event::NewYear { .. } => year_end = true,
                Event::Bankrupt { company } => {
                    let _ = writeln!(
                        self.lines,
                        r#"{{"type":"bankrupt","year":{},"company":{company}}}"#,
                        g.year()
                    );
                }
                _ => {}
            }
        }
        if year_end {
            // The year just closed.
            self.close(g, g.year().saturating_sub(1), true);
        }
    }

    /// Writes the books for a year; `full` once the year's figures have been carried over.
    fn close(&mut self, g: &Game, year: u16, full: bool) {
        let w = g.world();
        for (&(company, res), &(units, pence)) in &self.carried {
            let goods = g
                .defs()
                .resources
                .get(usize::from(res))
                .map_or("?", |r| r.name);
            let _ = writeln!(
                self.lines,
                r#"{{"type":"carried","year":{year},"company":{company},"goods":{},"units":{units},"pence":{pence}}}"#,
                text(goods)
            );
        }
        self.carried.clear();
        for (id, c) in (0u32..).zip(&w.companies) {
            let (took, spent) = if full {
                (c.income_last, c.spend_last)
            } else {
                (c.income_year, c.spend_year)
            };
            let stations = w.stations.iter().filter(|s| s.owner == id).count();
            let _ = writeln!(
                self.lines,
                r#"{{"type":"company","year":{year},"company":{id},"name":{},"cash":{},"debt":{},"worth":{},"took":{took},"spent":{spent},"stations":{stations},"bankrupt":{}}}"#,
                text(c.name),
                c.cash,
                c.loan,
                g.net_worth(id),
                c.bankrupt
            );
        }
        for (id, t) in w.trains.iter().filter(|(_, t)| t.owner != NOBODY) {
            let engine = g
                .defs()
                .locos
                .get(usize::from(t.loco))
                .map_or("?", |l| l.name);
            let stops: Vec<String> = t
                .orders
                .iter()
                .filter_map(|o| w.stations.get(o.station as usize))
                .map(|s| text(&s.name))
                .collect();
            let _ = writeln!(
                self.lines,
                r#"{{"type":"train","year":{year},"company":{},"train":{id},"engine":{},"wagons":{},"stops":[{}],"earned_to_date":{}}}"#,
                t.owner,
                text(engine),
                t.wagons.len(),
                stops.join(","),
                t.earned
            );
        }
    }
}

/// Replays a save, returning the finished game and the lines. Money is in pence or cents.
pub(crate) fn analyse(
    defs: Definitions,
    sc: &ScenarioDef,
    save: &SaveGame,
) -> Result<(Game, String), String> {
    let mut book = Book::default();
    let _ = writeln!(
        book.lines,
        r#"{{"type":"game","scenario":{},"seed":{},"ticks":{}}}"#,
        text(&save.scenario),
        save.seed,
        save.tick
    );
    // The save's own text gives each command its canonical form, after two header lines.
    for (entry, line) in save.log.iter().zip(save.to_text().lines().skip(2)) {
        let mut words = line.split_ascii_whitespace().skip(2);
        let verb = words.next().unwrap_or("");
        let args: Vec<String> = words.map(text).collect();
        let _ = writeln!(
            book.lines,
            r#"{{"type":"command","tick":{},"company":{},"verb":{},"args":[{}]}}"#,
            entry.tick,
            entry.company,
            text(verb),
            args.join(",")
        );
    }
    let game = Game::replay_watched(defs, sc, save, |g, report| book.see(g, report))
        .map_err(|e| format!("replay refused: {e:?}"))?;
    book.close(&game, game.year(), false);
    Ok((game, book.lines))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use rail_ai::Director;
    use rail_core::num::TICKS_PER_YEAR;

    #[test]
    fn a_logged_game_replays_into_one_object_per_line() {
        let mut g = rail_data::new_game("england@rising", 1).unwrap();
        let mut director = Director::new(&g, true);
        for _ in 0..TICKS_PER_YEAR + 100 {
            director.tick(&mut g);
        }
        let save = SaveGame::from_text(&g.save("england@rising").to_text()).unwrap();
        let sc = rail_data::scenario(&save.scenario).unwrap();
        let (again, lines) = analyse(rail_data::definitions_for(&sc), &sc, &save).unwrap();
        assert_eq!(again.state_hash(), g.state_hash());
        for kind in ["game", "command", "carried", "company", "train"] {
            assert!(lines.contains(&format!(r#"{{"type":"{kind}""#)), "{kind}");
        }
        assert!(
            lines
                .lines()
                .all(|l| l.starts_with('{') && l.ends_with('}'))
        );
        assert_eq!(text("a\"b\\c\n"), r#""a\"b\\c ""#);
    }
}
