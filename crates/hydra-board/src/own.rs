//! Hydra's own settings, one set for every character, kept in the window's
//! own file, `window.toml` in the data folder.
//!
//! They are:
//!
//! - **Recording each session's raw stream** to `.bytes` in the logs folder:
//!   on in a development build, off in a release one, until the switch says
//!   otherwise. `HYDRA_RECORD=1` or `0`
//!   overrides the file, for a run from the terminal.
//! - **Keeping the player log**: on unless switched off.
//! - **The theme**: the one worn, Despana unless chosen;
//!   and, with *Follow the computer* on, a light one worn while the
//!   computer is in light mode.
//! - **Zoom**: how large everything is drawn, 1 unless chosen; the title
//!   bar's − and + step it by a tenth, between [`ZOOM_LEAST`] and
//!   [`ZOOM_MOST`]. One size for every window: egui draws them all at one
//!   zoom.
//! - **Volume**: how loud every highlight's sound plays, a percent, 100
//!   unless chosen; a highlight's own percent is of this.
//! - **The web page**: off unless switched on, and the port it is served
//!   on, [`WEB_PORT`] unless chosen. On, any device on the home network
//!   that has the pairing can play; the hub shows the address.
//! - **The hub**: the windows' unless chosen, or a terminal's. With a
//!   terminal, the tray's *Open hub* opens one on the hub, and a character
//!   with no *Shown in* of its own is shown in a terminal: the windows are
//!   opened only for what asks for them.
//! - **Terminals of their own**: off unless switched on. On, a character
//!   started from a terminal's hub opens in a terminal of its own rather
//!   than in that one, unless its own *Shown in* says otherwise.
//! - **Starting fresh**: how many minutes after the last character stops,
//!   with no window open, Hydra starts itself again in the background,
//!   giving back all the memory its play held; [`FRESH_AFTER`] unless
//!   chosen, 0 never.
//!
//! The settings menu shows them as its *Window* page ([`Own::page`]), drawn
//! as any other; no behavior is behind them, so the window makes a change
//! itself ([`Own::change`]).

use std::path::{Path, PathBuf};

use hydra_ui::settings::{Page, Row, RowKind, Value};
use hydra_ui::theme::Theme;

/// The window's own file, in the data folder.
pub const FILE: &str = "window.toml";

/// The *Window* page's id.
pub const PAGE: &str = "window";

/// The hub the windows', as the file and the page write it.
const WINDOWS: &str = "windows";
/// The hub a terminal's.
const TERMINAL: &str = "terminal";

/// The variable that overrides the file's recording switch: `1` or `0`.
pub const RECORD_ENV: &str = "HYDRA_RECORD";

/// The port the web page is served on unless chosen.
pub const WEB_PORT: u16 = 8040;

/// How many minutes Hydra rests with nothing playing and no window open,
/// after something has, before it starts fresh, unless chosen.
pub const FRESH_AFTER: u32 = 1;

/// The most minutes the setting takes: a day.
const FRESH_MOST: u32 = 24 * 60;

/// The least zoom: everything at half size.
pub const ZOOM_LEAST: f32 = 0.5;
/// The most zoom: everything at three times its size.
pub const ZOOM_MOST: f32 = 3.0;
/// What a step of the − or + button changes the zoom by.
pub const ZOOM_STEP: f32 = 0.1;

/// The file as written: a key it leaves out is at its default.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    record_sessions: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    player_log: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    light_theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    follow_computer: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    web_page: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    web_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    zoom: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    volume: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fresh_after: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hub: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own_terminals: Option<bool>,
}

/// Hydra's own settings, and where they are kept.
#[derive(Debug, Default)]
pub struct Own {
    file: File,
    /// The data folder; `None`, and nothing is kept.
    data: Option<PathBuf>,
    /// Why the file does not read: nothing is written over it.
    problem: Option<String>,
}

