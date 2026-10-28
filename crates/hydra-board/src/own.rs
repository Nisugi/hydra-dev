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
//! - **Ebon Gate merchants**: when one opens for business, a banner in the
//!   window of each character the game tells, and a notification from the
//!   computer, once however many it tells (`crate::merchants`); each on
//!   unless switched off.
//! - **Pictures in the story**: the pictures scripts place there, on unless
//!   switched off; and the **pictures folder** a script's files may be read
//!   from, with the folders inside it, none unless chosen
//!   (`hydra_ui::picture`).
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
//! - **Updates**: Hydra looks for a newer release as it starts and every
//!   few hours, on unless switched off, and the hub says when one is out.
//!   With *Update on its own* on, off unless switched on, it fetches one as
//!   soon as it is out, to run from Hydra's next start.
//! - **Graphics**: on Windows, how the windows are drawn: Vulkan where a
//!   graphics card has it and DirectX 12 otherwise, unless one is chosen
//!   ([`Graphics`]). Takes from Hydra's next start; `WGPU_BACKEND` set in
//!   the environment still wins.
//!
//! The settings menu shows them as Hydra's own pages, *General* and *Hub*
//! ([`Own::pages`]), drawn as any other; no behavior is behind them, so the
//! window makes a change itself ([`Own::change`]).

use std::path::{Path, PathBuf};

use hydra_ui::settings::{Page, Row, RowKind, Value};
use hydra_ui::theme::Theme;

/// The window's own file, in the data folder.
pub const FILE: &str = "window.toml";

/// Hydra's *General* page's id: its own settings, every character's.
pub const PAGE: &str = "hydra_general";

/// Hydra's *Hub* page's id: the theme it wears.
pub const HUB_PAGE: &str = "hydra_hub";

/// The hub the windows', as the file and the page write it.
const WINDOWS: &str = "windows";
/// The hub a terminal's.
const TERMINAL: &str = "terminal";

/// What a terminal's title says unless chosen.
pub const TERMINAL_TITLE: &str = "{character} - Hydra";

/// The variable that overrides the file's recording switch: `1` or `0`.
pub const RECORD_ENV: &str = "HYDRA_RECORD";

/// The port the web page is served on unless chosen.
pub const WEB_PORT: u16 = 8040;

/// How many seconds Hydra rests with nothing playing and no window open,
/// after something has, before it starts fresh, unless chosen: a minute.
pub const FRESH_AFTER: u32 = 60;

/// The most seconds idle before a terminal covers itself: a day.
pub const WORK_IDLE_MOST: u32 = 86_400;

/// The most seconds the setting takes: a day.
const FRESH_MOST: u32 = 24 * 60 * 60;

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
    /// The wait before starting fresh as a file kept it in minutes, read
    /// into `fresh_seconds` and never written again.
    #[serde(default, skip_serializing)]
    fresh_after: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fresh_seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check_updates: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    update_when_idle: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    merchant_banners: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    merchant_notices: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    story_pictures: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pictures_folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    graphics: Option<String>,
    #[serde(default, skip_serializing_if = "crate::banner::BannerFile::is_empty")]
    banner: crate::banner::BannerFile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hub: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own_terminals: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    terminal_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    work_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    work_scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    work_on_focus_lost: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    work_after_idle: Option<u32>,
}

/// How the windows are drawn on Windows: the graphics API wgpu opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Graphics {
    /// Vulkan where a graphics card has it, DirectX 12 otherwise.
    #[default]
    Auto,
    /// Vulkan, whatever the probe would find.
    Vulkan,
    /// DirectX 12. Slower to open on some computers, with overlays in its
    /// way, but clear of the Vulkan driver's own presenting.
    DirectX12,
}

impl Graphics {
    /// Each choice, as the file writes it and as a player reads it.
    pub const CHOICES: [(Graphics, &'static str, &'static str); 3] = [
        (
            Graphics::Auto,
            "auto",
            "Vulkan where a card has it, DirectX 12 otherwise",
        ),
        (Graphics::Vulkan, "vulkan", "Vulkan"),
        (Graphics::DirectX12, "dx12", "DirectX 12"),
    ];

