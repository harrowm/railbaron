//! The menu bar. Each choice either types a command, takes up a tool or opens a form.

use crate::Window;
use crate::dialogs::Dialog;
use crate::tools::Tool;
use eframe::egui;

impl Window {
    /// A menu entry: true when chosen, and the menu shuts.
    fn entry(ui: &mut egui::Ui, label: &str) -> bool {
        let chosen = ui.button(label).clicked();
        if chosen {
            ui.close();
        }
        chosen
    }

    fn tool_entry(&mut self, ui: &mut egui::Ui, label: &str, tool: Tool) {
        if Self::entry(ui, label) {
            self.take_up(tool);
        }
    }

    fn command_entry(&mut self, ui: &mut egui::Ui, label: &str, command: &str) {
        if Self::entry(ui, label) {
            self.run(command);
        }
    }

    /// Brings one of the separate windows to the front, in case it opened behind this one.
    fn raise(ctx: &egui::Context, title: &str) {
        let id = egui::ViewportId::from_hash_of(title);
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
    }

    pub(crate) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("Game", |ui| {
                if Self::entry(ui, "New...") {
                    self.dialog = Some(Dialog::new_game());
                }
                if Self::entry(ui, "Load...") {
                    self.dialog = Some(Dialog::load());
                }
                if Self::entry(ui, "Save...") {
                    self.dialog = Some(Dialog::Save("mygame.sav".into()));
                }
                if Self::entry(ui, "Quit") {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Build", |ui| self.build_menu(ui));
            ui.menu_button("Trains", |ui| {
                if Self::entry(ui, "New service...") {
                    self.open_service(None);
                }
                self.command_entry(ui, "List trains", "trains");
                self.command_entry(ui, "Engines on sale", "locos");
            });
            ui.menu_button("Money", |ui| {
                self.command_entry(ui, "Accounts", "money");
                if Self::entry(ui, "Borrow, repay, set rates...") {
                    self.dialog = Some(Dialog::money());
                }
            });
            ui.menu_button("Advice", |ui| {
                if Self::entry(ui, "Ideas") {
                    self.panes.ideas = true;
                    self.run("ideas");
                    Self::raise(ui.ctx(), "Ideas");
                }
                if Self::entry(ui, "Rivals") {
                    self.panes.rivals = true;
                    Self::raise(ui.ctx(), "Rivals");
                }
            });
            ui.menu_button("View", |ui| {
                if Self::entry(ui, "Zoom in") {
                    self.map.zoom(1.4);
                }
                if Self::entry(ui, "Zoom out") {
                    self.map.zoom(1.0 / 1.4);
                }
                ui.checkbox(&mut self.map.show_jams, "Ring the jams");
                ui.checkbox(&mut self.map.show_names, "Names");
            });
            ui.menu_button("Windows", |ui| {
                let panes = &mut self.panes;
                for (open, title) in [
                    (&mut panes.rivals, "Rivals"),
                    (&mut panes.ideas, "Ideas"),
                    (&mut panes.trains, "Trains"),
                    (&mut panes.money, "Money"),
                    (&mut panes.engines, "Engines"),
                    (&mut panes.key, "Map key"),
                ] {
                    if ui.checkbox(open, title).changed() && *open {
                        Self::raise(ui.ctx(), title);
                    }
                }
            });
            ui.menu_button("Help", |ui| {
                self.command_entry(ui, "Commands", "help");
            });
        });
    }

    fn build_menu(&mut self, ui: &mut egui::Ui) {
        self.tool_entry(ui, "Line between two places", Tool::Line);
        ui.menu_button("Station", |ui| {
            for size in ["halt", "depot", "terminal"] {
                let tool = Tool::Station { size: size.into() };
                self.tool_entry(ui, size, tool);
            }
        });
        self.tool_entry(ui, "Enlarge a station", Tool::Enlarge);
        ui.separator();
        self.tool_entry(ui, "Passing siding", Tool::Siding);
        self.tool_entry(ui, "Second track", Tool::Double);
        self.tool_entry(ui, "One-way running", Tool::OneWay);
        self.tool_entry(ui, "Signal", Tool::Signal);
        ui.menu_button("Better rail", |ui| {
            for rail in ["iron", "steel"] {
                let tool = Tool::Relay { rail: rail.into() };
                self.tool_entry(ui, &format!("{rail}, between two stations"), tool);
                self.command_entry(ui, &format!("{rail}, everywhere"), &format!("relay {rail}"));
            }
        });
        ui.separator();
        self.tool_entry(ui, "Demolish a line", Tool::DemolishLine);
        self.tool_entry(ui, "Demolish a station", Tool::DemolishStation);
    }
}
