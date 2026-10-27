//! `lookout.toml` in the data folder: the player's choices, for every game.
//!
//! ```toml
//! occasions = 5          # occasions before a line is learned
//! window = 2.0           # seconds in which Hydra's characters' copies are one occasion
//! stat_floor = 1500      # a resolution stat at or over this is always shown
//! forget_days = 30       # one still learning that has not come in this many days is dropped
//! quiet_secs = 60        # after a login, lines are learned and not shown
//! mark = false           # a line shown is marked in the story too
//! paused = false
//! off = ["Zoleta"]       # characters whose lines are not read
//! ignore = ['^Obvious (?:exits|paths): ']   # the whole list; none, the built-in one
//! always = ["‹saysquietly,\"Areyouthere?\""] # sentences always shown
//! ```

use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file, in the data folder.
pub const FILE: &str = "lookout.toml";

/// The lines left out unless the player's file gives its own list:
/// structure, channels, and what the game says to every buy and sell.
/// Ordered by how often they take a line, most first, so most lines left
/// out are left at the first look.
pub const IGNORE: [&str; 28] = [
    r"^Obvious (?:exits|paths): ",
    r"^\[[^\]]+\](?: \(\d+\))?$",
    r"\[LNet\]|\[Merchant\]|\[Realm\]|\[General\]|\[Help\]|\[OOC\]",
    r#"^\[.*?\]-[A-Za-z]+:|^\[server\]: ""#,
    r"^In the",
    r"just (?:arrived|went)",
    r"^Today is",
    r"^The .* takes",
    r"^Also here",
    r"^You (?:put|remove|retrieve|carefully|slip)",
    r"(?i)^You notice",
    r"^You (?:open|close)",
    r"^You analyze",
    r"^You might be able to",
    r"^You offer to sell",
    r"^.* takes your",
    r"^You ask ",
    r"^Try as you might",
    r"^You can tell that",
    r"^You get no sense",
    r"^You summon",
    r"^As you place",
    r"^You search through",
    r"^You want a locksmith to open",
    r"^This .* has the Liquid Extractor unlock",
    r"An iron portcullis is raised",
    r"^(?:Magic Items|Special|Armor|Weapons|Containers|Wands|Gems|Herbs|Food/Drink|Clothing|Misc) \[\d+\]: ",
    r"^\s*>\s*$",
];

/// The player's choices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Occasions a sentence or an object comes on before it is learned.
    pub occasions: u8,
    /// Seconds in which the same line, heard by more than one of Hydra's
    /// characters, is one occasion.
    pub window: f64,
    /// A resolution stat at or over this is always shown, marked.
    pub stat_floor: i64,
    /// A key still learning that has not come in this many days is
    /// dropped; 0, never.
    pub forget_days: u32,
    /// Seconds after a login in which lines are learned and not shown.
    pub quiet_secs: u32,
    /// A line shown is marked in the story as well.
    pub mark: bool,
    /// Nothing is read or shown.
    pub paused: bool,
    /// The characters whose lines are not read, by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
    /// The lines left out, as patterns: the whole list. None, [`IGNORE`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignore: Option<Vec<String>>,
    /// Sentences always shown, as their keys are written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub always: Vec<String>,
    /// The Lookout trigger has been added to the highlights once: one the
    /// player removed is not added again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub trigger_added: bool,
    /// The last day of the player logs each game's lookout was seeded
    /// from, `YYYY-MM-DD`: a seeding again starts after it.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub seeded: std::collections::BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            occasions: 5,
            window: 2.0,
            stat_floor: 1500,
            forget_days: 30,
            quiet_secs: 60,
            mark: false,
            paused: false,
            off: Vec::new(),
            ignore: None,
            always: Vec::new(),
            trigger_added: false,
            seeded: std::collections::BTreeMap::new(),
        }
    }
}

impl Settings {
    /// The choices `dir`'s file makes; the defaults when there is none.
    ///
    /// # Errors
    ///
    /// The file could not be read, or does not read as choices.
    pub fn read(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Write them to `dir`'s file.
    ///
    /// # Errors
    ///
    /// They could not be written.
    pub fn write(&self, dir: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::file::write(&dir.join(FILE), text.as_bytes())
    }

    /// The ignore list as it is used: the player's, or [`IGNORE`].
    #[must_use]
    pub fn ignore_list(&self) -> Vec<String> {
        self.ignore
            .clone()
            .unwrap_or_else(|| IGNORE.iter().map(|pattern| (*pattern).to_owned()).collect())
    }

    /// Whether `who`'s lines are not read: by name, or as `GAME:Name`.
    #[must_use]
    pub fn is_off(&self, who: &str) -> bool {
        let name = who.split_once(':').map_or(who, |(_, name)| name);
        self.off.iter().any(|off| {
            off.trim().eq_ignore_ascii_case(name) || off.trim().eq_ignore_ascii_case(who)
        })
    }

    /// `who` read, or not.
    pub fn set_reads(&mut self, who: &str, reads: bool) {
        let name = who.split_once(':').map_or(who, |(_, name)| name).to_owned();
        self.off
            .retain(|off| !off.trim().eq_ignore_ascii_case(&name));
        if !reads {
            self.off.push(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_file_is_the_defaults_and_a_file_reads_back() {
        let dir =
            std::env::temp_dir().join(format!("hydra-lookout-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Settings::read(&dir), Ok(Settings::default()));
        let mut settings = Settings {
            mark: true,
            ..Settings::default()
        };
        settings.set_reads("GS3:Zoleta", false);
        settings.write(&dir).unwrap();
        let read = Settings::read(&dir).unwrap();
        assert_eq!(read, settings);
        assert!(read.is_off("Zoleta"));
        assert!(read.is_off("GS3:zoleta"));
        assert!(!read.is_off("Nisugi"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_built_in_ignore_list_reads() {
        for pattern in IGNORE {
            assert!(
                regex::Regex::new(&hydra_model::pattern::ascii(pattern)).is_ok(),
                "{pattern}"
            );
        }
    }
}
