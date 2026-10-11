//! Hydra starting on its own: `hydra serve --detach`, which leaves the
//! console and rests in the background; on Windows, the sign-in entry that
//! runs it; and Hydra starting fresh, which starts the next process so, with
//! `--again` (`rest`).
//!
//! `--in <dir>` says the working directory, which the data folder and the
//! logs are found from: at sign-in the system starts Hydra elsewhere. The
//! sign-in entry is the user's Run key, holding the command that starts
//! Hydra here, in the directory it ran in when the entry was made.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Hydra's own log while it rests with no console, in the data folder.
pub(crate) const LOG: &str = "hydra.log";

/// How long the log may grow before a start begins it afresh.
const LOG_MOST: u64 = 8 * 1024 * 1024;

/// `serve`'s arguments read: whether to detach, the directory said with
/// `--in`, whether Hydra starting fresh started this process (`--again`), the
/// port a team started for the web had the page on (`--web`), and the rest,
/// the characters to start.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Serve {
    pub(crate) detach: bool,
    pub(crate) dir: Option<PathBuf>,
    pub(crate) again: bool,
    pub(crate) web: Option<u16>,
    pub(crate) rest: Vec<String>,
}

impl Serve {
    /// Read `args`, everything after `serve`.
    pub(crate) fn read(args: &[String]) -> Self {
        let mut serve = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--detach" => serve.detach = true,
                "--in" => serve.dir = args.next().map(PathBuf::from),
                "--again" => serve.again = true,
                "--web" => serve.web = args.next().and_then(|port| port.parse().ok()),
                _ => serve.rest.push(arg.clone()),
            }
        }
        serve
    }

    /// What a detached start is told: all of this but `--detach` and
    /// `--in`, the directory being the one it starts in.
    pub(crate) fn args(&self) -> Vec<String> {
        let mut args = self.rest.clone();
        if self.again {
            args.push("--again".to_owned());
        }
        if let Some(port) = self.web {
            args.extend(["--web".to_owned(), port.to_string()]);
        }
        args
    }
}

/// Start `hydra serve` with `args` again, with no console, from the
/// working directory, and leave it running: its log goes to the data
/// folder's [`LOG`].
///
/// # Errors
///
/// The log could not be opened or Hydra could not be started again: why.
pub(crate) fn detach(args: &[String]) -> Result<(), String> {
    let data = crate::account::data_dir();
    std::fs::create_dir_all(&data)
        .map_err(|why| format!("The data folder {} cannot be made: {why}", data.display()))?;
    let path = data.join(LOG);
    let log =
        open_log(&path).map_err(|why| format!("{} cannot be opened: {why}", path.display()))?;
    let exe = std::env::current_exe().map_err(|why| format!("Hydra cannot find itself: {why}"))?;
    let mut command = Command::new(exe);
    command
        .arg("serve")
        .args(args)
        .stdin(Stdio::null())
        .stdout(
            log.try_clone()
                .map_err(|why| format!("{} cannot be shared: {why}", path.display()))?,
        )
        .stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // No console at all, and out of this one's group, so a Ctrl-C here
        // does not reach it.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    command
        .spawn()
        .map_err(|why| format!("Hydra cannot be started again: {why}"))?;
    eprintln!(
        "[hydra] resting in the background; its log is {}",
        path.display()
    );
    Ok(())
}

/// The log, to add to; begun afresh once it has grown past [`LOG_MOST`].
fn open_log(path: &Path) -> std::io::Result<std::fs::File> {
    let long = std::fs::metadata(path).is_ok_and(|kept| kept.len() > LOG_MOST);
    let mut options = OpenOptions::new();
    options.create(true);
    if long {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    options.open(path)
}

/// The command the sign-in entry runs: `exe` resting, detached, in `dir`.
#[cfg(any(windows, test))]
fn sign_in_command(exe: &Path, dir: &Path) -> String {
    format!(
        "{} serve --detach --in {}",
        quoted(exe.display()),
        quoted(dir.display())
    )
}

/// `word`, a path among them, in double quotes, for a Windows command line.
#[cfg(any(windows, test))]
pub(crate) fn quoted(word: impl std::fmt::Display) -> String {
    let word = word.to_string();
    // A backslash before the closing quote would escape it: `G:\` is `G:\.`.
    if word.ends_with('\\') {
        format!("\"{word}.\"")
    } else {
        format!("\"{word}\"")
    }
}

/// The user's Run key, which the system runs at sign-in, and Hydra's entry
/// in it.
#[cfg(windows)]
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const ENTRY: &str = "Hydra";

/// Whether Hydra starts at sign-in.
#[cfg(windows)]
pub(crate) fn starts_at_sign_in() -> bool {
    windows_registry::CURRENT_USER
        .open(RUN)
        .and_then(|key| key.get_string(ENTRY))
        .is_ok()
}

/// Start Hydra at sign-in, resting, as it runs now -- this program, in this
/// directory -- or no longer: what was done, in words.
///
/// # Errors
///
/// The Run key would not change, or Hydra cannot find itself: why.
#[cfg(windows)]
pub(crate) fn start_at_sign_in(on: bool) -> Result<String, String> {
    let key = windows_registry::CURRENT_USER
        .create(RUN)
        .map_err(|why| format!("The sign-in entry cannot be changed: {why}"))?;
    if on {
        let exe =
            std::env::current_exe().map_err(|why| format!("Hydra cannot find itself: {why}"))?;
        let dir = std::env::current_dir()
            .map_err(|why| format!("Hydra cannot find where it runs: {why}"))?;
        key.set_string(ENTRY, sign_in_command(&exe, &dir))
            .map_err(|why| format!("The sign-in entry cannot be made: {why}"))?;
        Ok("Hydra starts at sign-in, resting.".to_owned())
    } else {
        if starts_at_sign_in() {
            key.remove_value(ENTRY)
                .map_err(|why| format!("The sign-in entry cannot be taken away: {why}"))?;
        }
        Ok("Hydra no longer starts at sign-in.".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn serves_arguments_are_read_around_the_characters() {
        assert_eq!(Serve::read(&args("")), Serve::default());
        assert_eq!(
            Serve::read(&args("Nisugi --detach --in G:\\dev\\hydra Ashryn")),
            Serve {
                detach: true,
                dir: Some(PathBuf::from("G:\\dev\\hydra")),
                rest: args("Nisugi Ashryn"),
                ..Serve::default()
            }
        );
        let fresh = Serve {
            again: true,
            web: Some(8040),
            ..Serve::default()
        };
        assert_eq!(Serve::read(&args("--again --web 8040")), fresh);
        assert_eq!(Serve::read(&fresh.args()), fresh, "passed on as read");
    }

    #[test]
    fn the_sign_in_command_quotes_its_paths() {
        assert_eq!(
            sign_in_command(
                Path::new("G:\\dev\\hydra\\target\\release\\hydra.exe"),
                Path::new("G:\\dev\\hydra")
            ),
            "\"G:\\dev\\hydra\\target\\release\\hydra.exe\" serve --detach --in \"G:\\dev\\hydra\""
        );
        assert!(
            sign_in_command(Path::new("C:\\hydra.exe"), Path::new("G:\\"))
                .ends_with("--in \"G:\\.\""),
            "a root's backslash would escape the quote"
        );
    }
}
