//! The windowed game. All decisions are in the library; this file draws and reads the mouse and
//! keyboard.

mod map;
mod shot;
mod window;

use rail_gui::Session;
use std::process::ExitCode;

const USAGE: &str = "usage: railbaron-gui [--scenario england|usa] [--level level|rising|steep|summit] [--seed N] [--no-log]";

/// What the command line asked for.
struct Options {
    scenario: String,
    level: String,
    seed: u64,
    log: bool,
    /// Commands to run before the window opens, separated by `;`.
    run: String,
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
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--scenario" => o.scenario = args.next()?,
            "--level" => o.level = args.next()?,
            "--seed" => o.seed = args.next()?.parse().ok()?,
            "--no-log" => o.log = false,
            "--run" => o.run = args.next()?,
            "--shot" => o.shot = Some(args.next()?.into()),
            _ => return None,
        }
    }
    Some(o)
}

fn start_log(session: &mut Session, o: &Options) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = std::path::PathBuf::from(format!(
        "logs/{now}-{}-{}-{}.sav",
        o.scenario, o.level, o.seed
    ));
    match std::fs::create_dir_all("logs").and_then(|()| session.app.keep_journal(path.clone())) {
        Ok(()) => session.say(&format!("This game is logged to {}", path.display())),
        Err(e) => session.say(&format!("This game is not being logged: {e}")),
    }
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
        start_log(&mut session, &o);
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
    let shot = o.shot;
    match eframe::run_native(
        "railbaron",
        native,
        Box::new(move |_| Ok(Box::new(window::Window::new(session, shot)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("the window could not be opened: {e}");
            ExitCode::FAILURE
        }
    }
}
