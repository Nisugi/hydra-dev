//! A character's own pages in the settings menu, from its settings file
//! (`hydra_session::settings_store`): *General*, how it is shown as it
//! starts on its own, the command symbol, whether creatures' tags are shown
//! (`.targetid`) and how container looks are sorted;
//! *Player log*, how old days are kept (every feed is written); and
//! *Theme*, the theme its window wears and its own accent; *Travel*,
//! travel's settings (`hydra_travel::settings`); and *Fights*, how its
//! story shows fights, beside the page of every character's ([`fights`]).
//!
//! A character is named as the roster names it, `GAME:Name`, running or not:
//! its file is named by the instance its game calls itself. A file there
//! that cannot be trusted is shown with why, and never written over.

use std::collections::BTreeMap;
use std::path::Path;

use hydra_model::targetid::Shown;
use hydra_session::claimant;
use hydra_session::player_log::archive::{self, Archive};
use hydra_session::player_log::feed::{LogSettings, SECTION as LOG_SECTION};
use hydra_session::player_log::{retention, writer};
use hydra_session::settings_store::{self, SettingsFile};
use hydra_travel::settings::{self as travel, KeyKind, TravelSettings};
use hydra_ui::TeamMode;
use hydra_ui::history::Kept;
use hydra_ui::settings::{Change, Column, Page, Row, RowKind, Value};
use hydra_ui::sorter::Sorting;
use hydra_ui::story::Scrollback;
use hydra_ui::theme::{Chosen, Themes};

use crate::recording::{self, Recorder, Recording};

use hydra_enhancives::settings::{CHARGES_KEY, DAYS_KEY, INTERVAL_KEY};

pub mod fights;

/// The *General* page's id.
pub const GENERAL: &str = "general";
/// The General page's key for how the character is shown as it starts on
/// its own.
const SHOWN_IN: &str = "shown_in";
/// Each way a character can be shown, in the order the General page offers
/// them, as it names them.
const SHOWN: [(TeamMode, &str); 4] = [
    (TeamMode::Gui, "Its play window"),
    (TeamMode::Web, "The web page"),
    (TeamMode::Tui, "A terminal"),
    (TeamMode::Headless, "Nothing: headless"),
];
/// The *Shown in* choice of a terminal of its own, whoever starts it.
const OWN_TERMINAL: (&str, &str) = ("own_tui", "Its own terminal");
/// The *General* page's sorter switch, its width and its long names.
const SORTER: &str = "sorter";
const SORTER_WIDTH: &str = "sorter_width";
/// The General page's key for the fewest characters a line needs to be
/// kept in the history.
const HISTORY_MIN: &str = "history_min";
const HISTORY_MAX: &str = "history_max";
const HISTORY_LINES: &str = "history_lines";
const STORY_LINES: &str = "story_lines";
const STREAM_LINES: &str = "stream_lines";
const SORTER_LONG: &str = "sorter_long";
/// The *Player log* page's id.
pub const LOG: &str = "log";
/// The *Theme* page's id.
pub const THEME: &str = "theme";
/// The *Travel* page's id.
pub const TRAVEL: &str = "travel";
/// The *Macros* page's id.
pub const MACROS: &str = "macros";
/// The *Macros* page's one table: the macros.
const MACROS_TABLE: &str = "macros";

/// The *Logs* page's key for whether the log is kept at all.
const PLAYER_LOG: &str = "player_log";
/// The *Logs* page's key for whether sessions are recorded to `.bytes`.
const RECORD_SESSIONS: &str = "record_sessions";
/// The *Player log* page's key for how old days are kept.
const ARCHIVE: &str = "archive";
/// The *Player log* page's key for how many days are kept.
const KEEP: &str = "keep_days";

/// A character's settings file's `shown_in` section (the General page):
/// how it is shown as it starts on its own.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct ShownIn {
    /// Its play window when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<TeamMode>,
    /// Shown in a terminal, one of its own, even when a terminal's hub
    /// starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own_terminal: Option<bool>,
}

impl ShownIn {
    /// The section's name in the settings file.
    const SECTION: &str = SHOWN_IN;
}

/// The instance and name a roster name (`GAME:Name`) means.
///
/// # Errors
///
/// It is not a roster name, or names a game Hydra does not know.
pub fn who(character: &str) -> Result<(&'static str, &str), String> {
    let (game, name) = character
        .split_once(':')
        .ok_or_else(|| format!("{character} is not a roster name (GAME:Name)."))?;
    let instance =
        hydra_net::instance(game).ok_or_else(|| format!("{game} is not a game Hydra knows."))?;
    Ok((instance, name.trim()))
}

/// `character`'s pages, as its file holds them.
///
/// # Errors
///
/// As [`who`].
pub fn pages(dir: &Path, character: &str) -> Result<Vec<Page>, String> {
    let (instance, name) = who(character)?;
    let file_name = settings_store::settings_path(dir, instance, name).map_or_else(
        || format!("{instance}_{name}.settings.json"),
        |path| {
            path.strip_prefix(dir)
                .unwrap_or(&path)
                .display()
                .to_string()
        },
    );
    let page = |id: &str, title: &str, takes: &str| Page {
        id: id.to_owned(),
        title: title.to_owned(),
        file: file_name.clone(),
        takes: takes.to_owned(),
        problem: None,
        rows: Vec::new(),
    };
    let mut general = page(GENERAL, "General", "at once");
    let mut log = page(LOG, "Logs", "the next time the character logs in");
    let mut theme = page(THEME, "Theme", "at once");
    let mut travel = page(TRAVEL, "Travel", "the next route asked for");
    let mut macros = macros_page(dir, instance, name);
    let rows = load_file(dir, instance, name).and_then(|file| {
        Ok((
            general_rows(
                &section(&file, ShownIn::SECTION)?,
                &section(&file, claimant::SECTION)?,
                &section(&file, Shown::SECTION)?,
                &section(&file, Sorting::SECTION)?,
                (
                    &section(&file, Kept::SECTION)?,
                    &section(&file, Scrollback::SECTION)?,
                ),
                &section(&file, hydra_enhancives::SECTION)?,
            ),
            log_rows(
                &section(&file, LOG_SECTION)?,
                character,
                &section(&file, recording::SECTION)?,
            ),
            theme_rows(
                &section(&file, Chosen::SECTION)?,
                &Themes::load(&dir.join("themes")).names(),
            ),
            travel_rows(
                &section(&file, travel::SECTION)?,
                &memories(dir, instance, name),
            ),
        ))
    });
    match rows {
        Ok((general_rows, log_rows, theme_rows, travel_rows)) => {
            general.rows = general_rows;
            log.rows = log_rows;
            theme.rows = theme_rows;
            travel.rows = travel_rows;
        }
        Err(why) => {
            for page in [&mut general, &mut log, &mut theme, &mut travel, &mut macros] {
                page.problem = Some(format!("Nothing here is changed while {why}"));
            }
        }
    }
    let fights = match load_file(dir, instance, name) {
        Ok(file) => fights::page(dir, &file, &file_name),
        Err(why) => {
            let mut page = fights::page(dir, &SettingsFile::new(instance, name), &file_name);
            page.rows.clear();
            page.problem = Some(format!("Nothing here is changed while {why}"));
            page
        }
    };
    Ok(vec![
        general,
        log,
        theme,
        travel,
        fights,
        macros,
        rewards_page(dir),
        fights::every_page(dir),
    ])
}

/// The *Login rewards* page's id.
pub const REWARDS: &str = "rewards";

/// The *Rewards* page: `rewards.toml` in the data folder, the same for every
/// character. Two switches, each on its own: the login reward, which logs in
/// at a set time, and the store's Simucoins, which are claimed on the date
/// the store names. With neither on there is no file.
fn rewards_page(dir: &Path) -> Page {
    use hydra_rewards::schedule::{FILE, Settings};
    let mut page = Page {
        id: REWARDS.to_owned(),
        title: "Rewards".to_owned(),
        file: FILE.to_owned(),
        takes: "within half a minute".to_owned(),
        problem: None,
        rows: Vec::new(),
    };
    let shown = match Settings::read(dir) {
        Ok(settings) => settings.unwrap_or_else(none_rewards),
        Err(why) => {
            page.problem = Some(format!("Nothing here is changed while {why}"));
            return page;
        }
    };
    let login = shown.minute.is_some();
    let row = |key: &str, label: &str, help: &str, kind: RowKind, value: Value, here: bool| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind,
        value,
        here,
        from: None,
        // The time and the skip list rest on the login reward switch.
        needs: (!login && matches!(key, "time" | "skip"))
            .then(|| "Turn on Claim the login reward first.".to_owned()),
    };
    page.rows = vec![
        row(
            "claim",
            "Claim the login reward",
            "Log in for the game's daily login reward for a character that has not had it, at the              time below. Hydra logs in only when it is running: at that time, or, if it was started              after it, once nothing has been connected through it for ten minutes. An account with              a character connected through Hydra is left alone, and tried again until the game's              day (midnight Eastern) turns. Every character on the roster whose account has a kept              password is claimed for. A character played in another program on the same account              is not seen: choose a time you are not playing, or list it below.",
            RowKind::Toggle,
            Value::On(login),
            login,
        ),
        row(
            "time",
            "Claim at",
            "Your local time of day. Pick a minute that is not on the hour or the half hour, so              Simutronics' servers are not met by everyone at once.",
            RowKind::TimeOfDay,
            Value::Text((f64::from(shown.minute.unwrap_or(DEFAULT_MINUTE)) / 60.0).to_string()),
            login,
        ),
        row(
            "skip",
            "Never log in for",
            "Characters not to claim the login reward for, by name or as GAME:Name, with a comma              between.",
            RowKind::Words,
            Value::List(shown.skip),
            login,
        ),
        row(
            "store",
            "Claim the store's Simucoins",
            "The month's free Simucoins, claimed at the store's website for every account on the              roster with a kept password. The store says when the next is, and Hydra goes back              then. Signing in to the store does not disturb a character playing, and it does not              depend on the login reward above.",
            RowKind::Toggle,
            Value::On(shown.store),
            shown.store,
        ),
    ];
    page
}

/// What the login reward's time is when it is turned on: not on the hour or
/// the half hour.
const DEFAULT_MINUTE: u32 = 19 * 60 + 7;

/// Nothing claimed.
fn none_rewards() -> hydra_rewards::schedule::Settings {
    hydra_rewards::schedule::Settings {
        minute: None,
        skip: Vec::new(),
        store: false,
    }
}

