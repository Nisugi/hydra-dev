//! Hotbars: bars of slots, each slot holding one of the player's macros
//! (`crate::macros`), which is the button: what it shows and what a press
//! sends.
//!
//! **The file is `hotbars.toml`**, in the data folder for every character
//! and beside a character's layout for that one; a character's bar replaces
//! every character's bar of the same name, whole.
//!
//! ```toml
//! [[bars]]
//! name = "combat"
//! rows = 2                 # the grid: rows and columns of slots
//! columns = 6
//! button_width = 80        # each button's size, in points
//! button_height = 28
//!
//! [[bars.buttons]]
//! macro = "hide"           # the macro the slot holds
//! slot = 3                 # where on the grid, 0 the top left
//! ```
//!
//! **A button of its own**, as a file written for Vellum or by an earlier
//! Hydra has them -- a label, a command, a nickname, a hotkey, states with
//! their looks -- still reads, and still looks and sends as it says: the
//! first state whose condition holds styles it, its unset parts from the
//! button's `default_style`, then from the button. Hydra makes each such
//! button a macro once (`crate::macros::adopt`), leaving the button only
//! its slot and its macro.
//!
//! **A bar is a grid of slots.** A button sits in its `slot`; one with
//! none, or one whose slot is taken or off the grid, takes the first free
//! slot, in the file's order. A grid never hides a button: one too small
//! grows rows until every button has a slot. A button is found by its id,
//! its macro or its nickname, never by its slot, so moving it breaks
//! nothing that presses it.
//!
//! **A button's icon** (`icon.rs`) is a sheet's cell or an image of its
//! own, scaled to the button; `icon_mode` says whether its face is its
//! label, its icon, or both. A state's look may show another icon, and a
//! dimmed button's is drawn grey. What else a file says that Hydra does
//! not read is kept as it has it.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::condition::{Condition, EffectCategory, NameMatch, World};

mod icon;

pub use icon::{Art, CELL, GradientDir, Icon, IconMode, SHEETS, Sheet, Sheets, cell_in, source};

/// The file's name in the data folder.
pub const FILE: &str = "hotbars.toml";

/// The most rows a bar's file may give it; its grid grows past them only
/// to give every button a slot.
pub const MOST_ROWS: u16 = 20;

/// The most columns a bar's file may give it.
pub const MOST_COLUMNS: u16 = 40;

/// Every bar, in the file's order.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct HotbarFile {
    /// The bars.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bars: Vec<Bar>,
}

/// A bar: its name, its grid, its buttons.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Bar {
    /// Its name, by which it is pressed and placed.
    pub name: String,
    /// What its window is titled; its name unless it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Rows of slots; one unless it says, and [`MOST_ROWS`] at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u16>,
    /// Slots in a row; as many as it has buttons unless it says, and
    /// [`MOST_COLUMNS`] at most when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u16>,
    /// A button's size, in points; the widget's own unless it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button_width: Option<u16>,
    /// A button's height, in points; the widget's own unless it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button_height: Option<u16>,
    /// An icon's edge, in points; as big as its button allows unless it
    /// says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_size: Option<u32>,
    /// Its buttons, in the file's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
    /// What else the file says of the bar, kept as it is.
    #[serde(flatten)]
    pub rest: BTreeMap<String, toml::Value>,
}

/// A button.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Button {
    /// Its id, one to a bar; a button that runs a macro is found by the
    /// macro's name too.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The player's own name for it, by which it is pressed as by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    /// Its slot on the bar's grid, 0 the top left, along each row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<u16>,
    /// What it shows.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// What a press sends.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    /// The macro it runs (`crate::macros`), by name: then the macro is the
    /// button, its look and what a press runs, and the button only its
    /// place on the bar.
    #[serde(default, rename = "macro", skip_serializing_if = "Option::is_none")]
    pub macro_name: Option<String>,
    /// A key that presses it, written as a chord: `alt+h`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
    /// What hovering it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// A category of the player's own, kept as the file has it; Hydra does
    /// not read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// What it counts down.
    #[serde(default, skip_serializing_if = "Countdowns::is_empty")]
    pub countdown: Countdowns,
    /// In order: the first that holds styles it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<ButtonState>,
    /// Its look while no state holds, and beneath a state's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_style: Option<Style>,
    /// Its icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    /// Its face: its label, its icon, or both.
    #[serde(default, skip_serializing_if = "IconMode::is_text")]
    pub icon_mode: IconMode,
    /// What else the file says of the button, kept as it is.
    #[serde(flatten)]
    pub rest: BTreeMap<String, toml::Value>,
}

/// The seconds a button counts down.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Countdown {
    /// Roundtime.
    Roundtime,
    /// Casttime.
    Casttime,
    /// An effect's time left.
    Effect {
        /// The list it is on.
        category: EffectCategory,
        /// Its name.
        name: String,
        /// How the name is matched.
        #[serde(default)]
        name_match: NameMatch,
    },
    /// A spell laid on the room: the time left of one the character cast
    /// here, by the room-spell table.
    RoomSpell {
        /// The spell's name: `Breeze`.
        spell: String,
    },
}

