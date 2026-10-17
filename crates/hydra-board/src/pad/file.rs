//! A controller file: `[controller]`, each bind's key and what it does,
//! and `[controller_overlay]`, the binds the legend lists.
//!
//! ```toml
//! [controller]
//! south = { macro_text = "look\r" }          # commands, sent
//! east = { hotbar = "combat", button = "hide" }  # a hotbar's button
//! l2 = "controller_modifier"                 # held for chords
//! "l2+dpad_up" = "scroll_current_window_up_page"
//! select = "controller_overlay"
//!
//! [controller_overlay]
//! buttons = ["l2", "l2+south"]
//! ```
//!
//! A macro's text is sent as typed, a trailing `\r` or none alike, and a
//! `\r` inside it parts two commands. An action is one of Hydra's, by its
//! keybinds name (`scroll_page_up`), or by the name a controller file
//! written for Vellum gives it (`scroll_current_window_up_page`), so such
//! a file works as it is. A hotbar's button is pressed as a click on it
//! would be, by its bar and its id or nickname; a wheel's slice presses
//! one with the command `.hotbar <bar> <button>`. The file's other tables are the wheel's, rumble's
//! and tuning's, read where those are.

use std::collections::BTreeMap;
use std::path::Path;

use super::names::BindKey;
use crate::binding::{Action, Macro};

/// Hydra's own binds, used while the data folder has no controller file.
pub const HYDRAS: &str = include_str!("default.toml");

/// A menu's key, pressed with the pad while a menu is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// The entry above.
    Up,
    /// The entry below.
    Down,
    /// The entry above; in interact mode, the kind before.
    Left,
    /// The entry below; in interact mode, the kind after.
    Right,
    /// The menu closed with nothing chosen.
    Cancel,
}

/// What a bind does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    /// What a key's macro does: commands sent, or one of Hydra's actions.
    Does(Macro),
    /// Nothing alone: held, it makes another button's chord.
    Modifier,
    /// The legend shown, or put away.
    Overlay,
    /// Interact mode begun, or left.
    InteractMode,
    /// The thing interact mode is on, acted on; a menu's entry chosen.
    InteractSelect,
    /// A menu moved in, or closed.
    Menu(Menu),
    /// The wheel held open: the default one, or the one named.
    Wheel(Option<String>),
}

impl Bound {
    /// What it does, for the legend: a macro's text, or the action's name.
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::Does(Macro::Send(text) | Macro::Fill(text)) => {
                text.replace(['\r', '\n'], " ").trim().to_owned()
            }
            Self::Does(Macro::Act(action)) => action.name().to_owned(),
            Self::Does(Macro::Hotbar { bar, button }) => format!("hotbar {bar} {button}"),
            Self::Does(Macro::Run(name)) => format!("macro {name}"),
            Self::Modifier => "controller_modifier".to_owned(),
            Self::Overlay => "controller_overlay".to_owned(),
            Self::InteractMode => "interact_mode".to_owned(),
            Self::InteractSelect => "interact_select".to_owned(),
            Self::Menu(menu) => format!("menu_{}", format!("{menu:?}").to_lowercase()),
            Self::Wheel(None) => "controller_wheel".to_owned(),
            Self::Wheel(Some(name)) => format!("controller_wheel:{name}"),
        }
    }
}

/// The action `name` names: Hydra's, the controller's own, or Vellum's
/// name for one of Hydra's.
///
/// # Errors
///
/// Why it is none: one Hydra does not have.
fn named(name: &str) -> Result<Bound, String> {
    let name = name.trim();
    if let Some(action) = Action::named(name) {
        return Ok(Bound::Does(Macro::Act(action)));
    }
    if let Some(wheel) = name.strip_prefix("controller_wheel:") {
        return Ok(Bound::Wheel(Some(wheel.trim().to_owned())));
    }
    let act = |action| Bound::Does(Macro::Act(action));
    Ok(match name.to_ascii_lowercase().as_str() {
        "controller_modifier" | "controller_shift" => Bound::Modifier,
        "controller_overlay" => Bound::Overlay,
        "controller_wheel" => Bound::Wheel(None),
        "interact_mode" => Bound::InteractMode,
        "interact_select" => Bound::InteractSelect,
        "menu_up" => Bound::Menu(Menu::Up),
        "menu_down" => Bound::Menu(Menu::Down),
        "menu_left" => Bound::Menu(Menu::Left),
        "menu_right" => Bound::Menu(Menu::Right),
        "menu_cancel" => Bound::Menu(Menu::Cancel),
        "scroll_current_window_up_one" => act(Action::ScrollLineUp),
        "scroll_current_window_down_one" => act(Action::ScrollLineDown),
        "scroll_current_window_up_page" => act(Action::ScrollPageUp),
        "scroll_current_window_down_page" => act(Action::ScrollPageDown),
        "scroll_current_window_home" => act(Action::ScrollTop),
        "scroll_current_window_end" => act(Action::ScrollBottom),
        "send_last_command" => act(Action::RepeatLast),
        "send_second_last_command" => act(Action::RepeatSecondLast),
        "prev_tab" => act(Action::PreviousTab),
        _ => return Err(format!("{name} is not one of Hydra's actions")),
    })
}

