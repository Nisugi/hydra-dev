//! Macros: the player's chains, each with the logic, a key, an alias word
//! and its states. A macro is the core a keybind, an alias word and a
//! hotbar button are three doors into: the key for the hands, the word for
//! the command line and Lich, the button for the eyes.
//!
//! **The file is `macros.toml`**, in the data folder for every character and
//! beside a character's layout for that one; a character's macro replaces
//! every character's macro of the same name, whole.
//!
//! ```toml
//! [[macros]]
//! name = "barrage"
//! commands = "stance off, rt, weapon barrage" # the chain language (hydra_session::steps)
//! key = "F5"                                 # a key that runs it, as the keybinds write one
//! set = 1                                    # in this macro set; none, every set
//! alias = "wb"                               # a word that runs it from the command line
//! when = { type = "vital", vital = "stamina", cmp = ">=", value = 60, unit = "absolute" }
//!                                            # runs only when this holds; else unavailable
//!
//! [[macros.states]]
//! when = { type = "vital", vital = "stamina", cmp = "<", value = 60, unit = "absolute" }
//! unavailable = true                         # a press runs nothing: a reserve kept back
//!
//! [[macros.states]]
//! when = { type = "indicator", id = "stunned" }
//! chain = "stance def"                       # runs this instead
//! ```
//!
//! **`when` is the macro's condition**: not holding, the macro is
//! unavailable and a press runs nothing. **Its states are more logic**, the
//! first that holds deciding: unavailable, or another chain.
//!
//! **A macro is a hotbar's button** (`crate::hotbar`): a bar's slot only
//! names it. Its `label` (its name unless given), `icon`, `icon_mode` and
//! `default_style` are how the button looks, and a state's `style` how it
//! looks while that state holds; unavailable, the button is dim.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::condition::{Condition, World};
use crate::hotbar::{Button, ButtonState, Countdowns, HotbarFile, Icon, IconMode, Look, Style};

/// The macros file's name.
pub const FILE: &str = "macros.toml";

/// The file.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct MacroFile {
    /// Every macro, in the file's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<MacroDef>,
}

/// One macro.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct MacroDef {
    /// Its name, one word: what a button, a key and `.macro` run it by.
    pub name: String,
    /// Its commands: the chain, as the file's `commands` (or `chain`).
    #[serde(rename = "commands", alias = "chain")]
    pub chain: String,
    /// A key that runs it, written as the keybinds file writes a key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The macro set its key is in, 0 to 9; none, every set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<u8>,
    /// A word that runs it from the command line, kept as an alias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// The condition it runs under; none, always. Not holding, the macro
    /// is unavailable: a button greys, and a press runs nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Condition>,
    /// Seconds that must pass after it ran before it runs again; none,
    /// as often as pressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_after: Option<f32>,
    /// Runs once in a room: pressed again there, it runs nothing until
    /// the character has moved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once_per_room: bool,
    /// What a hover says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// What it counts down, when a button shows it.
    #[serde(default, skip_serializing_if = "Countdowns::is_empty")]
    pub countdown: Countdowns,
    /// Its states, in order: the first whose condition holds decides.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<MacroState>,
    /// What a button shows; none, its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// A button's look while no state holds, and beneath a state's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_style: Option<Style>,
    /// A button's icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    /// A button's face: its label, its icon, or both.
    #[serde(default, skip_serializing_if = "IconMode::is_text")]
    pub icon_mode: IconMode,
    /// Anything a later Hydra keeps here, kept as it is.
    #[serde(flatten)]
    pub rest: BTreeMap<String, toml::Value>,
}

/// One state of a macro.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct MacroState {
    /// When it holds.
    pub when: Condition,
    /// A press runs nothing: a reserve kept back, a thing not to do now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unavailable: bool,
    /// Another chain run instead of the macro's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain: Option<String>,
    /// What it counts down instead, when a button shows it.
    #[serde(default, skip_serializing_if = "Countdowns::is_empty")]
    pub countdown: Countdowns,
    /// How a button looks while it holds; what it leaves unset comes from
    /// the macro's.
    #[serde(default, skip_serializing_if = "Style::is_plain")]
    pub style: Style,
}

