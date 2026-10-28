//! Work mode: the terminal's screen covered, so that a glance at it shows a
//! terminal at work and nothing of the game.
//!
//! `.work` typed on a character's screen covers it; `.work off`, or `.work`
//! again, lifts the cover. `.work on` covers and `.work off` lifts, for a
//! key bound to one or the other. While covered, nothing of the game is
//! drawn, no menu or editor opens, the mouse does nothing, and the title is
//! a shell's; the command line is still the command line, drawn after a
//! shell's prompt, so what is typed goes to the game as always, and the
//! characters play on.
//!
//! The cover plays a *scene*: a shell running a job, line by line at a
//! believable pace, with its names drawn afresh each time round. Four are
//! shipped and written to `global/work/` in the data folder the first time
//! the cover goes up, where a player may change them or add their own:
//! `curl` (repositories fetched and cloned), `build` (a Rust workspace
//! compiled and tested), `tail` (a web server's log followed) and `ssh` (a
//! remote host's journal). `.work curl` plays that one and keeps to it;
//! bare `.work` plays one at random each time round. Nothing is fetched
//! from anywhere: a progress meter is a formula, and the names are lists in
//! the scene's file.
//!
//! One thing of the game does pass the cover: a line the lookout picked out
//! (`hydra_lookout`), which may be a script check. It is written into the
//! scene as its next line of output, in the scene's own colour, with no
//! mark: one odd line in a wall of output to anyone else, and the warning
//! to the player, who knows to look.
//!
//! A scene file:
//!
//! ```toml
//! title = "curl"                 # the terminal's title while this plays
//! prompt = "PS C:\\src{dir}> "   # {dir}: where the scene has gone
//! rest = 20                      # seconds idle at the prompt before it plays again
//!
//! [names]                        # {repo}, {user}: one picked each time round
//! repo = ["fast-json-rs", "kube-rollout"]
//! user = ["mkdev", "lindqvist"]
//!
//! [[lines]]
//! text = "git clone https://github.com/{user}/{repo}.git"
//! wait = 1.5                     # seconds after the line before
//! jitter = 1                     # at most this much more or less
//! color = "plain"                # plain, dim, green, yellow, red, cyan, magenta
//!
//! [[lines]]
//! meter = "git"                  # a progress meter, redrawn in place
//! lasts = 8                      # seconds to reach the end
//!
//! [[lines]]
//! text = "cd {repo}"
//! dir = "\\{repo}"               # the prompt's {dir} from here
//!
//! [[lines]]
//! text = "{n:100-999} {hash}"    # a number in a range, a short commit hash
//! times = 40                     # the line again this many times, names drawn afresh
//!
//! [[lines]]
//! text = "{date} {clock} ok"     # today, and the time of day as the scene has it
//! ```
//!
//! The clock is the real one, read when the cover goes up, and runs with
//! it: `{clock}` is `14:36:10`, `{date}` is `28/Oct/2026`, `{day}` is
//! `Oct 28`.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use serde::Deserialize;

use crate::edit::LineEdit;
use crate::hits::Hits;
use crate::text::{Piece, draw_row};

/// What `.work` asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Cover the screen.
    On,
    /// Lift the cover.
    Off,
    /// Whichever it is not.
    Toggle,
    /// Cover the screen with the scene named, and keep to it.
    Scene(String),
}

/// What `.work help` says.
pub const HELP: &str = "work: cover this terminal's screen so it shows a shell at work and \
    nothing of the game, or lift the cover; work on, work off: one or the other; work curl \
    (or build, tail, ssh, or a scene of your own in global/work): that scene, and no other. \
    What is typed still goes to the game.";

/// The words after `.work`, read.
///
/// # Errors
///
/// A word it does not know: the help.
pub fn asked(rest: &str) -> Result<Asked, String> {
    let word = rest.trim().to_ascii_lowercase();
    match word.as_str() {
        "" | "toggle" => Ok(Asked::Toggle),
        "on" => Ok(Asked::On),
        "off" => Ok(Asked::Off),
        "help" | "?" => Err(HELP.to_owned()),
        name if name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
        {
            Ok(Asked::Scene(name.to_owned()))
        }
        _ => Err(HELP.to_owned()),
    }
}

/// The scenes shipped, by name.
const SHIPPED: [(&str, &str); 4] = [
    ("curl", include_str!("../scenes/curl.toml")),
    ("build", include_str!("../scenes/build.toml")),
    ("tail", include_str!("../scenes/tail.toml")),
    ("ssh", include_str!("../scenes/ssh.toml")),
];

/// The most lines of output kept.
const MOST_ROWS: usize = 400;

/// How often a running meter is redrawn.
const METER_TICK: Duration = Duration::from_millis(120);

/// The ground every scene is drawn on.
const GROUND: Color = Color::Rgb(12, 12, 12);

