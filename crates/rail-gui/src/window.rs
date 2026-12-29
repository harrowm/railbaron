//! The main window: a menu bar, the status of the railway, the map with a panel about whatever is
//! selected on it, the text screen and the command line.

use crate::map::Map;
use eframe::egui;
use rail_gui::Session;
use rail_gui::view::{Thing, name_of};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The open window.
pub struct Window {
    session: Session,
    map: Map,
    selected: Option<Thing>,
    input: String,
    /// Place in the command history while the arrow keys walk it.
    recall: Option<usize>,
    last_frame: Instant,
    running: bool,
    shot: Option<PathBuf>,
    frames: u32,
    picture: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

impl Window {
    pub fn new(session: Session, shot: Option<PathBuf>) -> Self {
        Self {
            map: Map::new(session.app.game()),
            selected: None,
            session,
            input: String::new(),
            recall: None,
            last_frame: Instant::now(),
            running: true,
            shot,
            frames: 0,
            picture: Arc::default(),
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        // A window left in the background may not be drawn for a while.
        let elapsed = (now - self.last_frame).min(Duration::from_secs(1));
        self.last_frame = now;
        if ctx.input(|i| !i.events.is_empty()) {
            self.session.touched();
        }
        self.running = self.session.frame(elapsed);
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("Game", |ui| {
                if ui.button("Quit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Commands").clicked() {
                    self.session.command("help");
                    ui.close();
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let status = self.session.app.status_line(self.running);
            ui.label(egui::RichText::new(status).monospace().strong());
            ui.separator();
            let label = if self.running { "Pause" } else { "Resume" };
            if ui.button(label).clicked() {
                self.session
                    .command(if self.running { "pause" } else { "resume" });
            }
            for (label, command) in [("+Day", "day"), ("+Week", "week"), ("+Month", "month")] {
                if ui.button(label).clicked() {
                    self.session.command(command);
                }
            }
        });
    }

    fn command_line(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(">").monospace());
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.input)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY),
            );
            let (enter, up, down) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::ArrowDown),
                )
            });
            if field.lost_focus() && enter {
                let line = std::mem::take(&mut self.input);
                self.session.command(&line);
                if line.trim_start().starts_with("load ") {
                    self.map.reset(self.session.app.game());
                    self.selected = None;
                }
                self.recall = None;
                field.request_focus();
            }
            if field.has_focus() && (up || down) {
                let len = self.session.history.len();
                let at = self.recall.unwrap_or(len);
                let at = if up {
                    at.saturating_sub(1)
                } else {
                    (at + 1).min(len)
                };
                self.recall = Some(at);
                self.input = self.session.history.get(at).cloned().unwrap_or_default();
            }
            // The command line takes the keyboard when nothing else has it.
            if ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
        });
    }

    fn details(&mut self, ui: &mut egui::Ui) {
        let Some(thing) = self.selected else {
            ui.label("Click something on the map.\n\nDrag to move it; scroll or pinch to zoom.");
            return;
        };
        let app = &self.session.app;
        ui.heading(name_of(app.game(), thing));
        let text = match thing {
            Thing::Station(id) => app.about_station(id),
            Thing::Train(id) => app.about_train(id),
            Thing::City(_) | Thing::Industry(_) => app.about_place(&name_of(app.game(), thing)),
        };
        egui::ScrollArea::vertical().show(ui, |ui| ui.label(text));
    }

    fn map_area(&mut self, ui: &mut egui::Ui) {
        let jams = self.session.app.jam_spots();
        let pointed = self
            .map
            .show(ui, self.session.app.game(), &jams, self.selected);
        if let Some(thing) = pointed.clicked {
            self.session.touched();
            self.selected = thing;
        }
    }

    fn text_screen(&self, ui: &mut egui::Ui) {
        let height = ui.text_style_height(&egui::TextStyle::Monospace);
        egui::ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show_rows(ui, height, self.session.screen.len(), |ui, rows| {
                for line in &self.session.screen[rows] {
                    ui.add(
                        egui::Label::new(egui::RichText::new(line).monospace())
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                }
            });
    }

    /// With `--shot`: draw a few frames, save what is on screen and close.
    fn take_shot(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.shot else {
            return;
        };
        self.frames += 1;
        if self.frames == 5 {
            let slot = self.picture.clone();
            ctx.request_screenshot(move |image| {
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(image);
                }
            });
        }
        let image = self.picture.lock().ok().and_then(|mut s| s.take());
        if let Some(image) = image {
            if let Err(e) = crate::shot::save(path, &image) {
                eprintln!("no picture: {e}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for Window {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.session.app.save_journal();
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.tick(&ctx);
        egui::Panel::top("menu").show(root, |ui| {
            self.menu_bar(ui);
            self.status_bar(ui);
        });
        egui::Panel::bottom("command").show(root, |ui| self.command_line(ui));
        egui::Panel::bottom("text")
            .resizable(true)
            .default_size(230.0)
            .show(root, |ui| self.text_screen(ui));
        egui::Panel::right("details")
            .default_size(260.0)
            .show(root, |ui| self.details(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root, |ui| self.map_area(ui));
        if self.session.app.finished() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.take_shot(&ctx);
    }
}
