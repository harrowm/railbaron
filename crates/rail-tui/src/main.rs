//! The terminal game: reads a line, carries it out, prints the result. All the logic is in the
//! library so that whole sessions can be tested.

use rail_tui::App;
use std::io::{BufRead, Write};
use std::process::ExitCode;

const USAGE: &str = "usage: railbaron [--scenario england|usa] [--level level|rising|steep|summit] [--seed N] [--plain] [--no-log]";

fn main() -> ExitCode {
    let (mut scenario, mut seed, mut colour) = (String::from("england"), 1u64, true);
    let mut level = String::from("rising");
    let mut log = true;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let ok = match flag.as_str() {
            "--scenario" => args.next().map(|v| scenario = v).is_some(),
            "--seed" => args
                .next()
                .and_then(|v| v.parse().ok())
                .map(|v| seed = v)
                .is_some(),
            "--level" => args.next().map(|v| level = v).is_some(),
            "--no-log" => {
                log = false;
                true
            }
            "--plain" => {
                colour = false;
                true
            }
            _ => false,
        };
        if !ok {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    let Some(mut app) = App::new(&format!("{scenario}@{level}"), seed, colour) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let mut out = std::io::stdout();
    if log {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let path = std::path::PathBuf::from(format!("logs/{now}-{scenario}-{level}-{seed}.sav"));
        match std::fs::create_dir_all("logs").and_then(|()| app.keep_journal(path.clone())) {
            Ok(()) => eprintln!("This game is logged to {}", path.display()),
            Err(e) => eprintln!("this game is not being logged: {e}"),
        }
    }
    let mut lines = std::io::stdin().lock().lines();
    // A closed pipe simply ends the game.
    if writeln!(out, "{}", app.welcome()).is_err() {
        return ExitCode::SUCCESS;
    }
    while !app.finished() {
        if write!(out, "{}", app.prompt())
            .and_then(|()| out.flush())
            .is_err()
        {
            break;
        }
        let asked = std::time::Instant::now();
        let Some(Ok(line)) = lines.next() else { break };
        // The world does not wait: time has passed while the player was typing.
        if let Some(news) = app.pass_time(asked.elapsed()) {
            if writeln!(out, "{news}").is_err() {
                break;
            }
        }
        if let Some((days, frames)) = app.watch_request(&line) {
            for _ in 0..frames {
                let frame = app.watch_frame(days, frames);
                if writeln!(out, "\x1b[2J\x1b[H{frame}").is_err() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            continue;
        }
        if writeln!(out, "{}", app.execute(&line)).is_err() {
            break;
        }
    }
    ExitCode::SUCCESS
}
