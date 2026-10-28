//! Hydra starting on its own: `hydra serve --detach`, which leaves the
//! console and rests in the background; on Windows, the sign-in entry that
//! runs it; and Hydra starting fresh, which starts the next process so, with
//! `--again` (`rest`).
//!
//! `--in <dir>` says the working directory, which the data folder and the
//! logs are found from: at sign-in the system starts Hydra elsewhere. The
//! sign-in entry is the user's Run key, holding the command that starts
//! Hydra here, in the directory it ran in when the entry was made.
//!
//! On a Mac, Hydra started from its app runs in the user's Application
//! Support folder, `Hydra` in it ([`in_the_apps_home`]): the system starts
//! an app at the disk's root, where nothing can be made, and an app's
//! files belong there. Hydra started as a program alone, not from an app,
//! runs where it is started, as everywhere else.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::table::Resume;

/// Hydra's own log while it rests with no console, in the data folder.
pub(crate) const LOG: &str = "hydra.log";

/// How long the log may grow before a start begins it afresh.
const LOG_MOST: u64 = 8 * 1024 * 1024;

/// The program running, as it was found when Hydra started.
static EXE: OnceLock<Result<PathBuf, String>> = OnceLock::new();

/// The program running, as it was found when Hydra started: taken first
/// thing in `main` and kept. An update renames the running program aside,
/// and some systems then name it by the name it was given, which is no
/// longer the program to start again.
///
/// # Errors
///
/// Hydra cannot find itself: why.
pub(crate) fn exe() -> Result<PathBuf, String> {
    EXE.get_or_init(|| {
        std::env::current_exe().map_err(|why| format!("Hydra cannot find itself: {why}"))
    })
    .clone()
}

/// The mark of a Hydra started in the background ([`detach`]): it takes no
/// terminal's console as its own, so closing the terminal it was started
/// from, which closes every program on its console, leaves it playing.
pub(crate) const DETACHED: &str = "--detached";

/// Whether this Hydra was started in the background ([`DETACHED`]).
#[must_use]
pub(crate) fn detached() -> bool {
    std::env::args().any(|arg| arg == DETACHED)
}

/// `serve`'s arguments read: whether to detach, the directory said with
/// `--in`, whether the process before started this one (`--again`), the
/// port a team started for the web had the page on (`--web`), whether the
/// hub opens at once (`--open`), each character a restart starts again
/// (`--resume`), and the rest, the characters to start. [`DETACHED`] is
/// passed by.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Serve {
    pub(crate) detach: bool,
    pub(crate) dir: Option<PathBuf>,
    pub(crate) again: bool,
    pub(crate) web: Option<u16>,
    pub(crate) open: bool,
    pub(crate) resume: Vec<Resume>,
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
                DETACHED => {}
                "--in" => serve.dir = args.next().map(PathBuf::from),
                "--again" => serve.again = true,
                "--web" => serve.web = args.next().and_then(|port| port.parse().ok()),
                "--open" => serve.open = true,
                "--resume" => serve
                    .resume
                    .extend(args.next().map(|arg| Resume::read(arg))),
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
        if self.open {
            args.push("--open".to_owned());
        }
        for resume in &self.resume {
            args.extend(["--resume".to_owned(), resume.arg()]);
        }
        args
    }
}

/// Start `hydra serve` with `args` again, with no console, from the
/// working directory, and leave it running: its log goes to the data
/// folder's [`LOG`]. On Windows it leaves the job of the terminal it was
/// started from, so closing that terminal, which ends every process in its
/// job, leaves it playing; a job that will not let it leave keeps it, and
/// the log says so.
///
/// # Errors
///
/// The log could not be opened or Hydra could not be started again: why.
pub(crate) fn detach(args: &[String]) -> Result<(), String> {
    let data = crate::account::data_dir();
    std::fs::create_dir_all(&data)
        .map_err(|why| format!("The data folder {} cannot be made: {why}", data.display()))?;
    let path = data.join(LOG);
    let exe = exe()?;
    let start = |leave_job: bool| -> Result<(), String> {
        let log =
            open_log(&path).map_err(|why| format!("{} cannot be opened: {why}", path.display()))?;
        let mut command = Command::new(&exe);
        command
            .arg("serve")
            .arg(DETACHED)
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
            // No console at all, and out of this one's group, so a Ctrl-C
            // here does not reach it; and out of the terminal's job.
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
            let leave = if leave_job {
                CREATE_BREAKAWAY_FROM_JOB
            } else {
                0
            };
            command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | leave);
        }
        #[cfg(not(windows))]
        let _ = leave_job;
        command
            .spawn()
            .map(drop)
            .map_err(|why| format!("Hydra cannot be started again: {why}"))
    };
    // Said in the log too: the console this is said on may be cleared.
    let said = match start(true) {
        Ok(()) => "[hydra] started out of the terminal's job: closing it leaves Hydra".to_owned(),
        Err(why) => {
            start(false)?;
            format!(
                "[hydra] could not leave the terminal's job ({why}): closing that terminal                  ends Hydra"
            )
        }
    };
    eprintln!("{said}");
    if let Ok(mut log) = open_log(&path) {
        let _ = writeln!(log, "{said}");
    }
    eprintln!(
        "[hydra] resting in the background; its log is {}",
        path.display()
    );
    Ok(())
}

