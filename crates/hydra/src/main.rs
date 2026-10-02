//! Hydra's command line.
//!
//! ```text
//! hydra login <character> [--account <account>] [--game <code>]
//! ```

mod account;
mod connect;

use std::process::ExitCode;

const USAGE: &str = "usage: hydra login <character> [--account <account>] [--game <code>]";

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
        Some("login") => match connect::Target::from_args(&args[1..]) {
            Ok(target) => runtime.block_on(connect::login(target)),
            Err(e) => Err(e),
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