    /// As the file writes it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Graphics::Auto => "auto",
            Graphics::Vulkan => "vulkan",
            Graphics::DirectX12 => "dx12",
        }
    }

    /// The choice `key` names, as the file writes it; `None` for a word
    /// that is none of them.
    #[must_use]
    pub fn of(key: &str) -> Option<Self> {
        Self::CHOICES
            .iter()
            .find(|(_, name, _)| *name == key)
            .map(|(choice, _, _)| *choice)
    }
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

    /// What a terminal's title says, its words in braces filled
    /// (`{character}`, `{room}`, `{health}`, `{mana}`, `{stamina}`,
    /// `{unread}`): [`TERMINAL_TITLE`] unless chosen; empty, the title is
    /// left as the terminal has it.
    #[must_use]
    pub fn terminal_title(&self) -> &str {
        self.file
            .terminal_title
            .as_deref()
            .unwrap_or(TERMINAL_TITLE)
    }

    /// The prompt work mode draws the command line after, over the scene's
    /// own: `None` unless chosen.
    #[must_use]
    pub fn work_prompt(&self) -> Option<&str> {
        self.file
            .work_prompt
            .as_deref()
            .filter(|prompt| !prompt.is_empty())
    }

    /// The scene work mode plays and keeps to, by name; `None`, one at
    /// random each time round.
    #[must_use]
    pub fn work_scene(&self) -> Option<&str> {
        self.file
            .work_scene
            .as_deref()
            .filter(|scene| !scene.is_empty())
    }

    /// Whether a terminal covers itself when its window loses the focus.
    #[must_use]
    pub fn work_on_focus_lost(&self) -> bool {
        self.file.work_on_focus_lost.unwrap_or(false)
    }

    /// Seconds without a key before a terminal covers itself; 0, never.
    #[must_use]
    pub fn work_after_idle(&self) -> u32 {
        self.file.work_after_idle.unwrap_or(0)
    }

    /// How loud every sound plays, a percent: 100 unless chosen.
    #[must_use]
    pub fn volume(&self) -> u8 {
        self.file.volume.unwrap_or(100).min(100)
    }

    /// How long Hydra rests with nothing playing and no window open, after
    /// something has, before it starts fresh: [`FRESH_AFTER`] seconds unless
    /// chosen; `None`, never.
    #[must_use]
    pub fn fresh_after(&self) -> Option<std::time::Duration> {
        let seconds = self.fresh_seconds();
        (seconds > 0).then(|| std::time::Duration::from_secs(u64::from(seconds)))
    }

    fn fresh_seconds(&self) -> u32 {
        self.file
            .fresh_seconds
            .unwrap_or(FRESH_AFTER)
            .min(FRESH_MOST)
    }

    /// Whether Hydra looks for a newer release: on unless switched off.
    #[must_use]
    pub fn checks_for_updates(&self) -> bool {
        self.file.check_updates.unwrap_or(true)
    }

    /// Whether Hydra fetches a newer release on its own, as soon as one is
    /// out: off unless switched on.
    #[must_use]
    pub fn updates_on_its_own(&self) -> bool {
        self.file.update_when_idle.unwrap_or(false)
    }

    /// Whether an Ebon Gate merchant opening shows a banner in each
    /// character's window: on unless switched off.
    #[must_use]
    pub fn merchant_banners(&self) -> bool {
        self.file.merchant_banners.unwrap_or(true)
    }

    /// Whether an Ebon Gate merchant opening is told by a notification from
    /// the computer, once: on unless switched off.
    #[must_use]
    pub fn merchant_notices(&self) -> bool {
        self.file.merchant_notices.unwrap_or(true)
    }

    /// Whether the pictures scripts place in the story are shown: on
    /// unless switched off.
    #[must_use]
    pub fn story_pictures(&self) -> bool {
        self.file.story_pictures.unwrap_or(true)
    }

    /// The folder a script's pictures may be read from, with the folders
    /// inside it: none unless chosen.
    #[must_use]
    pub fn pictures_folder(&self) -> Option<PathBuf> {
        self.file.pictures_folder.as_ref().map(PathBuf::from)
    }

    /// How the windows are drawn on Windows: Vulkan where a graphics card
    /// has it and DirectX 12 otherwise, unless chosen. A word the file holds
    /// that is no choice is as none chosen.
    #[must_use]
    pub fn graphics(&self) -> Graphics {
        self.file
            .graphics
            .as_deref()
            .and_then(Graphics::of)
            .unwrap_or_default()
    }

    /// How large everything is drawn: 1 unless chosen, and held between
    /// [`ZOOM_LEAST`] and [`ZOOM_MOST`] whatever the file says -- a hand
    /// edit's 0 or `nan` would otherwise be what every window is drawn at.
    #[must_use]
    pub fn zoom(&self) -> f32 {
        self.file
            .zoom
            .filter(|zoom| zoom.is_finite())
            .map_or(1.0, |zoom| zoom.clamp(ZOOM_LEAST, ZOOM_MOST))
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

    /// Hydra's own pages: *General* -- what it records, the web page, the
    /// windows' zoom, sound, merchants, pictures, and Hydra itself -- and
    /// *Hub*, the theme it wears, `themes` the ones to choose from and
    /// `theme_problem` why the one chosen cannot be worn.
    #[must_use]
    pub fn pages(&self, themes: &[String], theme_problem: Option<&str>) -> Vec<Page> {
        let mut pages = vec![
            self.general_page(),
            self.hub_page(themes, theme_problem),
            self.file.banner.page(FILE),
        ];
        // The lookout's, kept in a file of its own beside this one.
        if let Some(data) = &self.data {
            pages.push(crate::lookout::page(data, &hydra_lookout::counts_all()));
        }
        pages
    }

    /// A change on the *Banners* page, `key` one of its own; `None` for
    /// another key.
    fn banner_change(&mut self, key: &str, to: Option<&str>) -> Option<Result<String, String>> {
        let banner = key.strip_prefix(crate::banner::KEY)?;
        let mut file = self.file.clone();
        Some(
            file.banner
                .change(banner, to)
                .and_then(|said| self.keep(file).map(|()| said)),
        )
    }

    /// How banners are shown, as the *Banners* page says.
    #[must_use]
    pub fn banner(&self) -> crate::banner::Look {
        self.file.banner.look()
    }

    /// The *General* page.
    fn general_page(&self) -> Page {
        Page {
            id: PAGE.to_owned(),
            title: "General".to_owned(),
            file: FILE.to_owned(),
            takes: "the next time a character logs in".to_owned(),
            problem: self.page_problem(),
            rows: vec![
                heading("Records"),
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
                    "Write each session's raw game stream to a .bytes file in the logs folder, for hydra import to read back. On in a development build, off in a release; HYDRA_RECORD=1 or 0 overrides it.",
                    self.record_sessions(),
                    self.file.record_sessions,
                ),
                heading("Web page"),
                toggle(
                    "web_page",
                    "Web page",
                    "Serve Hydra's web page to the home network, at once: a phone or a \
                     tablet opens the address the hub shows, or scans its code, and plays. \
                     Only a device given the pairing in that address can.",
                    self.file.web_page.unwrap_or(false),
                    self.file.web_page,
                ),
                self.web_port_row(),
                heading("Windows"),
                self.zoom_row(),
                heading("Terminals"),
                self.hub_row(),
                self.own_terminals_row(),
                self.terminal_title_row(),
                heading("Work mode"),
                self.work_prompt_row(),
                self.work_scene_row(),
                toggle(
                    "work_on_focus_lost",
                    "Cover on focus lost",
                    "A terminal covers itself with work mode (.work) when its window loses \
                     the focus, as you click away; .work lifts it.",
                    self.work_on_focus_lost(),
                    self.file.work_on_focus_lost,
                ),
                self.work_after_idle_row(),
                heading("Sound"),
                self.volume_row(),
                heading("Merchants"),
            ]
            .into_iter()
            .chain(self.merchant_rows())
            .chain([heading("Pictures")])
            .chain(self.picture_rows())
            .chain([heading("Hydra itself"), self.fresh_row()])
            .chain(self.update_rows())
            .chain([self.graphics_row()])
            .collect(),
        }
    }

    /// The *Hub* page: the theme Hydra wears, `themes` the ones to choose
    /// from, and the light theme it wears while following the computer.
    fn hub_page(&self, themes: &[String], theme_problem: Option<&str>) -> Page {
        let choice = |key: &str, label: &str, help: String, value: &str, set: bool| Row {
            key: key.to_owned(),
            label: label.to_owned(),
            help,
            kind: RowKind::Choice(themes.iter().map(|t| (t.clone(), t.clone())).collect()),
            value: Value::Text(value.to_owned()),
            here: set,
            from: None,
            needs: None,
        };
        Page {
            id: HUB_PAGE.to_owned(),
            title: "Hub".to_owned(),
            file: FILE.to_owned(),
            takes: "at once".to_owned(),
            problem: self.page_problem(),
            rows: vec![
                choice(
                    "theme",
                    "Theme",
                    theme_problem.map_or_else(
                        || {
                            "The colours Hydra wears: the hub, Settings, the Editors, and \
                             every play window whose character has no theme of its own. A \
                             file in the themes folder adds one."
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
                    "On, the light theme below is worn while the computer is in light mode, \
                     and the theme above while it is dark.",
                    self.follow_computer(),
                    self.file.follow_computer,
                ),
                Row {
                    needs: (!self.follow_computer()).then(|| {
                        "Turn on Follow the computer's dark or light mode first.".to_owned()
                    }),
                    ..choice(
                        "light_theme",
                        "Light theme",
                        "Worn while the computer is in light mode, when following it.".to_owned(),
                        self.light_theme(),
                        self.file.light_theme.is_some(),
                    )
                },
            ],
        }
    }

    /// The *Hub* row of the page.
    fn hub_row(&self) -> Row {
        Row {
            key: "hub".to_owned(),
            label: "Hydra's hub".to_owned(),
            help: "Where the tray's Open hub opens the hub, and where a character \
                   with no Shown in of its own is shown as it starts: the windows, \
                   or a terminal. A character started from a terminal's hub is \
                   shown there either way, unless its own Shown in says otherwise."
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
            needs: None,
        }
    }

    /// The *Characters in terminals of their own* row of the page.
    fn own_terminals_row(&self) -> Row {
        Row {
            key: "own_terminals".to_owned(),
            label: "Characters in terminals of their own".to_owned(),
            help: "On, a character started from a terminal's hub opens in a terminal of \
                   its own; off, in that terminal, beside the hub. A character's own \
                   Shown in decides for it. Any character can be put in a terminal of \
                   its own at any time: Alt+O on its screen, or o on its card."
                .to_owned(),
            kind: RowKind::Toggle,
            value: Value::On(self.own_terminals()),
            here: self.file.own_terminals.is_some(),
            from: None,
            needs: None,
        }
    }

    /// The *Terminal title* row of the page.
    fn terminal_title_row(&self) -> Row {
        Row {
            key: "terminal_title".to_owned(),
            label: "Terminal title".to_owned(),
            help: format!(
                "What a terminal's title says, kept up as it changes: {{character}}, \
                 {{room}}, {{health}}, {{mana}}, {{stamina}} and {{unread}} (the windows \
                 with lines not yet seen) are filled in. {TERMINAL_TITLE} unless chosen; \
                 empty, the title is left as the terminal has it."
            ),
            kind: RowKind::Text,
            value: Value::Text(self.terminal_title().to_owned()),
            here: self.file.terminal_title.is_some(),
            from: None,
            needs: None,
        }
    }

    /// The *Work mode prompt* row of the page.
    fn work_prompt_row(&self) -> Row {
        Row {
            key: "work_prompt".to_owned(),
            label: "Work mode prompt".to_owned(),
            help: "What the command line is drawn after while a terminal is covered by \
                   work mode (.work): PS C:\\src{dir}> or ops@web-03:~{dir}$ , where {dir} \
                   is where the scene has gone, with a space after it. Empty, each scene's own."
                .to_owned(),
            kind: RowKind::Text,
            value: Value::Text(self.work_prompt().unwrap_or("").to_owned()),
            here: self.file.work_prompt.is_some(),
            from: None,
            needs: None,
        }
    }

    /// The *Work mode scene* row of the page.
    fn work_scene_row(&self) -> Row {
        Row {
            key: "work_scene".to_owned(),
            label: "Work mode scene".to_owned(),
            help: "The scene work mode plays and keeps to: curl, build, tail or ssh, or a \
                   file of your own in global/work. Empty, one at random each time round."
                .to_owned(),
            kind: RowKind::Text,
            value: Value::Text(self.work_scene().unwrap_or("").to_owned()),
            here: self.file.work_scene.is_some(),
            from: None,
            needs: None,
        }
    }

    /// The *Cover after idle* row of the page.
    fn work_after_idle_row(&self) -> Row {
        Row {
            key: "work_after_idle".to_owned(),
            label: "Cover after idle".to_owned(),
            help: "Seconds without a key before a terminal covers itself with work mode; \
                   0 never."
                .to_owned(),
            kind: RowKind::Whole {
                min: 0,
                max: WORK_IDLE_MOST,
            },
            value: Value::Text(self.work_after_idle().to_string()),
            here: self.file.work_after_idle.is_some(),
            from: None,
            needs: None,
        }
    }

    /// Why nothing on Hydra's pages is changed, when nothing is.
    fn page_problem(&self) -> Option<String> {
        self.problem
            .as_ref()
            .map(|why| format!("Nothing here is changed while {why}"))
    }

    /// The *Web page port* row of the page.
    fn web_port_row(&self) -> Row {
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
            needs: None,
        }
    }

    /// The *Graphics* row of the page.
    fn graphics_row(&self) -> Row {
        Row {
            key: "graphics".to_owned(),
            label: "Graphics".to_owned(),
            help: "On Windows, how the windows are drawn. Vulkan opens at once; DirectX 12 can \
                   take half a minute to open on some computers, but is the one to choose where \
                   Vulkan crashes. Takes from Hydra's next start; WGPU_BACKEND set in the \
                   environment still wins."
                .to_owned(),
            kind: RowKind::Choice(
                Graphics::CHOICES
                    .iter()
                    .map(|(_, key, said)| ((*key).to_owned(), (*said).to_owned()))
                    .collect(),
            ),
            value: Value::Text(self.graphics().key().to_owned()),
            here: self
                .file
                .graphics
                .as_deref()
                .and_then(Graphics::of)
                .is_some(),
            from: None,
            needs: None,
        }
    }

    /// The graphics choice set to `named`, or back to its own. What was done.
    fn set_graphics_named(&mut self, named: Option<&str>) -> Result<String, String> {
        let choice =
            match named {
                None => None,
                Some(typed) => Some(Graphics::of(typed).ok_or_else(|| {
                    format!("The graphics are auto, vulkan or dx12, not {typed}.")
                })?),
            };
        let mut file = self.file.clone();
        file.graphics = choice
            .filter(|choice| *choice != Graphics::Auto)
            .map(|choice| choice.key().to_owned());
        self.keep(file)?;
        Ok(match self.graphics() {
            Graphics::Auto => {
                "The windows open on Vulkan where a card has it, DirectX 12 otherwise, from \
                 Hydra's next start."
                    .to_owned()
            }
            Graphics::Vulkan => "The windows open on Vulkan, from Hydra's next start.".to_owned(),
            Graphics::DirectX12 => {
                "The windows open on DirectX 12, from Hydra's next start.".to_owned()
            }
        })
    }

    /// The *Check for updates* and *Update on its own* rows of the page.
    fn update_rows(&self) -> [Row; 2] {
        [
            toggle(
                "check_updates",
                "Check for updates",
                "Look for a newer Hydra on its releases page as Hydra starts and \
                 every six hours; the hub says when one is out.",
                self.checks_for_updates(),
                self.file.check_updates,
            ),
            Row {
                // Fetched only once a look has found it.
                needs: (!self.checks_for_updates())
                    .then(|| "Turn on Check for updates first.".to_owned()),
                ..toggle(
                    "update_when_idle",
                    "Update on its own",
                    "Fetch a newer Hydra as soon as one is out, with no one asking. It \
                 runs from Hydra's next start: when Hydra starts fresh with nothing \
                 playing, or is started again.",
                    self.updates_on_its_own(),
                    self.file.update_when_idle,
                )
            },
        ]
    }

    /// The update switch `key` turned to `on`, or back to its own; `None`
    /// for another key.
    fn update_change(&mut self, key: &str, on: Option<bool>) -> Option<Result<String, String>> {
        let mut file = self.file.clone();
        match key {
            "check_updates" => file.check_updates = on.filter(|on| !on),
            "update_when_idle" => file.update_when_idle = on.filter(|on| *on),
            _ => return None,
        }
        if let Err(why) = self.keep(file) {
            return Some(Err(why));
        }
        Some(Ok(match key {
            "check_updates" if self.checks_for_updates() => {
                "Hydra looks for a newer release.".to_owned()
            }
            "check_updates" => "Hydra does not look for a newer release.".to_owned(),
            _ if self.updates_on_its_own() => {
                "Hydra fetches a newer release on its own, to run from its next start.".to_owned()
            }
            _ => "Hydra fetches a newer release only when asked.".to_owned(),
        }))
    }

    /// The web page's port set to `named`, or back to its own. What was
    /// done.
    fn set_web_port(&mut self, named: Option<&str>) -> Result<String, String> {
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
        Ok(format!("The web page's port is {}.", self.web_port()))
    }

    /// The switch for characters in terminals of their own turned to `on`,
    /// or back to its own; `None` for another key.
    fn terminals_change(&mut self, key: &str, on: Option<bool>) -> Option<Result<String, String>> {
        if key == "work_on_focus_lost" {
            let mut file = self.file.clone();
            file.work_on_focus_lost = on.filter(|on| *on);
            if let Err(why) = self.keep(file) {
                return Some(Err(why));
            }
            return Some(Ok(if self.work_on_focus_lost() {
                "A terminal covers itself as its window loses the focus.".to_owned()
            } else {
                "A terminal is covered by .work alone.".to_owned()
            }));
        }
        if key != "own_terminals" {
            return None;
        }
        let mut file = self.file.clone();
        file.own_terminals = on.filter(|on| *on);
        if let Err(why) = self.keep(file) {
            return Some(Err(why));
        }
        Some(Ok(if self.own_terminals() {
            "A character started from a terminal opens in a terminal of its own.".to_owned()
        } else {
            "A character started from a terminal opens in that terminal.".to_owned()
        }))
    }

    /// The Ebon Gate merchants' rows of the page: the banner and the
    /// notification.
    fn merchant_rows(&self) -> [Row; 2] {
        [
            toggle(
                "merchant_banners",
                "Ebon Gate merchant banners",
                "A banner in each character's window when an Ebon Gate merchant \
                 opens for business.",
                self.merchant_banners(),
                self.file.merchant_banners,
            ),
            toggle(
                "merchant_notices",
                "Ebon Gate merchant notifications",
                "A notification from the computer when an Ebon Gate merchant opens \
                 for business: once, however many characters the game tells.",
                self.merchant_notices(),
                self.file.merchant_notices,
            ),
        ]
    }

    /// The *Pictures in the story* and *Pictures folder* rows of the page.
    fn picture_rows(&self) -> [Row; 2] {
        [
            toggle(
                "story_pictures",
                "Pictures in the story",
                "Show the pictures scripts place in the story: from an https address, \
                 a data URI, or a file in the pictures folder.",
                self.story_pictures(),
                self.file.story_pictures,
            ),
            Row {
                key: "pictures_folder".to_owned(),
                label: "Pictures folder".to_owned(),
                help: "The folder a script's pictures may be read from, with the folders \
                       inside it. None unless chosen, and then no file is shown."
                    .to_owned(),
                kind: RowKind::Text,
                value: Value::Text(self.file.pictures_folder.clone().unwrap_or_default()),
                here: self.file.pictures_folder.is_some(),
                from: None,
                needs: (!self.story_pictures())
                    .then(|| "Turn on Pictures in the story first.".to_owned()),
            },
        ]
    }

    /// The pictures folder set to `named`, a folder there is, or to none.
    /// What was done.
    fn set_pictures_folder(&mut self, named: Option<&str>) -> Result<String, String> {
        if let Some(path) = named
            && !Path::new(path).is_dir()
        {
            return Err(format!("There is no folder at {path}."));
        }
        let mut file = self.file.clone();
        file.pictures_folder = named.map(str::to_owned);
        self.keep(file)?;
        Ok(match named {
            Some(path) => format!("Pictures are read from {path} and the folders inside it."),
            None => "No pictures folder is set: no script's file is shown.".to_owned(),
        })
    }

    /// The merchants' switch `key` turned to `on`, or back to its own;
    /// `None` for another key.
    fn merchant_change(&mut self, key: &str, on: Option<bool>) -> Option<Result<String, String>> {
        let mut file = self.file.clone();
        match key {
            "merchant_banners" => file.merchant_banners = on.filter(|on| !on),
            "merchant_notices" => file.merchant_notices = on.filter(|on| !on),
            "story_pictures" => file.story_pictures = on.filter(|on| !on),
            _ => return None,
        }
        if let Err(why) = self.keep(file) {
            return Some(Err(why));
        }
        Some(Ok(match key {
            "story_pictures" if self.story_pictures() => {
                "The pictures scripts place in the story are shown.".to_owned()
            }
            "story_pictures" => "No picture a script places in the story is shown.".to_owned(),
            "merchant_banners" if self.merchant_banners() => {
                "An Ebon Gate merchant opening shows a banner.".to_owned()
            }
            "merchant_banners" => "An Ebon Gate merchant opening shows no banner.".to_owned(),
            _ if self.merchant_notices() => {
                "An Ebon Gate merchant opening is told by a notification.".to_owned()
            }
            _ => "An Ebon Gate merchant opening is told by no notification.".to_owned(),
        }))
    }

    /// The *Start fresh after* row of the page.
    fn fresh_row(&self) -> Row {
        Row {
            key: "fresh_after".to_owned(),
            label: "Start fresh after".to_owned(),
            help: format!(
                "Seconds after the last character stops, with no window open, \
                 before Hydra starts itself again in the background, giving back \
                 all the memory its play held. {FRESH_AFTER} unless chosen; 0 never."
            ),
            kind: RowKind::Whole {
                min: 0,
                max: FRESH_MOST,
            },
            value: Value::Text(self.fresh_seconds().to_string()),
            here: self.file.fresh_seconds.is_some(),
            from: None,
            needs: None,
        }
    }

    /// The *Volume* row of the page.
    fn volume_row(&self) -> Row {
        Row {
            key: "volume".to_owned(),
            label: "Volume".to_owned(),
            help: "How loud every trigger's sound plays, a percent of the sound's \
               own loudness; a trigger's own volume is a percent of this. 0 is \
               silent."
                .to_owned(),
            kind: RowKind::Whole { min: 0, max: 100 },
            value: Value::Text(self.volume().to_string()),
            here: self.file.volume.is_some(),
            from: None,
            needs: None,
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
            needs: None,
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
            "work_prompt" => Some(self.set_work_text(named, true)),
            "work_scene" => Some(self.set_work_text(named, false)),
            "work_after_idle" => Some(self.set_work_after_idle(named)),
            "pictures_folder" => Some(self.set_pictures_folder(named)),
            "graphics" => Some(self.set_graphics_named(named)),
            _ => None,
        }
    }

    /// Work mode's prompt (`prompt`) or its scene, as the page writes it,
    /// or back to the scene's own. What was done.
    fn set_work_text(&mut self, named: Option<&str>, prompt: bool) -> Result<String, String> {
        let named = named.map(|word| word.trim_matches('"').to_owned());
        let mut file = self.file.clone();
        if prompt {
            file.work_prompt = named;
        } else {
            file.work_scene = named;
        }
        self.keep(file)?;
        Ok(if prompt {
            match self.work_prompt() {
                Some(prompt) => format!("Work mode's prompt is {prompt}"),
                None => "Work mode's prompt is each scene's own.".to_owned(),
            }
        } else {
            match self.work_scene() {
                Some(scene) => format!("Work mode plays {scene}."),
                None => "Work mode plays a scene at random each time round.".to_owned(),
            }
        })
    }

    /// Seconds idle before a terminal covers itself, as the page writes
    /// it, or back to never. What was done.
    fn set_work_after_idle(&mut self, named: Option<&str>) -> Result<String, String> {
        let seconds = match named {
            None => None,
            Some(typed) => Some(
                typed
                    .parse::<u32>()
                    .ok()
                    .filter(|seconds| *seconds <= WORK_IDLE_MOST)
                    .ok_or_else(|| {
                        format!(
                            "Covering is after 0 to {WORK_IDLE_MOST} seconds idle, not {typed}."
                        )
                    })?,
            ),
        };
        let mut file = self.file.clone();
        file.work_after_idle = seconds.filter(|seconds| *seconds != 0);
        self.keep(file)?;
        Ok(match self.work_after_idle() {
            0 => "A terminal never covers itself for idling.".to_owned(),
            n => format!("A terminal covers itself after {n} seconds without a key."),
        })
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
        let seconds = match named {
            None => None,
            Some(typed) => Some(
                typed
                    .parse::<u32>()
                    .ok()
                    .filter(|seconds| *seconds <= FRESH_MOST)
                    .ok_or_else(|| {
                        format!("Starting fresh is after 0 to {FRESH_MOST} seconds, not {typed}.")
                    })?,
            ),
        };
        let mut file = self.file.clone();
        file.fresh_seconds = seconds.filter(|seconds| *seconds != FRESH_AFTER);
        self.keep(file)?;
        let after = match self.fresh_seconds() {
            0 => return Ok("Hydra never starts fresh on its own.".to_owned()),
            60 => "a minute".to_owned(),
            n if n % 60 == 0 => format!("{} minutes", n / 60),
            1 => "a second".to_owned(),
            n => format!("{n} seconds"),
        };
        Ok(format!(
            "Hydra starts fresh {after} after the last character stops."
        ))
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

    /// Set `key` on Hydra's own pages to `to`, as the menu writes it, or
    /// back to its default (`None`), and keep it. What was done.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    pub fn change(&mut self, key: &str, to: Option<&str>) -> Result<String, String> {
        if let Some(done) = self.banner_change(key, to) {
            return done;
        }
        if let Some(lookout) = key.strip_prefix(crate::lookout::KEY) {
            let data = self.data.as_deref().ok_or_else(|| {
                "There is no data folder to keep the lookout's choices in.".to_owned()
            })?;
            return crate::lookout::change(data, lookout, to);
        }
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
            "web_port" => return self.set_web_port(named),
            "terminal_title" => {
                // Empty is kept: it leaves the title alone.
                let mut file = self.file.clone();
                file.terminal_title = to.map(str::to_owned);
                self.keep(file)?;
                return Ok(if self.terminal_title().is_empty() {
                    "A terminal's title is left as the terminal has it.".to_owned()
                } else {
                    format!("A terminal's title is {}.", self.terminal_title())
                });
            }
            _ => {}
        }
        let on = match to {
            None => None,
            Some("on") => Some(true),
            Some("off") => Some(false),
            Some(other) => return Err(format!("{key} is on or off, not {other}.")),
        };
        if let Some(done) = self.update_change(key, on) {
            return done;
        }
        if let Some(done) = self.merchant_change(key, on) {
            return done;
        }
        if let Some(done) = self.terminals_change(key, on) {
            return done;
        }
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
            other => Err(format!("Hydra's settings have no setting {other}.")),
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

/// A switch on the page: `on` now, and `set`, what the file holds of it.
/// A heading over the rows after it.
fn heading(label: &str) -> Row {
    Row {
        key: format!("heading:{}", label.to_lowercase().replace(' ', "_")),
        label: label.to_owned(),
        help: String::new(),
        kind: RowKind::Heading,
        value: Value::Unset,
        here: false,
        from: None,
        needs: None,
    }
}

fn toggle(key: &str, label: &str, help: &str, on: bool, set: Option<bool>) -> Row {
    Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(on),
        here: set.is_some(),
        from: None,
        needs: None,
    }
}

