//! The main window: a menu bar, the status of the railway, the map with a panel about whatever is
//! selected on it, the text screen and the command line.

use crate::Session;
use crate::dialogs::Dialog;
use crate::map::Map;
use crate::tools::{Building, ME, Step, Tool, quoted};
use crate::view::{Thing, name_of};
use crate::windows::Panes;
use eframe::egui;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The open window.
pub struct Window {
    /// The game being played.
    pub session: Session,
    pub(crate) map: Map,
    pub(crate) selected: Option<Thing>,
    /// The tool in use, if the next clicks on the map are for building.
    pub building: Option<Building>,
    /// The question or form in front of the player.
    pub dialog: Option<Dialog>,
    /// The separate windows which are open.
    pub panes: Panes,
    /// The last thing a tool had to say.
    pub(crate) note: &'static str,
    /// Which of the session's games the map was drawn for.
    seen_game: u32,
    input: String,
    /// Place in the command history while the arrow keys walk it.
    recall: Option<usize>,
    last_frame: Instant,
    running: bool,
    /// Write a picture of the window here and close.
    pub shot: Option<PathBuf>,
    frames: u32,
    /// With a picture: rest the mouse on the town of this name.
    pub point: Option<String>,
    picture: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

impl Window {
    /// A window on a game.
    #[must_use]
    pub fn new(session: Session) -> Self {
        Self {
            map: Map::new(session.app.game()),
            selected: None,
            building: None,
            dialog: None,
            panes: Panes::default(),
            note: "",
            seen_game: session.games,
            session,
            input: String::new(),
            recall: None,
            last_frame: Instant::now(),
            running: true,
            shot: None,
            frames: 0,
            point: None,
            picture: Arc::default(),
        }
    }

    /// Where a map position was last drawn on the screen.
    #[must_use]
    pub fn screen_of(&self, at: (f32, f32)) -> (f32, f32) {
        let mid = self.map.rect.center();
        self.map.view.to_screen((mid.x, mid.y), at)
    }

    /// Carries out a command chosen with the mouse, and asks `yes` or no if it quoted a price.
    pub fn run(&mut self, command: &str) {
        let reply = self.session.command(command);
        let verb = command.split_whitespace().next().unwrap_or("");
        if self.session.app.awaiting() {
            self.dialog = Some(Dialog::Quote(reply));
        } else if self.session.refused || matches!(verb, "line" | "service") {
            // Nothing was built: say why where it cannot be missed. A price that cannot be met
            // comes without a question.
            self.dialog = Some(Dialog::Notice(reply));
        }
    }

    /// Takes up a tool: the next clicks on the map are for it.
    pub fn take_up(&mut self, tool: Tool) {
        self.building = Some(Building::new(tool));
        self.note = "";
    }

    fn pointed(&mut self, thing: Option<Thing>, at: (f32, f32)) {
        self.session.touched();
        let Some(building) = &mut self.building else {
            self.selected = thing;
            return;
        };
        match building.click(self.session.app.game(), thing, at) {
            Step::More => self.note = "",
            Step::Wrong(why) => self.note = why,
            Step::Run(command) => {
                let destroys = building.tool.destroys();
                self.building = None;
                if destroys {
                    self.dialog = Some(Dialog::Sure(command));
                } else {
                    self.run(&command);
                }
            }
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
        // The clock waits while a quoted price is being considered.
        if !matches!(self.dialog, Some(Dialog::Quote(_) | Dialog::Sure(_))) {
            self.running = self.session.frame(elapsed);
        }
        if let Some(verdict) = self.session.app.take_announcement() {
            self.dialog = Some(Dialog::Notice(verdict));
        }
        if self.seen_game != self.session.games {
            self.seen_game = self.session.games;
            self.map.reset(self.session.app.game());
            self.selected = None;
            self.building = None;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.building.take().is_none() {
            self.close_dialog();
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let status = self.session.app.status_line(self.running);
            ui.label(egui::RichText::new(status).monospace().strong());
            ui.separator();
            let label = if self.running { "Pause" } else { "Resume" };
            if ui.button(label).clicked() {
                let command = if self.running { "pause" } else { "resume" };
                self.session.command(command);
            }
            for speed in [1, 2, 5] {
                let chosen = self.session.app.speed() == speed;
                if ui.selectable_label(chosen, format!("{speed}x")).clicked() {
                    self.session.command(&format!("speed {speed}"));
                }
            }
            ui.separator();
            for (label, command) in [("+Day", "day"), ("+Week", "week"), ("+Month", "month")] {
                if ui.button(label).clicked() {
                    self.session.command(command);
                }
            }
        });
        if let Some(prompt) = self.building.as_ref().map(Building::prompt) {
            ui.horizontal(|ui| {
                let prompt = format!("{prompt} {}", self.note);
                ui.label(
                    egui::RichText::new(prompt)
                        .strong()
                        .color(egui::Color32::from_rgb(255, 200, 0)),
                );
                if ui.button("Cancel").clicked() {
                    self.building = None;
                }
            });
        }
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
                self.run(&line);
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
            if self.dialog.is_none() && ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
        });
    }

