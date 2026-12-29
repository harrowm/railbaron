//! The separate windows: the rival companies, the ideas, the player's trains, the accounts and the
//! engines on sale. Each is a window of its own, to be put beside the map.

use crate::Window;
use crate::map::livery;
use crate::tools::ME;
use crate::view::{Thing, from_metres};
use eframe::egui;

/// Which of the separate windows are open, and the figures being entered in them.
#[derive(Clone, Debug)]
pub struct Panes {
    /// The rival companies beside the player.
    pub rivals: bool,
    /// The numbered ideas.
    pub ideas: bool,
    /// The player's trains.
    pub trains: bool,
    /// The accounts.
    pub money: bool,
    /// The engines on sale.
    pub engines: bool,
    /// What the signs for goods mean.
    pub key: bool,
    amount: u32,
    tariff: u32,
}

impl Default for Panes {
    fn default() -> Self {
        Self {
            rivals: false,
            ideas: false,
            trains: false,
            money: false,
            engines: false,
            key: false,
            amount: 50_000,
            tariff: 100,
        }
    }
}

impl Panes {
    /// Opens a window by name; false if there is none of that name.
    pub fn open(&mut self, name: &str) -> bool {
        let pane = match name {
            "rivals" => &mut self.rivals,
            "ideas" => &mut self.ideas,
            "trains" => &mut self.trains,
            "money" => &mut self.money,
            "engines" => &mut self.engines,
            "key" => &mut self.key,
            _ => return false,
        };
        *pane = true;
        true
    }
}

/// Shows `body` in its own window of the operating system; closing it clears `open`.
fn pane(
    ctx: &egui::Context,
    open: &mut bool,
    title: &str,
    size: [f32; 2],
    body: impl FnOnce(&mut egui::Ui),
) {
    if !*open {
        return;
    }
    let mut close = false;
    let mut body = Some(body);
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of(title),
        egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(size),
        |ui, _class| {
            close = ui.input(|i| i.viewport().close_requested());
            if let Some(body) = body.take() {
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::both().show(ui, body);
                });
            }
        },
    );
    *open &= !close;
}

impl Window {
    pub(crate) fn show_panes(&mut self, ctx: &egui::Context) {
        let mut panes = self.panes.clone();
        pane(ctx, &mut panes.rivals, "Rivals", [620.0, 180.0], |ui| {
            self.rivals_pane(ui);
        });
        pane(ctx, &mut panes.ideas, "Ideas", [560.0, 460.0], |ui| {
            self.ideas_pane(ui);
        });
        pane(ctx, &mut panes.trains, "Trains", [760.0, 340.0], |ui| {
            self.trains_pane(ui);
        });
        let (amount, tariff) = (&mut panes.amount, &mut panes.tariff);
        pane(ctx, &mut panes.money, "Money", [520.0, 300.0], |ui| {
            self.money_pane(ui, amount, tariff);
        });
        pane(ctx, &mut panes.engines, "Engines", [760.0, 340.0], |ui| {
            let text = self.session.app.engines_text();
            ui.label(egui::RichText::new(text).monospace());
        });
        pane(ctx, &mut panes.key, "Map key", [260.0, 520.0], |ui| {
            for goods in self.session.app.goods_names() {
                ui.horizontal(|ui| {
                    crate::icons::show(ui, goods);
                    ui.label(goods);
                });
            }
        });
        self.panes = panes;
    }

    fn rivals_pane(&self, ui: &mut egui::Ui) {
        let app = &self.session.app;
        let game = app.game();
        let w = game.world();
        ui.label(app.standing());
        egui::Grid::new("rivals")
            .striped(true)
            .min_col_width(60.0)
            .show(ui, |ui| {
                for head in [
                    "Company",
                    "Worth",
                    "Cash",
                    "Debt",
                    "Takings last year",
                    "Trains",
                    "Stations",
                ] {
                    ui.strong(head);
                }
                ui.end_row();
                for (id, c) in (0u32..).zip(&w.companies) {
                    let bust = if c.bankrupt { " (bankrupt)" } else { "" };
                    ui.colored_label(livery(id), format!("{}{bust}", c.name));
                    ui.label(app.format_money(game.net_worth(id)));
                    ui.label(app.format_money(c.cash));
                    ui.label(app.format_money(c.loan));
                    ui.label(app.format_money(c.income_last));
                    ui.label(
                        w.trains
                            .values()
                            .filter(|t| t.owner == id)
                            .count()
                            .to_string(),
                    );
                    ui.label(
                        w.stations
                            .iter()
                            .filter(|s| s.owner == id)
                            .count()
                            .to_string(),
                    );
                    ui.end_row();
                }
            });
    }

