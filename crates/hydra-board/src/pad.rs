//! A game controller's file (`controller.toml`): every character's in the
//! data folder, a character's own beside its layout over it. What each
//! button and wheel slice does, read here for the window's pad and for the
//! web page's touch wheel alike.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub mod file;
pub mod interact;
pub mod names;
pub mod rumble;
pub mod touch;
pub mod tuning;
pub mod wheel;

pub use file::{Bound, ControllerFile};
pub use names::BindKey;

/// Every character's controller file, in the data folder.
pub const FILE: &str = "controller.toml";

/// The controller file of the character `name` on `instance`, beside its
/// layout.
#[must_use]
pub fn character_path(layouts: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    crate::kept::file(layouts, instance, name).with_extension("controller.toml")
}

/// The binds in force for one character: every character's, its own taken
/// over them key by key, and the legend's entries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Binds {
    /// What each bind does, by its key as written: `l2+south`.
    pub by_key: std::collections::BTreeMap<String, Bound>,
    /// The legend's lines, as the file gives them.
    pub overlay: Vec<String>,
    /// How the controller feels.
    pub tuning: tuning::Tuning,
    /// The wheels, by name.
    pub wheels: wheel::Wheels,
    /// When and how the controller rumbles.
    pub rumble: rumble::Rumble,
}

impl Binds {
    /// `every` character's binds, with `own`'s over them; `own`'s legend,
    /// when it names one, in place of `every`'s.
    #[must_use]
    pub fn of(every: &ControllerFile, own: Option<&ControllerFile>) -> Self {
        let mut binds = every.binds.clone();
        let mut overlay = every.overlay.clone().unwrap_or_default();
        let mut tuning = every.tuning.clone().unwrap_or_default();
        let mut wheels = every.wheels.clone();
        let mut rumble = every.rumble.clone().unwrap_or_default();
        if let Some(own) = own {
            binds.extend(
                own.binds
                    .iter()
                    .map(|(key, bound)| (key.clone(), bound.clone())),
            );
            if let Some(own) = &own.overlay {
                overlay.clone_from(own);
            }
            if let Some(own) = &own.tuning {
                tuning = own.clone();
            }
            wheels.over(&own.wheels);
            if let Some(own) = &own.rumble {
                rumble = own.clone();
            }
        }
        Self {
            by_key: binds,
            overlay,
            tuning,
            wheels,
            rumble,
        }
    }

    /// The buttons bound to `controller_modifier`.
    #[must_use]
    pub fn modifiers(&self) -> BTreeSet<&str> {
        self.by_key
            .iter()
            .filter(|(_, bound)| **bound == Bound::Modifier)
            .map(|(key, _)| key.as_str())
            .collect()
    }

    /// What pressing `button` does with `held` held: the bind of `button`
    /// with exactly the held modifiers; none for a modifier itself, or no
    /// such bind.
    #[must_use]
    pub fn pressed(&self, button: &str, held: &BTreeSet<&str>) -> Option<&Bound> {
        let modifiers = self.modifiers();
        if modifiers.contains(button) {
            return None;
        }
        let mods = held
            .iter()
            .filter(|held| modifiers.contains(**held))
            .map(|held| (*held).to_owned());
        let key = BindKey::new(button, mods);
        self.by_key.get(&key.canonical())
    }

    /// The modifiers held, of `held`, in the order a key writes them.
    #[must_use]
    pub fn held_modifiers(&self, held: &BTreeSet<&str>) -> Vec<String> {
        let modifiers = self.modifiers();
        BindKey::new(
            "",
            held.iter()
                .filter(|held| modifiers.contains(**held))
                .map(|held| (*held).to_owned()),
        )
        .mods
    }

    /// The legend's lines, each with whether its modifiers are those held:
    /// `south - look`, `[l2] south - stand`. An entry naming no bind is
    /// left out.
    #[must_use]
    pub fn legend(&self, held: &BTreeSet<&str>) -> Vec<(String, bool)> {
        let held = self.held_modifiers(held);
        self.overlay
            .iter()
            .filter_map(|entry| {
                let key = BindKey::parse(entry)?;
                let bound = self.by_key.get(&key.canonical())?;
                let what = bound.said();
                let line = if key.mods.is_empty() {
                    format!("{} - {what}", key.button)
                } else {
                    format!("[{}] {} - {what}", key.mods.join("+"), key.button)
                };
                Some((line, key.mods == held))
            })
            .collect()
    }
}