/// A colour a line is drawn in: a dark terminal's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// The terminal's text.
    #[default]
    Plain,
    /// Dimmed.
    Dim,
    /// Green.
    Green,
    /// Yellow.
    Yellow,
    /// Red.
    Red,
    /// Cyan.
    Cyan,
    /// Magenta.
    Magenta,
}

impl Tone {
    /// The colour drawn.
    const fn color(self) -> Color {
        match self {
            Self::Plain => Color::Rgb(204, 204, 204),
            Self::Dim => Color::Rgb(118, 118, 118),
            Self::Green => Color::Rgb(22, 198, 12),
            Self::Yellow => Color::Rgb(193, 156, 0),
            Self::Red => Color::Rgb(231, 72, 86),
            Self::Cyan => Color::Rgb(58, 150, 221),
            Self::Magenta => Color::Rgb(180, 0, 158),
        }
    }
}

/// A progress meter, redrawn in place until it is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Meter {
    /// `curl`'s table: total, received, speed, times.
    Curl,
    /// `git clone`'s `Receiving objects`.
    Git,
}

/// One line of a scene.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptLine {
    /// The text, with its slots.
    #[serde(default)]
    pub text: String,
    /// Seconds after the line before.
    #[serde(default)]
    pub wait: f64,
    /// At most this many seconds more or less.
    #[serde(default)]
    pub jitter: f64,
    /// Its colour.
    #[serde(default)]
    pub color: Tone,
    /// A meter in place of text.
    #[serde(default)]
    pub meter: Option<Meter>,
    /// Seconds a meter takes to reach the end.
    #[serde(default)]
    pub lasts: f64,
    /// The prompt's `{dir}` from this line on.
    #[serde(default)]
    pub dir: Option<String>,
    /// The screen cleared before this line.
    #[serde(default)]
    pub clear: bool,
    /// The line again this many times, its slots drawn afresh each time.
    #[serde(default)]
    pub times: u32,
}

/// A scene: a shell's job, line by line.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// The terminal's title while it plays.
    pub title: String,
    /// The prompt, with `{dir}`.
    #[serde(default = "default_prompt")]
    pub prompt: String,
    /// Seconds idle at the prompt before it plays again.
    #[serde(default = "default_rest")]
    pub rest: f64,
    /// Each named list a slot draws from.
    #[serde(default)]
    pub names: BTreeMap<String, Vec<String>>,
    /// Its lines.
    #[serde(default)]
    pub lines: Vec<ScriptLine>,
}

fn default_prompt() -> String {
    "PS C:\\src{dir}> ".to_owned()
}

const fn default_rest() -> f64 {
    15.0
}

impl Scene {
    /// A scene read from its file's text.
    ///
    /// # Errors
    ///
    /// It is not a scene.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|why| why.to_string())
    }

    /// The folder the scenes are kept in, in the data folder `data`.
    #[must_use]
    pub fn folder(data: &Path) -> PathBuf {
        data.join("global").join("work")
    }

    /// The shipped scenes written to their folder, each unless one of its
    /// name is there already: what the player changes stays changed.
    pub fn ship(data: &Path) {
        let folder = Self::folder(data);
        if std::fs::create_dir_all(&folder).is_err() {
            return;
        }
        for (name, text) in SHIPPED {
            let path = folder.join(format!("{name}.toml"));
            if !path.exists() {
                let _ = std::fs::write(path, text);
            }
        }
    }

    /// Every scene's name: the files in the folder, else the shipped.
    #[must_use]
    pub fn names(data: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(Self::folder(data))
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
                    .filter_map(|path| {
                        path.file_stem()
                            .map(|stem| stem.to_string_lossy().into_owned())
                    })
                    .collect()
            })
            .unwrap_or_default();
        if names.is_empty() {
            names = SHIPPED.iter().map(|(name, _)| (*name).to_owned()).collect();
        }
        names.sort();
        names
    }

    /// The scene named `name`: the player's file, else the shipped one.
    ///
    /// # Errors
    ///
    /// None of that name, or a file that is not a scene.
    pub fn read(data: &Path, name: &str) -> Result<Self, String> {
        let path = Self::folder(data).join(format!("{name}.toml"));
        if let Ok(text) = std::fs::read_to_string(&path) {
            return Self::parse(&text).map_err(|why| format!("{}: {why}", path.display()));
        }
        SHIPPED
            .iter()
            .find(|(shipped, _)| *shipped == name)
            .map_or_else(
                || Err(format!("No scene is named {name}.")),
                |(_, text)| Self::parse(text),
            )
    }
}