impl MacroFile {
    /// Read from its text.
    ///
    /// # Errors
    ///
    /// Why the text is not a macros file.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|why| why.to_string())
    }

    /// As the file writes it.
    #[must_use]
    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Read from `path`; an empty file when there is none.
    ///
    /// # Errors
    ///
    /// The file is there and does not read.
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

    /// Everyone's with `character`'s over them: a macro of the same name
    /// replaced whole.
    #[must_use]
    pub fn merged(mut self, character: Self) -> Self {
        for made in character.macros {
            match self
                .macros
                .iter_mut()
                .find(|had| had.name.eq_ignore_ascii_case(&made.name))
            {
                Some(had) => *had = made,
                None => self.macros.push(made),
            }
        }
        self
    }

    /// The macro called `name`, without regard to case.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&MacroDef> {
        let name = name.trim();
        self.macros
            .iter()
            .find(|made| made.name.eq_ignore_ascii_case(name))
    }
}

/// When each macro last ran, and where: what `repeat_after` and
/// `once_per_room` are held against.
#[derive(Debug, Default)]
pub struct Runs {
    last: BTreeMap<String, (std::time::Instant, Option<String>)>,
}

impl Runs {
    /// Whether `made` may run at `now` in the room `room` (the game's id),
    /// held against when it last ran; why not, for the player.
    ///
    /// # Errors
    ///
    /// It ran too recently, or in this room already.
    pub fn allows(
        &self,
        made: &MacroDef,
        now: std::time::Instant,
        room: Option<&str>,
    ) -> Result<(), String> {
        let Some((at, there)) = self.last.get(&made.name.to_lowercase()) else {
            return Ok(());
        };
        if made.once_per_room && there.as_deref() == room && room.is_some() {
            return Err(format!(
                "{} has run in this room already: it runs once a room.",
                made.name
            ));
        }
        if let Some(after) = made.repeat_after {
            let since = now.saturating_duration_since(*at).as_secs_f32();
            if since < after {
                return Err(format!(
                    "{} ran {since:.0} s ago: it runs again after {after:.0} s.",
                    made.name
                ));
            }
        }
        Ok(())
    }

    /// `name` ran at `now` in `room`.
    pub fn note(&mut self, name: &str, now: std::time::Instant, room: Option<&str>) {
        self.last
            .insert(name.to_lowercase(), (now, room.map(str::to_owned)));
    }
}

/// How `button` looks in `world`: a button that names a macro, read from
/// `macros`, looks as the macro does; one naming a macro that is not there
/// shows the name, dim; one of its own, as it says.
#[must_use]
pub fn button_look(button: &Button, world: &World<'_>, macros: &MacroFile) -> Look {
    let Some(name) = macro_of(button) else {
        return button.look(world);
    };
    match macros.named(name) {
        Some(made) => made.look(world),
        None => Look {
            label: name.to_owned(),
            fg: None,
            bg: None,
            dim: true,
            countdown: None,
            countdown_colour: None,
            command: String::new(),
            state: None,
            icon: None,
            face: IconMode::default(),
        },
    }
}

