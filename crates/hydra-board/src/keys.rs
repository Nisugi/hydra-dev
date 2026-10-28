//! Keybinds: a key, and the macro it does on the character whose window
//! has the keyboard -- commands sent as if typed there, text put in the
//! command input, or one of Hydra's actions ([`crate::binding`]).
//!
//! **Hydra's defaults live in the code** (`defaults.rs`); the keybinds file
//! holds only what the player added or changed, a key written `""` unbinding
//! a default. A character's own keys file goes over it, and each holds ten
//! macro sets ([`mod@file`]).
//!
//! **A key is named by its winit code** -- `Numpad8`, `F13`, `KeyA`,
//! `ArrowUp` -- with `ctrl+`, `shift+`, `alt+` or `cmd+` before it. The
//! physical key, not the character it types, so a binding means the same key
//! on every keyboard layout, and a numpad key is never its digit. A key that
//! types -- a letter, a digit, a mark, with no Ctrl, Alt or Cmd -- never
//! fires a binding, or nobody could type it.
//!
//! **`NumLock` is nobody's.** On Windows and Linux it is the operating
//! system's switch for the numpad; on macOS, which has none, winit calls the
//! Clear key `NumLock`, and Clear is Hydra's switch there, the numpad typing
//! or sending its keys.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use crate::binding::{Action, Macro};
use file::Layer;
pub use file::{KeyFile, SETS, Whose};
use names::known;
pub use names::{CAPTURED, KNOWN, NUMPAD, types};
pub use write::{KeyChange, Place};

/// The keybinds file, in the data folder.
pub const FILE: &str = "keybinds.toml";

/// Ctrl, in [`Chord::held`].
pub const CTRL: u8 = 1;
/// Shift.
pub const SHIFT: u8 = 2;
/// Alt, Option on macOS.
pub const ALT: u8 = 4;
/// Cmd, on macOS. Nowhere else: a window sees the Command key only on
/// macOS, so a chord holding it is refused off macOS ([`Chord::refused`])
/// rather than written and never fired. It is not the Windows key elsewhere.
pub const CMD: u8 = 8;

/// A key of another front end's, made Hydra's (`wrayth.rs`, `vellum.rs`):
/// its set, its key and what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    /// The set, 0 to 9.
    pub set: u8,
    /// The key.
    pub chord: Chord,
    /// What it does.
    pub does: Macro,
}

/// A key with the modifiers held.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Chord {
    /// The key, as winit names its code.
    pub key: String,
    /// The modifiers held: [`CTRL`], [`SHIFT`], [`ALT`], [`CMD`].
    pub held: u8,
}

impl Chord {
    /// `key`, by its winit name, with the modifiers `held`: [`CTRL`],
    /// [`SHIFT`], [`ALT`], [`CMD`].
    #[must_use]
    pub fn new(key: &str, held: u8) -> Self {
        Self {
            key: key.to_owned(),
            held,
        }
    }

    /// A chord as written, `ctrl+shift+F1`: modifiers in any order and case,
    /// the key last, by its winit name or the fork's numpad name (`num_8`).
    ///
    /// # Errors
    ///
    /// What is wrong with it, in words for the player.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut chord = Self {
            key: String::new(),
            held: 0,
        };
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let Some((key, held)) = parts.split_last() else {
            return Err(format!("`{text}` names no key."));
        };
        for modifier in held {
            match modifier.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => chord.held |= CTRL,
                "shift" => chord.held |= SHIFT,
                "alt" | "option" => chord.held |= ALT,
                "cmd" | "command" | "super" | "win" => chord.held |= CMD,
                other => {
                    return Err(format!(
                        "`{other}` in `{text}` is not Ctrl, Shift, Alt or Cmd."
                    ));
                }
            }
        }
        chord.key = known(key).map_err(|why| format!("`{text}`: {why}"))?;
        Ok(chord)
    }

    /// The chord as the file and the Keys page write it: its modifiers in
    /// one order, then its key, `Ctrl+Shift+F1`. [`Chord::parse`] reads it
    /// back.
    #[must_use]
    pub fn written(&self) -> String {
        let mut written = String::new();
        for (bit, name) in [(CTRL, "Ctrl"), (SHIFT, "Shift"), (ALT, "Alt"), (CMD, "Cmd")] {
            if self.held & bit != 0 {
                written.push_str(name);
                written.push('+');
            }
        }
        written.push_str(&self.key);
        written
    }

    /// Why this chord cannot be bound, in words for the player: it types
    /// something rather than commanding -- a letter, a digit, a mark or the
    /// space, with no Ctrl, Alt or Cmd held -- or it is Enter alone, which
    /// sends what is typed (a key that cannot be bound should not look
    /// bindable); or it holds Cmd where there is none ([`CMD`]).
    #[must_use]
    pub fn refused(&self) -> Option<String> {
        let written = self.written();
        if self.held & CMD != 0 && !cfg!(target_os = "macos") {
            return Some(format!(
                "{written}: Cmd is macOS's Command key; Hydra does not see the Windows key."
            ));
        }
        if self.held & (CTRL | ALT | CMD) == 0 && types(&self.key) {
            return Some(format!(
                "{written} types: hold Ctrl, Alt or Cmd with it, or it could not be typed."
            ));
        }
        (self.held == 0 && self.key == "Enter")
            .then(|| "Enter sends what is typed: hold Ctrl, Shift, Alt or Cmd with it.".to_owned())
    }
}