/// Numbers drawn, from a seed: the same seed, the same scene.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    /// From `seed`.
    #[must_use]
    pub const fn seeded(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    /// From the clock.
    #[must_use]
    pub fn now() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |since| {
                u64::try_from(since.as_nanos() % (1u128 << 64)).unwrap_or(1)
            });
        Self::seeded(nanos ^ (u64::from(std::process::id()) << 32))
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number below `n`; 0 for 0.
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }

    /// A number from `low` to `high`, both in.
    pub fn range(&mut self, low: u64, high: u64) -> u64 {
        if high <= low {
            low
        } else {
            low + self.below(high - low + 1)
        }
    }

    /// From 0 up to, not reaching, 1.
    #[expect(
        clippy::cast_precision_loss,
        reason = "53 bits, which an f64 holds exactly"
    )]
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// One of `items`; none of none.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        let count = u64::try_from(items.len()).unwrap_or(u64::MAX);
        let at = usize::try_from(self.below(count)).unwrap_or(0);
        items.get(at)
    }
}

/// A meter running.
#[derive(Debug)]
struct Running {
    meter: Meter,
    began: Instant,
    lasts: Duration,
    /// Bytes for curl, objects for git.
    total: u64,
    /// The speed's wander, so it is never quite steady.
    wander: f64,
}

/// One row of output.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    text: String,
    tone: Tone,
}

/// The cover, and the scene it plays.
#[derive(Debug)]
pub struct Work {
    scene: Scene,
    /// The scene's name; none, one chosen at random each time round.
    chosen: Option<String>,
    /// The player's prompt, over every scene's own.
    prompt: Option<String>,
    data: PathBuf,
    rng: Rng,
    /// The names drawn for this time round.
    slots: BTreeMap<String, String>,
    dir: String,
    rows: VecDeque<Row>,
    /// The next line to play.
    at: usize,
    /// When the cover went up, and the clock then: `{clock}` is that clock
    /// run on by how long since.
    began: (Instant, jiff::Zoned),
    /// The last tick: what `{clock}` says.
    now: Instant,
    /// How many times the line at `at` has played.
    played: u32,
    next_at: Instant,
    meter: Option<Running>,
    /// Lookout lines heard, as far as shown.
    lookout_heard: u64,
}

impl Work {
    /// The cover up, over the data folder `data`, playing the scene named
    /// `chosen` or one at random, from `now`; `lookout_heard` lookout
    /// lines are old news.
    ///
    /// # Errors
    ///
    /// No scene of that name, or one that does not read.
    pub fn start(
        data: &Path,
        chosen: Option<&str>,
        now: Instant,
        lookout_heard: u64,
    ) -> Result<Self, String> {
        Self::start_with(data, chosen, now, lookout_heard, Rng::now())
    }

    /// [`Self::start`] drawing its numbers from `rng`.
    ///
    /// # Errors
    ///
    /// As [`Self::start`].
    pub fn start_with(
        data: &Path,
        chosen: Option<&str>,
        now: Instant,
        lookout_heard: u64,
        mut rng: Rng,
    ) -> Result<Self, String> {
        Scene::ship(data);
        let name = chosen.map_or_else(
            || {
                let names = Scene::names(data);
                rng.pick(&names)
                    .cloned()
                    .unwrap_or_else(|| "curl".to_owned())
            },
            str::to_owned,
        );
        let scene = Scene::read(data, &name)?;
        let mut work = Self {
            scene,
            chosen: chosen.map(str::to_owned),
            prompt: None,
            data: data.to_path_buf(),
            rng,
            slots: BTreeMap::new(),
            dir: String::new(),
            rows: VecDeque::new(),
            at: 0,
            began: (now, jiff::Zoned::now()),
            now,
            played: 0,
            next_at: now,
            meter: None,
            lookout_heard,
        };
        work.next_at = now + work.wait_of(0);
        Ok(work)
    }

