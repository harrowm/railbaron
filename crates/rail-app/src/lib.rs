//! The player's side of the railway, shared by the front ends: reports, advice, building and the
//! commands a player can give.
//! It changes the world only by submitting commands, as the computer companies do.

mod advice;
mod books;
mod build;
mod estimate;
mod facts;
mod map;
mod news;
mod report;
mod text;
mod trade;

pub use trade::Rate;

use rail_ai::Director;
use rail_core::num::{TICKS_PER_DAY, TICKS_PER_YEAR};
use rail_core::replay::SaveGame;
use rail_core::world::{Command, Game};
use std::fmt::Write as _;

/// The company the player runs.
const ME: u32 = 0;
/// Longest run a single command may ask for, in days.
const MAX_RUN_DAYS: u64 = 3_650;

/// Most game time that one stretch of thinking can add at a time.
const MAX_IDLE_DAYS: u64 = 90;
/// The clock stops after this long without a word from the player, so that walking away is not
/// ruin.
pub const IDLE_LIMIT: std::time::Duration = std::time::Duration::from_secs(300);
/// The year on whose first day the game is judged.
const JUDGED_IN: u16 = 1960;
/// The fastest the player may run the clock, against the level's own pace.
const MAX_SPEED: u32 = 10;

/// A game in progress and what the player is looking at.
pub struct App {
    game: Game,
    director: Director,
    scenario: String,
    colour: bool,
    centre: (i32, i32),
    /// A quoted building scheme awaiting `yes`.
    pending: Option<build::Scheme>,
    news: news::News,
    finished: bool,
    /// Where every command of this game, the player's and the rivals', is written.
    journal: Option<std::path::PathBuf>,
    /// The clock has been stopped by the player.
    paused: bool,
    /// How many times faster than the level's pace the player runs the clock.
    speed: u32,
    /// The year on whose first day the standings are final.
    judged_in: u16,
    /// The final standings, once the day has come.
    verdict: Option<String>,
    /// News of the final standings not yet shown to the player.
    unannounced: Option<String>,
    /// The last numbered list of ideas; `None` once an idea has been taken.
    offers: Vec<Option<advice::Offer>>,
    /// The words of that list: what each idea is, then its cost and worth.
    listed: Vec<(String, String)>,
    /// Monthly traffic returns, from which improvements are priced.
    books: books::Books,
    /// Whether replies may include the drawn text map; a windowed front end has its own.
    pictures: bool,
}

const HELP: &str = "\
LOOK      map [place]      pan n|s|e|w     ideas           idea <number>    test <number>    places [word]   info <place>
          stations         trains          money           rivals          locos
BUILD     service <from> <to> <goods> [wagons]   quote a line, stations and a train, then `yes`
          line <from> <to> [rail]                quote line and stations only
          station <place> [halt|depot|terminal]  enlarge <station>
          signal <x> <y>   siding <x> <y>        relay <wooden|iron|steel> [station station]
          demolish line <station> <station>      demolish station <station>
          double <station> <station>             oneway <station> <station>
          track <x> <y> <x> <y> [rail]           one straight piece, tunnelling if need be
TRAINS    buy <station> <engine#> <wagons> <goods>     orders <train#> <station> <station>.. [full]
          sell <train#>    fit <train#> <upgrade#>
          couple <train#> <load>                 change its wagons
          A load is goods, or a list with wagon numbers: passengers:3,mail:1
MONEY     borrow <amount>  repay <amount>  tariff <percent>
TIME      day | week | month | year | run <days> | watch <days>
CLOCK     pause   resume   speed <1-10>    (above the Level level it runs while you think)
GAME      save <file>      load <file>     help            quit

Places and stations may be named by any part of their name (quote names with spaces) or, for
stations, by number, such as s2. Coordinates are those shown along the map's edges.";

impl App {
    /// A new game, or `None` for an unknown scenario.
    #[must_use]
    pub fn new(scenario: &str, seed: u64, colour: bool) -> Option<Self> {
        let game = rail_data::new_game(scenario, seed)?;
        let director = Director::new(&game, false);
        let sc = rail_data::scenario(scenario)?;
        let centre = sc.cities.get(2).map_or((0, 0), |c| (c.x, c.y));
        Some(Self {
            game,
            director,
            scenario: scenario.to_string(),
            colour,
            centre,
            pending: None,
            news: news::News::default(),
            finished: false,
            journal: None,
            paused: false,
            speed: 1,
            judged_in: JUDGED_IN,
            verdict: None,
            unannounced: None,
            offers: Vec::new(),
            listed: Vec::new(),
            books: books::Books::default(),
            pictures: true,
        })
    }