/// A key as the Keys page lists it: what it does now, from whose file, and
/// what Hydra's default is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRow {
    /// The key, as the file writes it: `Ctrl+F1`, `Numpad8`.
    pub key: String,
    /// What it does now; `None` where a file unbinds it.
    pub does: Option<Macro>,
    /// What Hydra binds it to, if anything.
    pub default: Option<Macro>,
    /// Whose file binds or unbinds it; `None` for Hydra's default.
    pub from: Option<Whose>,
    /// What it would do without its file's line, if anything.
    pub beneath: Option<Macro>,
}

/// The keybinds: Hydra's defaults, and every character's file on top. A
/// character's own file goes over them in [`Keybinds::of`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keybinds {
    /// Hydra's own (`defaults.rs`), all in set 0.
    defaults: BTreeMap<Chord, Macro>,
    /// Every character's: the keybinds file.
    every: KeyFile,
}

impl Default for Keybinds {
    /// Hydra's defaults alone: no file.
    fn default() -> Self {
        Self {
            defaults: defaults::defaults(),
            every: KeyFile::default(),
        }
    }
}

impl Keybinds {
    /// Read `text`, every character's keybinds file, over Hydra's defaults.
    /// Every binding that is wrong is said, and the rest still bind.
    #[must_use]
    pub fn read(text: &str) -> (Self, Vec<String>) {
        let (every, problems) = KeyFile::read(text, Whose::Every);
        (
            Self {
                every,
                ..Self::default()
            },
            problems,
        )
    }

    /// Read the file at `path`; none there is no bindings and no problem.
    #[cfg(test)]
    pub(crate) fn load(path: &Path) -> (Self, Vec<String>) {
        let (every, problems) = KeyFile::load(path, Whose::Every);
        (
            Self {
                every,
                ..Self::default()
            },
            problems,
        )
    }

    /// The numpad sends its keys with `NumLock` on too: `numpad =
    /// "always"`. macOS has no `NumLock`, so this is how a Mac binds its
    /// numpad until the Clear key switches it (this module's docs).
    #[must_use]
    pub fn numpad_always(&self) -> bool {
        self.every.numpad_always
    }

    /// The keys in effect for the character whose own file is `mine`, or,
    /// with none, for no character.
    #[must_use]
    pub fn of<'a>(&'a self, mine: Option<&'a KeyFile>) -> Keys<'a> {
        Keys { binds: self, mine }
    }

    /// How many keys are bound for no character, defaults and all.
    #[must_use]
    #[expect(
        clippy::len_without_is_empty,
        reason = "a count said to the player; nothing asks whether it is empty"
    )]
    pub fn len(&self) -> usize {
        self.of(None).bound().count()
    }

    /// How many every character's file binds or unbinds, in every set.
    #[must_use]
    pub fn changed(&self) -> usize {
        self.every.len()
    }

    /// What `chord` does for no character, if it is bound.
    #[cfg(test)]
    pub(crate) fn does(&self, chord: &Chord) -> Option<&Macro> {
        self.of(None).does(chord)
    }

    /// What `chord` does in set 0 as the file `whose` has it now: its own
    /// line, binding or unbinding it, or else what is beneath it. A
    /// character's own file is `mine`.
    #[must_use]
    pub fn in_file<'a>(
        &'a self,
        whose: Whose,
        mine: Option<&'a KeyFile>,
        chord: &Chord,
    ) -> Option<&'a Macro> {
        let own = match whose {
            Whose::Character => mine.and_then(|mine| mine.sets[0].get(chord)),
            Whose::Every => self.every.sets[0].get(chord),
        };
        match own {
            Some(made) => made.as_ref(),
            None => self.beneath(whose, chord),
        }
    }

    /// What `chord` does in set 0 beneath a file's own line: under every
    /// character's, Hydra's default; under a character's, every
    /// character's, then Hydra's.
    #[must_use]
    pub fn beneath(&self, whose: Whose, chord: &Chord) -> Option<&Macro> {
        if whose == Whose::Character
            && let Some(made) = self.every.sets[0].get(chord)
        {
            return made.as_ref();
        }
        self.defaults.get(chord)
    }

    /// Every key set `set` binds or unbinds -- in `mine`, a character's own
    /// file, when the page is a character's, and in every character's --
    /// with what it does, whose file that came from, and Hydra's default:
    /// what the Keys page lists. Set 0's hold Hydra's defaults too.
    #[must_use]
    pub fn rows(&self, set: u8, mine: Option<&KeyFile>) -> Vec<KeyRow> {
        let set = usize::from(set.min(SETS - 1));
        let layers: Vec<(Whose, &Layer)> = mine
            .map(|mine| (Whose::Character, &mine.sets[set]))
            .into_iter()
            .chain(std::iter::once((Whose::Every, &self.every.sets[set])))
            .collect();
        let empty = BTreeMap::new();
        let defaults = if set == 0 { &self.defaults } else { &empty };
        let chords: BTreeSet<&Chord> = layers
            .iter()
            .flat_map(|(_, layer)| layer.keys())
            .chain(defaults.keys())
            .collect();
        chords
            .into_iter()
            .map(|chord| {
                // What the first layer after `from` binds it to, or Hydra.
                let after = |from: usize| {
                    layers[from..]
                        .iter()
                        .find_map(|(_, layer)| layer.get(chord).cloned())
                        .unwrap_or_else(|| defaults.get(chord).cloned())
                };
                let (does, from, beneath) = match layers
                    .iter()
                    .position(|(_, layer)| layer.contains_key(chord))
                {
                    Some(at) => (after(at), Some(layers[at].0), after(at + 1)),
                    None => (defaults.get(chord).cloned(), None, None),
                };
                KeyRow {
                    key: chord.written(),
                    does,
                    default: defaults.get(chord).cloned(),
                    from,
                    beneath,
                }
            })
            .collect()
    }
}