    /// The terminal's title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.scene.title
    }

    /// The scene's name, when one was asked for.
    #[must_use]
    pub fn chosen(&self) -> Option<&str> {
        self.chosen.as_deref()
    }

    /// The command line drawn after `prompt` rather than each scene's own,
    /// `{dir}` filled as the scene has gone.
    #[must_use]
    pub fn with_prompt(mut self, prompt: Option<&str>) -> Self {
        self.prompt = prompt.map(str::to_owned);
        self
    }

    /// The clock as the scene has it: the real one, run on from when the
    /// cover went up.
    fn clock(&self) -> jiff::Zoned {
        let since = self.now.saturating_duration_since(self.began.0);
        let since = jiff::SignedDuration::try_from(since).unwrap_or_default();
        self.began
            .1
            .checked_add(since)
            .unwrap_or_else(|_| self.began.1.clone())
    }

    /// The rows of output, for the tests.
    #[cfg(test)]
    fn texts(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.text.clone()).collect()
    }

    /// How long until the line at `at` is due.
    fn wait_of(&mut self, at: usize) -> Duration {
        let Some(line) = self.scene.lines.get(at) else {
            return Duration::from_secs_f64(self.scene.rest.max(0.0));
        };
        let jitter = line.jitter * (self.rng.unit() * 2.0 - 1.0);
        Duration::from_secs_f64((line.wait + jitter).max(0.0))
    }

    /// `text` with its slots filled: `{name}` from the scene's lists, kept
    /// for the time round; `{hash}` seven hex digits; `{n:a-b}` a number
    /// from a to b; `{dir}` where the scene has gone.
    fn fill(&mut self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            let Some(close) = after.find('}') else {
                out.push_str(&rest[open..]);
                return out;
            };
            let slot = &after[..close];
            rest = &after[close + 1..];
            if slot == "dir" {
                out.push_str(&self.dir);
            } else if slot == "clock" {
                out.push_str(&self.clock().strftime("%H:%M:%S").to_string());
            } else if slot == "date" {
                out.push_str(&self.clock().strftime("%d/%b/%Y").to_string());
            } else if slot == "day" {
                out.push_str(&self.clock().strftime("%b %d").to_string());
            } else if slot == "hash" {
                for _ in 0..7 {
                    let digit = u32::try_from(self.rng.below(16)).unwrap_or(0);
                    out.push(char::from_digit(digit, 16).unwrap_or('0'));
                }
            } else if let Some(range) = slot.strip_prefix("n:")
                && let Some((low, high)) = range.split_once('-')
                && let (Ok(low), Ok(high)) = (low.parse::<u64>(), high.parse::<u64>())
            {
                out.push_str(&self.rng.range(low, high).to_string());
            } else if let Some(kept) = self.slots.get(slot) {
                out.push_str(kept);
            } else if let Some(names) = self.scene.names.get(slot)
                && let Some(picked) = self.rng.pick(names).cloned()
            {
                // A name may hold slots of its own.
                let picked = self.fill(&picked);
                out.push_str(&picked);
                self.slots.insert(slot.to_owned(), picked);
            } else {
                out.push('{');
                out.push_str(slot);
                out.push('}');
            }
        }
        out.push_str(rest);
        out
    }

    /// `text` with slots filled afresh every time: `{name}` drawn again.
    fn fill_fresh(&mut self, text: &str) -> String {
        self.slots.clear();
        self.fill(text)
    }

    fn push(&mut self, text: String, tone: Tone) {
        if self.rows.len() >= MOST_ROWS {
            self.rows.pop_front();
        }
        self.rows.push_back(Row { text, tone });
    }

    /// The scene played up to `now`: each line due put out, a meter run
    /// on, the scene begun again once it is through.
    pub fn tick(&mut self, now: Instant) {
        self.now = now;
        if let Some(running) = &self.meter {
            let elapsed = now.saturating_duration_since(running.began);
            if elapsed < running.lasts {
                return;
            }
            let (text, tone) = meter_row(running, running.lasts, true);
            if let Some(last) = self.rows.back_mut() {
                *last = Row { text, tone };
            }
            self.meter = None;
            self.at += 1;
            self.played = 0;
            self.next_at = now + self.wait_of(self.at);
        }
        // At most a few lines a tick: a terminal left for an hour catches
        // up in a moment, not all at once.
        for _ in 0..64 {
            if now < self.next_at {
                return;
            }
            if self.at >= self.scene.lines.len() {
                self.again(now);
                continue;
            }
            let line = self.scene.lines[self.at].clone();
            if line.clear && self.played == 0 {
                self.rows.clear();
            }
            if let Some(dir) = &line.dir {
                self.dir = self.fill(dir);
            }
            if let Some(meter) = line.meter {
                let total = match meter {
                    Meter::Curl => self.rng.range(180_000, 42_000_000),
                    Meter::Git => self.rng.range(240, 9_000),
                };
                let running = Running {
                    meter,
                    began: now,
                    lasts: Duration::from_secs_f64(line.lasts.max(0.5)),
                    total,
                    wander: self.rng.unit(),
                };
                let (text, tone) = meter_row(&running, Duration::ZERO, false);
                self.push(text, tone);
                self.meter = Some(running);
                return;
            }
            let text = if line.times > 1 {
                self.fill_fresh(&line.text)
            } else {
                self.fill(&line.text)
            };
            self.push(text, line.color);
            self.played += 1;
            if self.played < line.times {
                let wait = self.wait_of(self.at);
                self.next_at += wait;
                continue;
            }
            self.at += 1;
            self.played = 0;
            let wait = self.wait_of(self.at);
            self.next_at += wait;
        }
    }

    /// The scene through: its names drawn afresh, or another scene when
    /// none was chosen, and begun again.
    fn again(&mut self, now: Instant) {
        self.slots.clear();
        self.dir.clear();
        self.at = 0;
        self.played = 0;
        if self.chosen.is_none() {
            let names = Scene::names(&self.data);
            if let Some(name) = self.rng.pick(&names).cloned()
                && let Ok(scene) = Scene::read(&self.data, &name)
            {
                self.scene = scene;
            }
        }
        self.next_at = now + self.wait_of(0);
    }

    /// How long until the scene has something to draw.
    #[must_use]
    pub fn due(&self, now: Instant) -> Duration {
        if self.meter.is_some() {
            return METER_TICK;
        }
        self.next_at.saturating_duration_since(now)
    }

    /// The lookout's lines heard on `streams`, those not yet shown put out
    /// as the scene's next lines.
    pub fn hear_lookout(&mut self, streams: &hydra_ui::story::Streams) {
        let Some(kept) = streams.get(hydra_lookout::STREAM) else {
            return;
        };
        if kept.heard <= self.lookout_heard {
            return;
        }
        let new = usize::try_from(kept.heard - self.lookout_heard).unwrap_or(usize::MAX);
        let skip = kept.lines.len().saturating_sub(new);
        let texts: Vec<String> = kept
            .lines
            .iter()
            .skip(skip)
            .map(|(_, runs)| runs.iter().map(|run| run.text.as_str()).collect::<String>())
            .collect();
        for text in texts {
            self.push(text, Tone::Plain);
        }
        self.lookout_heard = kept.heard;
    }

    /// The cover drawn over the whole of `area`: the scene's output above
    /// the prompt with the command line `input` after it, on the last row.
    /// Where the cursor goes.
    pub fn draw(&mut self, buf: &mut Buffer, area: Rect, input: &LineEdit) -> Option<(u16, u16)> {
        let plain = Style::default().fg(Tone::Plain.color()).bg(GROUND);
        buf.set_style(area, plain);
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                buf[(x, y)].set_symbol(" ");
            }
        }
        if area.height == 0 || area.width == 0 {
            return None;
        }
        if let Some(running) = &self.meter
            && let Some(last) = self.rows.back_mut()
        {
            let elapsed = Instant::now().saturating_duration_since(running.began);
            let (text, tone) = meter_row(running, elapsed, false);
            *last = Row { text, tone };
        }
        let y = area.y + area.height - 1;
        let shown = usize::from(area.height - 1);
        // Newest at the bottom, each row wrapped at the width as a terminal
        // wraps, mid-word and all; only as many as fit are laid out.
        let width = usize::from(area.width);
        let mut laid: Vec<(String, Tone)> = Vec::new();
        for row in self.rows.iter().rev() {
            let mut pieces = wrap(&row.text, width);
            pieces.reverse();
            for piece in pieces {
                laid.push((piece, row.tone));
                if laid.len() >= shown {
                    break;
                }
            }
            if laid.len() >= shown {
                break;
            }
        }
        let top = shown - laid.len();
        for (at, (text, tone)) in laid.into_iter().rev().enumerate() {
            draw_row(
                buf,
                (
                    area.x,
                    area.y + u16::try_from(top + at).unwrap_or(u16::MAX),
                    area.width,
                ),
                &[Piece::new(
                    text,
                    Style::default().fg(tone.color()).bg(GROUND),
                )],
                &mut Hits::default(),
                None,
            );
        }
        // A prompt ends in a space, whether the player's was kept with one.
        let mut prompt = self
            .prompt
            .as_deref()
            .unwrap_or(&self.scene.prompt)
            .replace("{dir}", &self.dir);
        if !prompt.ends_with(' ') {
            prompt.push(' ');
        }
        let took = draw_row(
            buf,
            (area.x, y, area.width),
            &[Piece::new(prompt, plain)],
            &mut Hits::default(),
            None,
        );
        let width = area.width.saturating_sub(took + 1);
        let (typed, at) = input.shown(usize::from(width));
        draw_row(
            buf,
            (area.x + took, y, width),
            &[Piece::new(typed, plain)],
            &mut Hits::default(),
            None,
        );
        let at = u16::try_from(at).unwrap_or(u16::MAX);
        Some((area.x + took + at.min(width), y))
    }
}