/// A change to the *Rewards* page: `key` to `to`, written to `rewards.toml`.
/// What was done.
fn rewards_change(dir: &Path, key: &str, to: Option<&str>) -> Result<String, String> {
    use hydra_rewards::schedule::Settings;
    let mut settings = Settings::read(dir)
        .map_err(|why| format!("Nothing was changed: {why}"))?
        .unwrap_or_else(none_rewards);
    let said = match key {
        "claim" => {
            if switch(key, to)? == Some(true) {
                let minute = settings.minute.unwrap_or(DEFAULT_MINUTE);
                settings.minute = Some(minute);
                format!(
                    "Login rewards are claimed at {:02}:{:02}.",
                    minute / 60,
                    minute % 60
                )
            } else {
                settings.minute = None;
                "Login rewards are not claimed.".to_owned()
            }
        }
        "time" => {
            if settings.minute.is_none() {
                return Err("Turn on Claim the login reward first.".to_owned());
            }
            let hours: f64 = to
                .and_then(|text| text.trim().parse().ok())
                .ok_or_else(|| "The time is hours from midnight, such as 19.25.".to_owned())?;
            if !(0.0..24.0).contains(&hours) {
                return Err("The time is within the day.".to_owned());
            }
            // A quarter hour a step on the slider; whole minutes after that.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "within the day, checked above"
            )]
            let minute = ((hours * 60.0).round() as u32).min(24 * 60 - 1);
            settings.minute = Some(minute);
            format!(
                "Login rewards are claimed at {:02}:{:02}.",
                minute / 60,
                minute % 60
            )
        }
        "store" => {
            settings.store = switch(key, to)? == Some(true);
            if settings.store {
                "The store's Simucoins are claimed.".to_owned()
            } else {
                "The store's Simucoins are not claimed.".to_owned()
            }
        }
        "skip" => {
            if settings.minute.is_none() {
                return Err("Turn on Claim the login reward first.".to_owned());
            }
            settings.skip = to
                .unwrap_or("")
                .split(',')
                .map(|word| word.trim().to_owned())
                .filter(|word| !word.is_empty())
                .collect();
            format!(
                "{} characters are never logged in for.",
                settings.skip.len()
            )
        }
        other => return Err(format!("The Rewards page has no setting {other}.")),
    };
    Settings::write(dir, Some(&settings))?;
    Ok(said)
}

/// The *Macros* page: the character's own macros file, its macros in one
/// table; a macro's condition is built in the window's macro editor.
fn macros_page(dir: &Path, instance: &str, name: &str) -> Page {
    use hydra_ui::macros::MacroFile;
    let path = hydra_board::macros_paths(dir, Some(instance), name)[1].clone();
    let file_name = path
        .strip_prefix(dir)
        .unwrap_or(&path)
        .display()
        .to_string();
    let mut page = Page {
        id: MACROS.to_owned(),
        title: "Macros".to_owned(),
        file: file_name,
        takes: "at once".to_owned(),
        problem: None,
        rows: Vec::new(),
    };
    match MacroFile::load(&path) {
        Ok(file) => page.rows = macros_rows(&file),
        Err(why) => page.problem = Some(format!("Nothing here is changed while {why}")),
    }
    page
}

/// The *Macros* page's rows.
fn macros_rows(file: &hydra_ui::macros::MacroFile) -> Vec<Row> {
    let macros = Row {
        key: MACROS_TABLE.to_owned(),
        label: "Macros".to_owned(),
        help: "Each macro: its name, one word; its commands, with a comma or a line between \
               them, s1.5 a wait, rt and ct the clock's, and the behaviour words such as \
               stance; a key that runs it, as the Keybinds page writes one; the macro set that \
               key is in, or none for every set; and a word that runs it from the command \
               line. Its condition is built in the window's macro editor. Every character's \
               macros are in macros.toml in the data folder."
            .to_owned(),
        kind: RowKind::Table(Column::all_words(&[
            "Name", "Commands", "Key", "Set", "Alias",
        ])),
        value: Value::Table(
            file.macros
                .iter()
                .map(|made| {
                    vec![
                        made.name.clone(),
                        made.chain.clone(),
                        made.key.clone().unwrap_or_default(),
                        made.set.map(|set| set.to_string()).unwrap_or_default(),
                        made.alias.clone().unwrap_or_default(),
                    ]
                })
                .collect(),
        ),
        here: !file.macros.is_empty(),
        from: None,
        needs: None,
    };
    vec![macros]
}

/// A change to the *Macros* page: `key`'s table as the page wrote it, a
/// JSON list of rows; `None` empties it. What was done.
fn macros_change(
    dir: &Path,
    (instance, name): (&str, &str),
    key: &str,
    to: Option<&str>,
) -> Result<String, String> {
    let path = hydra_board::macros_paths(dir, Some(instance), name)[1].clone();
    // The macros file's own lock, beside the settings file's: `.macro`
    // changes this file too.
    hydra_session::store::changing(&path, || macros_changed(&path, key, to))
}

/// [`macros_change`] to the file at `path`, its lock held.
fn macros_changed(path: &Path, key: &str, to: Option<&str>) -> Result<String, String> {
    use hydra_ui::macros::{MacroDef, MacroFile};
    let path = path.to_path_buf();
    let mut file = MacroFile::load(&path).map_err(|why| format!("Nothing was changed: {why}"))?;
    let rows: Vec<Vec<String>> = match to {
        None => Vec::new(),
        Some(text) => serde_json::from_str(text).map_err(|why| format!("Not a table: {why}"))?,
    };
    let cell =
        |row: &[String], at: usize| row.get(at).map(|s| s.trim()).unwrap_or_default().to_owned();
    let said = match key {
        MACROS_TABLE => {
            let mut macros = Vec::new();
            for row in &rows {
                let (made_name, chain) = (cell(row, 0), cell(row, 1));
                if made_name.is_empty() && chain.is_empty() {
                    continue;
                }
                if made_name.is_empty() || made_name.contains(char::is_whitespace) {
                    return Err(format!("A macro's name is one word: `{made_name}` is not."));
                }
                hydra_session::steps::steps(&chain)
                    .map_err(|why| format!("The macro {made_name}'s commands: {why}."))?;
                let set = match cell(row, 3).as_str() {
                    "" => None,
                    digit => Some(
                        digit
                            .parse::<u8>()
                            .ok()
                            .filter(|set| *set <= 9)
                            .ok_or_else(|| format!("A set is 0 to 9: `{digit}` is not."))?,
                    ),
                };
                let mut made = file.named(&made_name).cloned().unwrap_or_else(|| MacroDef {
                    name: made_name.clone(),
                    ..MacroDef::default()
                });
                made.name = made_name;
                made.chain = chain;
                made.key = Some(cell(row, 2)).filter(|key| !key.is_empty());
                made.set = set;
                made.alias = Some(cell(row, 4)).filter(|word| !word.is_empty());
                macros.push(made);
            }
            file.macros = macros;
            format!("{} macros kept.", file.macros.len())
        }
        other => return Err(format!("The Macros page has no setting {other}.")),
    };
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
    hydra_session::store::save_bytes(&folder, &path, file.to_toml().as_bytes())
        .map_err(|why| format!("Not saved: {why}"))?;
    Ok(said)
}

/// One section of `file`, or why it does not read.
fn section<T: serde::de::DeserializeOwned + Default>(
    file: &SettingsFile,
    name: &str,
) -> Result<T, String> {
    file.section(name)
        .map_err(|why| format!("its {name} section does not read: {why}"))
}

/// `character`'s (`GAME:Name`) section `name`, as its file says: the
/// defaults when it says nothing or cannot be read.
fn read<T: serde::de::DeserializeOwned + Default>(dir: &Path, character: &str, name: &str) -> T {
    who(character)
        .ok()
        .and_then(|(instance, who)| load_file(dir, instance, who).ok())
        .and_then(|file| file.section(name).ok())
        .unwrap_or_default()
}

/// `character`'s settings file, with the travel settings an earlier Hydra
/// kept in travel.json carried into its travel section: once, the first
/// time the section is found empty, and saved. A value the page no longer
/// has is dropped.
fn load_file(dir: &Path, instance: &str, name: &str) -> Result<SettingsFile, String> {
    let mut file = settings_store::load(dir, instance, name).map_err(|why| why.to_string())?;
    let mut settings: TravelSettings = section(&file, travel::SECTION)?;
    if !settings.0.is_empty() {
        return Ok(file);
    }
    let old = hydra_travel::file::take_settings(dir, instance, name)
        .map_err(|why| format!("travel.json: {why}"))?;
    if old.is_empty() {
        return Ok(file);
    }
    for (key, value) in &old {
        let _ = settings.set(key, Some(value));
    }
    put(&mut file, travel::SECTION, &settings)?;
    settings_store::save(dir, &file).map_err(|why| format!("Not saved: {why}"))?;
    Ok(file)
}

/// `character`'s player log settings.
#[must_use]
pub fn log_settings(dir: &Path, character: &str) -> LogSettings {
    read(dir, character, LOG_SECTION)
}

/// `character`'s own theme and accent.
#[must_use]
pub fn chosen(dir: &Path, character: &str) -> Chosen {
    read(dir, character, Chosen::SECTION)
}

/// Whether `character`'s creatures' tags are shown.
#[must_use]
pub fn targetid(dir: &Path, character: &str) -> Shown {
    read(dir, character, Shown::SECTION)
}

/// Whether `character`'s container looks are sorted, and how wide.
#[must_use]
pub fn sorting(dir: &Path, character: &str) -> Sorting {
    read(dir, character, Sorting::SECTION)
}

/// `character`'s travel settings.
#[must_use]
pub fn travel_settings(dir: &Path, character: &str) -> TravelSettings {
    read(dir, character, travel::SECTION)
}

/// How `character` is shown as it starts on its own: its play window unless
/// chosen.
#[must_use]
pub fn shown_in(dir: &Path, character: &str) -> TeamMode {
    shown_in_own(dir, character).unwrap_or_default()
}

/// Whether `character` is shown in a terminal of its own, even when a
/// terminal's hub starts it: its *Shown in* says so.
#[must_use]
pub fn own_terminal(dir: &Path, character: &str) -> bool {
    read::<ShownIn>(dir, character, ShownIn::SECTION).own_terminal == Some(true)
}

/// How `character` is shown as it starts on its own, when its *Shown in* is
/// chosen; `None` when it is not, and where it starts from decides.
#[must_use]
pub fn shown_in_own(dir: &Path, character: &str) -> Option<TeamMode> {
    read::<ShownIn>(dir, character, ShownIn::SECTION).mode
}

