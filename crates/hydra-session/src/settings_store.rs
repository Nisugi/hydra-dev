//! A character's settings: **one file, a section per system**.
//!
//! ```text
//! <data>/<instance>_<character>.settings.json
//! ```
//!
//! Blueprint: Cena's `cena-session/src/settings_store.rs`, whole. The author,
//! 2026-09-21: *"We now need a file to save settings/preferences. They should
//! probably go next to each other"*, and *"Can all these settings/preferences
//! from different systems share a file?"*
//!
//! # Not the snapshot
//!
//! The snapshot ([`crate::character_store`]) is **what the game said**,
//! rewritten whole and refused when the parser changes. This is **what the
//! player chose**, which the game never teaches again: a file that cannot be
//! trusted is never written over, and a schema change migrates.
//!
//! # Sections are kept as JSON until someone asks for one
//!
//! Each system reads and writes its own section by name, and every other
//! section rides along untouched. A typed struct of every section would drop,
//! on its next save, a section written by a system this build has not heard
//! of.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The version this build writes. Bump it **with a migration**.
pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

/// One character's settings, for every system that has any.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsFile {
    /// The envelope version it was written with.
    pub schema_version: u32,
    /// The game instance the character is on; checked on load, ignoring case.
    pub instance: String,
    /// The character's name; checked on load, ignoring case.
    pub character: String,
    /// By system name, in a stable order, so a diff shows what changed.
    #[serde(default)]
    pub sections: BTreeMap<String, serde_json::Value>,
}

impl SettingsFile {
    /// An empty file for this character: nothing chosen, every default.
    #[must_use]
    pub fn new(instance: &str, character: &str) -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            instance: instance.to_owned(),
            character: character.to_owned(),
            sections: BTreeMap::new(),
        }
    }

    /// One system's settings, or its defaults if it has none here.
    ///
    /// # Errors
    ///
    /// The section is there and is not the shape `T` reads: **not answered
    /// with the default**, since a player who mistyped a setting should be
    /// told.
    pub fn section<T: DeserializeOwned + Default>(
        &self,
        name: &str,
    ) -> Result<T, serde_json::Error> {
        self.sections
            .get(name)
            .map_or_else(|| Ok(T::default()), T::deserialize)
    }

    /// Replace one system's settings, leaving every other section as it was.
    ///
    /// # Errors
    ///
    /// `T` cannot be written as JSON.
    pub fn set_section<T: Serialize>(
        &mut self,
        name: &str,
        value: &T,
    ) -> Result<(), serde_json::Error> {
        self.sections
            .insert(name.to_owned(), serde_json::to_value(value)?);
        Ok(())
    }
}

/// Where a character's settings live; `None` when either half has nothing a
/// filename can carry.
#[must_use]
pub fn settings_path(dir: &Path, instance: &str, character: &str) -> Option<PathBuf> {
    crate::store::character_path(dir, instance, character, ".settings.json")
}

/// Why a settings file cannot be used. **A missing file is not here**: a
/// character who has changed nothing has an empty one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsLoadError {
    /// Written by a newer build: refused, and not to be written over.
    Newer {
        /// The file's version.
        found: u32,
    },
    /// The file names another character.
    WrongCharacter {
        /// Who it names, `instance/character`.
        found: String,
    },
    /// Unreadable, or not settings: not to be written over either, since a
    /// person can mend a file and cannot mend settings replaced with none.
    Unreadable(String),
}

impl std::fmt::Display for SettingsLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Newer { found } => write!(
                f,
                "its schema is {found}, and this build reads up to {SETTINGS_SCHEMA_VERSION}"
            ),
            Self::WrongCharacter { found } => write!(f, "it describes {found}"),
            Self::Unreadable(why) => write!(f, "it does not read: {why}"),
        }
    }
}

impl std::error::Error for SettingsLoadError {}

/// A character's settings; an empty file when there is none yet.
///
/// # Errors
///
/// [`SettingsLoadError`] when a file is there and cannot be trusted. **The
/// caller must then not save.**
pub fn load(
    dir: &Path,
    instance: &str,
    character: &str,
) -> Result<SettingsFile, SettingsLoadError> {
    let path = settings_path(dir, instance, character)
        .ok_or_else(|| SettingsLoadError::Unreadable("no usable filename".to_owned()))?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(SettingsFile::new(instance, character));
        }
        Err(err) => return Err(SettingsLoadError::Unreadable(err.to_string())),
    };
    let file: SettingsFile = serde_json::from_str(&text)
        .map_err(|err| SettingsLoadError::Unreadable(err.to_string()))?;
    if file.schema_version > SETTINGS_SCHEMA_VERSION {
        return Err(SettingsLoadError::Newer {
            found: file.schema_version,
        });
    }
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if !same(&file.instance, instance) || !same(&file.character, character) {
        return Err(SettingsLoadError::WrongCharacter {
            found: format!("{}/{}", file.instance, file.character),
        });
    }
    Ok(file)
}

/// Write a character's settings, atomically.
///
/// # Errors
///
/// It has no usable filename, or it cannot be written.
pub fn save(dir: &Path, file: &SettingsFile) -> io::Result<PathBuf> {
    let path = settings_path(dir, &file.instance, &file.character).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "character or instance has no usable filename",
        )
    })?;
    crate::store::save_json(dir, &path, file)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Mine {
        on: Option<bool>,
    }

    /// Nothing written is every default; a section written keeps every
    /// other, even one this build does not know.
    #[test]
    fn a_section_is_kept_and_the_rest_ride_along() {
        let dir = scratch("sections");
        let mut file = load(&dir, "Prime", "Ashryn").expect("empty");
        assert_eq!(
            file.section::<Mine>("mine").expect("default"),
            Mine::default()
        );
        file.sections
            .insert("unheard".to_owned(), serde_json::json!({"x": 1}));
        file.set_section("mine", &Mine { on: Some(true) })
            .expect("set");
        save(&dir, &file).expect("saved");
        let read = load(&dir, "prime", "ASHRYN").expect("read");
        assert_eq!(
            read.section::<Mine>("mine").expect("read"),
            Mine { on: Some(true) }
        );
        assert_eq!(
            read.sections.get("unheard"),
            Some(&serde_json::json!({"x": 1}))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cannot_be_trusted_is_refused() {
        let dir = scratch("refused");
        let path = settings_path(&dir, "Prime", "Ashryn").expect("path");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(&path, "{").expect("written");
        assert!(matches!(
            load(&dir, "Prime", "Ashryn"),
            Err(SettingsLoadError::Unreadable(_))
        ));
        let mut newer = SettingsFile::new("Prime", "Ashryn");
        newer.schema_version = SETTINGS_SCHEMA_VERSION + 1;
        save(&dir, &newer).expect("saved");
        assert!(matches!(
            load(&dir, "Prime", "Ashryn"),
            Err(SettingsLoadError::Newer { .. })
        ));
        let mut file = load(&dir, "Prime", "Bob").expect("empty");
        file.character = "Bob".to_owned();
        let text = serde_json::to_string(&file).expect("json");
        std::fs::write(&path, text).expect("written");
        assert!(matches!(
            load(&dir, "Prime", "Ashryn"),
            Err(SettingsLoadError::WrongCharacter { .. })
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
