//! The small forms and questions which appear over the map.

use crate::tools::{Tool, load_list, load_words, quoted};
use crate::{Window, saved_games};
use eframe::egui;

/// A form or question in front of the player.
#[derive(Clone, Debug)]
pub enum Dialog {
    /// A quoted price: build it or not.
    Quote(String),
    /// Why nothing was done.
    Notice(String),
    /// A command which destroys something, awaiting a second thought.
    Sure(String),
    /// A new train service.
    Service {
        /// Where it starts.
        from: String,
        /// Where it goes.
        to: String,
        /// What it carries, and the wagons for each.
        load: Vec<(String, u32)>,
    },
    /// Changing the wagons of a train.
    Wagons {
        /// The train.
        train: u32,
        /// What it is to carry, and the wagons for each.
        load: Vec<(String, u32)>,
    },
    /// Borrowing, repaying and rates.
    Money {
        /// Whole pounds or dollars.
        amount: u32,
        /// Per cent of the standard rate.
        tariff: u32,
    },
    /// Another game.
    NewGame {
        /// England or USA.
        country: &'static str,
        /// The difficulty.
        level: &'static str,
        /// Which deal of the map.
        seed: u64,
    },
    /// Choosing a saved game.
    Load {
        /// The file.
        file: String,
        /// The files found.
        found: Vec<String>,
    },
    /// Naming a file to save to.
    Save(String),
}

impl Dialog {
    pub(crate) const fn new_game() -> Self {
        Self::NewGame {
            country: "england",
            level: "rising",
            seed: 1,
        }
    }

    pub(crate) const fn money() -> Self {
        Self::Money {
            amount: 50_000,
            tariff: 100,
        }
    }

    pub(crate) fn load() -> Self {
        Self::Load {
            file: String::new(),
            found: saved_games(&[".", "logs"]),
        }
    }

    const fn title(&self) -> &'static str {
        match self {
            Self::Quote(_) => "Price",
            Self::Notice(_) => "Not done",
            Self::Sure(_) => "Are you sure?",
            Self::Service { .. } => "New service",
            Self::Wagons { .. } => "Wagons",
            Self::Money { .. } => "Money",
            Self::NewGame { .. } => "New game",
            Self::Load { .. } => "Load a game",
            Self::Save(_) => "Save the game",
        }
    }
}

/// What a form's buttons ask for.
enum Then {
    Stay,
    Close,
    /// Run the command and close.
    Run(String),
    /// Run the command and keep the form.
    RunOn(String),
    Pick(Tool),
    Start(&'static str, &'static str, u64),
}

/// Rows of goods and wagon numbers, with buttons to add and take away kinds.
fn edit_load(ui: &mut egui::Ui, load: &mut Vec<(String, u32)>, kinds: &[String]) {
    let mut gone = None;
    let several = load.len() > 1;
    for (i, (goods, wagons)) in load.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(("goods", i))
                .selected_text(goods.as_str())
                .show_ui(ui, |ui| {
                    for name in kinds {
                        ui.selectable_value(goods, name.clone(), name);
                    }
                });
            crate::icons::show(ui, goods);
            ui.add(egui::Slider::new(wagons, 1..=12).text("wagons"));
            if several && ui.button("Remove").clicked() {
                gone = Some(i);
            }
        });
    }
    if let Some(i) = gone {
        load.remove(i);
    }
    if ui.button("Add another kind of wagon").clicked() {
        load.push(("Mail".into(), 1));
    }
    ui.label("Passengers pay a quarter less on a train with goods wagons.");
}

fn choose(ui: &mut egui::Ui, label: &str, value: &mut String, among: &[String]) {
    egui::ComboBox::from_label(label)
        .selected_text(value.as_str())
        .show_ui(ui, |ui| {
            for name in among {
                ui.selectable_value(value, name.clone(), name);
            }
        });
}

impl Window {
    /// The form for a new service, starting at `from` if the player has chosen it already.
    pub fn open_service(&mut self, from: Option<String>) {
        self.building = None;
        self.dialog = Some(Dialog::Service {
            from: from.unwrap_or_default(),
            to: String::new(),
            load: vec![("Passengers".into(), 4)],
        });
    }

    /// The form for changing what a train is made up of.
    pub fn open_wagons(&mut self, train: u32) {
        let load = self
            .session
            .app
            .train_load(train)
            .into_iter()
            .map(|(goods, n)| (goods.to_string(), n))
            .collect();
        self.building = None;
        self.dialog = Some(Dialog::Wagons { train, load });
    }

    /// Puts the form away, dropping any price quoted.
    pub(crate) fn close_dialog(&mut self) {
        if matches!(self.dialog, Some(Dialog::Quote(_))) {
            self.session.app.cancel();
            self.session.say("Not built.");
        }
        self.dialog = None;
    }

    fn kinds(&self) -> Vec<String> {
        self.session
            .app
            .goods_names()
            .iter()
            .map(|g| (*g).to_string())
            .collect()
    }

