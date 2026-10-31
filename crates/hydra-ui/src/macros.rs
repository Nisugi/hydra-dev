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
//! first that holds deciding: unavailable, or another chain. How a state looks on a button
//! is the hotbar's business (`crate::hotbar`).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::condition::{Condition, World};
use crate::hotbar::{Button, Countdowns, Look};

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

/// How `button` looks in `world`, with the macro it names, if one, read
/// from `macros`: dim when the macro is unavailable now, and counting the
/// macro's countdown down when the button has none of its own.
#[must_use]
pub fn button_look(button: &Button, world: &World<'_>, macros: &MacroFile) -> Look {
    let mut look = button.look(world);
    let Some(made) = button
        .macro_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .and_then(|name| macros.named(name))
    else {
        return look;
    };
    if made.chain_in(world).is_err() {
        look.dim = true;
    }
    if look.countdown.is_none()
        && let Some((seconds, colour)) = made.countdown_in(world)
    {
        look.countdown = Some(seconds);
        look.countdown_colour = colour;
    }
    look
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
