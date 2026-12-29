//! The windowed front end's memory of a game being played: the text screen, the commands typed or
//! chosen from menus, and the clock. Nothing here draws, so that it can be tested without a window.

pub mod view;

use rail_app::App;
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
            since_journal: Duration::ZERO,
            idle: Duration::ZERO,
        };
        let welcome = session.app.welcome();
        session.say(&welcome);
        Some(session)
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
        let reply = self.app.execute(line);
        self.say(&reply);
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
