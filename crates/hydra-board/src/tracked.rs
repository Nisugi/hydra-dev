//! Tracked effects: the effects a character watches, one list for the four
//! effect lists, each with what the player gave it.
//!
//! A tracked effect is right-clicked into the list from any effect widget, or
//! written in on a settings page. Each may have a colour for its row, a short
//! label shown in place of the game's name, a command its name runs when
//! clicked, and *missing* on: while it is not up, it is listed in a Missing
//! box at the top of its list, and in the Missing widget.
//!
//! **Which effect is which.** By the base of its name -- the game's text
//! with a trailing `(…)` or ` - …` taken off, so `Resist Nature (50%)` is
//! `Resist Nature` and Mage Armor's four elements are one -- and by spell
//! number when the spell table knows that name.
//!
//! Kept per character beside its layout, in `<game>_<name>.tracked.json`: a
//! layout laid out afresh keeps them. The windows track and change them;
//! a terminal reads them.

use std::path::{Path, PathBuf};

use hydra_model::GameState;
use hydra_ui::widget::Category;
use serde::{Deserialize, Serialize};

/// The file's version: one that reads another is not this one's.
const VERSION: u32 = 1;

/// A character's tracked effects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedEffects {
    version: u32,
    /// Each, in the order tracked.
    #[serde(default)]
    pub effects: Vec<Tracked>,
}

impl Default for TrackedEffects {
    fn default() -> Self {
        Self {
            version: VERSION,
            effects: Vec::new(),
        }
    }
}

/// One tracked effect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tracked {
    /// The list it is in.
    pub category: Category,
    /// Its name, as the game said it when tracked.
    pub name: String,
    /// What its row says in place of the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Its row's colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// What clicking its name sends; without one, a missing spell the
    /// character knows is incanted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Listed as missing while it is not up.
    #[serde(default = "yes")]
    pub missing: bool,
}

fn yes() -> bool {
    true
}

/// A change to the tracked effects, from a right-click or a settings page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Track this effect, missing on.
    Track(Category, String),
    /// Track every effect the list shows now.
    TrackAll(Category, Vec<String>),
    /// Stop tracking it.
    Untrack(Category, String),
    /// Missing on or off.
    Missing(Category, String, bool),
    /// Its row's colour; `None` for the list's own.
    Color(Category, String, Option<[u8; 3]>),
    /// Its command; `None` for none.
    Command(Category, String, Option<String>),
    /// Its label; `None` for the game's name.
    Label(Category, String, Option<String>),
    /// The whole list, as the settings page's table wrote it.
    All(Vec<Tracked>),
}

/// The base of an effect's name: without a trailing `(…)` or ` - …`.
#[must_use]
pub fn base(name: &str) -> &str {
    let name = name.trim();
    let name = match name.rfind(" (") {
        Some(at) if name.ends_with(')') => &name[..at],
        _ => name,
    };
    name.split(" - ").next().unwrap_or(name).trim()
}

/// The spell an effect's name is, when the spell table knows it.
#[must_use]
pub fn spell_number(name: &str) -> Option<u16> {
    hydra_model::spell_named(base(name)).map(|spell| spell.number)
}

/// Whether two names are the same effect: by spell number when both are
/// spells, else by the base of their names.
#[must_use]
pub fn same(one: &str, other: &str) -> bool {
    match (spell_number(one), spell_number(other)) {
        (Some(one), Some(other)) => one == other,
        _ => base(one).eq_ignore_ascii_case(base(other)),
    }
}

impl TrackedEffects {
    /// The tracked entry for `name` in `category`.
    #[must_use]
    pub fn find(&self, category: Category, name: &str) -> Option<&Tracked> {
        self.effects
            .iter()
            .find(|tracked| tracked.category == category && same(&tracked.name, name))
    }

    fn find_mut(&mut self, category: Category, name: &str) -> Option<&mut Tracked> {
        self.effects
            .iter_mut()
            .find(|tracked| tracked.category == category && same(&tracked.name, name))
    }