impl Own {
    /// Read from `data`, the data folder; no file there is every default.
    #[must_use]
    pub fn load(data: &Path) -> Self {
        let (file, problem) = read(data);
        Self {
            file,
            data: Some(data.to_path_buf()),
            problem,
        }
    }

    /// The data folder they are kept in; `None`, nothing is kept.
    #[must_use]
    pub fn data(&self) -> Option<&Path> {
        self.data.as_deref()
    }

    /// Whether a session started now records its raw stream: the file's
    /// switch, or the build's default.
    #[must_use]
    pub fn record_sessions(&self) -> bool {
        self.file.record_sessions.unwrap_or(RECORD_BY_DEFAULT)
    }

    /// Whether a session started now keeps its player log: on unless
    /// switched off.
    #[must_use]
    pub fn player_log(&self) -> bool {
        self.file.player_log.unwrap_or(true)
    }

    /// The theme worn: Despana unless chosen.
    #[must_use]
    pub fn theme(&self) -> &str {
        self.file.theme.as_deref().unwrap_or(Theme::DEFAULT)
    }

    /// The theme worn while the computer is in light mode, when following
    /// it: Light unless chosen.
    #[must_use]
    pub fn light_theme(&self) -> &str {
        self.file.light_theme.as_deref().unwrap_or(Theme::LIGHT)
    }

    /// Whether the theme follows the computer's dark or light mode.
    #[must_use]
    pub fn follow_computer(&self) -> bool {
        self.file.follow_computer.unwrap_or(false)
    }

    /// The port the web page is served on, when it is switched on.
    #[must_use]
    pub fn web(&self) -> Option<u16> {
        self.file.web_page.unwrap_or(false).then(|| self.web_port())
    }

    /// The port the web page is served on when on: [`WEB_PORT`] unless
    /// chosen.
    fn web_port(&self) -> u16 {
        self.file.web_port.unwrap_or(WEB_PORT)
    }

    /// Whether Hydra's hub is a terminal's, not the windows'.
    #[must_use]
    pub fn hub_in_terminal(&self) -> bool {
        self.file.hub.as_deref() == Some(TERMINAL)
    }

    /// Whether a character started from a terminal's hub opens in a terminal
    /// of its own, not in that one.
    #[must_use]
    pub fn own_terminals(&self) -> bool {
        self.file.own_terminals.unwrap_or(false)
    }

    /// How loud every sound plays, a percent: 100 unless chosen.
    #[must_use]
    pub fn volume(&self) -> u8 {
        self.file.volume.unwrap_or(100).min(100)
    }

    /// How long Hydra rests with nothing playing and no window open, after
    /// something has, before it starts fresh: [`FRESH_AFTER`] minutes unless
    /// chosen; `None`, never.
    #[must_use]
    pub fn fresh_after(&self) -> Option<std::time::Duration> {
        let minutes = self.fresh_minutes();
        (minutes > 0).then(|| std::time::Duration::from_secs(u64::from(minutes) * 60))
    }

    fn fresh_minutes(&self) -> u32 {
        self.file.fresh_after.unwrap_or(FRESH_AFTER).min(FRESH_MOST)
    }

    /// How large everything is drawn: 1 unless chosen.
    #[must_use]
    pub fn zoom(&self) -> f32 {
        self.file.zoom.unwrap_or(1.0)
    }

    /// Draw everything at `zoom`, held between [`ZOOM_LEAST`] and
    /// [`ZOOM_MOST`] and rounded to a hundredth, and keep it. What it is.
    ///
    /// # Errors
    ///
    /// As [`Self::set_record_sessions`].
    pub fn set_zoom(&mut self, zoom: f32) -> Result<f32, String> {
        let zoom = (zoom.clamp(ZOOM_LEAST, ZOOM_MOST) * 100.0).round() / 100.0;
        let mut file = self.file.clone();
        file.zoom = ((zoom - 1.0).abs() > f32::EPSILON).then_some(zoom);
        self.keep(file)?;
        Ok(zoom)
    }

