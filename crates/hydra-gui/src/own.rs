//! Hydra's own settings, one set for every character, kept in the window's
//! own file, `window.toml` in the data folder.
//!
//! Blueprint: Cena's `cena-gui/src/own.rs`, its file and its reading; its
//! settings come over with the settings menu. Here so far:
//!
//! - **Recording each session's raw stream** to `.bytes` in the logs folder
//!   (the author, 2026-10-02: *"each session should have a .bytes log during
//!   development. It will be turned off by default on release. With an easy
//!   toggle to turn it on."*): on in a development build, off in a release
//!   one, until the hub's switch says otherwise. `HYDRA_RECORD=1` or `0`
//!   overrides the file, for a run from the terminal.
//! - **Keeping the player log** (the author, 2026-10-02: *"the player log can
//!   be on by default, but should be able to be toggled"*): on unless
//!   switched off.
//!
//! The settings menu shows them as its *Window* page ([`Own::page`]), drawn
//! as any other; no behavior is behind them, so the window makes a change
//! itself ([`Own::change`]). They were the hub's two switches until the menu
//! came (the author, 2026-10-02: settings only).

use std::path::{Path, PathBuf};

use hydra_ui::settings::{Page, Row, RowKind, Value};

/// The window's own file, in the data folder.
pub const FILE: &str = "window.toml";

/// The *Window* page's id.
pub(crate) const PAGE: &str = "window";

/// The variable that overrides the file's recording switch: `1` or `0`.
pub const RECORD_ENV: &str = "HYDRA_RECORD";

/// The file as written: a key it leaves out is at its default.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    record_sessions: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    player_log: Option<bool>,
}

/// Hydra's own settings, and where they are kept.
#[derive(Debug, Default)]
pub(crate) struct Own {
    file: File,
    /// The data folder; `None`, and nothing is kept.
    data: Option<PathBuf>,
    /// Why the file does not read: nothing is written over it.
    problem: Option<String>,
}

impl Own {
    /// Read from `data`, the data folder; no file there is every default.
    pub(crate) fn load(data: &Path) -> Self {
        let (file, problem) = read(data);
        Self {
            file,
            data: Some(data.to_path_buf()),
            problem,
        }
    }

    /// Whether a session started now records its raw stream: the file's
    /// switch, or the build's default.
    pub(crate) fn record_sessions(&self) -> bool {
        self.file.record_sessions.unwrap_or(RECORD_BY_DEFAULT)
    }

    /// Whether a session started now keeps its player log: on unless
    /// switched off.
    pub(crate) fn player_log(&self) -> bool {
        self.file.player_log.unwrap_or(true)
    }

    /// Why the file does not read, if it does not.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Record the sessions started from now, or not, and keep it.
    ///
    /// # Errors
    ///
    /// Why it was not kept: the file does not read, so nothing is written
    /// over it, or it could not be written.
    pub(crate) fn set_record_sessions(&mut self, on: bool) -> Result<(), String> {
        let mut file = self.file.clone();
        file.record_sessions = (on != RECORD_BY_DEFAULT).then_some(on);
        self.keep(file)
    }

    /// Keep each session's player log from now, or not, and keep that.
    ///
    /// # Errors
    ///
    /// As [`Self::set_record_sessions`].
    pub(crate) fn set_player_log(&mut self, on: bool) -> Result<(), String> {
        let mut file = self.file.clone();
        file.player_log = (!on).then_some(false);
        self.keep(file)
    }

    /// The *Window* page, as the menu draws it.
    pub(crate) fn page(&self) -> Page {
        let toggle = |key: &str, label: &str, help: &str, on: bool, set: Option<bool>| Row {
            key: key.to_owned(),
            label: label.to_owned(),
            help: help.to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(on),
            here: set.is_some(),
            from: None,
        };
        Page {
            id: PAGE.to_owned(),
            title: "Window".to_owned(),
            file: FILE.to_owned(),
            takes: "the next time a character logs in".to_owned(),
            problem: self
                .problem
                .as_ref()
                .map(|why| format!("Nothing here is changed while {why}")),
            rows: vec![
                toggle(
                    "player_log",
                    "Player log",
                    "Keep what each character reads, a file a day.",
                    self.player_log(),
                    self.file.player_log,
                ),
                toggle(
                    "record_sessions",
                    "Record sessions",
                    "Write each session's raw game stream to a .bytes file in the logs folder.                      On in a development build; HYDRA_RECORD=1 or 0 overrides it.",
                    self.record_sessions(),
                    self.file.record_sessions,
                ),
            ],
        }
    }