    /// Keeps a record of the game in a file, rewritten as play goes on. It is an ordinary save:
    /// it can be loaded, replayed and analysed.
    ///
    /// # Errors
    /// The file cannot be written.
    pub fn keep_journal(&mut self, path: std::path::PathBuf) -> std::io::Result<()> {
        std::fs::write(&path, self.game.save(&self.scenario).to_text())?;
        self.journal = Some(path);
        Ok(())
    }

    fn write_journal(&mut self) {
        if let Some(path) = &self.journal {
            // A full disk must not end the game; say so once and stop trying.
            if let Err(e) = std::fs::write(path, self.game.save(&self.scenario).to_text()) {
                eprintln!("the game log could not be written: {e}");
                self.journal = None;
            }
        }
    }

    /// Milliseconds of the player's thinking that make one day of the game; `None` if the level,
    /// or the player, holds the clock still.
    #[must_use]
    pub fn day_millis(&self) -> Option<u64> {
        let millis: u64 = match self.level() {
            "rising" => 1_000,
            "steep" => 600,
            "summit" => 400,
            _ => return None,
        };
        (!self.paused).then_some(millis / u64::from(self.speed.max(1)))
    }

    /// How many times faster than usual the clock is set to run.
    #[must_use]
    pub fn speed(&self) -> u32 {
        self.speed
    }

    /// Changes the year in which the game is judged, for short games.
    pub fn judge_in(&mut self, year: u16) {
        self.judged_in = year;
    }

    /// The year in which the game is judged.
    #[must_use]
    pub fn judged_in(&self) -> u16 {
        self.judged_in
    }

    /// The final standings, once, for a front end to make a show of.
    pub fn take_announcement(&mut self) -> Option<String> {
        self.unannounced.take()
    }

    /// A line saying whether the standings are final.
    #[must_use]
    pub fn standing(&self) -> String {
        if self.verdict.is_some() {
            format!(
                "Final standings were taken on 1 January {}.",
                self.judged_in
            )
        } else {
            format!(
                "Standings so far: the game is judged on 1 January {}.",
                self.judged_in
            )
        }
    }

    /// Takes the final standings and stops the clock.
    fn judge(&mut self) {
        let companies = &self.game.world().companies;
        let mut table: Vec<(i64, u32, &str)> = (0u32..)
            .zip(companies)
            .map(|(id, c)| (self.game.net_worth(id), id, c.name))
            .collect();
        table.sort_by_key(|&(worth, id, _)| (std::cmp::Reverse(worth), id));
        let won = table.first().is_some_and(|first| first.1 == ME);
        let mut out = format!(
            "1 January {}: the game is judged. {}\n",
            self.judged_in,
            if won {
                "You have won."
            } else {
                "You have been beaten."
            }
        );
        for (place, (worth, _, name)) in table.iter().enumerate() {
            let _ = writeln!(out, "  {}. {name}  {}", place + 1, self.money(*worth));
        }
        self.verdict = Some(out.clone());
        self.unannounced = Some(out);
        self.paused = true;
    }

    fn clock_ticks(&self, elapsed: std::time::Duration) -> Option<u64> {
        let per_day = u128::from(self.day_millis()?.max(1));
        let ticks = elapsed.as_millis() * u128::from(TICKS_PER_DAY) / per_day;
        Some(
            u64::try_from(ticks)
                .unwrap_or(u64::MAX)
                .min(MAX_IDLE_DAYS * TICKS_PER_DAY),
        )
    }

    /// Runs the clock on screen while the player is at the prompt. False once it has stood idle
    /// for as long as it will run alone, or when it is stopped.
    pub fn run_clock(&mut self, elapsed: std::time::Duration, idle: std::time::Duration) -> bool {
        let Some(ticks) = self.clock_ticks(elapsed) else {
            return false;
        };
        if idle >= IDLE_LIMIT {
            return false;
        }
        self.advance(ticks);
        self.write_journal();
        true
    }