    /// Apply `change`; whether anything changed.
    pub fn apply(&mut self, change: Change) -> bool {
        let before = self.clone();
        match change {
            Change::Track(category, name) => self.track(category, &name),
            Change::TrackAll(category, names) => {
                for name in names {
                    self.track(category, &name);
                }
            }
            Change::Untrack(category, name) => self
                .effects
                .retain(|tracked| !(tracked.category == category && same(&tracked.name, &name))),
            Change::Missing(category, name, on) => {
                if let Some(tracked) = self.find_mut(category, &name) {
                    tracked.missing = on;
                }
            }
            Change::Color(category, name, color) => {
                if let Some(tracked) = self.find_mut(category, &name) {
                    tracked.color = color;
                }
            }
            Change::Command(category, name, command) => {
                if let Some(tracked) = self.find_mut(category, &name) {
                    tracked.command = command.filter(|command| !command.trim().is_empty());
                }
            }
            Change::Label(category, name, label) => {
                if let Some(tracked) = self.find_mut(category, &name) {
                    tracked.label = label.filter(|label| !label.trim().is_empty());
                }
            }
            Change::All(effects) => self.effects = effects,
        }
        *self != before
    }

    fn track(&mut self, category: Category, name: &str) {
        if self.find(category, name).is_none() {
            self.effects.push(Tracked {
                category,
                name: base(name).to_owned(),
                label: None,
                color: None,
                command: None,
                missing: true,
            });
        }
    }

    /// The tracked effects of `category` with missing on that are not up
    /// now, as `state` has it: not listed, or listed and run out by the
    /// clock. None while the game has not yet listed the category, which
    /// would call everything missing.
    #[must_use]
    pub fn missing<'a>(&'a self, category: Category, state: &GameState) -> Vec<&'a Tracked> {
        if !state.effects.saw_category(category.game_id()) {
            return Vec::new();
        }
        // With no clock yet, a listed effect is taken as up.
        let now = state.game_time_now();
        let up: Vec<&str> = state
            .effects
            .in_category(category.game_id())
            .filter(|(id, _)| now.is_none_or(|now| state.effects.active(id, now) != Some(false)))
            .map(|(_, effect)| effect.text.as_str())
            .collect();
        self.effects
            .iter()
            .filter(|tracked| tracked.category == category && tracked.missing)
            .filter(|tracked| !up.iter().any(|name| same(name, &tracked.name)))
            .collect()
    }

    /// Read from `dir`, as `character` on `instance` keeps them; none when
    /// there is no file, or one of another version.
    #[must_use]
    pub fn load(dir: &Path, instance: Option<&str>, character: &str) -> Self {
        Self::read(&file(dir, instance, character)).unwrap_or_default()
    }

    /// The file at `path`, when it is there and of this version.
    #[must_use]
    pub fn read(path: &Path) -> Option<Self> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|kept| kept.version == VERSION)
    }

    /// Write to `dir`. **A file already there that [`Self::load`] could not
    /// read is kept** beside it as `.unread`, as a layout's is: it loaded as
    /// none, and the first change would otherwise write over it.
    ///
    /// # Errors
    ///
    /// The file could not be written, or an unread file could not be kept:
    /// one kept earlier is still there.
    pub fn save(&self, dir: &Path, instance: Option<&str>, character: &str) -> std::io::Result<()> {
        let path = file(dir, instance, character);
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        // With the next batch of saves, an unreadable file kept aside first.
        crate::store::whole_keeping_unread(dir, &path, text.into_bytes(), |text| {
            serde_json::from_str::<Self>(text).is_ok_and(|kept| kept.version == VERSION)
        });
        Ok(())
    }
}

