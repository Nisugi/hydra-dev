//! `hydra-tui`: this terminal attached to Hydra, which draws its screen.
//!
//! ```text
//! hydra-tui [GAME:Name] [--in <dir>] [--kitty]
//! ```
//!
//! A console program of its own, beside `hydra`: the shell waits on it and
//! leaves it the terminal's keys and mouse, here or over SSH, where Hydra
//! itself, a program with windows, is not waited on.
//!
//! Hydra is asked for a screen on the data folder's loopback port
//! (`hydra_tui::ask`); when it is not running, `hydra serve --detach` beside
//! this program starts it, resting in the background with its tray, and
//! this terminal attaches once it answers. Named, the screen opens on that
//! character. Leaving (Ctrl+Q), or closing the terminal, leaves every
//! character playing.
//!
//! `--in` runs from that directory, where the data folder is: over SSH the
//! shell starts elsewhere. `--kitty` speaks the kitty keyboard protocol
//! even where the terminal is not recognised as one that does: the numpad's
//! own keys over SSH from a terminal that speaks it.

use std::path::PathBuf;
use std::process::{Command, ExitCode};

/// How to run it.
const USAGE: &str = "hydra-tui [GAME:Name] [--in <dir>] [--kitty]";

/// The arguments read.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    seat: Option<String>,
    dir: Option<PathBuf>,
    kitty: bool,
}

impl Asked {
    /// Read `args`, everything after the program's name.
    fn read(args: &[String]) -> Result<Self, String> {
        let mut asked = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--in" => asked.dir = args.next().map(PathBuf::from),
                "--kitty" => asked.kitty = true,
                other if other.starts_with("--") => return Err(format!("`{other}`: {USAGE}")),
                other => asked.seat = Some(other.to_owned()),
            }
        }
        Ok(asked)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// Attach this terminal to Hydra, started first when it is not running.
/// What the screen said as it closed.
fn run(args: &[String]) -> Result<String, String> {
    let asked = Asked::read(args)?;
    if let Some(dir) = &asked.dir {
        std::env::set_current_dir(dir)
            .map_err(|why| format!("Hydra cannot run in {}: {why}", dir.display()))?;
    }
    let data = hydra_tui::ask::data_dir();
    if !hydra_tui::ask::running(&data) {
        start_hydra()?;
    }
    let stream = hydra_tui::ask::ask(&data, asked.seat.as_deref())?;
    hydra_tui::client::attach(stream, asked.kitty)
}

/// Hydra started from beside this program, resting in the background: its
/// `serve --detach` starts it and leaves.
fn start_hydra() -> Result<(), String> {
    let here =
        std::env::current_exe().map_err(|why| format!("hydra-tui cannot find itself: {why}"))?;
    let hydra = here.with_file_name(format!("hydra{}", std::env::consts::EXE_SUFFIX));
    let status = Command::new(&hydra)
        .args(["serve", "--detach"])
        .status()
        .map_err(|why| format!("Hydra ({}) cannot be started: {why}", hydra.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "Hydra ({}) did not start: {status}",
            hydra.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn its_arguments_are_read() {
        assert_eq!(Asked::read(&args("")), Ok(Asked::default()));
        assert_eq!(
            Asked::read(&args("GS3:Ashryn --in G:\\dev\\hydra --kitty")),
            Ok(Asked {
                seat: Some("GS3:Ashryn".to_owned()),
                dir: Some(PathBuf::from("G:\\dev\\hydra")),
                kitty: true,
            })
        );
        assert!(Asked::read(&args("--nope")).is_err());
    }
}