    /// One line, under eighty columns: the date, money, trains and the latest headline.
    #[must_use]
    pub fn status_line(&self, running: bool) -> String {
        let w = self.game.world();
        let cash = w.companies.first().map_or(0, |c| c.cash);
        let trains = w.trains.values().filter(|t| t.owner == ME).count();
        let line = format!(
            "{} day {:>3} {:02}:00  cash {}  worth {}  trains {trains}  {}",
            self.game.year(),
            self.game.day_of_year() + 1,
            w.tick % TICKS_PER_DAY / (TICKS_PER_DAY / 24),
            self.money(cash),
            self.money(self.game.net_worth(ME)),
            if !running {
                "[clock stopped]"
            } else {
                self.news.latest()
            },
        );
        line.chars().take(79).collect()
    }

    /// Lets the game run for the time the player spent before giving a command, and reports what
    /// happened if a day or more went by.
    pub fn pass_time(&mut self, thought: std::time::Duration) -> Option<String> {
        let ticks = self.clock_ticks(thought)?;
        if ticks < TICKS_PER_DAY {
            self.advance(ticks);
            self.write_journal();
            return None;
        }
        let days = ticks / TICKS_PER_DAY;
        self.advance(ticks - days * TICKS_PER_DAY);
        let out = self.run_days(days);
        self.write_journal();
        Some(format!("While you were thinking:\n{out}"))
    }

    /// Leaves the drawn text map out of the opening screen and the reply to `load`.
    pub const fn without_pictures(&mut self) {
        self.pictures = false;
    }

    /// Lets `elapsed` of the player's time pass on the game's clock, without writing the log:
    /// for front ends which draw many times a second. False if the clock is standing still.
    pub fn tick_clock(&mut self, elapsed: std::time::Duration) -> bool {
        let Some(ticks) = self.clock_ticks(elapsed) else {
            return false;
        };
        self.advance(ticks);
        true
    }

    /// Writes the game log now.
    pub fn save_journal(&mut self) {
        self.write_journal();
    }

    /// The newest headline.
    #[must_use]
    pub fn headline(&self) -> &str {
        self.news.latest()
    }

    /// An amount of pence or cents as the player sees it.
    #[must_use]
    pub fn format_money(&self, amount: i64) -> String {
        self.money(amount)
    }

    /// The game being played.
    #[must_use]
    pub const fn game(&self) -> &Game {
        &self.game
    }

    /// True once the player has quit.
    #[must_use]
    pub const fn finished(&self) -> bool {
        self.finished
    }

    /// The opening screen.
    #[must_use]
    pub fn welcome(&self) -> String {
        let map = if self.pictures {
            format!("{}\n\n", self.map_view())
        } else {
            String::new()
        };
        format!(
            "{map}You run {} from {}, on the {} level. Rivals are building too.\n\
             Start with `ideas`, then `idea 1` to do the first of them, then `month`.\n\
             `help` lists every command.",
            self.my_name(),
            self.game.year(),
            self.level(),
        )
    }

    fn level(&self) -> &str {
        self.scenario.split_once('@').map_or("rising", |s| s.1)
    }