    /// Why the file does not read, if it does not.
    #[must_use]
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Record the sessions started from now, or not, and keep it.
    ///
    /// # Errors
    ///
    /// Why it was not kept: the file does not read, so nothing is written
    /// over it, or it could not be written.
    pub fn set_record_sessions(&mut self, on: bool) -> Result<(), String> {
        let mut file = self.file.clone();
        file.record_sessions = (on != RECORD_BY_DEFAULT).then_some(on);
        self.keep(file)
    }

    /// Keep each session's player log from now, or not, and keep that.
    ///
    /// # Errors
    ///
    /// As [`Self::set_record_sessions`].
    pub fn set_player_log(&mut self, on: bool) -> Result<(), String> {
        let mut file = self.file.clone();
        file.player_log = (!on).then_some(false);
        self.keep(file)
    }

    /// The *Window* page, as the menu draws it: `themes` are the names to
    /// choose from, and `theme_problem` why the theme chosen is not worn.
    pub fn page(&self, themes: &[String], theme_problem: Option<&str>) -> Page {
        let choice = |key: &str, label: &str, help: String, value: &str, set: bool| Row {
            key: key.to_owned(),
            label: label.to_owned(),
            help,
            kind: RowKind::Choice(themes.iter().map(|t| (t.clone(), t.clone())).collect()),
            value: Value::Text(value.to_owned()),
            here: set,
            from: None,
        };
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
                choice(
                    "theme",
                    "Theme",
                    theme_problem.map_or_else(
                        || {
                            "The colours Hydra wears. A file in the themes folder adds one."
                                .to_owned()
                        },
                        str::to_owned,
                    ),
                    self.theme(),
                    self.file.theme.is_some(),
                ),
                toggle(
                    "follow_computer",
                    "Follow the computer's dark or light mode",
                    "On, the light theme is worn while the computer is in light mode.",
                    self.follow_computer(),
                    self.file.follow_computer,
                ),
                choice(
                    "light_theme",
                    "Light theme",
                    "Worn while the computer is in light mode, when following it.".to_owned(),
                    self.light_theme(),
                    self.file.light_theme.is_some(),
                ),
                toggle(
                    "web_page",
                    "Web page",
                    "Serve Hydra's web page to the home network, at once: a phone or a \
                     tablet opens the address the hub shows, or scans its code, and plays. \
                     Only a device given the pairing in that address can.",
                    self.file.web_page.unwrap_or(false),
                    self.file.web_page,
                ),
                Row {
                    key: "web_port".to_owned(),
                    label: "Web page port".to_owned(),
                    help: format!(
                        "The port the web page is served on, {WEB_PORT} unless chosen; a \
                         change moves it at once."
                    ),
                    kind: RowKind::Whole {
                        min: 1024,
                        max: u32::from(u16::MAX),
                    },
                    value: Value::Text(self.web_port().to_string()),
                    here: self.file.web_port.is_some(),
                    from: None,
                },
                self.hub_row(),
                self.own_terminals_row(),
                self.zoom_row(),
                self.volume_row(),
                self.fresh_row(),
            ],
        }
    }

    /// The *Hub* row of the page.
    fn hub_row(&self) -> Row {
        Row {
            key: "hub".to_owned(),
            label: "Hydra's hub".to_owned(),
            help: "Where the tray's Open hub opens the hub, and where a character                    with no Shown in of its own is shown as it starts: the windows,                    or a terminal. A character started from a terminal's hub is                    shown there either way, unless its own Shown in says otherwise."
                .to_owned(),
            kind: RowKind::Choice(vec![
                (WINDOWS.to_owned(), "The windows".to_owned()),
                (TERMINAL.to_owned(), "A terminal".to_owned()),
            ]),
            value: Value::Text(
                if self.hub_in_terminal() {
                    TERMINAL
                } else {
                    WINDOWS
                }
                .to_owned(),
            ),
            here: self.file.hub.is_some(),
            from: None,
        }
    }

    /// The *Characters in terminals of their own* row of the page.
    fn own_terminals_row(&self) -> Row {
        Row {
            key: "own_terminals".to_owned(),
            label: "Characters in terminals of their own".to_owned(),
            help: "On, a character started from a terminal's hub opens in a terminal of                    its own; off, in that terminal, beside the hub. A character's own                    Shown in decides for it. Any character can be put in a terminal of                    its own at any time: Alt+O on its screen, or o on its card."
                .to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(self.own_terminals()),
            here: self.file.own_terminals.is_some(),
            from: None,
        }
    }

    /// The *Start fresh after* row of the page.
    fn fresh_row(&self) -> Row {
        Row {
            key: "fresh_after".to_owned(),
            label: "Start fresh after".to_owned(),
            help: format!(
                "Minutes after the last character stops, with no window open, \
                 before Hydra starts itself again in the background, giving back \
                 all the memory its play held. {FRESH_AFTER} unless chosen; 0 never."
            ),
            kind: RowKind::Whole {
                min: 0,
                max: FRESH_MOST,
            },
            value: Value::Text(self.fresh_minutes().to_string()),
            here: self.file.fresh_after.is_some(),
            from: None,
        }
    }

    /// The *Volume* row of the page.
    fn volume_row(&self) -> Row {
        Row {
            key: "volume".to_owned(),
            label: "Volume".to_owned(),
            help: "How loud every highlight's sound plays, a percent of the sound's \
               own loudness; a highlight's own volume is a percent of this. 0 is \
               silent."
                .to_owned(),
            kind: RowKind::Whole { min: 0, max: 100 },
            value: Value::Text(self.volume().to_string()),
            here: self.file.volume.is_some(),
            from: None,
        }
    }

    /// The *Zoom* row of the page.
    fn zoom_row(&self) -> Row {
        Row {
            key: "zoom".to_owned(),
            label: "Zoom".to_owned(),
            help: format!(
                "How large everything is drawn, in every window: 1 is the \
             computer's own size, {ZOOM_LEAST} the least and {ZOOM_MOST} the \
             most. The title bar's − and + step it; a change takes at once."
            ),
            kind: RowKind::Number {
                min: f64::from(ZOOM_LEAST),
                max: f64::from(ZOOM_MOST),
            },
            value: Value::Text(self.zoom().to_string()),
            here: self.file.zoom.is_some(),
            from: None,
        }
    }

    /// The volume or zoom set to `named`, or back to its own; `None` for
    /// another key.
    fn drawn_change(&mut self, key: &str, named: Option<&str>) -> Option<Result<String, String>> {
        match key {
            "hub" => Some(self.set_hub_named(named)),
            "volume" => Some(self.set_volume_named(named)),
            "zoom" => Some(self.set_zoom_named(named)),
            "fresh_after" => Some(self.set_fresh_named(named)),
            _ => None,
        }
    }

    /// The hub the windows' or a terminal's, as the page writes it, or back
    /// to the windows'. What was done.
    fn set_hub_named(&mut self, named: Option<&str>) -> Result<String, String> {
        let named = named.map(|word| word.trim_matches('"'));
        let terminal = match named {
            None | Some(WINDOWS) => false,
            Some(TERMINAL) => true,
            Some(other) => {
                return Err(format!(
                    "Hydra's hub is {WINDOWS} or {TERMINAL}, not {other}."
                ));
            }
        };
        let mut file = self.file.clone();
        file.hub = terminal.then(|| TERMINAL.to_owned());
        self.keep(file)?;
        Ok(if terminal {
            "Hydra's hub is a terminal's: the tray opens one on it.".to_owned()
        } else {
            "Hydra's hub is the windows'.".to_owned()
        })
    }

    /// The minutes before starting fresh as the page writes them, or back
    /// to their own. What was done.
    fn set_fresh_named(&mut self, named: Option<&str>) -> Result<String, String> {
        let minutes = match named {
            None => None,
            Some(typed) => Some(
                typed
                    .parse::<u32>()
                    .ok()
                    .filter(|minutes| *minutes <= FRESH_MOST)
                    .ok_or_else(|| {
                        format!("Starting fresh is after 0 to {FRESH_MOST} minutes, not {typed}.")
                    })?,
            ),
        };
        let mut file = self.file.clone();
        file.fresh_after = minutes.filter(|minutes| *minutes != FRESH_AFTER);
        self.keep(file)?;
        Ok(match self.fresh_minutes() {
            0 => "Hydra never starts fresh on its own.".to_owned(),
            1 => "Hydra starts fresh a minute after the last character stops.".to_owned(),
            n => format!("Hydra starts fresh {n} minutes after the last character stops."),
        })
    }

    /// The volume as the page writes it, or back to its own. What was done.
    fn set_volume_named(&mut self, named: Option<&str>) -> Result<String, String> {
        let volume = match named {
            None => None,
            Some(typed) => Some(
                typed
                    .parse::<u8>()
                    .ok()
                    .filter(|volume| *volume <= 100)
                    .ok_or_else(|| {
                        format!("The volume is a percent from 0 to 100, not {typed}.")
                    })?,
            ),
        };
        let mut file = self.file.clone();
        file.volume = volume.filter(|volume| *volume != 100);
        self.keep(file)?;
        Ok(format!("Sounds play at {} percent.", self.volume()))
    }

    /// The zoom as the page writes it, or back to its own. What was done.
    fn set_zoom_named(&mut self, named: Option<&str>) -> Result<String, String> {
        let zoom = match named {
            None => 1.0,
            Some(typed) => typed.parse::<f32>().ok().ok_or_else(|| {
                format!("The zoom is a number from {ZOOM_LEAST} to {ZOOM_MOST}, not {typed}.")
            })?,
        };
        let zoom = self.set_zoom(zoom)?;
        Ok(format!("Everything is drawn at {zoom} times its size."))
    }

    /// Set `key` on the *Window* page to `to`, as the menu writes it, or
    /// back to its default (`None`), and keep it. What was done.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    pub fn change(&mut self, key: &str, to: Option<&str>) -> Result<String, String> {
        let named = to.map(str::trim).filter(|name| !name.is_empty());
        if let Some(done) = self.drawn_change(key, named) {
            return done;
        }
        match key {
            "theme" => {
                let mut file = self.file.clone();
                file.theme = named.map(str::to_owned);
                self.keep(file)?;
                return Ok(format!("The theme is {}.", self.theme()));
            }
            "light_theme" => {
                let mut file = self.file.clone();
                file.light_theme = named.map(str::to_owned);
                self.keep(file)?;
                return Ok(format!("The light theme is {}.", self.light_theme()));
            }
            "web_port" => {
                let port = match named {
                    None => None,
                    Some(typed) => Some(
                        typed
                            .parse::<u16>()
                            .ok()
                            .filter(|port| *port >= 1024)
                            .ok_or_else(|| {
                                format!("The web page's port is from 1024 to 65535, not {typed}.")
                            })?,
                    ),
                };
                let mut file = self.file.clone();
                file.web_port = port.filter(|port| *port != WEB_PORT);
                self.keep(file)?;
                return Ok(format!("The web page's port is {}.", self.web_port()));
            }
            _ => {}
        }
        let on = match to {
            None => None,
            Some("on") => Some(true),
            Some("off") => Some(false),
            Some(other) => return Err(format!("{key} is on or off, not {other}.")),
        };
        match key {
            "follow_computer" => {
                let mut file = self.file.clone();
                file.follow_computer = on.filter(|on| *on);
                self.keep(file)?;
                Ok(format!(
                    "The theme {} the computer's dark or light mode.",
                    if self.follow_computer() {
                        "follows"
                    } else {
                        "does not follow"
                    }
                ))
            }
            "web_page" => {
                let mut file = self.file.clone();
                file.web_page = on.filter(|on| *on);
                self.keep(file)?;
                Ok(if self.web().is_some() {
                    "The web page is served: the hub shows its address.".to_owned()
                } else {
                    "The web page is not served.".to_owned()
                })
            }
            "own_terminals" => {
                let mut file = self.file.clone();
                file.own_terminals = on.filter(|on| *on);
                self.keep(file)?;
                Ok(if self.own_terminals() {
                    "A character started from a terminal opens in a terminal of its own.".to_owned()
                } else {
                    "A character started from a terminal opens in that terminal.".to_owned()
                })
            }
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
            crate::store::whole(data, &data.join(FILE), text.into_bytes());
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

/// The port the web page is served on, by the settings kept in `data`, the
/// data folder; `None` while its switch is off. What Hydra resting with no
/// window open serves by, as the window does once it opens.
#[must_use]
pub fn web_page(data: &Path) -> Option<u16> {
    Own::load(data).web()
}

/// The port the settings kept in `data` serve the web page on, switched on
/// or not: where a team started for the web is served.
#[must_use]
pub fn web_page_port(data: &Path) -> u16 {
    Own::load(data).web_port()
}

/// How long Hydra, on `data`, the data folder, rests with nothing playing
/// and no window open, after something has, before it starts fresh; `None`,
/// never.
#[must_use]
pub fn starts_fresh_after(data: &Path) -> Option<std::time::Duration> {
    Own::load(data).fresh_after()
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

    /// The hub is the windows' unless chosen; a terminal's is kept, and the
    /// windows' written by leaving it out; anything else is refused.
    #[test]
    fn the_hub_is_the_windows_unless_a_terminals_is_chosen() {
        let data = std::env::temp_dir().join(format!("hydra-own-hub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert!(!own.hub_in_terminal());
        assert!(own.change("hub", Some("terminal")).is_ok());
        assert!(Own::load(&data).hub_in_terminal());
        assert!(
            own.change("hub", Some("\"windows\"")).is_ok(),
            "as the menu quotes it"
        );
        assert!(!Own::load(&data).hub_in_terminal());
        assert!(own.change("hub", Some("phone")).is_err());
        assert!(!own.own_terminals());
        assert!(own.change("own_terminals", Some("on")).is_ok());
        assert!(Own::load(&data).own_terminals());
        assert!(own.change("own_terminals", Some("off")).is_ok());
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some(""),
            "the windows' is written by leaving it out"
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// The zoom is 1 unless chosen, held within its bounds, and the file
    /// holds nothing of it at 1.
    #[test]
    fn the_zoom_is_kept_within_its_bounds() {
        let data = std::env::temp_dir().join(format!("hydra-own-zoom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert!((own.zoom() - 1.0).abs() < f32::EPSILON);
        assert_eq!(own.set_zoom(1.2 + 0.1), Ok(1.3), "rounded to a hundredth");
        assert!((Own::load(&data).zoom() - 1.3).abs() < f32::EPSILON);
        assert_eq!(own.set_zoom(9.0), Ok(ZOOM_MOST));
        assert_eq!(own.set_zoom(0.0), Ok(ZOOM_LEAST));
        assert!(own.change("zoom", Some("big")).is_err());
        assert!(own.change("zoom", None).is_ok());
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some(""),
            "1 is written by leaving it out"
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A minute unless chosen, 0 never, the file holding nothing of it at a
    /// minute.
    #[test]
    fn starting_fresh_is_after_a_minute_unless_chosen() {
        use std::time::Duration;
        let data = std::env::temp_dir().join(format!("hydra-own-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert_eq!(own.fresh_after(), Some(Duration::from_mins(1)));
        assert!(own.change("fresh_after", Some("10")).is_ok());
        assert_eq!(starts_fresh_after(&data), Some(Duration::from_mins(10)));
        assert!(own.change("fresh_after", Some("0")).is_ok());
        assert_eq!(starts_fresh_after(&data), None, "0 is never");
        assert!(own.change("fresh_after", Some("soon")).is_err());
        assert!(own.change("fresh_after", Some("1")).is_ok());
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some(""),
            "a minute is written by leaving it out"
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