/// The log, to add to; begun afresh once it has grown past [`LOG_MOST`].
pub(crate) fn open_log(path: &Path) -> std::io::Result<std::fs::File> {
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
        let exe = exe()?;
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

/// Whether `exe` is an app's own program, `<Name>.app/Contents/MacOS/<exe>`.
fn in_an_app(exe: &Path) -> bool {
    let named = |dir: Option<&Path>, name: &str| {
        dir.and_then(Path::file_name).is_some_and(|dir| dir == name)
    };
    let mut up = exe.ancestors().skip(1);
    let (macos, contents, app) = (up.next(), up.next(), up.next());
    named(macos, "MacOS")
        && named(contents, "Contents")
        && app
            .and_then(Path::extension)
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
}

/// Started from its app, Hydra runs in `~/Library/Application Support/Hydra`,
/// made if it is not there yet; a program started alone stays where it is.
/// Only a Mac's program is ever inside an app, so this is asked everywhere.
///
/// # Errors
///
/// Hydra cannot find itself or the home folder, or that folder cannot be
/// made or entered: why.
pub(crate) fn in_the_apps_home() -> Result<(), String> {
    let exe = exe()?;
    if !in_an_app(&exe) {
        return Ok(());
    }
    let home =
        std::env::var_os("HOME").ok_or("Hydra cannot find the home folder: HOME is not set")?;
    let dir = Path::new(&home)
        .join("Library")
        .join("Application Support")
        .join("Hydra");
    std::fs::create_dir_all(&dir)
        .map_err(|why| format!("{} cannot be made: {why}", dir.display()))?;
    std::env::set_current_dir(&dir)
        .map_err(|why| format!("Hydra cannot run in {}: {why}", dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program inside an app's bundle is told from one standing alone,
    /// and from another file of the bundle.
    #[test]
    fn a_program_in_an_app_is_told_from_one_alone() {
        assert!(in_an_app(Path::new(
            "/Applications/Hydra.app/Contents/MacOS/hydra"
        )));
        assert!(in_an_app(Path::new(
            "/Users/me/Hydra.APP/Contents/MacOS/hydra"
        )));
        assert!(!in_an_app(Path::new("/Users/me/Hydra/hydra")));
        assert!(!in_an_app(Path::new(
            "/Applications/Hydra.app/Contents/Resources/hydra"
        )));
        assert!(!in_an_app(Path::new(
            "/Applications/Hydra/Contents/MacOS/hydra"
        )));
        assert!(!in_an_app(Path::new("hydra")));
    }

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// The background start's mark is no character to start.
    #[test]
    fn the_detached_mark_is_passed_by() {
        let read = Serve::read(&args("--detached Nisugi"));
        assert_eq!(read.rest, ["Nisugi"]);
        assert!(!read.detach);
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
        let restarted = Serve {
            again: true,
            open: true,
            resume: vec![
                Resume {
                    character: "GS3:Nisugi".to_owned(),
                    team: Some("Night hunt".to_owned()),
                },
                Resume {
                    character: "GS3:Ashryn".to_owned(),
                    team: None,
                },
            ],
            ..Serve::default()
        };
        assert_eq!(
            Serve::read(&restarted.args()),
            restarted,
            "a restart's characters passed on as read, a team's name whole"
        );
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