/// `mode` as the settings file and the menu write it.
fn mode_word(mode: TeamMode) -> String {
    serde_json::to_value(mode)
        .ok()
        .and_then(|word| word.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// What `character`'s crossings have written down, for the Travel page;
/// nothing when the travel file cannot be read.
fn memories(dir: &Path, instance: &str, name: &str) -> BTreeMap<String, String> {
    hydra_travel::file::load(dir, instance, name)
        .map(|notes| notes.memories)
        .unwrap_or_default()
}

/// The *Travel* page's rows: each group under its heading, a sub-setting
/// indented under the setting it belongs to, and the memories the map keys
/// on shown as settings among them.
fn travel_rows(settings: &TravelSettings, memories: &BTreeMap<String, String>) -> Vec<Row> {
    let mut rows = Vec::new();
    for group in travel::GROUPS {
        rows.push(Row {
            key: format!("group:{}", group.title),
            label: group.title.to_owned(),
            help: String::new(),
            kind: if group.folded {
                RowKind::Fold
            } else {
                RowKind::Heading
            },
            value: Value::Unset,
            here: false,
            from: None,
            needs: None,
        });
        if group.memories {
            rows.extend(
                travel::MEMORIES
                    .iter()
                    .map(|memory| memory_row(memory, memories)),
            );
        }
        // The setting a row sits under: the one above it that does not.
        let mut over: Option<&travel::Key> = None;
        for (name, under) in group.keys {
            let Some(key) = travel::key(name) else {
                continue;
            };
            let mut row = travel_row(key, settings, *under);
            if !*under {
                over = Some(key);
            } else if let Some(over) = over.filter(|over| !travel_set(over, settings)) {
                row.needs = Some(match over.kind {
                    KeyKind::Toggle => format!("Turn on {} first.", over.label),
                    _ => format!("Set {} first.", over.label),
                });
            }
            rows.push(row);
        }
    }
    rows
}

/// Whether `key` is on, or for one that is not a switch, says something:
/// what a setting under it rests on.
fn travel_set(key: &travel::Key, settings: &TravelSettings) -> bool {
    match key.kind {
        KeyKind::Toggle => settings.on(key.name),
        _ => !settings.shown(key).trim().is_empty(),
    }
}

/// One travel setting's row, indented when it sits `under` another.
fn travel_row(key: &travel::Key, settings: &TravelSettings, under: bool) -> Row {
    Row {
        key: key.name.to_owned(),
        label: if under {
            format!("    {}", key.label)
        } else {
            key.label.to_owned()
        },
        help: key.help.to_owned(),
        kind: match key.kind {
            KeyKind::Toggle => RowKind::Toggle,
            KeyKind::Text => RowKind::Text,
            KeyKind::Whole { min, max } => RowKind::Whole { min, max },
            KeyKind::Seconds { min, max } => RowKind::Number { min, max },
            KeyKind::Choice(choices) => RowKind::Choice(
                choices
                    .iter()
                    .map(|(value, said)| ((*value).to_owned(), (*said).to_owned()))
                    .collect(),
            ),
        },
        value: match key.kind {
            KeyKind::Toggle => Value::On(settings.on(key.name)),
            _ => Value::Text(settings.shown(key)),
        },
        here: settings.0.contains_key(key.name),
        from: None,
        needs: None,
    }
}

/// A memory's row: a choice with blank for unknown first, or a room's
/// number; set when the memory is written.
fn memory_row(memory: &travel::Memory, memories: &BTreeMap<String, String>) -> Row {
    let value = memories.get(memory.name).cloned().unwrap_or_default();
    Row {
        key: memory.name.to_owned(),
        label: memory.label.to_owned(),
        help: memory.help.to_owned(),
        kind: match memory.kind {
            travel::MemoryKind::Choice(choices) => RowKind::Choice(
                std::iter::once((String::new(), "not known".to_owned()))
                    .chain(
                        choices
                            .iter()
                            .map(|(value, said)| ((*value).to_owned(), (*said).to_owned())),
                    )
                    .collect(),
            ),
            travel::MemoryKind::Room => RowKind::Text,
        },
        value: Value::Text(value),
        here: memories.contains_key(memory.name),
        from: None,
        needs: None,
    }
}

/// A memory changed from the page: written to the travel file as a crossing
/// would write it, or forgotten when set blank.
fn memory_change(
    dir: &Path,
    (instance, name): (&str, &str),
    memory: &travel::Memory,
    to: Option<&str>,
) -> Result<String, String> {
    let value = memory.accept(to)?;
    let mut memories = hydra_travel::file::load(dir, instance, name)
        .map_err(|why| format!("Nothing was changed: {why}"))?
        .memories;
    let said = match &value {
        Some(value) => format!("{} is {}.", memory.label, memory.called(value)),
        None => format!("{} is not known.", memory.label),
    };
    match value {
        Some(value) => memories.insert(memory.name.to_owned(), value),
        None => memories.remove(memory.name),
    };
    hydra_travel::file::save_memories(dir, instance, name, &memories)
        .map_err(|why| format!("Not saved: {why}"))?;
    Ok(said)
}

/// `character`'s command symbols: Hydra's, and its Lich's.
#[must_use]
pub fn symbols(dir: &Path, character: &str) -> (char, char) {
    let commands = read::<claimant::Settings>(dir, character, claimant::SECTION);
    (commands.symbol(), commands.lich_symbol())
}

/// A switch's row.
fn toggle(key: &str, label: &str, help: &str, set: Option<bool>, default: bool) -> Row {
    Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help: help.to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(set.unwrap_or(default)),
        here: set.is_some(),
        from: None,
        needs: None,
    }
}

/// The General page's *Shown in* row, as `shown` says.
fn shown_in_row(shown: &ShownIn) -> Row {
    Row {
        key: SHOWN_IN.to_owned(),
        label: "Shown in".to_owned(),
        help: "How this character is shown as it starts on its own, from its next start: its \
               play window; the web page served for it, with no play window; a terminal opened \
               on it, in a console window of its own; or nothing, its card opening a play \
               window when asked. A team it starts with shows it as the team says. Unless \
               chosen, a terminal's hub that starts it shows it there, and anything else as \
               Hydra's hub is set on Hydra's General page: the windows, or a terminal."
            .to_owned(),
        kind: RowKind::Choice({
            let mut choices: Vec<(String, String)> = SHOWN
                .iter()
                .map(|(mode, said)| (mode_word(*mode), (*said).to_owned()))
                .collect();
            choices.insert(3, (OWN_TERMINAL.0.to_owned(), OWN_TERMINAL.1.to_owned()));
            choices
        }),
        value: Value::Text(if shown.own_terminal == Some(true) {
            OWN_TERMINAL.0.to_owned()
        } else {
            mode_word(shown.mode.unwrap_or_default())
        }),
        here: shown.mode.is_some(),
        from: None,
        needs: None,
    }
}

fn general_rows(
    shown: &ShownIn,
    commands: &claimant::Settings,
    tags: &Shown,
    sorting: &Sorting,
    (kept, scrollback): (&Kept, &Scrollback),
    enhancives: &hydra_enhancives::Settings,
) -> Vec<Row> {
    let shown_in = shown_in_row(shown);
    let symbol = Row {
        key: "symbol".to_owned(),
        label: "Command symbol".to_owned(),
        help: "What begins a line that is Hydra's, not the game's or Lich's: . unless chosen."
            .to_owned(),
        kind: RowKind::Text,
        value: Value::Text(commands.symbol().to_string()),
        here: commands.symbol.is_some(),
        from: None,
        needs: None,
    };
    let lich = Row {
        key: "lich_symbol".to_owned(),
        label: "Lich command symbol".to_owned(),
        help: "What begins a line that is your Lich's, not the game's or Hydra's: ; unless \
               chosen. Make it the one your Lich answers to."
            .to_owned(),
        kind: RowKind::Text,
        value: Value::Text(commands.lich_symbol().to_string()),
        here: commands.lich_symbol.is_some(),
        from: None,
        needs: None,
    };
    let tags = toggle(
        "targetid",
        "Creature tags",
        "A short tag after each creature's name in the room, to tell creatures of one name \
         apart: its first letter is no other creature's here. .targetid switches it.",
        tags.enabled,
        false,
    );
    let sorter = toggle(
        SORTER,
        "Sort container looks",
        "A look in or on a container shown as its contents by item type, each type's items \
         together and counted, rather than the game's one line.",
        sorting.enabled,
        false,
    );
    let width = Row {
        key: SORTER_WIDTH.to_owned(),
        label: "Sorted looks' width".to_owned(),
        help: "With a width, in characters, each type's items are laid out in columns that fit \
               it; 0 shows them as a list."
            .to_owned(),
        kind: RowKind::Whole {
            min: 0,
            max: u32::from(u16::MAX),
        },
        value: Value::Text(sorting.width.unwrap_or(0).to_string()),
        here: sorting.width.is_some(),
        from: None,
        needs: None,
    };
    // How a sorted look is laid out: nothing to set while none is sorted.
    let unsorted = (!sorting.enabled.unwrap_or(false))
        .then(|| "Turn on Sort container looks first.".to_owned());
    let width = Row {
        needs: unsorted.clone(),
        ..width
    };
    let long = toggle(
        SORTER_LONG,
        "Sorted looks' long names",
        "Each thing in a sorted look named in full, its article and what follows its name, as \
         the game lists it; off, by its name alone.",
        sorting.long_names,
        true,
    );
    let long = Row {
        needs: unsorted,
        ..long
    };
    let mut rows = vec![
        heading("Starting"),
        shown_in,
        heading("Commands"),
        symbol,
        lich,
        heading("The room"),
        tags,
        sorter,
        width,
        long,
        heading("History and scrollback"),
    ];
    rows.extend(history_rows(kept));
    rows.extend(scrollback_rows(scrollback));
    rows.push(heading("Enhancives"));
    rows.extend(enhancive_rows(enhancives));
    rows
}

/// The Logs page's rows for what goes to the ledger: a switch a recorder.
fn recording_rows(recording: &Recording) -> impl Iterator<Item = Row> {
    Recorder::ALL.into_iter().map(|recorder| {
        toggle(
            recorder.key(),
            recorder.label(),
            recorder.help(),
            recording.chosen(recorder),
            true,
        )
    })
}

/// The General page's rows for the enhancives: how often the list is
/// asked for while the benefits are on, and the two thresholds an item
/// is warned under.
fn enhancive_rows(settings: &hydra_enhancives::Settings) -> [Row; 3] {
    use hydra_enhancives::settings::{CHARGE_THRESHOLD, DAYS_THRESHOLD, INTERVAL_MINUTES};
    let whole =
        |key: &str, label: &str, help: &str, set: Option<u32>, default: u32, max: u32| Row {
            key: key.to_owned(),
            label: label.to_owned(),
            help: help.to_owned(),
            kind: RowKind::Whole { min: 0, max },
            value: Value::Text(set.unwrap_or(default).to_string()),
            here: set.is_some(),
            from: None,
            needs: None,
        };
    [
        whole(
            INTERVAL_KEY,
            "Ask for the enhancive list every",
            "Minutes between quiet asks for inventory enhancive list while the benefits are on, \
             each held back while a fight is on, a hostile creature is in the room or roundtime \
             runs; 0, never on an interval. Asked once as the character is seated and once as \
             it quits regardless. Takes effect the next time the character logs in.",
            settings.interval_minutes,
            INTERVAL_MINUTES,
            1440,
        ),
        whole(
            CHARGES_KEY,
            "Warn at this many charges",
            "An item with this many charges or fewer is warned of in the story when a list is \
             seen, once until its charges change. Takes effect the next time the character \
             logs in.",
            settings.charge_threshold,
            CHARGE_THRESHOLD,
            10_000,
        ),
        whole(
            DAYS_KEY,
            "Warn within this many days",
            "A time-charged item charged until within this many days is warned of in the story \
             when a list is seen, once until its time changes. Takes effect the next time the \
             character logs in.",
            settings.days_threshold,
            DAYS_THRESHOLD,
            3650,
        ),
    ]
}

/// `character`'s (`GAME:Name`) enhancive settings, as its file says.
#[must_use]
pub fn enhancive_settings(dir: &Path, character: &str) -> hydra_enhancives::Settings {
    read::<hydra_enhancives::Settings>(dir, character, hydra_enhancives::SECTION)
}

/// What `character` (`GAME:Name`) records to the ledger, as its file says:
/// everything, unless switched off.
#[must_use]
pub fn recording(dir: &Path, character: &str) -> Recording {
    read::<Recording>(dir, character, recording::SECTION)
}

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

/// The General page's rows for the scrollback: how many lines the story
/// keeps, and how many each stream does.
fn scrollback_rows(scrollback: &Scrollback) -> [Row; 2] {
    let row = |key: &str, label: &str, help: String, (value, here): (usize, bool)| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help,
        kind: RowKind::Whole {
            min: Scrollback::FEWEST,
            max: Scrollback::MOST,
        },
        value: Value::Text(value.to_string()),
        here,
        from: None,
        needs: None,
    };
    [
        row(
            STORY_LINES,
            "Story lines kept",
            format!(
                "How many lines the story keeps to scroll back through, in the window and \
                 on the web page; {} unless chosen. Fewer lets the oldest go at once.",
                hydra_ui::story::MAX_STORY
            ),
            (scrollback.story(), scrollback.story.is_some()),
        ),
        row(
            STREAM_LINES,
            "Stream lines kept",
            format!(
                "How many lines each stream -- Thoughts, Speech and the rest -- keeps; {} \
                 unless chosen.",
                hydra_ui::story::MAX_STREAM
            ),
            (scrollback.streams(), scrollback.streams.is_some()),
        ),
    ]
}