/// One timer counted down, and the colour its seconds are drawn in.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Timer {
    /// What it counts.
    #[serde(flatten)]
    pub countdown: Countdown,
    /// The seconds' colour, `#rrggbb`; none, the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

impl From<Countdown> for Timer {
    fn from(countdown: Countdown) -> Self {
        Self {
            countdown,
            colour: None,
        }
    }
}

/// What a button counts down: timers in order, the first running shown --
/// a buff's time while it is up, then its cooldown's. The file writes one
/// as a table and more as a list of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Countdowns(pub Vec<Timer>);

impl Countdowns {
    /// Whether it counts nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The seconds left of the first timer running in `world`, with its
    /// colour.
    #[must_use]
    pub fn left(&self, world: &World<'_>) -> Option<(u32, Option<String>)> {
        self.0.iter().find_map(|timer| {
            timer
                .countdown
                .left(world)
                .map(|seconds| (seconds, timer.colour.clone()))
        })
    }
}

impl From<Option<Countdown>> for Countdowns {
    fn from(countdown: Option<Countdown>) -> Self {
        Self(countdown.into_iter().map(Timer::from).collect())
    }
}

impl Serialize for Countdowns {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [one] => one.serialize(serializer),
            many => many.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Countdowns {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Many(Vec<Timer>),
            One(Timer),
        }
        Ok(match Written::deserialize(deserializer)? {
            Written::Many(many) => Self(many),
            Written::One(one) => Self(vec![one]),
        })
    }
}

/// A look a button takes while a condition holds.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct ButtonState {
    /// The condition.
    pub when: Condition,
    /// The look.
    #[serde(default)]
    pub style: Style,
    /// Counted down instead of the button's.
    #[serde(default, skip_serializing_if = "Countdowns::is_empty")]
    pub countdown: Countdowns,
    /// Sent instead of the button's command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

/// A look: what is unset comes from beneath.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Style {
    /// What the button shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The text colour, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    /// The background colour, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    /// Drawn faded, its icon grey.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dim: bool,
    /// Another icon, shown instead of the button's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    /// What else the file says of the look, kept as it is.
    #[serde(flatten)]
    pub rest: BTreeMap<String, toml::Value>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
const fn is_false(value: &bool) -> bool {
    !*value
}

/// A button as it is now: what it shows and what a press sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// What it shows.
    pub label: String,
    /// The text colour, `#rrggbb`; none, the widget's.
    pub fg: Option<String>,
    /// The background colour, `#rrggbb`; none, the widget's.
    pub bg: Option<String>,
    /// Drawn faded, its icon grey.
    pub dim: bool,
    /// The seconds left of what it counts down; none when nothing is
    /// running.
    pub countdown: Option<u32>,
    /// The colour those seconds are drawn in, `#rrggbb`; none, the
    /// theme's.
    pub countdown_colour: Option<String>,
    /// What a press sends.
    pub command: String,
    /// The state that styles it, by its place; none for none.
    pub state: Option<usize>,
    /// The icon it shows, when its face has one.
    pub icon: Option<Icon>,
    /// Its face: its label, its icon, or both.
    pub face: IconMode,
}

/// A bar's grid: its shape, and the button in each slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    /// Rows of slots.
    pub rows: u16,
    /// Slots in a row.
    pub columns: u16,
    /// Along each row, top to bottom: the button's place in the bar's
    /// list, or none for an empty slot.
    pub slots: Vec<Option<usize>>,
}

impl HotbarFile {
    /// Read from `text`.
    ///
    /// # Errors
    ///
    /// Why it does not read.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|why| why.to_string())
    }

    /// As the file writes it.
    #[must_use]
    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// The file at `path`; none there, no bars.
    ///
    /// # Errors
    ///
    /// It is there and does not read.
    pub fn load(path: &Path) -> Result<Self, String> {
        let name = path.file_name().map_or_else(
            || FILE.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map_err(|why| format!("{name}: {why}")),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(why) => Err(format!("{name} cannot be read: {why}")),
        }
    }

    /// Every character's bars with one character's over them: a bar of the
    /// same name replaces the other whole; a bar of its own comes after.
    #[must_use]
    pub fn merged(mut self, character: Self) -> Self {
        for bar in character.bars {
            match self.bars.iter_mut().find(|had| had.name == bar.name) {
                Some(had) => *had = bar,
                None => self.bars.push(bar),
            }
        }
        self
    }

    /// The bar named `name`, case aside.
    #[must_use]
    pub fn bar(&self, name: &str) -> Option<&Bar> {
        let name = name.trim();
        self.bars
            .iter()
            .find(|bar| bar.name.eq_ignore_ascii_case(name))
    }
}