/// The macro `button` runs, by name; none for a button of its own.
#[must_use]
pub fn macro_of(button: &Button) -> Option<&str> {
    button
        .macro_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

/// Every button of `bars` not yet a macro's made one: its look and what it
/// sends kept in a new macro of `macros`, which it then names. A button
/// that names one of `macros` gives that macro what it says of its look,
/// where the macro says nothing of it. Either way the button is left its
/// slot and its macro. How many macros were made.
pub fn adopt(bars: &mut HotbarFile, macros: &mut MacroFile) -> usize {
    let mut made = 0;
    for bar in &mut bars.bars {
        for button in &mut bar.buttons {
            if let Some(named) = macro_of(button).map(str::to_owned) {
                if let Some(had) = macros
                    .macros
                    .iter_mut()
                    .find(|had| had.name.eq_ignore_ascii_case(&named))
                {
                    give_look(had, button);
                }
            } else {
                let called = free_name(macros, &bar.name, button);
                let mut fresh = MacroDef {
                    name: called.clone(),
                    chain: std::mem::take(&mut button.command),
                    ..MacroDef::default()
                };
                give_look(&mut fresh, button);
                macros.macros.push(fresh);
                button.macro_name = Some(called);
                made += 1;
            }
            slim(button);
        }
    }
    made
}

/// Whether a button of `bars` is not yet only a place for a macro.
#[must_use]
pub fn unadopted(bars: &HotbarFile) -> bool {
    bars.bars
        .iter()
        .flat_map(|bar| &bar.buttons)
        .any(|button| macro_of(button).is_none() || *button != slimmed(button))
}

/// What `button` says of its look and its press given to `made`, where
/// `made` says nothing of it; its states after the macro's.
fn give_look(made: &mut MacroDef, button: &mut Button) {
    let label = std::mem::take(&mut button.label);
    if made.label.is_none() && !label.trim().is_empty() && label.trim() != made.name {
        made.label = Some(label);
    }
    if made.key.is_none() {
        made.key = button.hotkey.take();
    }
    if made.tooltip.is_none() {
        made.tooltip = button.tooltip.take();
    }
    if made.countdown.is_empty() {
        made.countdown = std::mem::take(&mut button.countdown);
    }
    if made.default_style.is_none() {
        made.default_style = button.default_style.take();
    }
    if made.icon.is_none() {
        made.icon = button.icon.take();
    }
    if made.icon_mode.is_text() {
        made.icon_mode = button.icon_mode;
    }
    made.states
        .extend(std::mem::take(&mut button.states).into_iter().map(
            |ButtonState {
                 when,
                 style,
                 countdown,
                 command,
             }| MacroState {
                when,
                unavailable: false,
                chain: command,
                countdown,
                style,
            },
        ));
}

/// `button` as only its macro's place on a bar: its slot, the macro, its
/// id the macro's name, and what else its file says.
fn slimmed(button: &Button) -> Button {
    let named = macro_of(button).unwrap_or_default().to_owned();
    Button {
        id: named.clone(),
        slot: button.slot,
        macro_name: Some(named),
        rest: button.rest.clone(),
        ..Button::default()
    }
}

/// `button` made [`slimmed`].
fn slim(button: &mut Button) {
    *button = slimmed(button);
}

/// The name the macro made of `button`, on the bar `bar`, takes: its label
/// as one word, else its id, else the bar's name and `button`; a name
/// `macros` has already gets a number after it.
fn free_name(macros: &MacroFile, bar: &str, button: &Button) -> String {
    let word = |text: &str| -> String { text.split_whitespace().collect::<Vec<_>>().join("-") };
    let base = [button.label.as_str(), button.id.as_str()]
        .into_iter()
        .map(word)
        .find(|word| !word.is_empty())
        .unwrap_or_else(|| format!("{}-button", word(bar)));
    let mut name = base.clone();
    let mut number = 1;
    while macros.named(&name).is_some() {
        number += 1;
        name = format!("{base}{number}");
    }
    name
}

impl MacroDef {
    /// The state that holds in `world`, if any: the first.
    #[must_use]
    pub fn state_in(&self, world: &World<'_>) -> Option<&MacroState> {
        self.states.iter().find(|state| state.when.holds(world))
    }

    /// The chain a press runs in `world`: the macro's, or what its state
    /// says instead.
    ///
    /// # Errors
    ///
    /// The state that holds makes it unavailable: why, for the player.
    pub fn chain_in(&self, world: &World<'_>) -> Result<&str, String> {
        if !self.available_in(world) {
            return Err(format!(
                "{} runs only when its condition holds, and it does not now.",
                self.name
            ));
        }
        match self.state_in(world) {
            Some(state) if state.unavailable => Err(format!("{} is not available now.", self.name)),
            Some(state) => Ok(state.chain.as_deref().unwrap_or(&self.chain)),
            None => Ok(&self.chain),
        }
    }

    /// How a button running it looks in `world`, and what a press sends:
    /// the state that holds styles it over its own look; unavailable, it is
    /// dim and sends nothing.
    #[must_use]
    pub fn look(&self, world: &World<'_>) -> Look {
        let state = self.states.iter().position(|state| state.when.holds(world));
        let style = state.map(|place| &self.states[place].style);
        let base = self.default_style.as_ref();
        let pick = |part: fn(&Style) -> Option<&String>| {
            style
                .and_then(part)
                .or_else(|| base.and_then(part))
                .cloned()
        };
        let chain = self.chain_in(world).ok().map(str::to_owned);
        let counted = self.countdown_in(world);
        Look {
            label: pick(|style| style.label.as_ref())
                .or_else(|| self.label.clone())
                .unwrap_or_else(|| self.name.clone()),
            fg: pick(|style| style.fg.as_ref()),
            bg: pick(|style| style.bg.as_ref()),
            dim: chain.is_none()
                || style.map_or_else(|| base.is_some_and(|base| base.dim), |style| style.dim),
            countdown: counted.as_ref().map(|(seconds, _)| *seconds),
            countdown_colour: counted.and_then(|(_, colour)| colour),
            command: chain.unwrap_or_default(),
            state,
            icon: style
                .and_then(|style| style.icon.clone())
                .or_else(|| base.and_then(|base| base.icon.clone()))
                .or_else(|| self.icon.clone()),
            face: self.icon_mode,
        }
    }

    /// Whether its condition holds in `world`: with none, it does.
    #[must_use]
    pub fn available_in(&self, world: &World<'_>) -> bool {
        self.when.as_ref().is_none_or(|when| when.holds(world))
    }

    /// What it counts down in `world`, with the colour: its state's, else
    /// its own.
    #[must_use]
    pub fn countdown_in(&self, world: &World<'_>) -> Option<(u32, Option<String>)> {
        self.state_in(world)
            .map(|state| &state.countdown)
            .filter(|countdown| !countdown.is_empty())
            .unwrap_or(&self.countdown)
            .left(world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE_TEXT: &str = r#"
[[macros]]
name = "barrage"
chain = "stance off, rt, weapon barrage"
key = "F5"
set = 1
alias = "wb"

[[macros.states]]
when = { type = "vital", vital = "stamina", cmp = "<", value = 60, unit = "absolute" }
unavailable = true

[[macros.states]]
when = { type = "indicator", id = "stunned" }
chain = "stance def"
"#;

    /// The file reads, a character's macro replaces everyone's of the name,
    /// and a name is found without regard to case.
    #[test]
    fn the_file_reads_and_a_characters_macro_replaces_everyones() {
        let every = MacroFile::parse(FILE_TEXT).expect("reads");
        let barrage = every.named("BARRAGE").expect("named");
        assert_eq!(barrage.key.as_deref(), Some("F5"));
        assert_eq!(barrage.set, Some(1));
        assert_eq!(barrage.states.len(), 2);
        let own = MacroFile::parse("[[macros]]\nname = \"Barrage\"\nchain = \"attack\"\n")
            .expect("reads");
        let merged = every.merged(own);
        assert_eq!(merged.macros.len(), 1);
        assert_eq!(
            merged.named("barrage").map(|m| m.chain.as_str()),
            Some("attack")
        );
        assert!(MacroFile::parse("[[macros]]\nname = 1\n").is_err());
        let written = merged.to_toml();
        assert!(written.contains("name = \"Barrage\""), "{written}");
        assert!(written.contains("commands = \"attack\""), "{written}");
    }

    /// A macro with a condition runs only while it holds; one without
    /// always runs.
    #[test]
    fn a_macros_condition_makes_it_unavailable() {
        use crate::condition::Flags;
        let file = MacroFile::parse(
            "[[macros]]\nname = \"look\"\ncommands = \"look\"\nwhen = { type = \"rt_active\" }\n",
        )
        .expect("reads");
        let (state, flags) = (hydra_model::GameState::default(), Flags::default());
        let world = World {
            state: &state,
            flags: &flags,
            statuses: &flags,
            unix: 0,
        };
        let look = file.named("look").expect("named");
        assert!(!look.available_in(&world), "no roundtime: it does not hold");
        assert!(look.chain_in(&world).is_err());
        let always = MacroDef {
            name: "x".to_owned(),
            chain: "look".to_owned(),
            ..MacroDef::default()
        };
        assert!(always.available_in(&world));
    }

    /// A button that names a macro is dim while the macro's condition does
    /// not hold, and as it is otherwise; one naming no macro is untouched.
    #[test]
    fn a_button_is_dim_while_its_macro_is_unavailable() {
        use crate::condition::Flags;
        let file = MacroFile::parse(
            "[[macros]]\nname = \"look\"\ncommands = \"look\"\nwhen = { type = \"rt_active\" }\n",
        )
        .expect("reads");
        let (state, flags) = (hydra_model::GameState::default(), Flags::default());
        let world = World {
            state: &state,
            flags: &flags,
            statuses: &flags,
            unix: 0,
        };
        let button = Button {
            id: "look".to_owned(),
            label: "Look".to_owned(),
            macro_name: Some("look".to_owned()),
            ..Button::default()
        };
        assert!(
            button_look(&button, &world, &file).dim,
            "no roundtime: unavailable"
        );
        let plain = Button {
            macro_name: None,
            command: "look".to_owned(),
            ..button.clone()
        };
        assert!(!button_look(&plain, &world, &file).dim);
    }

    /// A button that names a macro looks as the macro does: its label, else
    /// its name; its look; and a press sends its chain. Naming one that is
    /// not there, it shows the name, dim.
    #[test]
    fn a_button_looks_as_its_macro_does() {
        use crate::condition::Flags;
        let (state, flags) = (hydra_model::GameState::default(), Flags::default());
        let world = World {
            state: &state,
            flags: &flags,
            statuses: &flags,
            unix: 0,
        };
        let mut file = MacroFile::default();
        file.macros.push(MacroDef {
            name: "hide".to_owned(),
            chain: "hide".to_owned(),
            label: Some("Hide!".to_owned()),
            default_style: Some(Style {
                fg: Some("#80ff80".to_owned()),
                ..Style::default()
            }),
            ..MacroDef::default()
        });
        let button = Button {
            label: "ignored".to_owned(),
            macro_name: Some("HIDE".to_owned()),
            ..Button::default()
        };
        let look = button_look(&button, &world, &file);
        assert_eq!(look.label, "Hide!");
        assert_eq!(look.fg.as_deref(), Some("#80ff80"));
        assert_eq!(look.command, "hide");
        assert!(!look.dim);
        let gone = Button {
            macro_name: Some("sneak".to_owned()),
            ..Button::default()
        };
        let look = button_look(&gone, &world, &file);
        assert_eq!((look.label.as_str(), look.dim), ("sneak", true));
    }

    /// A bar's buttons of their own become macros, named for their labels,
    /// a number after a name already taken; a button naming a macro gives
    /// it the look it lacks; each is left only its slot and its macro.
    #[test]
    fn a_bars_buttons_are_adopted_as_macros() {
        let mut bars = HotbarFile::parse(
            r##"
[[bars]]
name = "combat"

[[bars.buttons]]
id = "b1"
slot = 3
label = "Hide"
command = "hide"
hotkey = "alt+h"
tooltip = "Hide"

[[bars.buttons.states]]
when = { type = "indicator", id = "hidden" }
style = { label = "Hidden", fg = "#80ff80" }

[[bars.buttons]]
id = "b2"
label = "Strike"
macro = "barrage"
icon_mode = "icon"
"##,
        )
        .expect("reads");
        let mut macros = MacroFile::parse(FILE_TEXT).expect("reads");
        macros.macros.push(MacroDef {
            name: "Hide".to_owned(),
            chain: "say taken".to_owned(),
            ..MacroDef::default()
        });
        assert!(unadopted(&bars));
        assert_eq!(adopt(&mut bars, &mut macros), 1);
        assert!(!unadopted(&bars));
        let made = macros.named("Hide2").expect("made, numbered");
        assert_eq!(made.chain, "hide");
        assert_eq!(made.key.as_deref(), Some("alt+h"));
        assert_eq!(
            made.label.as_deref(),
            Some("Hide"),
            "its label, not its name"
        );
        assert_eq!(made.states[0].style.label.as_deref(), Some("Hidden"));
        let hide = &bars.bars[0].buttons[0];
        assert_eq!(
            (hide.id.as_str(), hide.slot, hide.macro_name.as_deref()),
            ("Hide2", Some(3), Some("Hide2"))
        );
        assert!(hide.label.is_empty() && hide.states.is_empty());
        let barrage = macros.named("barrage").expect("had");
        assert_eq!(barrage.label.as_deref(), Some("Strike"));
        assert_eq!(barrage.icon_mode, IconMode::Icon);
        let text = bars.to_toml();
        assert!(!text.contains("label"), "{text}");
    }

    /// A macro that runs once a room runs nothing pressed again there, and
    /// runs in the next room; one with a wait between runs is held for it.
    #[test]
    fn a_macros_runs_are_throttled() {
        use std::time::{Duration, Instant};
        let once = MacroDef {
            name: "Pick".to_owned(),
            chain: "search".to_owned(),
            once_per_room: true,
            ..MacroDef::default()
        };
        let mut runs = Runs::default();
        let now = Instant::now();
        assert!(runs.allows(&once, now, Some("100")).is_ok());
        runs.note("pick", now, Some("100"));
        assert!(
            runs.allows(&once, now, Some("100")).is_err(),
            "the same room"
        );
        assert!(runs.allows(&once, now, Some("101")).is_ok(), "moved");
        let spaced = MacroDef {
            name: "shout".to_owned(),
            chain: "cman shout".to_owned(),
            repeat_after: Some(10.0),
            ..MacroDef::default()
        };
        runs.note("shout", now, None);
        assert!(
            runs.allows(&spaced, now + Duration::from_secs(3), None)
                .is_err()
        );
        assert!(
            runs.allows(&spaced, now + Duration::from_secs(10), None)
                .is_ok()
        );
    }
}