/// Whether a session records when nothing says: in a development build.
const RECORD_BY_DEFAULT: bool = cfg!(debug_assertions);

/// The file in `data`, and why it does not read, if it does not.
fn read(data: &Path) -> (File, Option<String>) {
    match std::fs::read_to_string(data.join(FILE)) {
        Ok(text) => match toml::from_str::<File>(&text) {
            // A wait kept in minutes, before it was in seconds, kept as
            // seconds from now.
            Ok(mut file) => {
                let minutes = file.fresh_after.take();
                file.fresh_seconds = file
                    .fresh_seconds
                    .or_else(|| minutes.map(|minutes| minutes.saturating_mul(60)));
                (file, None)
            }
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

/// How the windows are drawn on Windows, by the settings kept in `data`,
/// the data folder: read before the windows open, as the window itself is
/// built only once they have.
#[must_use]
pub fn graphics(data: &Path) -> Graphics {
    Own::load(data).graphics()
}

/// How long Hydra, on `data`, the data folder, rests with nothing playing
/// and no window open, after something has, before it starts fresh; `None`,
/// never.
#[must_use]
pub fn starts_fresh_after(data: &Path) -> Option<std::time::Duration> {
    Own::load(data).fresh_after()
}

/// Whether Hydra, on `data`, the data folder, looks for a newer release, and
/// whether it fetches one on its own: read afresh each time, so a switch
/// turned in the window takes at once.
#[must_use]
pub fn updates(data: &Path) -> (bool, bool) {
    let own = Own::load(data);
    (own.checks_for_updates(), own.updates_on_its_own())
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

    /// Auto until chosen; chosen, the file holds the word; auto again, it
    /// holds nothing; a word that is no choice is refused, and one a hand
    /// edit left is read as auto.
    #[test]
    fn the_graphics_choice_is_kept() {
        let mut own = Own::default();
        assert_eq!(own.graphics(), Graphics::Auto);
        assert_eq!(
            own.change("graphics", Some("dx12")),
            Ok("The windows open on DirectX 12, from Hydra's next start.".to_owned())
        );
        assert_eq!(own.graphics(), Graphics::DirectX12);
        assert_eq!(own.file.graphics.as_deref(), Some("dx12"));
        assert!(own.change("graphics", Some("opengl")).is_err());
        assert_eq!(own.graphics(), Graphics::DirectX12);
        own.change("graphics", Some("auto")).unwrap();
        assert_eq!(own.file.graphics, None);
        own.change("graphics", Some("vulkan")).unwrap();
        own.change("graphics", None).unwrap();
        assert_eq!(own.file.graphics, None);
        own.file.graphics = Some("metal".to_owned());
        assert_eq!(own.graphics(), Graphics::Auto);
        let row = own
            .pages(&[], None)
            .into_iter()
            .flat_map(|page| page.rows)
            .find(|row| row.key == "graphics")
            .expect("a Graphics row");
        assert_eq!(row.value, Value::Text("auto".to_owned()));
        assert!(!row.here);
    }

    /// Hydra's own settings are three pages: *General* -- what it records,
    /// serves, plays and is -- *Hub*, the theme it wears, there alone, and
    /// *Banners*, how every window shows them.
    #[test]
    fn hydras_own_settings_are_general_hub_and_banners() {
        let own = Own::default();
        let pages = own.pages(&["Despana".to_owned()], None);
        let ids: Vec<&str> = pages.iter().map(|page| page.id.as_str()).collect();
        assert_eq!(ids, [PAGE, HUB_PAGE, crate::banner::PAGE]);
        let keys = |at: usize| -> Vec<&str> {
            pages[at]
                .rows
                .iter()
                .filter(|row| row.kind != RowKind::Heading)
                .map(|row| row.key.as_str())
                .collect()
        };
        for key in [
            "player_log",
            "record_sessions",
            "web_page",
            "zoom",
            "volume",
            "graphics",
        ] {
            assert!(keys(0).contains(&key), "{key} on General");
        }
        assert!(!keys(0).contains(&"theme"), "the theme is the Hub's");
        assert_eq!(keys(1), ["theme", "follow_computer", "light_theme"]);
    }

    /// A zoom the file gives that no window could be drawn at is read as
    /// one it could: the nearest bound, or 1 for one that is no number.
    #[test]
    fn a_zoom_from_the_file_is_held_to_what_can_be_drawn() {
        let mut own = Own::default();
        for (written, read) in [
            (Some(0.0), ZOOM_LEAST),
            (Some(50.0), ZOOM_MOST),
            (Some(f32::NAN), 1.0),
            (Some(1.25), 1.25),
            (None, 1.0),
        ] {
            own.file.zoom = written;
            assert!((own.zoom() - read).abs() < f32::EPSILON, "{written:?}");
        }
    }

    /// A terminal's title is the default until chosen; chosen empty, it is
    /// kept empty, which leaves the title alone; put back, the default.
    #[test]
    fn work_mode_settings_are_kept() {
        let data = std::env::temp_dir().join(format!("hydra-own-work-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert_eq!(own.work_prompt(), None);
        assert_eq!(own.work_scene(), None);
        assert!(!own.work_on_focus_lost());
        assert_eq!(own.work_after_idle(), 0);
        assert!(own.change("work_prompt", Some("PS C:\\> ")).is_ok());
        assert!(own.change("work_scene", Some("\"curl\"")).is_ok());
        assert!(own.change("work_on_focus_lost", Some("on")).is_ok());
        assert!(own.change("work_after_idle", Some("120")).is_ok());
        let kept = Own::load(&data);
        assert_eq!(
            kept.work_prompt(),
            Some("PS C:\\>"),
            "trimmed as kept; a space is drawn after it"
        );
        assert_eq!(kept.work_scene(), Some("curl"));
        assert!(kept.work_on_focus_lost());
        assert_eq!(kept.work_after_idle(), 120);
        assert!(own.change("work_after_idle", Some("day")).is_err());
        assert!(own.change("work_after_idle", Some("0")).is_ok());
        assert!(own.change("work_prompt", Some("")).is_ok());
        assert_eq!(Own::load(&data).work_after_idle(), 0);
        assert_eq!(Own::load(&data).work_prompt(), None);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_terminal_title_is_kept_even_empty() {
        let data = std::env::temp_dir().join(format!("hydra-own-title-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert_eq!(own.terminal_title(), TERMINAL_TITLE);
        assert!(
            own.change("terminal_title", Some("{character} in {room}"))
                .is_ok()
        );
        assert_eq!(Own::load(&data).terminal_title(), "{character} in {room}");
        assert!(own.change("terminal_title", Some("")).is_ok());
        assert_eq!(Own::load(&data).terminal_title(), "");
        assert!(own.change("terminal_title", None).is_ok());
        assert_eq!(Own::load(&data).terminal_title(), TERMINAL_TITLE);
        let _ = std::fs::remove_dir_all(&data);
    }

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

    /// A minute unless chosen, in seconds, 0 never, the file holding
    /// nothing of it at a minute; a wait kept in minutes before is read as
    /// those minutes.
    #[test]
    fn starting_fresh_is_after_a_minute_unless_chosen() {
        use std::time::Duration;
        let data = std::env::temp_dir().join(format!("hydra-own-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert_eq!(own.fresh_after(), Some(Duration::from_mins(1)));
        assert!(own.change("fresh_after", Some("90")).is_ok());
        assert_eq!(starts_fresh_after(&data), Some(Duration::from_secs(90)));
        assert!(own.change("fresh_after", Some("0")).is_ok());
        assert_eq!(starts_fresh_after(&data), None, "0 is never");
        assert!(own.change("fresh_after", Some("soon")).is_err());
        std::fs::write(data.join(FILE), "fresh_after = 10\n").expect("written");
        assert_eq!(
            starts_fresh_after(&data),
            Some(Duration::from_mins(10)),
            "minutes, as it was kept"
        );
        let mut own = Own::load(&data);
        assert!(own.change("fresh_after", Some("60")).is_ok());
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some(""),
            "a minute is written by leaving it out"
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Hydra looks for updates unless switched off, and fetches one on its
    /// own only when switched on; at either default the file holds nothing
    /// of it.
    #[test]
    fn updates_are_looked_for_and_fetched_only_when_asked() {
        let data = std::env::temp_dir().join(format!("hydra-own-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert_eq!(updates(&data), (true, false));
        assert!(own.change("check_updates", Some("off")).is_ok());
        assert!(own.change("update_when_idle", Some("on")).is_ok());
        assert_eq!(updates(&data), (false, true));
        assert!(own.change("update_when_idle", Some("soon")).is_err());
        assert!(own.change("check_updates", Some("on")).is_ok());
        assert!(own.change("update_when_idle", None).is_ok());
        assert_eq!(updates(&data), (true, false));
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some(""),
            "the defaults are written by leaving them out"
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A merchant's banner and notification are each on unless switched
    /// off, both on the page; switched back on, the file holds nothing.
    #[test]
    fn the_merchants_switches_are_kept() {
        let data = std::env::temp_dir().join(format!("hydra-own-merchants-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut own = Own::load(&data);
        assert!(
            own.merchant_banners() && own.merchant_notices(),
            "on by default"
        );
        let keys: Vec<String> = own
            .pages(&[], None)
            .into_iter()
            .flat_map(|page| page.rows)
            .map(|row| row.key)
            .collect();
        assert!(keys.contains(&"merchant_banners".to_owned()), "{keys:?}");
        assert!(keys.contains(&"merchant_notices".to_owned()), "{keys:?}");
        assert!(own.change("merchant_banners", Some("off")).is_ok());
        assert!(own.change("merchant_notices", Some("off")).is_ok());
        let kept = Own::load(&data);
        assert!(!kept.merchant_banners() && !kept.merchant_notices());
        assert!(own.change("merchant_notices", Some("soon")).is_err());
        assert!(own.change("merchant_banners", Some("on")).is_ok());
        assert!(own.change("merchant_notices", None).is_ok());
        assert!(own.merchant_banners() && own.merchant_notices());
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some(""),
            "the defaults are written by leaving them out"
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Pictures are shown unless switched off; the folder is none unless
    /// chosen, only a folder there is, and none again when cleared.
    #[test]
    fn the_pictures_settings_are_kept() {
        let data = std::env::temp_dir().join(format!("hydra-own-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let pictures = data.join("pictures");
        std::fs::create_dir_all(&pictures).expect("made");
        let mut own = Own::load(&data);
        assert!(own.story_pictures(), "on by default");
        assert_eq!(own.pictures_folder(), None, "none unless chosen");
        assert!(own.change("story_pictures", Some("off")).is_ok());
        assert!(!Own::load(&data).story_pictures());
        assert!(
            own.change(
                "pictures_folder",
                Some(&data.join("none").to_string_lossy())
            )
            .is_err(),
            "no folder there"
        );
        assert!(
            own.change("pictures_folder", Some(&pictures.to_string_lossy()))
                .is_ok()
        );
        assert_eq!(Own::load(&data).pictures_folder(), Some(pictures.clone()));
        assert!(
            own.change("pictures_folder", Some("  ")).is_ok(),
            "blank is none"
        );
        assert_eq!(own.pictures_folder(), None);
        assert!(own.change("story_pictures", None).is_ok());
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).ok().as_deref(),
            Some(""),
            "the defaults are written by leaving them out"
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
