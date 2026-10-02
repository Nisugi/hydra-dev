//! Hydra's command line.
//!
//! ```text
//! hydra login <character> [--account <account>] [--game <code>]   raw stream
//! hydra play  <character> [--account <account>] [--game <code>]   readable text
//! hydra replay <file.bytes|file.xml> [--summary | --text]
//! ```

mod account;
mod connect;
mod render;
mod replay;

use std::process::ExitCode;

const USAGE: &str = "usage:
  hydra login <character> [--account <account>] [--game <code>]   raw stream
  hydra play  <character> [--account <account>] [--game <code>]   readable text
  hydra replay <file.bytes|file.xml> [--summary | --text]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("cannot start the async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = match args.first().map(String::as_str) {
        Some(cmd @ ("login" | "play")) => {
            let view = if cmd == "login" {
                connect::View::Raw
            } else {
                connect::View::Text
            };
            match connect::Target::from_args(&args[1..]) {
                Ok(target) => runtime.block_on(connect::run(target, view)),
                Err(e) => Err(e),
            }
        }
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
