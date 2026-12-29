//! The windowed front end: the game being played (commands, the text screen and the clock), what
//! lies where on the map, the building tools, and the drawing of the window.

mod dialogs;
mod hover;
pub mod icons;
mod map;
mod menus;
mod shot;
pub mod tools;
pub mod view;
mod window;
mod windows;

pub use dialogs::Dialog;
pub use window::Window;
pub use windows::Panes;

use rail_app::App;
use std::path::PathBuf;
use std::time::Duration;

/// Lines of the text screen that are kept.
const KEEP_LINES: usize = 2_000;
/// How often the game log is rewritten while the clock runs.
const JOURNAL_EVERY: Duration = Duration::from_secs(5);

/// A game in a window.
pub struct Session {
    /// The game and the commands that act on it.
    pub app: App,
    /// The text screen, oldest first.
    pub screen: Vec<String>,
    /// Commands given, oldest first, for the arrow keys.
    pub history: Vec<String>,
    /// The reply to the last command.
    pub reply: String,
    /// True if the last command was refused.
    pub refused: bool,
    /// Counts the games begun or loaded, so that the map knows to start afresh.
    pub games: u32,
    /// Whether new games are logged under `logs/`.
    logging: bool,
    since_journal: Duration,
    idle: Duration,
}

impl Session {
    /// A new game, or `None` for an unknown country or level.
    #[must_use]
    pub fn new(scenario: &str, level: &str, seed: u64) -> Option<Self> {
        let mut app = App::new(&format!("{scenario}@{level}"), seed, false)?;
        app.without_pictures();
        let mut session = Self {
            app,
            screen: Vec::new(),
            history: Vec::new(),
            reply: String::new(),
            refused: false,
            games: 0,
            logging: false,
            since_journal: Duration::ZERO,
            idle: Duration::ZERO,
        };
        let welcome = session.app.welcome();
        session.say(&welcome);
        Some(session)
    }

    /// Records this game, and any begun later, in a file under `logs/`.
    pub fn start_log(&mut self, scenario: &str, level: &str, seed: u64) {
        self.logging = true;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let path = PathBuf::from(format!("logs/{now}-{scenario}-{level}-{seed}.sav"));
        match std::fs::create_dir_all("logs").and_then(|()| self.app.keep_journal(path.clone())) {
            Ok(()) => self.say(&format!("This game is logged to {}", path.display())),
            Err(e) => self.say(&format!("This game is not being logged: {e}")),
        }
    }

    /// Puts the game away and starts another. False for an unknown country or level.
    pub fn new_game(&mut self, scenario: &str, level: &str, seed: u64) -> bool {
        let Some(mut next) = Self::new(scenario, level, seed) else {
            return false;
        };
        self.app.save_journal();
        next.games = self.games + 1;
        next.history = std::mem::take(&mut self.history);
        if self.logging {
            next.start_log(scenario, level, seed);
        }
        *self = next;
        true
    }

    /// Adds text to the screen.
    pub fn say(&mut self, text: &str) {
        self.screen.extend(text.lines().map(str::to_string));
        let excess = self.screen.len().saturating_sub(KEEP_LINES);
        self.screen.drain(..excess);
    }

    /// Carries out a command, showing it and its reply on the text screen.
    pub fn command(&mut self, line: &str) -> String {
        let line = line.trim();
        if line.is_empty() {
            return String::new();
        }
        self.touched();
        self.say(&format!("> {line}"));
        self.history.push(line.to_string());
        let result = self.app.attempt(line);
        self.refused = result.is_err();
        self.reply = result.unwrap_or_else(|e| e);
        let reply = self.reply.clone();
        self.say(&reply);
        if line.starts_with("load ") && reply.starts_with("Loaded") {
            self.games += 1;
        }
        reply
    }

    /// The player has done something, so the clock may run on.
    pub fn touched(&mut self) {
        self.idle = Duration::ZERO;
    }

    /// Lets the clock run for a frame's worth of time. It stops by itself if nobody has touched
    /// the window for as long as ninety days of the game.
    pub fn frame(&mut self, elapsed: Duration) -> bool {
        self.idle += elapsed;
        let longest = self
            .app
            .seconds_per_day()
            .map_or(Duration::ZERO, |s| Duration::from_secs(s * 90));
        if self.idle > longest || !self.app.tick_clock(elapsed) {
            return false;
        }
        self.since_journal += elapsed;
        if self.since_journal >= JOURNAL_EVERY {
            self.since_journal = Duration::ZERO;
            self.app.save_journal();
        }
        true
    }
}

/// Saved games and logs which can be loaded, newest names first.
#[must_use]
pub fn saved_games(folders: &[&str]) -> Vec<String> {
    let mut found: Vec<String> = folders
        .iter()
        .filter_map(|f| std::fs::read_dir(f).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sav"))
        .map(|p| p.display().to_string().trim_start_matches("./").to_string())
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found
}