/// What clicking `tracked`'s name sends: its command, or, for a spell the
/// character knows, `incant <number>`.
#[must_use]
pub fn command(tracked: &Tracked, state: &GameState) -> Option<String> {
    if let Some(command) = &tracked.command {
        return Some(command.clone());
    }
    let number = spell_number(&tracked.name)?;
    (state.known_spells.knows(u32::from(number)) == Some(true)).then(|| format!("incant {number}"))
}

/// The settings page's key for the tracked effects' table.
pub const TABLE: &str = "tracked";

/// The table's headings.
const HEADINGS: [&str; 6] = ["List", "Name", "Label", "Colour", "Command", "Missing"];

/// The tracked effects as a settings row: a table, a row each.
#[must_use]
pub fn table(tracked: &TrackedEffects) -> hydra_ui::settings::Row {
    use hydra_ui::settings::{Column, Row, RowKind, Value};
    let rows = tracked
        .effects
        .iter()
        .map(|entry| {
            vec![
                entry.category.name().to_owned(),
                entry.name.clone(),
                entry.label.clone().unwrap_or_default(),
                entry.color.map(hydra_ui::theme::hex).unwrap_or_default(),
                entry.command.clone().unwrap_or_default(),
                if entry.missing { "yes" } else { "no" }.to_owned(),
            ]
        })
        .collect();
    Row {
        key: TABLE.to_owned(),
        label: "Tracked effects".to_owned(),
        help: "The character's, shared by every effects window. List is Active \
               spells, Buffs, Debuffs or Cooldowns; a Colour of its own or none; \
               Missing yes or no. Right-click a row in a list to track it."
            .to_owned(),
        kind: RowKind::Table(
            HEADINGS
                .iter()
                .map(|heading| {
                    if *heading == "Colour" {
                        Column::colour_or_none(heading)
                    } else {
                        Column::words(heading)
                    }
                })
                .collect(),
        ),
        value: Value::Table(rows),
        here: false,
        from: None,
        needs: None,
    }
}

/// The tracked effects the table `written` says.
///
/// # Errors
///
/// A row naming no list, a colour not `#rrggbb`, or Missing not yes or no.
pub fn from_table(written: &str) -> Result<Vec<Tracked>, String> {
    let rows: Vec<Vec<String>> =
        serde_json::from_str(written).map_err(|_| "not rows of cells".to_owned())?;
    rows.into_iter()
        .map(|mut cells| {
            cells.resize(HEADINGS.len(), String::new());
            let cell = |at: usize| cells[at].trim().to_owned();
            let category = Category::ALL
                .into_iter()
                .find(|category| {
                    category.name().eq_ignore_ascii_case(&cell(0))
                        || category.game_id().eq_ignore_ascii_case(&cell(0))
                })
                .ok_or_else(|| format!("{:?} is not a list of effects", cell(0)))?;
            let color = match cell(3) {
                none if none.is_empty() => None,
                written => Some(
                    hydra_ui::settings::rgb(&written)
                        .ok_or_else(|| format!("{written:?} is not a colour #rrggbb"))?,
                ),
            };
            let missing = match cell(5).to_lowercase().as_str() {
                "" | "yes" | "y" | "on" | "true" => true,
                "no" | "n" | "off" | "false" => false,
                other => return Err(format!("Missing is yes or no, not {other:?}")),
            };
            let optional = |text: String| (!text.is_empty()).then_some(text);
            Ok(Tracked {
                category,
                name: base(&cell(1)).to_owned(),
                label: optional(cell(2)),
                color,
                command: optional(cell(4)),
                missing,
            })
        })
        .filter(|entry| !matches!(entry, Ok(entry) if entry.name.is_empty()))
        .collect()
}

/// The file `character` on `instance` keeps its tracked effects in, in
/// `dir`, the layouts' folder: beside its layout.
#[must_use]
pub fn file(dir: &Path, instance: Option<&str>, character: &str) -> PathBuf {
    crate::kept::file(dir, instance, character).with_extension("tracked.json")
}

#[cfg(test)]
mod tests;