/// The General page's scrollback row `key` -- the story's lines or each
/// stream's -- set to `to`, or back to its own.
fn scrollback_change(
    file: &mut SettingsFile,
    key: &str,
    to: Option<&str>,
) -> Result<String, String> {
    let mut scrollback: Scrollback = section(file, Scrollback::SECTION)?;
    let lines = to
        .map(str::trim)
        .map(|typed| {
            typed
                .parse::<u32>()
                .ok()
                .filter(|n| (Scrollback::FEWEST..=Scrollback::MOST).contains(n))
                .ok_or_else(|| {
                    format!(
                        "`{typed}` is not a number of lines from {} to {}.",
                        Scrollback::FEWEST,
                        Scrollback::MOST
                    )
                })
        })
        .transpose()?;
    let said = if key == STORY_LINES {
        scrollback.story = lines;
        format!("The story keeps the newest {} lines.", scrollback.story())
    } else {
        scrollback.streams = lines;
        format!(
            "Each stream keeps the newest {} lines.",
            scrollback.streams()
        )
    };
    put(file, Scrollback::SECTION, &scrollback)?;
    Ok(said)
}

/// The General page's rows for the history: the shortest and longest line
/// it keeps, and how many lines.
fn history_rows(kept: &Kept) -> [Row; 3] {
    let row = |key: &str, label: &str, help: String, (min, max): (u32, u32)| Row {
        key: key.to_owned(),
        label: label.to_owned(),
        help,
        kind: RowKind::Whole { min, max },
        value: Value::Unset,
        here: false,
        from: None,
        needs: None,
    };
    let shortest = Row {
        value: Value::Text(kept.min_length().to_string()),
        here: kept.min_length.is_some(),
        ..row(
            HISTORY_MIN,
            "Shortest line kept in the history",
            format!(
                "A line typed with fewer characters than this is sent and not kept, so `n` \
                 and `l` do not fill what up and down walk; {} unless chosen, 0 keeps every \
                 line.",
                Kept::MIN_LENGTH
            ),
            (0, 200),
        )
    };
    let longest = Row {
        value: Value::Text(kept.max_length().unwrap_or(0).to_string()),
        here: kept.max_length.is_some(),
        ..row(
            HISTORY_MAX,
            "Longest line kept in the history",
            "A line typed with more characters than this is sent and not kept, so a long \
             pasted line does not crowd what up and down walk; 0, unless chosen, keeps a line \
             of any length."
                .to_owned(),
            (0, u32::from(Kept::LONGEST)),
        )
    };
    let lines = Row {
        value: Value::Text(kept.lines().to_string()),
        here: kept.lines.is_some(),
        ..row(
            HISTORY_LINES,
            "Lines kept in the history",
            format!(
                "How many lines up and down walk back through, the newest; {} unless chosen. \
                 Fewer lets the oldest go at once.",
                hydra_ui::history::MAX_HISTORY
            ),
            (u32::from(Kept::FEWEST_LINES), u32::from(Kept::MOST_LINES)),
        )
    };
    [shortest, longest, lines]
}

/// The *Logs* page: the player log, kept or not and how long, then what
/// goes to the ledger, a switch a recorder.
fn log_rows(log: &LogSettings, character: &str, recording: &Recording) -> Vec<Row> {
    let kept = log.kept.unwrap_or(true);
    let sessions = toggle(
        RECORD_SESSIONS,
        "Record sessions",
        "Write each of this character's sessions, the raw game stream, to a .bytes file in \
         the logs folder, for hydra import to read back. Unset, on in a development build \
         and off in a release, and HYDRA_RECORD=1 or 0 overrides either. Takes effect the \
         next time the character logs in.",
        log.record_sessions,
        hydra_board::records_by_default(),
    );
    let switch = toggle(
        PLAYER_LOG,
        "Player log",
        "Keep what this character reads, a file a day, under the logs folder. Takes effect \
         the next time the character logs in.",
        log.kept,
        true,
    );
    let keep_days = log.keep_days.unwrap_or(0);
    let keep = Row {
        key: KEEP.to_owned(),
        label: "Keep logs for (days)".to_owned(),
        help: if keep_days == 0 {
            "0 keeps them forever, and nothing is ever removed.".to_owned()
        } else {
            format!(
                "Days kept, counting today; 0 is forever. {}",
                retention::doomed(
                    &writer::root(),
                    character,
                    keep_days,
                    &hydra_net::date_dir()
                )
                .map_or_else(
                    |why| format!("The log could not be read: {why}"),
                    |doomed| retention::preview(&doomed),
                )
            )
        },
        kind: RowKind::Whole {
            min: 0,
            max: 36_500,
        },
        value: Value::Text(keep_days.to_string()),
        here: log.keep_days.is_some(),
        from: None,
        needs: None,
    };
    let archive = Row {
        key: ARCHIVE.to_owned(),
        label: "Archive old days".to_owned(),
        help: format!(
            "Gzip each finished month or week (Eastern, as the game keeps time) into one file. \
             Today's log stays plain text, and .history and the Log window read archives as \
             they read the rest. {}",
            disk_used(character)
        ),
        kind: RowKind::Choice(
            [
                (Archive::Monthly, "Every month"),
                (Archive::Weekly, "Every week, Sunday to Saturday"),
                (Archive::Off, "Never"),
            ]
            .iter()
            .map(|(choice, called)| (choice.word().to_owned(), (*called).to_owned()))
            .collect(),
        ),
        value: Value::Text(log.archive.unwrap_or_default().word().to_owned()),
        here: log.archive.is_some(),
        from: None,
        needs: None,
    };
    // Nothing is written, archived or removed while the log is not kept.
    let needs = (!kept).then(|| "Turn on Player log first.".to_owned());
    let (archive, keep) = (
        Row {
            needs: needs.clone(),
            ..archive
        },
        Row { needs, ..keep },
    );
    // No choice of what is written: every feed a player reads is, and the
    // log window chooses what is shown.
    let mut rows = vec![heading("Player log"), switch, archive, keep];
    rows.push(heading("Sessions"));
    rows.push(sessions);
    rows.push(heading("Ledger"));
    rows.extend(recording_rows(recording));
    rows
}

/// The *Theme* page's rows: the theme, Hydra's own unless chosen, and the
/// accent.
fn theme_rows(chosen: &Chosen, themes: &[String]) -> Vec<Row> {
    let mut choice = vec![(String::new(), "Hydra's".to_owned())];
    choice.extend(themes.iter().map(|t| (t.clone(), t.clone())));
    vec![
        Row {
            key: "theme".to_owned(),
            label: "Theme".to_owned(),
            help: "The theme this character's window wears; Hydra's, chosen on Hydra's Hub page, \
                   unless one is chosen here."
                .to_owned(),
            kind: RowKind::Choice(choice),
            value: Value::Text(chosen.theme.clone().unwrap_or_default()),
            here: chosen.theme.is_some(),
            from: None,
            needs: None,
        },
        Row {
            key: "accent".to_owned(),
            label: "Accent".to_owned(),
            help: "This character's own accent, over whichever theme its window wears: what is \
                   chosen, a guide, a find's hit."
                .to_owned(),
            kind: RowKind::Color,
            value: Value::Text(chosen.accent.clone().unwrap_or_default()),
            here: chosen.accent.is_some(),
            from: None,
            needs: None,
        },
    ]
}

/// A change on the *Theme* page, made to `chosen`. What was done.
fn theme_change(
    chosen: &mut Chosen,
    name: &str,
    key: &str,
    to: Option<&str>,
) -> Result<String, String> {
    Ok(match (key, to.map(str::trim)) {
        ("theme", Some("") | None) => {
            chosen.theme = None;
            format!("{name}'s window wears Hydra's theme.")
        }
        ("theme", Some(to)) => {
            chosen.theme = Some(to.to_owned());
            format!("{name}'s window wears {to}.")
        }
        ("accent", Some("") | None) => {
            chosen.accent = None;
            format!("{name} has no accent of its own.")
        }
        ("accent", Some(to)) => {
            let rgb = hydra_ui::theme::parse_hex(to)
                .ok_or_else(|| format!("`{to}` is not a colour: say #rrggbb."))?;
            chosen.accent = Some(hydra_ui::theme::hex(rgb));
            format!("{name}'s accent is {}.", hydra_ui::theme::hex(rgb))
        }
        (key, _) => return Err(format!("The theme page has no setting {key}.")),
    })
}

/// What `character`'s (`GAME:Name`) player log takes on disk, as the page
/// says it.
fn disk_used(character: &str) -> String {
    use hydra_ui::settings::size;
    use std::fmt::Write as _;
    match archive::usage(&writer::root(), character) {
        Ok(usage) if usage.days == 0 => "Nothing is kept yet.".to_owned(),
        Ok(usage) => {
            let mut said = format!(
                "Kept now: {} days, {} in all ({} plain, {} archived).",
                usage.days,
                size(usage.total()),
                size(usage.plain),
                size(usage.archived)
            );
            if !usage.unreadable.is_empty() {
                let _ = write!(
                    said,
                    " {} archive(s) could not be read, and their days are not listed: {}.",
                    usage.unreadable.len(),
                    usage.unreadable.join("; ")
                );
            }
            said
        }
        Err(why) => format!("The log could not be read: {why}"),
    }
}

