//! What appears beside the mouse when it rests on something on the map.

use crate::icons;
use crate::view::{Thing, name_of};
use eframe::egui;
use rail_app::App;

/// A row: the sign, then words.
fn row(ui: &mut egui::Ui, goods: &str, words: String) {
    ui.horizontal(|ui| {
        icons::show(ui, goods);
        ui.label(words);
    });
}

/// What a town is and takes.
fn town(ui: &mut egui::Ui, app: &App, i: usize) {
    let Some(c) = app.game().world().cities.get(i) else {
        return;
    };
    ui.label(format!("{} people", c.pop));
    ui.label("Wants (pay per unit carried 50 km):");
    for r in app.town_buys(i) {
        let glut = if r.percent < 100 {
            format!(", now {}% of full", r.percent)
        } else {
            String::new()
        };
        let words = format!(
            "{}  {}  about {} a day{glut}",
            r.goods,
            app.format_rate(r.pay),
            r.daily.max(1)
        );
        row(ui, r.goods, words);
    }
    for (r, who) in app.needs_nearby(i) {
        let words = format!("{}  {}  for {who}", r.goods, app.format_rate(r.pay));
        row(ui, r.goods, words);
    }
    ui.label("Supplies:");
    for (goods, daily) in app.town_sends(i) {
        row(ui, goods, format!("{goods}, about {daily} a day"));
    }
    for (goods, from) in app.goods_nearby(i) {
        row(ui, goods, format!("{goods} from {from}"));
    }
}

/// Fills the box shown over `thing`.
pub fn show(ui: &mut egui::Ui, app: &App, thing: Thing) {
    let game = app.game();
    let w = game.world();
    ui.strong(name_of(game, thing));
    match thing {
        Thing::City(i) => town(ui, app, i),
        Thing::Industry(i) => {
            for goods in app.works_makes(i) {
                row(ui, goods, format!("makes {goods}"));
            }
            for (r, room) in app.works_needs(i) {
                let pay = app.format_rate(r.pay);
                row(
                    ui,
                    r.goods,
                    format!("takes {}  {pay} a unit, room for {room}", r.goods),
                );
            }
        }
        Thing::Station(id) => {
            let owner = w
                .stations
                .get(id as usize)
                .and_then(|s| w.companies.get(s.owner as usize));
            ui.label(owner.map_or("", |c| c.name));
            let waiting = app.waiting_at(id);
            if waiting.is_empty() {
                ui.label("Nothing is waiting.");
            }
            for (goods, units) in waiting {
                row(ui, goods, format!("{units} {goods} waiting"));
            }
            // A station often hides the town it serves, so tell of that too.
            if let Some(&i) = w.stations.get(id as usize).and_then(|s| s.cities.first()) {
                let i = i as usize;
                if let Some(c) = w.cities.get(i) {
                    ui.separator();
                    ui.strong(c.name);
                    town(ui, app, i);
                }
            }
        }
        Thing::Train(_) => {}
    }
}
