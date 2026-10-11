//! `hydra tui`: this terminal attached to Hydra, which draws its screen.
//!
//! ```text
//! hydra tui [GAME:Name] [--in <dir>] [--kitty]
//! ```
//!
//! Hydra is asked for a screen on the data folder's loopback port, as
//! another launch asks for the windows; when it is not running it is
//! started the usual way first, resting in the background with its tray,
//! and this terminal attaches once it answers. Named, the screen opens on
//! that character. Leaving (Ctrl+Q), or closing the terminal, leaves every
//! character playing.
//!
//! `--in` runs from that directory, where the data folder is: over SSH the
//! shell starts elsewhere. `--kitty` speaks the kitty keyboard protocol
//! even where the terminal is not recognised as one that does: the numpad's
//! own keys over SSH from a terminal that speaks it.

use std::path::PathBuf;

/// `tui`'s arguments read.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    seat: Option<String>,
    dir: Option<PathBuf>,
    kitty: bool,
}

impl Asked {
    /// Read `args`, everything after `tui`.
    fn read(args: &[String]) -> Result<Self, String> {
        let mut asked = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--in" => asked.dir = args.next().map(PathBuf::from),
                "--kitty" => asked.kitty = true,
                other if other.starts_with("--") => {
                    return Err(format!(
                        "`{other}`: hydra tui [GAME:Name] [--in <dir>] [--kitty]"
                    ));
                }
                other => asked.seat = Some(other.to_owned()),
            }
        }
        Ok(asked)
    }
}

/// Attach this terminal to Hydra, started first when it is not running.
///
/// # Errors
///
/// The directory, Hydra's start, its answer, or the terminal failed: why.
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let asked = Asked::read(args)?;
    if let Some(dir) = &asked.dir {
        std::env::set_current_dir(dir)
            .map_err(|why| format!("Hydra cannot run in {}: {why}", dir.display()))?;
    }
    let data = crate::account::data_dir();
    if !crate::instance::running(&data) {
        crate::startup::detach(&crate::startup::Serve::default().args())?;
    }
    let stream = crate::instance::ask_tui(&data, asked.seat.as_deref())?;
    let said = hydra_tui::client::attach(stream, asked.kitty)?;
    println!("{said}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn tuis_arguments_are_read() {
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