/// One controller file: its binds by key, and the legend's entries when it
/// names them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControllerFile {
    /// What each key does, by its key as written in order (`l2+south`).
    pub binds: BTreeMap<String, Bound>,
    /// The keys the legend lists; `None` when the file names none.
    pub overlay: Option<Vec<String>>,
    /// How the controller feels; `None` when the file says nothing of it.
    pub tuning: Option<super::tuning::Tuning>,
    /// Its wheels (`wheel.rs`).
    pub wheels: super::wheel::Wheels,
    /// Its rumble; `None` when the file says nothing of it.
    pub rumble: Option<super::rumble::Rumble>,
}

impl ControllerFile {
    /// Read `path`; `None` when there is no file. What is wrong in it is
    /// said, and that bind left out.
    #[must_use]
    pub fn load(path: &Path) -> Option<(Self, Vec<String>)> {
        let text = std::fs::read_to_string(path).ok()?;
        let (file, problems) = Self::read(&text);
        let problems = problems
            .into_iter()
            .map(|problem| format!("{}: {problem}.", path.display()))
            .collect();
        Some((file, problems))
    }

    /// Hydra's own binds.
    #[must_use]
    pub fn hydras() -> (Self, Vec<String>) {
        Self::read(HYDRAS)
    }

    /// The file `text`, and what is wrong in it.
    pub fn read(text: &str) -> (Self, Vec<String>) {
        let mut file = Self::default();
        let table: toml::Table = match text.parse() {
            Ok(table) => table,
            Err(why) => return (file, vec![format!("not read: {}", why.message())]),
        };
        let mut problems = Vec::new();
        if let Some(binds) = table.get("controller").and_then(toml::Value::as_table) {
            for (written, value) in binds {
                match bind(written, value) {
                    Ok((key, bound)) => {
                        file.binds.insert(key, bound);
                    }
                    Err(why) => problems.push(format!("{written}: {why}")),
                }
            }
        }
        let (wheels, wrong) = super::wheel::Wheels::read(&table);
        file.wheels = wheels;
        problems.extend(wrong);
        match super::rumble::Rumble::read(&table) {
            Some(Ok(rumble)) => file.rumble = Some(rumble),
            Some(Err(why)) => problems.push(why),
            None => {}
        }
        if table.contains_key("controller_tuning") {
            file.tuning = Some(super::tuning::Tuning::read(&table));
        }
        if let Some(overlay) = table
            .get("controller_overlay")
            .and_then(toml::Value::as_table)
        {
            let buttons = overlay
                .get("buttons")
                .and_then(toml::Value::as_array)
                .map(|buttons| {
                    buttons
                        .iter()
                        .filter_map(toml::Value::as_str)
                        .filter_map(BindKey::parse)
                        .map(|key| key.canonical())
                        .collect()
                });
            file.overlay = buttons;
        }
        (file, problems)
    }
}

/// A bind to a hotbar's button: `{ hotbar = "combat", button = "hide" }`,
/// the button by its id or nickname.
fn hotbar(table: &toml::Table) -> Result<Macro, String> {
    let word = |key: &str| {
        table
            .get(key)
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
    };
    match (word("hotbar"), word("button")) {
        (Some(bar), Some(button)) => Ok(Macro::Hotbar { bar, button }),
        _ => Err("a hotbar bind names its hotbar and its button".to_owned()),
    }
}

/// The bind written `written = value`: its key in order, and what it does.
fn bind(written: &str, value: &toml::Value) -> Result<(String, Bound), String> {
    let key = BindKey::parse(written).ok_or("no button")?;
    if !key.known() {
        return Err("names a button a controller does not have".to_owned());
    }
    let bound = match value {
        toml::Value::String(name) => named(name)?,
        toml::Value::Table(table) if table.contains_key("hotbar") => {
            let made = hotbar(table)?;
            made.check()?;
            Bound::Does(made)
        }
        toml::Value::Table(table) => {
            let text = table
                .get("macro_text")
                .and_then(toml::Value::as_str)
                .ok_or("neither an action nor a macro_text")?;
            let text = text.trim_end_matches(['\r', '\n']);
            if text.trim().is_empty() {
                return Err("an empty macro".to_owned());
            }
            let made = Macro::Send(text.to_owned());
            made.steps()?;
            Bound::Does(made)
        }
        _ => return Err("neither an action nor a macro_text".to_owned()),
    };
    if bound == Bound::Modifier && !key.mods.is_empty() {
        return Err("a modifier is a button alone".to_owned());
    }
    Ok((key.canonical(), bound))
}