    fn form(&mut self, ui: &mut egui::Ui, dialog: &mut Dialog) -> Then {
        let mut then = Then::Stay;
        match dialog {
            Dialog::Quote(text) => {
                // The buttons below say what typing would.
                ui.label(text.replace(" Type `yes` to build.", ""));
                ui.horizontal(|ui| {
                    if ui.button("Build").clicked() {
                        then = Then::Run("yes".into());
                    }
                    if ui.button("Cancel").clicked() {
                        then = Then::Close;
                    }
                });
            }
            Dialog::Notice(text) => {
                ui.label(text.as_str());
                if ui.button("OK").clicked() {
                    then = Then::Close;
                }
            }
            Dialog::Sure(command) => {
                ui.label(format!("This cannot be undone:  {command}"));
                ui.horizontal(|ui| {
                    if ui.button("Do it").clicked() {
                        then = Then::Run(command.clone());
                    }
                    if ui.button("Cancel").clicked() {
                        then = Then::Close;
                    }
                });
            }
            Dialog::Service { from, to, load } => {
                let places = self.session.app.place_names();
                let kinds = self.kinds();
                choose(ui, "from", from, &places);
                choose(ui, "to", to, &places);
                edit_load(ui, load, &kinds);
                ui.horizontal(|ui| {
                    let ready = !from.is_empty() && !to.is_empty() && from != to;
                    if ui
                        .add_enabled(ready, egui::Button::new("Get a price"))
                        .clicked()
                    {
                        then = Then::Run(format!(
                            "service {} {} {}",
                            quoted(from),
                            quoted(to),
                            load_words(load)
                        ));
                    }
                    if ui.button("Click the places on the map").clicked() {
                        then = Then::Pick(Tool::Service { load: load.clone() });
                    }
                    if ui.button("Cancel").clicked() {
                        then = Then::Close;
                    }
                });
            }
            Dialog::Wagons { train, load } => {
                let kinds = self.kinds();
                ui.label(format!("Train {train}"));
                edit_load(ui, load, &kinds);
                ui.horizontal(|ui| {
                    if ui.button("Couple up").clicked() {
                        then = Then::Run(format!("couple {train} {}", load_list(load)));
                    }
                    if ui.button("Cancel").clicked() {
                        then = Then::Close;
                    }
                });
            }
            Dialog::Money { amount, tariff } => {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(amount).speed(1_000));
                    if ui.button("Borrow").clicked() {
                        then = Then::RunOn(format!("borrow {amount}"));
                    }
                    if ui.button("Repay").clicked() {
                        then = Then::RunOn(format!("repay {amount}"));
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(tariff, 50..=150).text("% of standard rates"));
                    if ui.button("Post rates").clicked() {
                        then = Then::RunOn(format!("tariff {tariff}"));
                    }
                });
                ui.label(self.session.reply.as_str());
                if ui.button("Close").clicked() {
                    then = Then::Close;
                }
            }
            Dialog::NewGame {
                country,
                level,
                seed,
            } => {
                ui.horizontal(|ui| {
                    ui.radio_value(country, "england", "England");
                    ui.radio_value(country, "usa", "USA");
                });
                ui.horizontal(|ui| {
                    for l in ["level", "rising", "steep", "summit"] {
                        ui.radio_value(level, l, l);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("seed");
                    ui.add(egui::DragValue::new(seed));
                });
                ui.horizontal(|ui| {
                    if ui.button("Start").clicked() {
                        then = Then::Start(country, level, *seed);
                    }
                    if ui.button("Cancel").clicked() {
                        then = Then::Close;
                    }
                });
            }
            Dialog::Load { file, found } => {
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for name in found.iter() {
                            ui.selectable_value(file, name.clone(), name);
                        }
                    });
                ui.text_edit_singleline(file);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!file.is_empty(), egui::Button::new("Load"))
                        .clicked()
                    {
                        then = Then::Run(format!("load \"{file}\""));
                    }
                    if ui.button("Cancel").clicked() {
                        then = Then::Close;
                    }
                });
            }
            Dialog::Save(file) => {
                ui.text_edit_singleline(file);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!file.is_empty(), egui::Button::new("Save"))
                        .clicked()
                    {
                        then = Then::Run(format!("save \"{file}\""));
                    }
                    if ui.button("Cancel").clicked() {
                        then = Then::Close;
                    }
                });
            }
        }
        then
    }

    pub(crate) fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut then = Then::Stay;
        egui::Window::new(dialog.title())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -80.0])
            .show(ctx, |ui| then = self.form(ui, &mut dialog));
        self.dialog = Some(dialog);
        match then {
            Then::Stay => {}
            Then::Close => self.close_dialog(),
            Then::Run(command) => {
                self.dialog = None;
                self.run(&command);
            }
            Then::RunOn(command) => {
                self.session.command(&command);
            }
            Then::Pick(tool) => {
                self.dialog = None;
                self.take_up(tool);
            }
            Then::Start(country, level, seed) => {
                self.dialog = None;
                self.session.new_game(country, level, seed);
            }
        }
    }
}
