//! Hydra's command line.
//!
//! ```text
//! hydra                                                             the hub
//! hydra login <character> [--account <account>] [--game <code>]   raw stream
//! hydra play  <character> [--account <account>] [--game <code>]   readable text, `;status`
//! hydra gui   [<character>... | <character> [--account <account>] [--game <code>]]   the hub
//! hydra serve [<character>... | <character> [--account <account>] [--game <code>]] [--detach] [--in <dir>] [--web <port>]
//!                                                                   resting, no window
//! hydra replay <file.bytes|file.xml> [--summary | --text]
//! ```
//!
//! `--detach` leaves the console and rests in the background, its log in the
//! data folder (`startup.rs`); `--in` runs Hydra from that directory; `--web`
//! serves the web page on that port for the run, whatever its setting.
//! `--again`, `--open` and `--resume` are for Hydra's own use: starting
//! fresh, it starts the next process with `--again`; restarting, with
//! `--open` as well, the hub opened at once, and a `--resume` for each
//! character to start again (`gui.rs`).

// No console window of Hydra's own: started from a shortcut or by a double
// click, only the hub or a play window appears. Started from a terminal, the
// typed modes write to that terminal, attached in `main`.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod attention;
mod connect;
// The table and the commands, where the binary's own once were.
use hydra_table::{account, commands, connector, lich_command, relay, session, table};

mod gui;
mod instance;
mod play;
mod render;
mod replay;
mod rest;
mod started;
mod startup;
mod status;
mod terminal;
#[cfg(windows)]
mod tray;
mod update;

use std::process::ExitCode;

const USAGE: &str = "usage:
  hydra                                                             the hub
  hydra login <character> [--account <account>] [--game <code>]   raw stream
  hydra play  <character> [--account <account>] [--game <code>]   readable text, `;status`
  hydra gui   [<character>... | <character> [--account <account>] [--game <code>]]   the hub
  hydra serve [<character>... | <character> [--account <account>] [--game <code>]] [--detach] [--in <dir>] [--web <port>]
                                                                    resting, no window
  hydra replay <file.bytes|file.xml> [--summary | --text]
  hydra import <file.bytes|lich log.xml|folder>...                  recordings and Lich's logs into the ledger: hunts and experience
  hydra lookout seed                                                the player logs taught to the lookout, Hydra stopped
  hydra chunks learn                                                the chunk kinds learned again from the recordings, Hydra stopped";

