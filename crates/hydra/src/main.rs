//! Hydra's command line.
//!
//! ```text
//! hydra                                                             the hub
//! hydra login <character> [--account <account>] [--game <code>]   raw stream
//! hydra play  <character> [--account <account>] [--game <code>]   readable text, `;status`
//! hydra gui   [<character>... | <character> [--account <account>] [--game <code>]]   the hub
//! hydra serve [<character>... | <character> [--account <account>] [--game <code>]] [--detach] [--in <dir>]
//!                                                                   resting, no window
//! hydra replay <file.bytes|file.xml> [--summary | --text]
//! ```
//!
//! `--detach` leaves the console and rests in the background, its log in the
//! data folder (`startup.rs`); `--in` runs Hydra from that directory.

mod account;
mod alias_command;
mod bestiary_command;
mod caster_command;
mod commands;
mod connect;
mod connector;
mod gui;
mod highlight_command;
mod history;
mod hotbar_command;
mod instance;
mod inventory_command;
mod lich_command;
mod pages;
mod play;
mod quick_command;
mod relay;
mod render;
mod replay;
mod rest;
mod roster;
mod sorter_command;
mod startup;
mod status;
mod survey_command;
mod table;
mod targetid_command;
mod teams;
mod theme_command;
mod timer_command;
mod travel_command;
#[cfg(windows)]
mod tray;

use std::process::ExitCode;

const USAGE: &str = "usage:
  hydra                                                             the hub
  hydra login <character> [--account <account>] [--game <code>]   raw stream
  hydra play  <character> [--account <account>] [--game <code>]   readable text, `;status`
  hydra gui   [<character>... | <character> [--account <account>] [--game <code>]]   the hub
  hydra serve [<character>... | <character> [--account <account>] [--game <code>]] [--detach] [--in <dir>]
                                                                    resting, no window
  hydra replay <file.bytes|file.xml> [--summary | --text]";

fn main() -> ExitCode {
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
        None => gui::run(&runtime, Vec::new(), true),
        Some("gui") => match connect::Target::many(&args[1..]) {
            Ok(targets) => gui::run(&runtime, targets, true),
            Err(e) => Err(e),
        },
        Some("serve") => serve(&runtime, &args[1..]),
        Some("replay") => match args.get(1) {
            Some(file) => {
                replay::replay(std::path::Path::new(file), replay::Show::from_args(&args))
            }
            None => Err(USAGE.to_string()),
        },
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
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
        return startup::detach(&serve.rest);
    }
    let targets = connect::Target::many(&serve.rest)?;
    gui::run(runtime, targets, false)
}