    fn ideas_pane(&mut self, ui: &mut egui::Ui) {
        if ui.button("Think again").clicked() {
            self.session.command("ideas");
        }
        let list: Vec<(usize, String, String, bool)> = self
            .session
            .app
            .idea_list()
            .into_iter()
            .map(|(n, what, worth, done)| (n, what.to_string(), worth.to_string(), done))
            .collect();
        if list.is_empty() {
            ui.label("Press `Think again` for a list of ideas.");
        }
        let mut chosen = None;
        for (number, what, worth, done) in list {
            ui.separator();
            ui.label(egui::RichText::new(format!("{number}. {what}")).strong());
            ui.horizontal(|ui| {
                if done {
                    ui.label("Done.");
                    return;
                }
                if ui.button("Do it").clicked() {
                    chosen = Some(format!("idea {number}"));
                }
                if ui.button("Try it first").clicked() {
                    chosen = Some(format!("test {number}"));
                }
                ui.label(worth);
            });
        }
        if !self.session.reply.is_empty() && !self.session.reply.starts_with("Rough") {
            ui.separator();
            ui.label(self.session.reply.as_str());
        }
        if let Some(command) = chosen {
            self.run(&command);
        }
    }

    fn trains_pane(&mut self, ui: &mut egui::Ui) {
        let app = &self.session.app;
        let w = app.game().world();
        let (mut show, mut sell, mut wagons) = (None, None, None);
        egui::Grid::new("trains").striped(true).show(ui, |ui| {
            for head in ["Train", "Calls", "Earned", "Aboard", "", "", ""] {
                ui.strong(head);
            }
            ui.end_row();
            for (&id, t) in w.trains.iter().filter(|(_, t)| t.owner == ME) {
                let calls: Vec<&str> = t
                    .orders
                    .iter()
                    .filter_map(|o| w.stations.get(o.station as usize).map(|s| s.name.as_str()))
                    .collect();
                ui.label(id.to_string());
                ui.label(calls.join(" - "));
                ui.label(app.format_money(t.earned));
                let load: u32 = t.wagons.iter().map(rail_core::world::Wagon::units).sum();
                ui.label(load.to_string());
                if ui.button("Show").clicked() {
                    show = Some(id);
                }
                if ui.button("Wagons...").clicked() {
                    wagons = Some(id);
                }
                if ui.button("Sell...").clicked() {
                    sell = Some(id);
                }
                ui.end_row();
            }
        });
        if !w.trains.values().any(|t| t.owner == ME) {
            ui.label("You have no trains yet.");
        }
        if let Some(id) = wagons {
            self.open_wagons(id);
        }
        if let Some(id) = show {
            self.show_train(id);
        }
        if let Some(id) = sell {
            self.dialog = Some(crate::Dialog::Sure(format!("sell {id}")));
        }
    }

    /// Selects a train and brings it to the middle of the map.
    pub fn show_train(&mut self, id: u32) {
        let game = self.session.app.game();
        if let Some(t) = game.world().trains.get(&id) {
            let (x, y) = game.train_xy(t);
            self.map.view.centre = from_metres(game, x, y);
            self.selected = Some(Thing::Train(id));
        }
    }

    fn money_pane(&mut self, ui: &mut egui::Ui, amount: &mut u32, tariff: &mut u32) {
        ui.label(egui::RichText::new(self.session.app.accounts_text()).monospace());
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(amount).speed(1_000));
            if ui.button("Borrow").clicked() {
                self.session.command(&format!("borrow {amount}"));
            }
            if ui.button("Repay").clicked() {
                self.session.command(&format!("repay {amount}"));
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(tariff, 50..=150).text("% of standard rates"));
            if ui.button("Post rates").clicked() {
                self.session.command(&format!("tariff {tariff}"));
            }
        });
    }
}
