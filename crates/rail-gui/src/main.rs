//! The windowed game. All decisions are in the library; this file draws and reads the mouse and
//! keyboard.

use rail_gui::{Session, Window};
use std::process::ExitCode;

const USAGE: &str = "usage: railbaron-gui [--scenario england|usa] [--level level|rising|steep|summit] [--seed N] [--no-log] [--open rivals,ideas,trains,money,engines,key]";

/// What the command line asked for.
struct Options {
    scenario: String,
    level: String,
    seed: u64,
    log: bool,
    /// Commands to run before the window opens, separated by `;`.
    run: String,
    /// Separate windows to open at the start, separated by commas.
    open: String,
    /// For a picture: rest the mouse on this town.
    point: Option<String>,
    /// Write a picture of the window to this file and leave; for checking the drawing.
    shot: Option<std::path::PathBuf>,
}

fn options() -> Option<Options> {
    let mut o = Options {
        scenario: "england".into(),
        level: "rising".into(),
        seed: 1,
        log: true,
        run: String::new(),
        shot: None,
        point: None,
        open: String::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--scenario" => o.scenario = args.next()?,
            "--level" => o.level = args.next()?,
            "--seed" => o.seed = args.next()?.parse().ok()?,
            "--no-log" => o.log = false,
            "--run" => o.run = args.next()?,
            "--open" => o.open = args.next()?,
            "--point" => o.point = Some(args.next()?),
            "--shot" => o.shot = Some(args.next()?.into()),
            _ => return None,
        }
    }
    Some(o)
}

fn main() -> ExitCode {
    let Some(o) = options() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let Some(mut session) = Session::new(&o.scenario, &o.level, o.seed) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if o.log && o.shot.is_none() {
        session.start_log(&o.scenario, &o.level, o.seed);
    }
    for line in o.run.split(';') {
        session.command(line);
    }
    let native = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Railbaron")
            .with_inner_size([1280.0, 820.0]),
        ..Default::default()
    };
    let mut window = Window::new(session);
    window.shot = o.shot;
    window.point = o.point;
    for name in o.open.split(',').filter(|n| !n.is_empty()) {
        if !window.panes.open(name) {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    // A quoted price left by `--run` is asked about, as it would be from a menu.
    if window.session.app.awaiting() {
        let quote = window.session.reply.clone();
        window.dialog = Some(rail_gui::Dialog::Quote(quote));
    }
    match eframe::run_native("railbaron", native, Box::new(move |_| Ok(Box::new(window)))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("the window could not be opened: {e}");
            ExitCode::FAILURE
        }
    }
}