/// A switch as the menu writes it, or back to its default (`None`).
fn switch(key: &str, to: Option<&str>) -> Result<Option<bool>, String> {
    match to.map(str::trim) {
        None => Ok(None),
        Some("on" | "true" | "yes") => Ok(Some(true)),
        Some("off" | "false" | "no") => Ok(Some(false)),
        Some(_) => Err(format!("{key} is on or off.")),
    }
}

/// What a change did, and, when it changed a command symbol, both symbols
/// now: for a running character to take at once.
#[derive(Debug, PartialEq, Eq)]
pub struct Done {
    /// What was done, or why nothing was.
    pub said: String,
    /// Hydra's command symbol and Lich's, when the change set one.
    pub symbols: Option<(char, char)>,
}

impl Done {
    /// A change that set no command symbol, which did as `said` says.
    fn said(said: String) -> Self {
        Self {
            said,
            symbols: None,
        }
    }
}

/// Make `wanted` to its character's file, or to every character's for
/// every character's Fights page. What was done.
pub fn apply(dir: &Path, wanted: &Change) -> Done {
    let failed = |said: String| Done {
        said,
        symbols: None,
    };
    let (instance, name) = match who(&wanted.character) {
        Ok(who) => who,
        Err(why) => return failed(why),
    };
    // Every character's Fights page is no character's file.
    if wanted.page == fights::EVERY {
        let to = wanted.to.as_deref().map(unquoted);
        return fights::every_change(dir, &wanted.key, to.as_deref())
            .map_or_else(failed, Done::said);
    }
    let Some(path) = settings_store::settings_path(dir, instance, name) else {
        return failed(format!("{name} is not a name a file can have."));
    };
    hydra_session::store::changing(&path, || {
        changed(dir, (instance, name), wanted).unwrap_or_else(failed)
    })
}

/// Lich's command symbol in `file` set to `to`, or put back: what was done,
/// and both symbols now.
fn lich_symbol_change(
    file: &mut SettingsFile,
    to: Option<&str>,
) -> Result<(String, (char, char)), String> {
    let mut commands: claimant::Settings = section(file, claimant::SECTION)?;
    commands.lich_symbol = match to.map(str::trim) {
        None => None,
        Some(mark) => {
            let mut marks = mark.chars();
            match (marks.next(), marks.next()) {
                (Some(one), None) if one == commands.symbol() => {
                    return Err(format!(
                        "{one} is Hydra's command symbol: Lich's must be another."
                    ));
                }
                (Some(one), None) if claimant::usable(one) => Some(one.to_string()),
                _ => {
                    return Err("Lich's command symbol is one mark, such as ; or ,: \
                                not a letter, a digit or a space."
                        .to_owned());
                }
            }
        }
    };
    // Checked as it will be, its default included: put back to `;` while
    // Hydra's is `;`, the two would be one.
    if commands.lich_symbol() == commands.symbol() {
        return Err(format!(
            "{} is Hydra's command symbol: Lich's must be another.",
            commands.lich_symbol()
        ));
    }
    put(file, claimant::SECTION, &commands)?;
    Ok((
        format!("Lich's command symbol is {}.", commands.lich_symbol()),
        (commands.symbol(), commands.lich_symbol()),
    ))
}

/// `value` out of the quotes the settings menu writes words in, a quote or
/// a backslash it escaped put back; anything else as it is.
fn unquoted(value: &str) -> String {
    let inside = value
        .trim()
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'));
    let Some(inside) = inside else {
        return value.to_owned();
    };
    let mut plain = String::with_capacity(inside.len());
    let mut letters = inside.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => plain.extend(letters.next()),
            letter => plain.push(letter),
        }
    }
    plain
}

/// [`apply`], with the file's lock held.
fn changed(dir: &Path, (instance, name): (&str, &str), wanted: &Change) -> Result<Done, String> {
    let mut file = settings_store::load(dir, instance, name)
        .map_err(|why| format!("Nothing was changed: {why}"))?;
    // Words come from the settings menu in quotes: taken out of them here.
    let plain = wanted.to.as_deref().map(unquoted);
    let (key, to) = (wanted.key.as_str(), plain.as_deref());
    let mut symbols = None;
    let said = match (wanted.page.as_str(), key) {
        (GENERAL, SHOWN_IN) => shown_in_change(&mut file, name, to)?,
        (GENERAL, "symbol") => {
            let mut commands: claimant::Settings = section(&file, claimant::SECTION)?;
            commands.symbol = match to.map(str::trim) {
                None => None,
                Some(mark) => {
                    let mut marks = mark.chars();
                    match (marks.next(), marks.next()) {
                        (Some(one), None) if claimant::usable(one) => Some(one.to_string()),
                        _ => {
                            return Err("The command symbol is one mark, such as . or /: \
                                        not a letter, a digit or a space."
                                .to_owned());
                        }
                    }
                }
            };
            if commands.symbol() == commands.lich_symbol() {
                return Err(format!(
                    "{} is Lich's command symbol: Hydra's must be another.",
                    commands.symbol()
                ));
            }
            put(&mut file, claimant::SECTION, &commands)?;
            symbols = Some((commands.symbol(), commands.lich_symbol()));
            format!("The command symbol is {}.", commands.symbol())
        }
        (GENERAL, "lich_symbol") => {
            let (said, both) = lich_symbol_change(&mut file, to)?;
            symbols = Some(both);
            said
        }
        (GENERAL, "targetid") => tags_change(&mut file, to)?,
        (GENERAL, key @ (SORTER | SORTER_WIDTH | SORTER_LONG)) => {
            sorter_change(&mut file, key, to)?
        }
        (GENERAL, key @ (HISTORY_MIN | HISTORY_MAX | HISTORY_LINES)) => {
            history_change(&mut file, key, to)?
        }
        (GENERAL, key @ (STORY_LINES | STREAM_LINES)) => scrollback_change(&mut file, key, to)?,
        (GENERAL, key @ (INTERVAL_KEY | CHARGES_KEY | DAYS_KEY)) => {
            let mut settings: hydra_enhancives::Settings =
                section(&file, hydra_enhancives::SECTION)?;
            let said = settings.set(key, to)?;
            put(&mut file, hydra_enhancives::SECTION, &settings)?;
            said
        }
        (LOG, key) if Recorder::of_key(key).is_some() => {
            let recorder = Recorder::of_key(key).ok_or_else(|| format!("No recorder {key}."))?;
            let mut recording: Recording = section(&file, recording::SECTION)?;
            let said = recording.set(recorder, switch(key, to)?);
            put(&mut file, recording::SECTION, &recording)?;
            said
        }
        (LOG, key) => {
            let mut log: LogSettings = section(&file, LOG_SECTION)?;
            let said = log_change(&mut log, key, to)?;
            put(&mut file, LOG_SECTION, &log)?;
            said
        }
        (THEME, key) => {
            let mut chosen: Chosen = section(&file, Chosen::SECTION)?;
            let said = theme_change(&mut chosen, name, key, to)?;
            put(&mut file, Chosen::SECTION, &chosen)?;
            said
        }
        (MACROS, key) => macros_change(dir, (instance, name), key, to)?,
        (REWARDS, key) => rewards_change(dir, key, to)?,
        (fights::FIGHTS, key) => fights::change(&mut file, key, to)?,
        (TRAVEL, key) if travel::memory(key).is_some() => {
            let memory = travel::memory(key).ok_or_else(|| format!("No memory {key}."))?;
            memory_change(dir, (instance, name), memory, to)?
        }
        (TRAVEL, key) => {
            let mut settings: TravelSettings = section(&file, travel::SECTION)?;
            let said = settings.set(key, to)?;
            put(&mut file, travel::SECTION, &settings)?;
            said
        }
        (page, key) => return Err(format!("The {page} page has no setting {key}.")),
    };
    settings_store::save(dir, &file).map_err(|why| format!("Not saved: {why}"))?;
    Ok(Done { said, symbols })
}

/// `value` as section `name` of `file`.
fn put<T: serde::Serialize>(file: &mut SettingsFile, name: &str, value: &T) -> Result<(), String> {
    file.set_section(name, value)
        .map_err(|why| format!("Not saved: {why}"))
}

/// How `name` is shown as it starts on its own set to `to`, or back to its
/// play window. What was done.
fn shown_in_change(
    file: &mut SettingsFile,
    name: &str,
    to: Option<&str>,
) -> Result<String, String> {
    let mut shown: ShownIn = section(file, ShownIn::SECTION)?;
    let word = to.map(|word| word.trim().trim_matches('"'));
    shown.own_terminal = (word == Some(OWN_TERMINAL.0)).then_some(true);
    shown.mode = match word {
        None => None,
        Some(word) if word == OWN_TERMINAL.0 => Some(TeamMode::Tui),
        Some(word) => Some(
            SHOWN
                .iter()
                .map(|(mode, _)| *mode)
                .find(|mode| mode_word(*mode) == word)
                .ok_or_else(|| {
                    format!("`{word}` is not a choice: say gui, web, tui, own_tui or headless.")
                })?,
        ),
    };
    put(file, ShownIn::SECTION, &shown)?;
    Ok(match shown.mode.unwrap_or_default() {
        TeamMode::Gui => format!("{name} opens its play window as it starts."),
        TeamMode::Web => {
            format!("{name} is served on the web page as it starts, with no play window.")
        }
        TeamMode::Tui if shown.own_terminal == Some(true) => format!(
            "{name} opens a terminal of its own as it starts, whoever starts it, with no play \
               window."
        ),
        TeamMode::Tui => format!("{name} opens a terminal as it starts, with no play window."),
        TeamMode::Headless => format!("{name} starts headless: its card opens a play window."),
    })
}

/// A change to the sorter's switch, width or long names, made to `file`'s
/// section.
/// What was done.
/// The General page's creature tags switched as `to` says.
fn tags_change(file: &mut SettingsFile, to: Option<&str>) -> Result<String, String> {
    let mut tags: Shown = section(file, Shown::SECTION)?;
    tags.enabled = switch("targetid", to)?;
    put(file, Shown::SECTION, &tags)?;
    Ok(if tags.enabled.unwrap_or(false) {
        "Creature tags are shown.".to_owned()
    } else {
        "Creature tags are not shown.".to_owned()
    })
}

/// The General page's history row `key` -- the shortest line kept, the
/// longest, or how many lines -- set to `to`, or back to its own.
fn history_change(file: &mut SettingsFile, key: &str, to: Option<&str>) -> Result<String, String> {
    let mut kept: Kept = section(file, Kept::SECTION)?;
    let count = |(least, most): (u16, u16), what: &str| -> Result<Option<u16>, String> {
        to.map(str::trim)
            .map(|typed| {
                typed
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (least..=most).contains(n))
                    .ok_or_else(|| format!("`{typed}` is not {what} from {least} to {most}."))
            })
            .transpose()
    };
    let said = match key {
        HISTORY_MAX => {
            kept.max_length = count((0, Kept::LONGEST), "a count of characters")?;
            match kept.max_length() {
                None => "A line of any length is kept in the history.".to_owned(),
                Some(n) => {
                    format!("A line of more than {n} characters is not kept in the history.")
                }
            }
        }
        HISTORY_LINES => {
            kept.lines = count((Kept::FEWEST_LINES, Kept::MOST_LINES), "a number of lines")?;
            format!("The history keeps the newest {} lines.", kept.lines())
        }
        _ => {
            kept.min_length = count((0, 200), "a count of characters")?;
            match kept.min_length() {
                0 => "Every line typed is kept in the history.".to_owned(),
                n => format!("A line of fewer than {n} characters is not kept in the history."),
            }
        }
    };
    put(file, Kept::SECTION, &kept)?;
    Ok(said)
}