fn main() -> ExitCode {
    // Where this program is, found before an update can rename it aside.
    let _ = startup::exe();
    started::begin();
    // Started in the background, it takes no terminal's console: closing
    // that terminal would close it.
    if !startup::detached() {
        attach_console();
    }
    if let Err(why) = startup::in_the_apps_home() {
        eprintln!("{why}");
        return ExitCode::FAILURE;
    }
    // Counting what each part of Hydra holds, in a build with `measure`:
    // what the main thread and the runtime's threads make outside every
    // other part is counted as theirs.
    hydra_mem::start();
    hydra_mem::thread(hydra_mem::Part::MainThread);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .on_thread_start(|| hydra_mem::thread(hydra_mem::Part::Background))
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("cannot start the async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = match args.first().map(String::as_str) {
        Some("login") => match connect::Target::from_args(&args[1..]) {
            Ok(target) => runtime.block_on(connect::run(target)),
            Err(e) => Err(e),
        },
        Some("play") => match connect::Target::from_args(&args[1..]) {
            Ok(target) => runtime.block_on(play::run(target)),
            Err(e) => Err(e),
        },
        None => gui::run(&runtime, Vec::new(), true, gui::Told::default(), Vec::new()),
        Some("gui") => match connect::Target::many(&args[1..]) {
            Ok(targets) => gui::run(&runtime, targets, true, gui::Told::default(), Vec::new()),
            Err(e) => Err(e),
        },
        Some("serve") => serve(&runtime, &args[1..]),
        // A program with windows is not waited on by the shell, which keeps
        // the terminal's keys: the terminal is a console program's.
        Some("tui") => Err("The terminal is hydra-tui: run `hydra-tui`.".to_owned()),
        Some("import") if args.len() > 1 => runtime.block_on(async {
            hydra_import::import(&account::data_dir(), &args[1..], &mut |line| {
                println!("{line}");
            })
            .await
        }),
        Some("lookout") if args.get(1).map(String::as_str) == Some("seed") => lookout_seed(),
        Some("chunks") if args.get(1).map(String::as_str) == Some("learn") => chunks_learn(),
        Some("replay") => match args.get(1) {
            Some(file) => {
                replay::replay(std::path::Path::new(file), replay::Show::from_args(&args))
            }
            None => Err(USAGE.to_string()),
        },
        _ => Err(USAGE.to_string()),
    };
    // `login` and `play` read the terminal on a thread the runtime would
    // otherwise wait for at its drop, until Enter is pressed.
    if matches!(args.first().map(String::as_str), Some("login" | "play")) {
        runtime.shutdown_background();
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// `hydra lookout seed`: every day of the player logs not yet taught to the
/// lookout, taught, with Hydra stopped -- a Hydra running holds the lookout
/// it learned and would write it over what the seeding learned.
fn lookout_seed() -> Result<(), String> {
    let data = account::data_dir();
    let _held = match instance::claim(&data)? {
        instance::Claim::First(held, _) => held,
        instance::Claim::Running => {
            return Err(
                "Hydra is running on this data folder: shut it down, then seed the lookout."
                    .to_owned(),
            );
        }
    };
    let seeded = hydra_session::lookout_seed::seed(
        &hydra_net::log_dir(),
        &data,
        &hydra_net::date_dir(),
        &mut |line| println!("{line}"),
    )?;
    if seeded.is_empty() {
        println!("No player logs to teach the lookout from.");
    }
    for game in seeded {
        let days = game.days.map_or_else(
            || "no new days".to_owned(),
            |(first, last)| format!("{first} to {last}"),
        );
        println!(
            "{}: {} lines of {} ({days}); {} learned, {} still learning, {} bytes.",
            game.game,
            game.lines,
            game.characters.join(", "),
            game.counts.learned,
            game.counts.learning,
            game.counts.bytes
        );
    }
    Ok(())
}

/// `hydra chunks learn`: each game's chunk kinds learned afresh from every
/// recording in the logs folder, with Hydra stopped -- a Hydra running holds
/// the tables it learned and would write them over what this learned.
fn chunks_learn() -> Result<(), String> {
    let data = account::data_dir();
    let _held = match instance::claim(&data)? {
        instance::Claim::First(held, _) => held,
        instance::Claim::Running => {
            return Err(
                "Hydra is running on this data folder: shut it down, then learn the chunk kinds."
                    .to_owned(),
            );
        }
    };
    let rules = hydra_session::stream_rules::Rules::load(&data)?;
    let rules = hydra_session::stream_rules::StreamRules::new(&rules).0;
    let learned = hydra_session::chunk_kinds::learn::learn(
        &hydra_net::log_dir(),
        &data,
        &rules,
        &mut |line| println!("{line}"),
    )?;
    if learned.is_empty() {
        println!("No recordings to learn the chunk kinds from.");
    }
    for game in learned {
        println!(
            "{}: {} recordings, {} chunks; {} sentences counted.",
            game.game, game.files, game.chunks, game.sentences
        );
    }
    Ok(())
}

/// `hydra serve`: from the directory `--in` says, resting here, or started
/// again in the background with `--detach`.
fn serve(runtime: &tokio::runtime::Runtime, args: &[String]) -> Result<(), String> {
    let serve = startup::Serve::read(args);
    if let Some(dir) = &serve.dir {
        std::env::set_current_dir(dir)
            .map_err(|why| format!("Hydra cannot run in {}: {why}", dir.display()))?;
    }
    if serve.detach {
        return startup::detach(&serve.args());
    }
    let targets = connect::Target::many(&serve.rest)?;
    let told = gui::Told {
        again: serve.again,
        web: serve.web,
    };
    gui::run(runtime, targets, serve.open, told, serve.resume)
}

/// The terminal Hydra was started from, if any, taken as its own: without
/// a console of its own, `login`, `play` and `replay` would say nothing.
/// Started by a double click there is none, and nothing is opened.
#[cfg(windows)]
#[allow(unsafe_code)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: a plain call with no pointers; failure only means no parent
    // console, which is the double-click case.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}