/// The keys in effect for one character, or for none: a press looks in the
/// chosen set, the character's own file and then every character's; then
/// in set 0 the same way; then at Hydra's defaults. The first that binds or
/// unbinds the key has it.
#[derive(Clone, Copy, Debug)]
pub struct Keys<'a> {
    binds: &'a Keybinds,
    mine: Option<&'a KeyFile>,
}

impl<'a> Keys<'a> {
    /// The files' sets a press looks in, in order, before Hydra's defaults.
    fn layers(self) -> impl Iterator<Item = &'a Layer> {
        let chosen = self.mine.map_or(0, |mine| mine.chosen.min(SETS - 1));
        let sets = if chosen == 0 {
            vec![0]
        } else {
            vec![chosen, 0]
        };
        sets.into_iter().flat_map(move |set| {
            let set = usize::from(set);
            self.mine
                .map(|mine| &mine.sets[set])
                .into_iter()
                .chain(std::iter::once(&self.binds.every.sets[set]))
        })
    }

    /// What `chord` does, if it is bound.
    #[must_use]
    pub fn does(self, chord: &Chord) -> Option<&'a Macro> {
        for layer in self.layers() {
            if let Some(made) = layer.get(chord) {
                return made.as_ref();
            }
        }
        self.binds.defaults.get(chord)
    }

    /// Each key bound, and what it does.
    pub fn bound(self) -> impl Iterator<Item = (&'a Chord, &'a Macro)> {
        let chords: BTreeSet<&'a Chord> = self
            .layers()
            .flat_map(BTreeMap::keys)
            .chain(self.binds.defaults.keys())
            .collect();
        chords
            .into_iter()
            .filter_map(move |chord| self.does(chord).map(|made| (chord, made)))
    }

    /// The fork's names for the numpad keys that are bound, whatever the
    /// modifiers ([`NUMPAD`]): what it is told to catch, so an unbound
    /// numpad key still types.
    #[must_use]
    pub fn numpad_caught(self) -> HashSet<String> {
        self.bound()
            .filter_map(|(chord, _)| NUMPAD.iter().find(|(winit, _)| *winit == chord.key))
            .map(|(_, fork)| (*fork).to_owned())
            .collect()
    }
}

/// Whether a held key's repeats do `made` again. A send does, as holding a
/// direction keeps walking; so does an action that steps -- scrolling, the
/// history, the next window, tab, line found or target -- as a held arrow
/// keeps moving. A switch does not, so a held one ends where one press
/// leaves it: a macro set, the Find bar, a drawer, Lock, Arrange, a
/// character's window. Nor does a fill, which would only write the same
/// words over.
#[must_use]
pub fn repeats(made: &Macro) -> bool {
    match made {
        Macro::Send(_) => true,
        Macro::Fill(_) | Macro::Hotbar { .. } | Macro::Run(_) => false,
        Macro::Act(action) => !matches!(
            action,
            Action::Set(_)
                | Action::Find
                | Action::DrawerTop
                | Action::DrawerBottom
                | Action::DrawerLeft
                | Action::DrawerRight
                | Action::Lock
                | Action::Arrange
                | Action::Character(_)
                | Action::TargetNext
                | Action::TargetPrevious
                | Action::TargetClear
        ),
    }
}

/// The keybinds file for `data`, the data folder.
#[must_use]
pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

/// A character's own keys file, in `layouts` beside its layout, by its
/// game and its name.
#[must_use]
pub fn character_path(layouts: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    crate::kept::file(layouts, instance, name).with_extension("keys.toml")
}

mod defaults;
pub mod file;
mod names;
#[cfg(test)]
mod tests;
pub mod vellum;
pub mod wizard;
pub mod wrayth;
pub mod write;