/// A change to the sorter's switch, width or long names, made to `file`'s
/// section. What was done.
fn sorter_change(file: &mut SettingsFile, key: &str, to: Option<&str>) -> Result<String, String> {
    let mut sorting: Sorting = section(file, Sorting::SECTION)?;
    let said = if key == SORTER {
        sorting.enabled = switch(SORTER, to)?;
        if sorting.enabled.unwrap_or(false) {
            "Container looks are sorted.".to_owned()
        } else {
            "Container looks are shown as the game sends them.".to_owned()
        }
    } else if key == SORTER_LONG {
        sorting.long_names = switch(SORTER_LONG, to)?;
        if sorting.long_names.unwrap_or(true) {
            "Sorted looks name each thing in full.".to_owned()
        } else {
            "Sorted looks name each thing by its name alone.".to_owned()
        }
    } else {
        sorting.width = match to.map(str::trim) {
            None => None,
            Some(width) => Some(width.parse::<u16>().map_err(|_| {
                format!("`{width}` is not a width: a whole number of characters, 0 for none.")
            })?),
        };
        match sorting.width.unwrap_or(0) {
            0 => "Sorted looks are shown as a list.".to_owned(),
            width => format!("Sorted looks are laid out in columns {width} characters wide."),
        }
    };
    put(file, Sorting::SECTION, &sorting)?;
    Ok(said)
}