/// `text` cut into rows no wider than `width`, as a terminal wraps a
/// long line: at the width, whatever the word. An empty text is one empty
/// row; a width of 0, the text whole.
fn wrap(text: &str, width: usize) -> Vec<String> {
    use unicode_width::UnicodeWidthChar as _;
    if width == 0 || text.is_empty() {
        return vec![text.to_owned()];
    }
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > width && !row.is_empty() {
            rows.push(std::mem::take(&mut row));
            used = 0;
        }
        row.push(c);
        used += w;
    }
    rows.push(row);
    rows
}

/// `bytes` as curl prints a size: `1234k`, `12.3M`.
#[expect(
    clippy::cast_precision_loss,
    reason = "a download's size, far below 2^53"
)]
fn size(bytes: u64) -> String {
    if bytes >= 10_000_000 {
        format!("{:.1}M", bytes as f64 / 1_048_576.0)
    } else if bytes >= 10_000 {
        format!("{}k", bytes / 1024)
    } else {
        bytes.to_string()
    }
}

/// `seconds` as curl prints a time: `0:00:12`.
fn clock(seconds: u64) -> String {
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// `bytes` as git prints a size: `12.40 MiB`.
fn mib(bytes: f64) -> String {
    if bytes >= 1_048_576.0 {
        format!("{:.2} MiB", bytes / 1_048_576.0)
    } else {
        format!("{:.2} KiB", bytes / 1024.0)
    }
}

/// A running meter's row after `elapsed`; `done`, its last.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a meter's shares, sizes and seconds: small, rounded, never negative"
)]
fn meter_row(running: &Running, elapsed: Duration, done: bool) -> (String, Tone) {
    let lasts = running.lasts.as_secs_f64().max(0.001);
    let secs = elapsed.as_secs_f64();
    // Not quite steady: a little faster, then slower, as a download is.
    let wobble = 1.0 + 0.12 * (secs * (2.0 + running.wander * 3.0)).sin();
    let share = if done {
        1.0
    } else {
        (secs / lasts * wobble).clamp(0.0, 0.99)
    };
    let seconds = secs.round() as u64;
    let text = match running.meter {
        Meter::Curl => {
            let got = (running.total as f64 * share) as u64;
            let speed = if secs > 0.2 {
                (got as f64 / secs) as u64
            } else {
                0
            };
            let left = if done {
                "--:--:--".to_owned()
            } else {
                clock(((lasts - secs).max(0.0)).round() as u64)
            };
            let pct = (share * 100.0) as u64;
            format!(
                "{pct:>3} {:>5}  {pct:>3} {:>5}    0     0  {:>5}      0  {}  {}  {}  {:>5}",
                size(running.total),
                size(got),
                size(speed),
                clock(lasts.round() as u64),
                clock(seconds),
                left,
                size(speed),
            )
        }
        Meter::Git => {
            let got = (running.total as f64 * share) as u64;
            let bytes = running.total as f64 * 6_700.0 * share;
            let speed = if secs > 0.2 { bytes / secs } else { 0.0 };
            let pct = (share * 100.0) as u64;
            if done {
                format!(
                    "Receiving objects: 100% ({got}/{}), {}, {}/s, done.",
                    running.total,
                    mib(bytes),
                    mib(speed)
                )
            } else {
                format!(
                    "Receiving objects: {pct:>3}% ({got}/{}), {} | {}/s",
                    running.total,
                    mib(bytes),
                    mib(speed)
                )
            }
        }
    };
    (text, Tone::Plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-tui-work-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        dir
    }

    /// `.work` toggles, `on` and `off` say which, anything else is the help.
    #[test]
    fn the_words_are_read() {
        assert_eq!(asked(""), Ok(Asked::Toggle));
        assert_eq!(asked(" ON "), Ok(Asked::On));
        assert_eq!(asked("off"), Ok(Asked::Off));
        assert_eq!(asked("two words"), Err(HELP.to_owned()));
    }

    /// Every shipped scene parses, has a title and lines, and names every
    /// slot its lines use.
    #[test]
    fn the_shipped_scenes_are_whole() {
        for (name, text) in SHIPPED {
            let scene = Scene::parse(text).unwrap_or_else(|why| panic!("{name}: {why}"));
            assert!(!scene.title.is_empty(), "{name} has a title");
            assert!(scene.lines.len() > 5, "{name} has lines");
            for line in &scene.lines {
                let mut rest = line.text.as_str();
                while let Some(open) = rest.find('{') {
                    let after = &rest[open + 1..];
                    let close = after.find('}').expect("a slot closes");
                    let slot = &after[..close];
                    rest = &after[close + 1..];
                    let known = matches!(slot, "dir" | "hash" | "clock" | "date" | "day")
                        || slot.starts_with("n:")
                        || scene.names.contains_key(slot);
                    assert!(known, "{name}: {{{slot}}} is named in [names]");
                }
                if line.meter.is_some() {
                    assert!(line.lasts > 0.0, "{name}: a meter lasts");
                }
            }
        }
    }

    /// The shipped scenes are written to the data folder once, and a
    /// player's own file is read over the shipped one.
    #[test]
    fn the_scenes_are_shipped_and_the_players_read() {
        let dir = folder("ship");
        Scene::ship(&dir);
        let names = Scene::names(&dir);
        assert_eq!(names, ["build", "curl", "ssh", "tail"]);
        std::fs::write(
            Scene::folder(&dir).join("curl.toml"),
            "title = \"mine\"\n[[lines]]\ntext = \"echo hi\"\n",
        )
        .expect("written");
        Scene::ship(&dir);
        assert_eq!(Scene::read(&dir, "curl").expect("read").title, "mine");
        assert!(Scene::read(&dir, "nope").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A scene plays its lines in order at their waits, fills its slots
    /// the same all the way round, draws a meter to its end, and goes
    /// round again with the names drawn afresh.
    #[test]
    fn a_scene_plays_in_order() {
        let dir = folder("plays");
        let text = r#"
title = "t"
rest = 5
[names]
repo = ["alpha", "beta", "gamma", "delta"]
[[lines]]
text = "git clone {repo}"
[[lines]]
meter = "git"
lasts = 2
wait = 1
[[lines]]
text = "cd {repo}"
dir = "\\{repo}"
wait = 1
"#;
        std::fs::create_dir_all(Scene::folder(&dir)).expect("made");
        std::fs::write(Scene::folder(&dir).join("t.toml"), text).expect("written");
        let now = Instant::now();
        let mut work = Work::start_with(&dir, Some("t"), now, 0, Rng::seeded(7)).expect("started");
        work.tick(now);
        let first = work.texts();
        assert_eq!(first.len(), 1);
        let repo = first[0]
            .strip_prefix("git clone ")
            .expect("a clone")
            .to_owned();
        work.tick(now + Duration::from_millis(1100));
        assert!(
            work.texts()[1].starts_with("Receiving objects:"),
            "{:?}",
            work.texts()
        );
        assert!(work.due(now + Duration::from_millis(1100)) <= METER_TICK);
        work.tick(now + Duration::from_millis(3200));
        assert!(work.texts()[1].ends_with("done."), "{:?}", work.texts());
        work.tick(now + Duration::from_millis(4300));
        assert_eq!(
            work.texts()[2],
            format!("cd {repo}"),
            "the same name all round"
        );
        assert_eq!(work.dir, format!("\\{repo}"));
        let area = Rect::new(0, 0, 60, 4);
        let mut buf = Buffer::empty(area);
        let cursor = work.draw(&mut buf, area, &LineEdit::default());
        let row = |y: u16| -> String { (0..60).map(|x| buf[(x, y)].symbol().to_owned()).collect() };
        assert_eq!(row(2).trim_end(), format!("cd {repo}"));
        assert_eq!(row(3).trim_end(), format!("PS C:\\src\\{repo}>"));
        assert_eq!(cursor.map(|(_, y)| y), Some(3));
        // Round again after the rest.
        work.tick(now + Duration::from_millis(9400));
        assert_eq!(work.texts().len(), 4, "{:?}", work.texts());
        assert!(work.texts()[3].starts_with("git clone "));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A lookout line heard goes in as the next line of output, plain;
    /// those heard before the cover went up do not.
    #[test]
    fn a_lookout_line_passes_the_cover() {
        use hydra_ui::StyledRun;
        let dir = folder("lookout");
        let now = Instant::now();
        let mut streams = hydra_ui::story::Streams::default();
        let run = |text: &str| vec![StyledRun::plain(text)];
        streams.hear(hydra_lookout::STREAM, [run("old news")]);
        let mut work =
            Work::start_with(&dir, Some("curl"), now, 1, Rng::seeded(3)).expect("started");
        work.hear_lookout(&streams);
        assert!(work.texts().is_empty());
        streams.hear(
            hydra_lookout::STREAM,
            [run("Nisugi says, \"are you there?\""), run("Nisugi waves.")],
        );
        work.hear_lookout(&streams);
        assert_eq!(
            work.texts(),
            ["Nisugi says, \"are you there?\"", "Nisugi waves."]
        );
        work.hear_lookout(&streams);
        assert_eq!(work.texts().len(), 2, "not twice");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every shipped scene plays an hour through, round and round, with
    /// its slots all filled and nothing left over the most rows kept.
    #[test]
    fn every_shipped_scene_plays_an_hour() {
        let dir = folder("hour");
        for (name, _) in SHIPPED {
            let now = Instant::now();
            let mut work = Work::start_with(&dir, Some(name), now, 0, Rng::seeded(11)).expect(name);
            let mut rows = 0;
            for second in 0..3600 {
                work.tick(now + Duration::from_millis(second * 1000 + 500));
                rows = rows.max(work.rows.len());
            }
            assert!(rows > 30, "{name} put out {rows} rows");
            assert!(work.rows.len() <= MOST_ROWS);
            for row in &work.rows {
                assert!(
                    !row.text.contains('{'),
                    "{name}: a slot left unfilled: {}",
                    row.text
                );
            }
            let area = Rect::new(0, 0, 100, 30);
            let mut buf = Buffer::empty(area);
            assert!(work.draw(&mut buf, area, &LineEdit::default()).is_some());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A scene's name asks for that scene; help is the help.
    #[test]
    fn a_scene_is_asked_by_name() {
        assert_eq!(asked("curl"), Ok(Asked::Scene("curl".to_owned())));
        assert_eq!(asked(" My-Scene "), Ok(Asked::Scene("my-scene".to_owned())));
        assert_eq!(asked("help"), Err(HELP.to_owned()));
        assert_eq!(asked("two words"), Err(HELP.to_owned()));
    }

    /// `{clock}` is the real clock run on with the scene: a line put out
    /// a minute later says a minute later.
    #[test]
    fn the_clock_runs_on() {
        let dir = folder("clock");
        std::fs::create_dir_all(Scene::folder(&dir)).expect("made");
        std::fs::write(
            Scene::folder(&dir).join("t.toml"),
            "title = \"t\"\n[[lines]]\ntext = \"{date} {clock}\"\ntimes = 2\nwait = 60\n",
        )
        .expect("written");
        let now = Instant::now();
        let mut work = Work::start_with(&dir, Some("t"), now, 0, Rng::seeded(1)).expect("started");
        work.tick(now + Duration::from_mins(1));
        work.tick(now + Duration::from_mins(2));
        let texts = work.texts();
        assert_eq!(texts.len(), 2, "{texts:?}");
        let time = |text: &str| -> jiff::civil::Time {
            text.split(' ')
                .nth(1)
                .expect("a clock")
                .parse()
                .expect("a time")
        };
        let (first, second) = (time(&texts[0]), time(&texts[1]));
        let apart = second.duration_until(first).abs();
        assert!(
            apart == jiff::SignedDuration::from_secs(60)
                || apart == jiff::SignedDuration::from_secs(86_340),
            "{texts:?}"
        );
        assert!(
            texts[0]
                .split(' ')
                .next()
                .is_some_and(|date| date.len() == 11),
            "{texts:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A long row wraps at the width as a terminal does, and the newest
    /// rows sit at the bottom, just above the prompt.
    #[test]
    fn long_rows_wrap_and_the_newest_sit_at_the_bottom() {
        assert_eq!(wrap("", 10), [""]);
        assert_eq!(wrap("abcdefghij", 10), ["abcdefghij"]);
        assert_eq!(wrap("abcdefghijk", 10), ["abcdefghij", "k"]);
        assert_eq!(wrap("日本語", 4), ["日本", "語"]);
        let dir = folder("wrap");
        let now = Instant::now();
        let mut work =
            Work::start_with(&dir, Some("curl"), now, 0, Rng::seeded(5)).expect("started");
        work.rows.clear();
        work.push("a".repeat(25), Tone::Plain);
        work.push("last".to_owned(), Tone::Green);
        let area = Rect::new(0, 0, 10, 6);
        let mut buf = Buffer::empty(area);
        work.draw(&mut buf, area, &LineEdit::default());
        let row = |y: u16| -> String { (0..10).map(|x| buf[(x, y)].symbol().to_owned()).collect() };
        assert_eq!(row(0).trim(), "");
        assert_eq!(row(1), "aaaaaaaaaa");
        assert_eq!(row(2), "aaaaaaaaaa");
        assert_eq!(row(3).trim_end(), "aaaaa");
        assert_eq!(row(4).trim_end(), "last");
        assert!(row(5).starts_with("PS "));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The player's prompt is drawn over the scene's.
    #[test]
    fn the_players_prompt_is_drawn() {
        let dir = folder("prompt");
        let now = Instant::now();
        let mut work = Work::start_with(&dir, Some("curl"), now, 0, Rng::seeded(2))
            .expect("started")
            .with_prompt(Some("me@box{dir}$ "));
        let area = Rect::new(0, 0, 30, 2);
        let mut buf = Buffer::empty(area);
        work.draw(&mut buf, area, &LineEdit::default());
        let row: String = (0..30).map(|x| buf[(x, 1)].symbol().to_owned()).collect();
        assert_eq!(row.trim_end(), "me@box$");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Curl's meter reaches its total and git's says done.
    #[test]
    fn the_meters_reach_the_end() {
        let running = Running {
            meter: Meter::Curl,
            began: Instant::now(),
            lasts: Duration::from_secs(4),
            total: 2_400_000,
            wander: 0.5,
        };
        let (row, _) = meter_row(&running, Duration::from_secs(4), true);
        assert!(row.starts_with("100 2343k  100 2343k"), "{row}");
        let running = Running {
            meter: Meter::Git,
            ..running
        };
        let (row, _) = meter_row(&running, Duration::from_secs(2), false);
        assert!(row.starts_with("Receiving objects:  "), "{row}");
        let (row, _) = meter_row(&running, Duration::from_secs(4), true);
        assert!(row.ends_with("done."), "{row}");
    }
}