    /// What can be done with the selected thing.
    fn actions(&mut self, ui: &mut egui::Ui, thing: Thing) {
        let game = self.session.app.game();
        let w = game.world();
        match thing {
            Thing::City(_) | Thing::Industry(_) => {
                let name = name_of(game, thing);
                if ui.button("Start a service from here...").clicked() {
                    self.open_service(Some(name.clone()));
                }
                if ui.button("Build a station here").clicked() {
                    self.run(&format!("station {} depot", quoted(&name)));
                }
            }
            Thing::Station(id) => {
                let mine = w.stations.get(id as usize).is_some_and(|s| s.owner == ME);
                if !mine {
                    return;
                }
                let name = name_of(game, thing);
                if ui.button("Start a service from here...").clicked() {
                    self.open_service(Some(name));
                }
                if ui.button("Enlarge").clicked() {
                    self.run(&format!("enlarge s{id}"));
                }
                if ui.button("Demolish...").clicked() {
                    self.dialog = Some(Dialog::Sure(format!("demolish station s{id}")));
                }
            }
            Thing::Train(id) => {
                if !w.trains.get(&id).is_some_and(|t| t.owner == ME) {
                    return;
                }
                if ui.button("Wagons...").clicked() {
                    self.open_wagons(id);
                }
                if ui.button("Sell...").clicked() {
                    self.dialog = Some(Dialog::Sure(format!("sell {id}")));
                }
                for (number, name) in self.session.app.upgrade_names() {
                    if ui.button(format!("Fit {name}")).clicked() {
                        self.run(&format!("fit {id} {number}"));
                    }
                }
            }
        }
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
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(text);
            ui.separator();
            self.actions(ui, thing);
        });
    }

    fn map_area(&mut self, ui: &mut egui::Ui) {
        let jams = self.session.app.jam_spots();
        let pointed = self.map.show(ui, &self.session.app, &jams, self.selected);
        if let Some((thing, at)) = pointed {
            self.pointed(thing, at);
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

    /// With a picture asked for: draw a few frames, save what is on screen and close.
    fn take_shot(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.shot else {
            return;
        };
        self.frames += 1;
        if self.frames == 150 {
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

    /// Draws one frame of the whole window.
    pub fn draw(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        if self.shot.is_some() {
            // A picture can only be taken of the main window, so keep the others inside it.
            ctx.set_embed_viewports(true);
        }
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
        self.show_dialog(&ctx);
        self.show_panes(&ctx);
        if self.session.app.finished() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.take_shot(&ctx);
    }
}

impl eframe::App for Window {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.session.app.save_journal();
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        // The mouse is put there and then left still, as the box waits for it to stop.
        let Some(name) = self
            .point
            .as_ref()
            .filter(|_| (2..5).contains(&self.frames))
        else {
            return;
        };
        let cities = &self.session.app.game().world().cities;
        if let Some(c) = cities.iter().find(|c| c.name == *name) {
            let (x, y) = self.screen_of(crate::view::middle_of(c.tx, c.ty));
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(x, y)));
        }
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(root);
    }
}