/// A change on the *Player log* page, made to `log`. What was done.
fn log_change(log: &mut LogSettings, key: &str, to: Option<&str>) -> Result<String, String> {
    Ok(match key {
        RECORD_SESSIONS => {
            log.record_sessions = switch(key, to)?;
            match log.record_sessions {
                Some(true) => "Sessions are recorded, from the next login.".to_owned(),
                Some(false) => "Sessions are not recorded, from the next login.".to_owned(),
                None => {
                    "Sessions are recorded as the build has it, from the next login.".to_owned()
                }
            }
        }
        PLAYER_LOG => {
            log.kept = switch(key, to)?;
            match log.kept {
                Some(true) | None => "The player log is kept, from the next login.".to_owned(),
                Some(false) => "The player log is not kept, from the next login.".to_owned(),
            }
        }
        ARCHIVE => {
            log.archive = match to {
                None => None,
                Some(word) => Some(Archive::from_word(word).ok_or_else(|| {
                    format!("`{word}` is not a choice: say monthly, weekly or off.")
                })?),
            };
            match log.archive.unwrap_or_default() {
                Archive::Off => "Old days stay plain text.".to_owned(),
                choice => format!(
                    "Old days are archived {}, from the next login.",
                    choice.word()
                ),
            }
        }
        KEEP => {
            log.keep_days = match to {
                None => None,
                Some(days) => Some(
                    days.trim()
                        .parse::<u32>()
                        .map_err(|_| format!("`{days}` is not a whole number of days."))?,
                ),
            };
            match log.keep_days.unwrap_or(0) {
                0 => "Logs are kept forever.".to_owned(),
                days => format!("Logs are kept {days} days, from the next login."),
            }
        }
        other => return Err(format!("The Player log page has no setting {other}.")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-pages-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn change(page: &str, key: &str, to: Option<&str>) -> Change {
        Change {
            character: "GS3:Ashryn".to_owned(),
            page: page.to_owned(),
            key: key.to_owned(),
            to: to.map(str::to_owned),
        }
    }

    fn row<'a>(pages: &'a [Page], page: &str, key: &str) -> Option<&'a Row> {
        pages
            .iter()
            .find(|p| p.id == page)
            .and_then(|p| p.rows.iter().find(|row| row.key == key))
    }

    #[test]
    fn a_roster_name_means_an_instance_and_a_name() {
        assert_eq!(who("GS3:Ashryn"), Ok(("Prime", "Ashryn")));
        assert!(who("Ashryn").is_err());
        assert!(who("XX:Ashryn").is_err());
    }

    /// Settings an earlier Hydra kept in travel.json come onto the page the
    /// first time it is read, once, and are gone from travel.json.
    #[test]
    fn old_travel_json_settings_come_onto_the_page_once() {
        let dir = scratch("carried");
        std::fs::create_dir_all(&dir).expect("a test folder");
        std::fs::write(
            hydra_travel::file::travel_path(&dir),
            r#"{"schema_version":3,"targets":{},"characters":{"prime_ashryn":{
                "settings":{"fwi_trinket":"scarab","get_silvers":"true","premium":"true"},
                "memories":{}}}}"#,
        )
        .expect("written");
        let kept = travel_settings(&dir, "GS3:Ashryn");
        assert_eq!(
            kept.0.get("fwi_trinket").map(String::as_str),
            Some("scarab")
        );
        assert!(kept.on("get_silvers"));
        let text = std::fs::read_to_string(hydra_travel::file::travel_path(&dir)).expect("read");
        assert!(!text.contains("scarab"), "{text}");
        apply(&dir, &change(TRAVEL, "fwi_trinket", None));
        let kept = travel_settings(&dir, "GS3:Ashryn");
        assert_eq!(kept.0.get("fwi_trinket"), None, "not carried twice");
        assert!(kept.on("get_silvers"));
    }

    /// The Login rewards page makes `rewards.toml`, changes it, and takes it
    /// away; nothing but the first row works while there is none.
    #[test]
    fn the_rewards_page_keeps_two_separate_switches_in_rewards_toml() {
        use hydra_rewards::schedule::{FILE, Settings};
        let dir = scratch("rewards");
        std::fs::create_dir_all(&dir).expect("a test folder");
        let value = |dir: &Path, key: &str| {
            let pages = pages(dir, "GS3:Ashryn").expect("pages");
            row(&pages, REWARDS, key).map(|r| r.value.clone())
        };
        let needs = |dir: &Path, key: &str| {
            let pages = pages(dir, "GS3:Ashryn").expect("pages");
            row(&pages, REWARDS, key).and_then(|r| r.needs.clone())
        };
        // Nothing is claimed until a switch is turned on. The time and the
        // skip list rest on the login reward; the two switches do not.
        assert_eq!(value(&dir, "claim"), Some(Value::On(false)));
        assert_eq!(value(&dir, "store"), Some(Value::On(false)));
        for key in ["claim", "store"] {
            assert_eq!(needs(&dir, key), None, "{key}");
        }
        for key in ["time", "skip"] {
            assert_eq!(
                needs(&dir, key).as_deref(),
                Some("Turn on Claim the login reward first."),
                "{key}"
            );
        }
        let refused = apply(&dir, &change(REWARDS, "time", Some("20")));
        assert_eq!(refused.said, "Turn on Claim the login reward first.");

        // The store alone: no time, so no login for a reward.
        let done = apply(&dir, &change(REWARDS, "store", Some("on")));
        assert_eq!(done.said, "The store's Simucoins are claimed.");
        let settings = Settings::read(&dir).expect("reads").expect("on");
        assert_eq!((settings.minute, settings.store), (None, true));
        assert_eq!(value(&dir, "claim"), Some(Value::On(false)));
        assert_eq!(value(&dir, "store"), Some(Value::On(true)));

        // The login reward on top of it, the store untouched.
        let done = apply(&dir, &change(REWARDS, "claim", Some("on")));
        assert_eq!(done.said, "Login rewards are claimed at 19:07.");
        let done = apply(&dir, &change(REWARDS, "time", Some("20.25")));
        assert_eq!(done.said, "Login rewards are claimed at 20:15.");
        apply(&dir, &change(REWARDS, "skip", Some("GS3:Dicate, Nerten")));
        let settings = Settings::read(&dir).expect("reads").expect("on");
        assert_eq!(settings.minute, Some(20 * 60 + 15));
        assert_eq!(settings.skip, ["GS3:Dicate", "Nerten"]);
        assert!(settings.store);
        assert_eq!(
            needs(&dir, "time"),
            None,
            "free once the login reward is on"
        );
        let late = apply(&dir, &change(REWARDS, "time", Some("25")));
        assert_eq!(late.said, "The time is within the day.");

        // The login reward off leaves the store on.
        let done = apply(&dir, &change(REWARDS, "claim", Some("off")));
        assert_eq!(done.said, "Login rewards are not claimed.");
        let settings = Settings::read(&dir)
            .expect("reads")
            .expect("store still on");
        assert_eq!((settings.minute, settings.store), (None, true));

        // Neither on: no file.
        apply(&dir, &change(REWARDS, "store", Some("off")));
        assert!(!dir.join(FILE).exists());
        assert_eq!(value(&dir, "store"), Some(Value::On(false)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The Macros page writes the character's own macros file: the table of
    /// macros, a macro's condition kept as it was.
    #[test]
    fn the_macros_page_writes_the_characters_own_macros_file() {
        let dir = scratch("macros");
        std::fs::create_dir_all(&dir).expect("a test folder");
        let rows = r#"[["barrage","stance off, rt, weapon barrage","F5","1","wb"],["flee","stance def, hide","","",""]]"#;
        let done = apply(&dir, &change(MACROS, MACROS_TABLE, Some(rows)));
        assert_eq!(done.said, "2 macros kept.");
        let path = hydra_board::macros_paths(&dir, Some("Prime"), "Ashryn")[1].clone();
        let mut kept = hydra_ui::macros::MacroFile::load(&path).expect("reads");
        kept.macros[0].when = Some(hydra_ui::condition::Condition::RtActive);
        hydra_board::keep_macro(&path, &kept.macros[0], Some("barrage")).expect("kept");
        let rows = r#"[["barrage","stance off, rt, weapon barrage","F5","1","wb"],["flee","stance def, hide","","",""]]"#;
        let done = apply(&dir, &change(MACROS, MACROS_TABLE, Some(rows)));
        assert_eq!(done.said, "2 macros kept.");
        let (file, problems) = hydra_board::macros_for(&dir, Some("Prime"), "Ashryn");
        assert!(problems.is_empty(), "{problems:?}");
        let barrage = file.named("barrage").expect("kept");
        assert_eq!(
            (
                barrage.key.as_deref(),
                barrage.set,
                barrage.alias.as_deref()
            ),
            (Some("F5"), Some(1), Some("wb"))
        );
        assert_eq!(
            barrage.when,
            Some(hydra_ui::condition::Condition::RtActive),
            "the condition is the editor's, kept through the table"
        );
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&pages, MACROS, MACROS_TABLE).expect("row");
        assert!(matches!(&shown.kind, RowKind::Table(columns) if columns[1].heading == "Commands"));
        // Commands that read wrong are refused; a set past 9 is refused.
        let refused = apply(
            &dir,
            &change(MACROS, MACROS_TABLE, Some(r#"[["bad","s1, rt","","",""]]"#)),
        );
        assert!(refused.said.contains("commands"), "{}", refused.said);
        let refused = apply(
            &dir,
            &change(MACROS, MACROS_TABLE, Some(r#"[["x","look","F1","12",""]]"#)),
        );
        assert!(refused.said.contains("0 to 9"), "{}", refused.said);
    }

    /// A memory on the Travel page is the travel file's own: set from the
    /// page it is what a crossing wrote, shown by name, and blank forgets it.
    /// A travel setting set under another rests on it: greyed while that
    /// one is off, free once it is on; one under a word rests on the word.
    #[test]
    fn a_travel_setting_under_another_rests_on_it() {
        let dir = scratch("travel-under");
        std::fs::create_dir_all(&dir).expect("a test folder");
        let needs = |key: &str| {
            let pages = pages(&dir, "GS3:Ashryn").expect("pages");
            row(&pages, TRAVEL, key).and_then(|r| r.needs.clone())
        };
        assert_eq!(needs("use_day_pass"), None, "the switch itself is free");
        assert!(
            needs("day_pass_sack").is_some(),
            "greyed with day passes off"
        );
        assert!(needs("key_sack").is_some(), "greyed with no key named");
        apply(&dir, &change(TRAVEL, "use_day_pass", Some("on")));
        assert_eq!(needs("day_pass_sack"), None, "free once they are on");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_memory_on_the_page_is_the_travel_files_own() {
        let dir = scratch("memory");
        std::fs::create_dir_all(&dir).expect("a test folder");
        let done = apply(
            &dir,
            &change(TRAVEL, "hinterwilds_location", Some("Icemule Trace")),
        );
        assert_eq!(done.said, "Hinterwilds side is Icemule Trace.");
        let notes = hydra_travel::file::load(&dir, "Prime", "Ashryn").expect("loads");
        assert_eq!(
            notes
                .memories
                .get("hinterwilds_location")
                .map(String::as_str),
            Some("IM")
        );
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&pages, TRAVEL, "hinterwilds_location").expect("row");
        assert_eq!(
            (&shown.value, shown.here),
            (&Value::Text("IM".to_owned()), true)
        );
        assert!(matches!(&shown.kind, RowKind::Choice(choices) if choices[0].0.is_empty()));
        let refused = apply(&dir, &change(TRAVEL, "hinterwilds_location", Some("WL")));
        assert!(refused.said.contains("one of"), "{}", refused.said);
        let done = apply(&dir, &change(TRAVEL, "hinterwilds_location", None));
        assert_eq!(done.said, "Hinterwilds side is not known.");
        let notes = hydra_travel::file::load(&dir, "Prime", "Ashryn").expect("loads");
        assert!(notes.memories.is_empty());
        // The page's groups: each heading once, the properties folded.
        let shown = super::pages(&dir, "GS3:Ashryn").expect("pages");
        let travel = shown.iter().find(|page| page.id == TRAVEL).expect("travel");
        let folds: Vec<&str> = travel
            .rows
            .iter()
            .filter(|row| row.kind == RowKind::Fold)
            .map(|row| row.label.as_str())
            .collect();
        assert_eq!(folds, ["Private properties"]);
        assert!(travel.rows.iter().all(|row| row.key != "premium"));
    }

    /// Words the settings menu sends in quotes are kept without them: the
    /// game is sent the sack's name, not its name in quotes.
    #[test]
    fn words_from_the_menu_are_kept_out_of_their_quotes() {
        let dir = scratch("quoted");
        let done = apply(&dir, &change(TRAVEL, "day_pass_sack", Some("\"cloak\"")));
        assert_eq!(done.said, "Day pass sack is cloak.");
        apply(&dir, &change(TRAVEL, "buy_day_pass", Some("yes")));
        let kept = travel_settings(&dir, "GS3:Ashryn");
        assert_eq!(
            kept.0.get("day_pass_sack").map(String::as_str),
            Some("cloak")
        );
        assert_eq!(kept.0.get("buy_day_pass").map(String::as_str), Some("yes"));
        assert_eq!(unquoted(r#""a \"fine\" sack""#), r#"a "fine" sack"#);
        let done = apply(&dir, &change(GENERAL, "symbol", Some("\"/\"")));
        assert_eq!(done.symbols, Some(('/', ';')), "{}", done.said);
    }

    /// The symbol is set, read back, refused when it is not one mark, and
    /// put back to its default.
    #[test]
    fn the_command_symbol_is_kept_and_checked() {
        let dir = scratch("symbol");
        assert_eq!(symbols(&dir, "GS3:Ashryn"), ('.', ';'));
        let done = apply(&dir, &change(GENERAL, "symbol", Some("/")));
        assert_eq!(done.symbols, Some(('/', ';')), "{}", done.said);
        assert_eq!(symbols(&dir, "GS3:Ashryn"), ('/', ';'));
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&pages, GENERAL, "symbol").expect("row");
        assert_eq!(
            (&shown.value, shown.here),
            (&Value::Text("/".to_owned()), true)
        );

        for refused in ["a", "//", " ", ";"] {
            let done = apply(&dir, &change(GENERAL, "symbol", Some(refused)));
            assert_eq!(done.symbols, None, "{refused:?}: {}", done.said);
        }
        assert_eq!(symbols(&dir, "GS3:Ashryn"), ('/', ';'));
        assert_eq!(
            apply(&dir, &change(GENERAL, "symbol", None)).symbols,
            Some(('.', ';'))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A character is shown in its play window until chosen; each choice
    /// the General page offers is kept and read back, as the menu sends it
    /// in quotes too; another word is refused; and it is put back.
    #[test]
    fn how_a_character_is_shown_is_kept() {
        let dir = scratch("shown-in");
        assert_eq!(shown_in(&dir, "GS3:Ashryn"), TeamMode::Gui);
        let now = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&now, GENERAL, SHOWN_IN).expect("row");
        assert_eq!(
            (&shown.value, shown.here),
            (&Value::Text("gui".to_owned()), false)
        );
        let RowKind::Choice(choices) = &shown.kind else {
            panic!("a choice: {:?}", shown.kind);
        };
        let words: Vec<&str> = choices.iter().map(|(word, _)| word.as_str()).collect();
        assert_eq!(words, ["gui", "web", "tui", "own_tui", "headless"]);

        let done = apply(&dir, &change(GENERAL, SHOWN_IN, Some("tui")));
        assert_eq!(
            done.said,
            "Ashryn opens a terminal as it starts, with no play window."
        );
        assert_eq!(shown_in(&dir, "GS3:Ashryn"), TeamMode::Tui);
        let now = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&now, GENERAL, SHOWN_IN).expect("row");
        assert_eq!(
            (&shown.value, shown.here),
            (&Value::Text("tui".to_owned()), true)
        );
        for (word, mode) in [
            ("\"web\"", TeamMode::Web),
            ("headless", TeamMode::Headless),
            ("gui", TeamMode::Gui),
        ] {
            apply(&dir, &change(GENERAL, SHOWN_IN, Some(word)));
            assert_eq!(shown_in(&dir, "GS3:Ashryn"), mode, "{word}");
        }

        let own = apply(&dir, &change(GENERAL, SHOWN_IN, Some("own_tui")));
        assert!(own.said.contains("of its own"), "{}", own.said);
        assert_eq!(shown_in(&dir, "GS3:Ashryn"), TeamMode::Tui);
        assert!(own_terminal(&dir, "GS3:Ashryn"));
        let now = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&now, GENERAL, SHOWN_IN).expect("row");
        assert_eq!(shown.value, Value::Text("own_tui".to_owned()));
        apply(&dir, &change(GENERAL, SHOWN_IN, Some("web")));
        assert!(!own_terminal(&dir, "GS3:Ashryn"), "another choice ends it");
        let refused = apply(&dir, &change(GENERAL, SHOWN_IN, Some("window")));
        assert!(refused.said.contains("not a choice"), "{}", refused.said);
        assert_eq!(shown_in(&dir, "GS3:Ashryn"), TeamMode::Web, "unchanged");
        apply(&dir, &change(GENERAL, SHOWN_IN, None));
        assert_eq!(shown_in(&dir, "GS3:Ashryn"), TeamMode::Gui);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Container looks are not sorted until switched on; a width is kept,
    /// one that is not a number refused, and 0 is a list.
    #[test]
    fn the_sorter_is_switched_and_its_width_kept() {
        use hydra_ui::sorter::Layout;
        let dir = scratch("sorter");
        let sorted = |dir: &Path| {
            read::<Sorting>(dir, "GS3:Ashryn", Sorting::SECTION)
                .sorted()
                .map(|sorted| sorted.layout)
        };
        assert_eq!(sorted(&dir), None);
        let done = apply(&dir, &change(GENERAL, SORTER, Some("on")));
        assert_eq!(done.said, "Container looks are sorted.");
        assert_eq!(sorted(&dir), Some(Layout::List));
        apply(&dir, &change(GENERAL, SORTER_WIDTH, Some("80")));
        assert_eq!(sorted(&dir), Some(Layout::Columns(80)));
        let refused = apply(&dir, &change(GENERAL, SORTER_WIDTH, Some("wide")));
        assert!(refused.said.contains("not a width"), "{}", refused.said);
        assert_eq!(sorted(&dir), Some(Layout::Columns(80)), "kept");
        apply(&dir, &change(GENERAL, SORTER_WIDTH, Some("0")));
        assert_eq!(sorted(&dir), Some(Layout::List), "0 is a list");
        let long = |dir: &Path| {
            read::<Sorting>(dir, "GS3:Ashryn", Sorting::SECTION)
                .sorted()
                .map(|sorted| sorted.long_names)
        };
        assert_eq!(long(&dir), Some(true), "long unless set");
        apply(&dir, &change(GENERAL, SORTER_LONG, Some("off")));
        assert_eq!(long(&dir), Some(false));
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let switch = row(&pages, GENERAL, SORTER).expect("row");
        assert_eq!(switch.value, Value::On(true));
        apply(&dir, &change(GENERAL, SORTER, Some("off")));
        assert_eq!(sorted(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Each recorder is on until its General page row switches it off, and
    /// what the file says is what a login reads.
    #[test]
    fn a_recorder_switched_off_is_read_as_off() {
        let dir = scratch("recording");
        assert!(recording(&dir, "GS3:Ashryn").records(Recorder::Combat));
        let done = apply(&dir, &change(LOG, "record_combat", Some("off")));
        assert_eq!(done.said, "Combat is not recorded from the next login.");
        let read = recording(&dir, "GS3:Ashryn");
        assert!(!read.records(Recorder::Combat));
        assert!(read.records(Recorder::Loot), "the others stay on");
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let row = row(&pages, LOG, "record_combat").expect("row");
        assert_eq!(row.value, Value::On(false));
        assert!(row.here);
        let refused = apply(&dir, &change(LOG, "record_combat", Some("sometimes")));
        assert_eq!(refused.said, "record_combat is on or off.");
        apply(&dir, &change(LOG, "record_combat", None));
        assert!(recording(&dir, "GS3:Ashryn").records(Recorder::Combat));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The enhancive interval and thresholds are kept in their own section,
    /// shown on the General page with their defaults until set, and one
    /// that is not a whole number is refused.
    #[test]
    fn the_enhancive_settings_are_kept_and_checked() {
        let dir = scratch("enhancives");
        assert_eq!(enhancive_settings(&dir, "GS3:Ashryn").interval_minutes(), 5);
        let done = apply(&dir, &change(GENERAL, INTERVAL_KEY, Some("10")));
        assert_eq!(done.said, "Enhancives: minutes between asks is 10.");
        assert_eq!(
            enhancive_settings(&dir, "GS3:Ashryn").interval_minutes(),
            10
        );
        let refused = apply(&dir, &change(GENERAL, CHARGES_KEY, Some("few")));
        assert!(
            refused.said.contains("not a whole number"),
            "{}",
            refused.said
        );
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let interval = row(&pages, GENERAL, INTERVAL_KEY).expect("row");
        assert_eq!(interval.value, Value::Text("10".to_owned()));
        assert!(interval.here);
        let days = row(&pages, GENERAL, DAYS_KEY).expect("row");
        assert_eq!(days.value, Value::Text("7".to_owned()));
        assert!(!days.here);
        apply(&dir, &change(GENERAL, INTERVAL_KEY, None));
        assert_eq!(enhancive_settings(&dir, "GS3:Ashryn").interval_minutes(), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The history's shortest and longest line and how many lines are
    /// kept, shown on the General page; one out of its range refused, and
    /// each put back to its own.
    #[test]
    fn the_historys_limits_are_kept_and_checked() {
        let dir = scratch("history");
        let kept = |dir: &Path| read::<Kept>(dir, "GS3:Ashryn", Kept::SECTION);
        let done = apply(&dir, &change(GENERAL, HISTORY_MAX, Some("200")));
        assert!(done.said.contains("more than 200"), "{}", done.said);
        let done = apply(&dir, &change(GENERAL, HISTORY_LINES, Some("250")));
        assert!(done.said.contains("newest 250"), "{}", done.said);
        assert_eq!(kept(&dir).max_length(), Some(200));
        assert_eq!(kept(&dir).lines(), 250);
        for (key, refused) in [
            (HISTORY_LINES, "5"),
            (HISTORY_LINES, "5000"),
            (HISTORY_MAX, "words"),
        ] {
            let done = apply(&dir, &change(GENERAL, key, Some(refused)));
            assert!(done.said.contains("is not"), "{refused}: {}", done.said);
        }
        assert_eq!(kept(&dir).lines(), 250, "kept");
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&pages, GENERAL, HISTORY_LINES).expect("row");
        assert_eq!(
            (&shown.value, shown.here),
            (&Value::Text("250".to_owned()), true)
        );
        apply(&dir, &change(GENERAL, HISTORY_MAX, Some("0")));
        assert_eq!(kept(&dir).max_length(), None, "0 is any length");
        apply(&dir, &change(GENERAL, HISTORY_LINES, None));
        assert_eq!(kept(&dir).lines(), hydra_ui::history::MAX_HISTORY);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The scrollback's two numbers, shown on the General page; one out of
    /// its range refused, and each put back to its own.
    #[test]
    fn the_scrollback_is_kept_and_checked() {
        let dir = scratch("scrollback");
        let kept = |dir: &Path| read::<Scrollback>(dir, "GS3:Ashryn", Scrollback::SECTION);
        let done = apply(&dir, &change(GENERAL, STORY_LINES, Some("5000")));
        assert!(done.said.contains("newest 5000"), "{}", done.said);
        apply(&dir, &change(GENERAL, STREAM_LINES, Some("800")));
        assert_eq!((kept(&dir).story(), kept(&dir).streams()), (5000, 800));
        for refused in ["50", "50000", "lots"] {
            let done = apply(&dir, &change(GENERAL, STORY_LINES, Some(refused)));
            assert!(done.said.contains("is not"), "{refused}: {}", done.said);
        }
        assert_eq!(kept(&dir).story(), 5000, "kept");
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&pages, GENERAL, STORY_LINES).expect("row");
        assert_eq!(
            (&shown.value, shown.here),
            (&Value::Text("5000".to_owned()), true)
        );
        apply(&dir, &change(GENERAL, STORY_LINES, None));
        assert_eq!(kept(&dir).story(), hydra_ui::story::MAX_STORY);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lich's symbol beside Hydra's: `;` until chosen, never Hydra's, and
    /// put back to its default.
    #[test]
    fn the_lich_command_symbol_is_kept_and_checked() {
        let dir = scratch("lich-symbol");
        let pages_now = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&pages_now, GENERAL, "lich_symbol").expect("row");
        assert_eq!(
            (&shown.value, shown.here),
            (&Value::Text(";".to_owned()), false)
        );
        let done = apply(&dir, &change(GENERAL, "lich_symbol", Some(",")));
        assert_eq!(done.symbols, Some(('.', ',')), "{}", done.said);
        assert_eq!(symbols(&dir, "GS3:Ashryn"), ('.', ','));
        for refused in [".", "a", ",,", " "] {
            let done = apply(&dir, &change(GENERAL, "lich_symbol", Some(refused)));
            assert_eq!(done.symbols, None, "{refused:?}: {}", done.said);
        }
        assert_eq!(symbols(&dir, "GS3:Ashryn"), ('.', ','));
        assert_eq!(
            apply(&dir, &change(GENERAL, "lich_symbol", None)).symbols,
            Some(('.', ';'))
        );
        // Hydra's is `;` once Lich's is not; putting Lich's back to its
        // default `;` then is refused, not made the same as Hydra's.
        apply(&dir, &change(GENERAL, "lich_symbol", Some(",")));
        apply(&dir, &change(GENERAL, "symbol", Some(";")));
        assert_eq!(symbols(&dir, "GS3:Ashryn"), (';', ','));
        let reset = apply(&dir, &change(GENERAL, "lich_symbol", None));
        assert_eq!(reset.symbols, None, "{}", reset.said);
        assert_eq!(symbols(&dir, "GS3:Ashryn"), (';', ','));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_player_logs_choices_are_kept() {
        let dir = scratch("log");
        apply(&dir, &change(LOG, KEEP, Some("30")));
        apply(&dir, &change(LOG, ARCHIVE, Some("weekly")));
        let log = log_settings(&dir, "GS3:Ashryn");
        assert_eq!(log.keep_days, Some(30));
        assert_eq!(log.archive, Some(Archive::Weekly));
        assert!(
            apply(&dir, &change(LOG, KEEP, Some("soon")))
                .said
                .contains("not a whole")
        );
        // What is written is no choice: every feed is.
        assert!(
            apply(&dir, &change(LOG, "thoughts", Some("off")))
                .said
                .contains("no setting thoughts")
        );
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        assert!(row(&pages, LOG, "thoughts").is_none());
        assert!(row(&pages, LOG, KEEP).is_some());
        // Whether the log is kept is the character's: on unless switched
        // off here, and the retention rows wait on it.
        let switch = row(&pages, LOG, PLAYER_LOG).expect("the switch");
        assert_eq!(switch.value, Value::On(true));
        assert!(!switch.here);
        assert!(row(&pages, LOG, KEEP).expect("keep").needs.is_none());
        let done = apply(&dir, &change(LOG, PLAYER_LOG, Some("off")));
        assert_eq!(
            done.said,
            "The player log is not kept, from the next login."
        );
        let done = apply(&dir, &change(LOG, RECORD_SESSIONS, Some("on")));
        assert_eq!(done.said, "Sessions are recorded, from the next login.");
        assert_eq!(log_settings(&dir, "GS3:Ashryn").record_sessions, Some(true));
        assert_eq!(log_settings(&dir, "GS3:Ashryn").kept, Some(false));
        let pages = super::pages(&dir, "GS3:Ashryn").expect("pages");
        assert_eq!(
            row(&pages, LOG, KEEP).expect("keep").needs.as_deref(),
            Some("Turn on Player log first.")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A settings file that still names feeds, as players once chose them,
    /// is read without them, and its other choices kept.
    #[test]
    fn a_file_that_names_feeds_is_read_without_them() {
        let dir = scratch("log-feeds");
        let (instance, name) = who("GS3:Ashryn").expect("a roster name");
        let mut file = settings_store::load(&dir, instance, name).expect("the file");
        file.set_section(
            LOG_SECTION,
            &serde_json::json!({ "feeds": { "thoughts": false, "room": true }, "keep_days": 30 }),
        )
        .expect("a section");
        settings_store::save(&dir, &file).expect("saved");
        assert_eq!(log_settings(&dir, "GS3:Ashryn").keep_days, Some(30));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_theme_and_an_accent_are_kept_and_put_back() {
        let dir = scratch("theme");
        let shown_pages = pages(&dir, "GS3:Ashryn").expect("pages");
        let shown = row(&shown_pages, THEME, "theme").expect("row");
        assert!(!shown.here);
        assert!(
            matches!(&shown.kind, RowKind::Choice(choices) if choices.iter().any(|(c, _)| c == "Light"))
        );
        let done = apply(&dir, &change(THEME, "theme", Some("Light")));
        assert_eq!(done.said, "Ashryn's window wears Light.");
        let done = apply(&dir, &change(THEME, "accent", Some("#C9733A")));
        assert_eq!(done.said, "Ashryn's accent is #c9733a.");
        let shown_pages = pages(&dir, "GS3:Ashryn").expect("pages");
        assert_eq!(
            row(&shown_pages, THEME, "accent").map(|row| (&row.value, row.here)),
            Some((&Value::Text("#c9733a".to_owned()), true))
        );
        assert!(
            apply(&dir, &change(THEME, "accent", Some("orange")))
                .said
                .contains("not a colour")
        );
        apply(&dir, &change(THEME, "theme", None));
        apply(&dir, &change(THEME, "accent", Some("")));
        assert_eq!(
            read::<Chosen>(&dir, "GS3:Ashryn", Chosen::SECTION),
            Chosen::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that does not read is shown with why and never written over.
    #[test]
    fn a_broken_file_is_not_written_over() {
        let dir = scratch("broken");
        let path = settings_store::settings_path(&dir, "Prime", "Ashryn").expect("path");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(&path, "{").expect("written");
        let pages = pages(&dir, "GS3:Ashryn").expect("pages");
        // The pages of the character's file; the Login rewards page is
        // `rewards.toml`'s and the every-character Fights page
        // `fights.toml`'s, and neither depends on it.
        assert!(
            pages
                .iter()
                .filter(|page| page.id != REWARDS && page.id != fights::EVERY)
                .all(|page| page.problem.is_some())
        );
        assert!(
            pages
                .iter()
                .find(|page| page.id == REWARDS)
                .is_some_and(|page| page.problem.is_none())
        );
        assert!(
            apply(&dir, &change(GENERAL, "symbol", Some("/")))
                .symbols
                .is_none()
        );
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some("{"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
