//! The terminal game: reads a line, carries it out, prints the result. All the logic is in the
//! library so that whole sessions can be tested.

use rail_app::App;
use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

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
    // A thread does the waiting for the keyboard so that the clock can go on meanwhile.
    let live = colour && std::io::stdin().is_terminal() && out.is_terminal();
    let (send, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    // A closed pipe simply ends the game.
    if writeln!(out, "{}", app.welcome()).is_err() {
        return ExitCode::SUCCESS;
    }
    while !app.finished() {
        // On a terminal with the clock running, a status line above the prompt ticks along.
        let ticking = live && app.day_millis().is_some();
        let prompt = if ticking {
            format!("{}\n> ", app.status_line(true))
        } else {
            app.prompt()
        };
        if write!(out, "{prompt}").and_then(|()| out.flush()).is_err() {
            break;
        }
        let line = if ticking {
            let Some(line) = wait_while_running(&mut app, &lines, &mut out) else {
                break;
            };
            line
        } else {
            let asked = Instant::now();
            let Ok(line) = lines.recv() else { break };
            // The world does not wait: time has passed while the player was typing.
            if let Some(news) = app.pass_time(asked.elapsed()) {
                if writeln!(out, "{news}").is_err() {
                    break;
                }
            }
            line
        };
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
        let mut reply = app.execute(&line);
        if let Some(verdict) = app.take_announcement() {
            reply = format!("{reply}\n{verdict}");
        }
        if writeln!(out, "{reply}").is_err() {
            break;
        }
    }
    ExitCode::SUCCESS
}

/// Keeps the clock and the status line going until a command is typed; `None` at end of input.
fn wait_while_running(
    app: &mut App,
    lines: &Receiver<String>,
    out: &mut impl Write,
) -> Option<String> {
    let started = Instant::now();
    let mut last = started;
    loop {
        match lines.recv_timeout(Duration::from_millis(500)) {
            Ok(line) => return Some(line),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                let running = app.run_clock(now - last, now - started);
                last = now;
                // Save the cursor, rewrite the line above, and put the cursor back, so that a
                // half-typed command is left alone.
                if let Some(verdict) = app.take_announcement() {
                    write!(out, "\n{verdict}\n> ").ok()?;
                }
                let status = app.status_line(running);
                write!(out, "\x1b7\x1b[1A\r\x1b[2K{status}\x1b8")
                    .and_then(|()| out.flush())
                    .ok()?;
            }
        }
    }
}