    /// Set `key` on the *Window* page to `to`, as the menu writes it, or
    /// back to its default (`None`), and keep it. What was done.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    pub(crate) fn change(&mut self, key: &str, to: Option<&str>) -> Result<String, String> {
        let on = match to {
            None => None,
            Some("on") => Some(true),
            Some("off") => Some(false),
            Some(other) => return Err(format!("{key} is on or off, not {other}.")),
        };
        match key {
            "player_log" => {
                self.set_player_log(on.unwrap_or(true))?;
                Ok(format!(
                    "The player log is {}kept, from each character's next login.",
                    if self.player_log() { "" } else { "not " }
                ))
            }
            "record_sessions" => {
                self.set_record_sessions(on.unwrap_or(RECORD_BY_DEFAULT))?;
                Ok(format!(
                    "Sessions are {}recorded, from each character's next login.",
                    if self.record_sessions() { "" } else { "not " }
                ))
            }
            other => Err(format!("The Window page has no setting {other}.")),
        }
    }

    /// `file` written over the window's own, and in use.
    fn keep(&mut self, file: File) -> Result<(), String> {
        if let Some(why) = &self.problem {
            return Err(format!("{FILE} was not changed: {why}"));
        }
        if let Some(data) = &self.data {
            let text = toml::to_string(&file).map_err(|why| why.to_string())?;
            crate::store::save_bytes(data, &data.join(FILE), text.as_bytes())
                .map_err(|why| format!("{FILE} was not saved: {why}"))?;
        }
        self.file = file;
        Ok(())
    }
}

/// Whether a session records when nothing says: in a development build.
const RECORD_BY_DEFAULT: bool = cfg!(debug_assertions);

/// The file in `data`, and why it does not read, if it does not.
fn read(data: &Path) -> (File, Option<String>) {
    match std::fs::read_to_string(data.join(FILE)) {
        Ok(text) => match toml::from_str::<File>(&text) {
            Ok(file) => (file, None),
            Err(why) => (File::default(), Some(format!("it does not read: {why}"))),
        },
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => (File::default(), None),
        Err(why) => (File::default(), Some(format!("it cannot be read: {why}"))),
    }
}

/// Whether a session started now with `data` as its data folder keeps its
/// player log: on unless the hub's switch turned it off.
#[must_use]
pub fn keeps_player_log(data: &Path) -> bool {
    Own::load(data).player_log()
}

/// Whether a session started now with `data` as its data folder records its
/// raw stream to `.bytes`: `HYDRA_RECORD` when it is set to `1` or `0`,
/// else the window's file, else on in a development build and off in a
/// release one.
#[must_use]
pub fn records_sessions(data: &Path) -> bool {
    match std::env::var(RECORD_ENV).as_deref().map(str::trim) {
        Ok("1") => true,
        Ok("0") => false,
        _ => Own::load(data).record_sessions(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The build's default until the switch is turned; turned to the
    /// default, the file holds nothing; a file that does not read is not
    /// written over.
    #[test]
    fn the_recording_switch_is_kept() {
        let data = std::env::temp_dir().join(format!("hydra-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert_eq!(own.record_sessions(), cfg!(debug_assertions));
        assert_eq!(own.set_record_sessions(!RECORD_BY_DEFAULT), Ok(()));
        assert_eq!(Own::load(&data).record_sessions(), !RECORD_BY_DEFAULT);
        assert_eq!(own.set_record_sessions(RECORD_BY_DEFAULT), Ok(()));
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some(""),
            "the default is written by leaving it out"
        );

        std::fs::write(data.join(FILE), "record_sessions = maybe\n").expect("written");
        let mut broken = Own::load(&data);
        assert!(broken.problem().is_some());
        assert!(broken.set_record_sessions(true).is_err());
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some("record_sessions = maybe\n"),
            "left as it was"
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// The player log is kept unless switched off; switched back on, the
    /// file holds nothing of it.
    #[test]
    fn the_player_log_switch_is_kept() {
        let data = std::env::temp_dir().join(format!("hydra-own-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert!(own.player_log(), "on by default");
        assert_eq!(own.set_player_log(false), Ok(()));
        assert!(!keeps_player_log(&data));
        assert_eq!(own.set_player_log(true), Ok(()));
        assert!(keeps_player_log(&data));
        assert!(
            std::fs::read_to_string(data.join(FILE)).is_ok_and(|text| !text.contains("player_log")),
            "the default is written by leaving it out"
        );
        let _ = std::fs::remove_dir_all(&data);
    }
}