impl Style {
    /// Whether it sets nothing.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

impl Bar {
    /// The button whose id, macro or nickname is `key`, case aside: an id
    /// first.
    #[must_use]
    pub fn button(&self, key: &str) -> Option<&Button> {
        let key = key.trim();
        self.buttons
            .iter()
            .find(|button| button.id.eq_ignore_ascii_case(key))
            .or_else(|| {
                self.buttons.iter().find(|button| {
                    button
                        .macro_name
                        .as_deref()
                        .is_some_and(|name| name.trim().eq_ignore_ascii_case(key))
                })
            })
            .or_else(|| {
                self.buttons.iter().find(|button| {
                    button
                        .nickname
                        .as_deref()
                        .is_some_and(|nickname| nickname.trim().eq_ignore_ascii_case(key))
                })
            })
    }

    /// Its grid, every button in a slot.
    #[must_use]
    pub fn grid(&self) -> Grid {
        let count = self.buttons.len();
        let columns = self.columns.filter(|columns| *columns > 0).map_or_else(
            || u16::try_from(count.max(1)).unwrap_or(u16::MAX),
            |columns| columns.min(MOST_COLUMNS),
        );
        let mut rows = self
            .rows
            .filter(|rows| *rows > 0)
            .unwrap_or(1)
            .min(MOST_ROWS);
        let width = usize::from(columns);
        while usize::from(rows) * width < count && rows < u16::MAX {
            rows += 1;
        }
        let mut slots = vec![None; usize::from(rows) * width];
        let mut unplaced = Vec::new();
        for (place, button) in self.buttons.iter().enumerate() {
            match button.slot.map(usize::from) {
                Some(slot) if slot < slots.len() && slots[slot].is_none() => {
                    slots[slot] = Some(place);
                }
                _ => unplaced.push(place),
            }
        }
        let mut free = (0..slots.len())
            .filter(|slot| slots[*slot].is_none())
            .collect::<Vec<_>>();
        free.reverse();
        for place in unplaced {
            if let Some(slot) = free.pop() {
                slots[slot] = Some(place);
            }
        }
        Grid {
            rows,
            columns,
            slots,
        }
    }

    /// The button in slot `from` moved to slot `to`, trading places with
    /// one there. Every button's slot is written as the grid has it, so
    /// none moves but these.
    pub fn move_button(&mut self, from: u16, to: u16) {
        let grid = self.grid();
        for (slot, place) in grid.slots.iter().enumerate() {
            if let Some(place) = place {
                self.buttons[*place].slot = u16::try_from(slot).ok();
            }
        }
        let at = |slot: u16| grid.slots.get(usize::from(slot)).copied().flatten();
        if usize::from(to) >= grid.slots.len() {
            return;
        }
        let (moving, there) = (at(from), at(to));
        if let Some(moving) = moving {
            self.buttons[moving].slot = Some(to);
            if let Some(there) = there {
                self.buttons[there].slot = Some(from);
            }
        }
    }
}

impl Button {
    /// How it looks in `world`, and what a press sends.
    #[must_use]
    pub fn look(&self, world: &World<'_>) -> Look {
        let state = self.states.iter().position(|state| state.when.holds(world));
        let matched = state.map(|place| &self.states[place]);
        let style = matched.map(|state| &state.style);
        let base = self.default_style.as_ref();
        let counted = matched
            .map(|state| &state.countdown)
            .filter(|countdown| !countdown.is_empty())
            .unwrap_or(&self.countdown)
            .left(world);
        let pick = |part: fn(&Style) -> Option<&String>| {
            style
                .and_then(part)
                .or_else(|| base.and_then(part))
                .cloned()
        };
        Look {
            label: pick(|style| style.label.as_ref()).unwrap_or_else(|| self.label.clone()),
            fg: pick(|style| style.fg.as_ref()),
            bg: pick(|style| style.bg.as_ref()),
            dim: style.map_or_else(|| base.is_some_and(|base| base.dim), |style| style.dim),
            countdown: counted.as_ref().map(|(seconds, _)| *seconds),
            countdown_colour: counted.and_then(|(_, colour)| colour),
            command: matched
                .and_then(|state| state.command.clone())
                .unwrap_or_else(|| self.command.clone()),
            state,
            icon: style
                .and_then(|style| style.icon.clone())
                .or_else(|| base.and_then(|base| base.icon.clone()))
                .or_else(|| self.icon.clone()),
            face: self.icon_mode,
        }
    }
}

impl Countdown {
    /// The seconds left in `world`; none when nothing is running.
    #[must_use]
    pub fn left(&self, world: &World<'_>) -> Option<u32> {
        let state = world.state;
        let left = match self {
            Self::Roundtime => state.roundtime_remaining()?,
            Self::Casttime => state.casttime_remaining()?,
            Self::Effect {
                category,
                name,
                name_match,
            } => {
                let now = state.game_time_now()?;
                state
                    .effects
                    .in_category(category.dialog())
                    .filter(|(_, effect)| name_match.matches(&effect.text, name))
                    .filter_map(|(id, _)| state.effects.remaining(id, now))
                    .max()?
            }
            Self::RoomSpell { spell } => {
                let ends = state.room_spell_here(spell)?.ends_at?;
                ends.saturating_sub(state.game_time_now()?)
            }
        };
        (left > 0).then_some(left)
    }
}

#[cfg(test)]
mod tests;