    fn my_name(&self) -> &'static str {
        self.game.world().companies.first().map_or("", |c| c.name)
    }

    /// The prompt: date and cash.
    #[must_use]
    pub fn prompt(&self) -> String {
        let cash = self.game.world().companies.first().map_or(0, |c| c.cash);
        format!(
            "{} day {} | {}> ",
            self.game.year(),
            self.game.day_of_year() + 1,
            self.money(cash)
        )
    }

    /// For `watch`: the days to cover and the number of pictures.
    #[must_use]
    pub fn watch_request(&self, line: &str) -> Option<(u64, u64)> {
        let mut words = line.split_whitespace();
        if words.next()? != "watch" {
            return None;
        }
        let days = words
            .next()
            .and_then(|d| d.parse().ok())
            .unwrap_or(5)
            .clamp(1, 60);
        // A picture for every two hours of the game.
        Some((days, days * 12))
    }

    /// Advances one picture's worth of time and draws it.
    pub fn watch_frame(&mut self, days: u64, frames: u64) -> String {
        self.advance(days * TICKS_PER_DAY / frames.max(1));
        self.write_journal();
        format!("{}\n{}", self.map_view(), self.prompt())
    }

    fn advance(&mut self, ticks: u64) {
        let now = self.game.world().tick;
        let mut end = now.saturating_add(ticks);
        // Time stops on judgement day, so that the standings are taken exactly then.
        let years = u64::from(self.judged_in.saturating_sub(self.game.world().start_year));
        let day = years * TICKS_PER_YEAR;
        let judging = self.verdict.is_none() && now < day && end >= day;
        if judging {
            end = day;
        }
        while self.game.world().tick < end {
            let report = self.director.step(&mut self.game, end);
            self.news.take(&self.game, report);
            self.books.note(&self.game);
        }
        if judging {
            self.judge();
        }
    }

    fn run_days(&mut self, days: u64) -> String {
        let days = days.clamp(1, MAX_RUN_DAYS);
        let before = self.game.world().companies.first().map_or(0, |c| c.cash);
        self.advance(days * TICKS_PER_DAY);
        let after = self.game.world().companies.first().map_or(0, |c| c.cash);
        let mut out = std::mem::take(&mut self.news).digest(self);
        let _ = write!(
            out,
            "{days} day(s) pass. Cash {} ({})",
            self.money(after),
            self.signed(after - before)
        );
        out
    }

    /// Carries out one command line and returns what to show.
    pub fn execute(&mut self, line: &str) -> String {
        self.attempt(line).unwrap_or_else(|e| e)
    }

    /// As [`Self::execute`], but telling a refusal apart from a reply.
    ///
    /// # Errors
    /// Why the command was not carried out.
    pub fn attempt(&mut self, line: &str) -> Result<String, String> {
        let words = text::words(line);
        let Some((verb, rest)) = words.split_first() else {
            return Ok(String::new());
        };
        let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
        let result = self.dispatch(verb, &rest);
        self.write_journal();
        result
    }

    fn dispatch(&mut self, verb: &str, args: &[&str]) -> Result<String, String> {
        let number = |i: usize| -> Result<i64, String> {
            args.get(i)
                .and_then(|a| a.parse().ok())
                .ok_or_else(|| format!("`{verb}` needs a number; see `help`"))
        };
        let out = match verb {
            "help" | "?" => HELP.to_string(),
            "quit" | "exit" => {
                self.finished = true;
                "The books are closed.".to_string()
            }
            "map" | "m" => {
                if let Some(name) = args.first() {
                    self.centre = self.place(name)?.1;
                }
                self.map_view()
            }
            "pan" => {
                let (dx, dy) = match args.first() {
                    Some(&"n") => (0, -12),
                    Some(&"s") => (0, 12),
                    Some(&"w") => (-30, 0),
                    Some(&"e") => (30, 0),
                    _ => return Err("pan n, s, e or w".into()),
                };
                let t = &self.game.world().terrain;
                self.centre = (
                    (self.centre.0 + dx).clamp(0, t.w - 1),
                    (self.centre.1 + dy).clamp(0, t.h - 1),
                );
                self.map_view()
            }
            "pause" => match self.level() {
                "steep" | "summit" => {
                    return Err("the clock does not stop for you at this level".into());
                }
                _ => {
                    self.paused = true;
                    "The clock is stopped.".to_string()
                }
            },
            "speed" => {
                let speed = u32::try_from(number(0)?)
                    .ok()
                    .filter(|s| (1..=MAX_SPEED).contains(s))
                    .ok_or_else(|| format!("speed is from 1 to {MAX_SPEED}"))?;
                self.speed = speed;
                format!("The clock runs at {speed} times its usual pace.")
            }
            "resume" => {
                self.paused = false;
                "The clock is running.".to_string()
            }
            // "ides" is a likely slip of the fingers.
            "test" => self.test_idea(number(0)?)?,
            "ideas" | "idea" | "ides" | "do" => match args.first() {
                Some(_) => self.take_idea(number(0)?)?,
                None => self.ideas(),
            },
            "places" => self.places(args.first().copied()),
            "info" => self.info(args.first().ok_or("info <place>")?)?,
            "stations" => self.stations(),
            "trains" => self.trains(),
            "money" => self.accounts(),
            "rivals" => self.rivals(),
            "locos" => self.locos(),
            "service" => {
                let [from, to, goods, ..] = args else {
                    return Err("service <from> <to> <goods> [wagons]".into());
                };
                let wagons = args.get(3).map(|_| number(3)).transpose()?;
                self.quote(from, to, Some((goods, wagons)), None)?
            }
            "line" => {
                let [from, to, ..] = args else {
                    return Err("line <from> <to> [rail]".into());
                };
                self.quote(from, to, None, args.get(2).copied())?
            }
            "yes" | "y" => self.confirm()?,
            "signal" | "siding" => {
                let tile = (small(number(0)?)?, small(number(1)?)?);
                self.signal_or_siding(verb == "siding", tile)?
            }
            "station" => self.found(
                args.first().ok_or("station <place> [size]")?,
                args.get(1).copied(),
            )?,
            "relay" => self.relay(
                args.first().ok_or("relay <rail> [station station]")?,
                args.get(1..).unwrap_or(&[]),
            )?,
            "demolish" => self.demolish(args)?,
            "double" | "oneway" => {
                let [from, to] = args else {
                    return Err(format!("{verb} <station> <station>"));
                };
                if verb == "double" {
                    self.double(from, to)?
                } else {
                    self.one_way(from, to)?
                }
            }
            "track" => {
                let from = (small(number(0)?)?, small(number(1)?)?);
                let to = (small(number(2)?)?, small(number(3)?)?);
                self.lay(from, to, args.get(4).copied())?
            }
            "enlarge" => self.enlarge(args.first().ok_or("enlarge <station>")?)?,
            "buy" => {
                let [station, _, _, goods] = args else {
                    return Err("buy <station> <engine#> <wagons> <goods>".into());
                };
                self.buy(station, number(1)?, number(2)?, goods)?
            }
            "couple" => {
                let [_, load] = args else {
                    return Err("couple <train#> <goods:n,goods:n...>".into());
                };
                self.couple(number(0)?, load)?
            }
            "orders" => self.orders(number(0)?, args.get(1..).unwrap_or(&[]))?,
            "sell" => {
                let train = small(number(0)?)?;
                self.send(Command::SellTrain { train }, "Sold.")?
            }
            "fit" => {
                let (train, upgrade) = (small(number(0)?)?, small(number(1)?)?);
                self.send(Command::UpgradeTrain { train, upgrade }, "Fitted.")?
            }
            "borrow" => {
                let amount = number(0)?.saturating_mul(100);
                self.send(Command::TakeLoan { amount }, "The bank obliges.")?
            }
            "repay" => {
                let amount = number(0)?.saturating_mul(100);
                self.send(Command::RepayLoan { amount }, "Repaid.")?
            }
            "tariff" => {
                let bp = number(0)?.saturating_mul(100);
                self.send(Command::SetTariff { bp }, "Rates posted.")?;
                let full = rail_core::pricing::willing_bp(bp) / 100;
                if full < 100 {
                    format!(
                        "Rates posted. At that price only {full}% of goods and travellers will come."
                    )
                } else {
                    "Rates posted.".into()
                }
            }
            "day" | "d" => self.run_days(1),
            "week" | "w" => self.run_days(7),
            "month" => self.run_days(30),
            "year" => self.run_days(365),
            "run" => {
                let days = u64::try_from(number(0)?).map_err(|_| "run <days>")?;
                self.run_days(days)
            }
            "save" => {
                let file = args.first().ok_or("save <file>")?;
                std::fs::write(file, self.game.save(&self.scenario).to_text())
                    .map_err(|e| format!("could not save: {e}"))?;
                format!("Saved to {file}.")
            }
            "load" => self.load(args.first().ok_or("load <file>")?)?,
            _ => return Err(format!("unknown command `{verb}`; try `help`")),
        };
        Ok(out)
    }

    fn send(&mut self, cmd: Command, done: &str) -> Result<String, String> {
        self.game.submit(ME, cmd).map_err(text::refusal)?;
        Ok(done.to_string())
    }

    fn load(&mut self, file: &str) -> Result<String, String> {
        let body = std::fs::read_to_string(file).map_err(|e| format!("could not read: {e}"))?;
        let save = SaveGame::from_text(&body).map_err(|e| format!("not a usable save: {e:?}"))?;
        let sc = rail_data::scenario(&save.scenario).ok_or("the save names an unknown scenario")?;
        let mut books = books::Books::default();
        let defs = rail_data::definitions_for(&sc);
        let game = Game::replay_watched(defs, &sc, &save, |g, _| books.note(g))
            .map_err(|e| format!("the save does not replay: {e:?}"))?;
        self.director = Director::new(&game, false);
        self.game = game;
        self.verdict = None;
        self.unannounced = None;
        self.scenario = save.scenario;
        self.pending = None;
        self.offers.clear();
        self.listed.clear();
        self.books = books;
        self.news = news::News::default();
        Ok(if self.pictures {
            format!("Loaded {file}.\n{}", self.map_view())
        } else {
            format!("Loaded {file}.")
        })
    }
}

fn small<T: TryFrom<i64>>(n: i64) -> Result<T, String> {
    T::try_from(n).map_err(|_| format!("{n} is out of range"))
}
