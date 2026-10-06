//! A game controller: its buttons, alone or held together, do what a key
//! does -- commands sent, the command input filled, one of Hydra's
//! actions -- on the character whose play window has the keyboard.
//!
//! **What a button does is written in `controller.toml`**, in the data
//! folder for every character, and in `<game>_<name>.controller.toml`
//! beside a character's layout for that one, whose binds are taken over
//! every character's key by key (`file.rs`). With no file in the data folder
//! Hydra's own are used (`default.toml`).
//!
//! **A chord** is a button pressed while others are held: a button bound to
//! `controller_modifier` does nothing alone, and is held to make another
//! button's chord, `l2+south`. Only a chord bound to exactly the modifiers
//! held is done: holding `l2` and pressing `south` does `l2+south`, never
//! `south`.
//!
//! **The pad is read each frame** while one is connected, through gilrs
//! (`reader.rs`, built with the `gamepad` feature): the presses since the
//! last frame, and what is held now. A pad connected or gone is said in the
//! story of the window with the keyboard.
//!
//! **The legend**, `controller_overlay`, lists the binds the file names
//! beside the play window's right edge, a chord's drawn strong while its
//! modifiers are held (`legend.rs`).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub(crate) use file::{Bound, ControllerFile};
pub(crate) use names::BindKey;

mod file;
mod legend;
mod names;
#[cfg(feature = "gamepad")]
mod reader;

pub(crate) use legend::legend;

/// Every character's controller file, in the data folder.
pub(crate) const FILE: &str = "controller.toml";

/// The controller file of the character `name` on `instance`, beside its
/// layout.
pub(crate) fn character_path(layouts: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    crate::layout::character_file(layouts, instance, name).with_extension("controller.toml")
}

/// The binds in force for one character: every character's, its own taken
/// over them key by key, and the legend's entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Binds {
    binds: std::collections::BTreeMap<String, Bound>,
    overlay: Vec<String>,
}

impl Binds {
    /// `every` character's binds, with `own`'s over them; `own`'s legend,
    /// when it names one, in place of `every`'s.
    #[must_use]
    pub(crate) fn of(every: &ControllerFile, own: Option<&ControllerFile>) -> Self {
        let mut binds = every.binds.clone();
        let mut overlay = every.overlay.clone().unwrap_or_default();
        if let Some(own) = own {
            binds.extend(
                own.binds
                    .iter()
                    .map(|(key, bound)| (key.clone(), bound.clone())),
            );
            if let Some(own) = &own.overlay {
                overlay.clone_from(own);
            }
        }
        Self { binds, overlay }
    }

    /// The buttons bound to `controller_modifier`.
    #[must_use]
    pub(crate) fn modifiers(&self) -> BTreeSet<&str> {
        self.binds
            .iter()
            .filter(|(_, bound)| **bound == Bound::Modifier)
            .map(|(key, _)| key.as_str())
            .collect()
    }

    /// What pressing `button` does with `held` held: the bind of `button`
    /// with exactly the held modifiers; none for a modifier itself, or no
    /// such bind.
    #[must_use]
    pub(crate) fn pressed(&self, button: &str, held: &BTreeSet<&str>) -> Option<&Bound> {
        let modifiers = self.modifiers();
        if modifiers.contains(button) {
            return None;
        }
        let mods = held
            .iter()
            .filter(|held| modifiers.contains(**held))
            .map(|held| (*held).to_owned());
        let key = BindKey::new(button, mods);
        self.binds.get(&key.canonical())
    }

    /// The modifiers held, of `held`, in the order a key writes them.
    #[must_use]
    pub(crate) fn held_modifiers(&self, held: &BTreeSet<&str>) -> Vec<String> {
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
    pub(crate) fn legend(&self, held: &BTreeSet<&str>) -> Vec<(String, bool)> {
        let held = self.held_modifiers(held);
        self.overlay
            .iter()
            .filter_map(|entry| {
                let key = BindKey::parse(entry)?;
                let bound = self.binds.get(&key.canonical())?;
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

/// The macros `pressed` does on the play window `play` with `binds`: a
/// key's, as a key's would be, one on the command input left while
/// something else has the keyboard; the legend shown or put away in
/// `legend`. The wheel's, interact mode's and a menu's are done with the
/// sticks.
pub(crate) fn pressed(
    context: &egui::Context,
    binds: &Binds,
    pressed: &[Press],
    play: &crate::play::Play,
    legend: &mut bool,
) -> Vec<crate::keys::Macro> {
    let typing = play.typing(context);
    let mut made = Vec::new();
    for press in pressed {
        match binds.pressed(press.button, &press.held) {
            Some(Bound::Does(crate::keys::Macro::Act(action))) if action.on_input() && !typing => {}
            Some(Bound::Does(does)) => made.push(does.clone()),
            Some(Bound::Overlay) => *legend = !*legend,
            _ => {}
        }
    }
    made
}

/// A button pressed, and what was held as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Press {
    pub(crate) button: &'static str,
    pub(crate) held: BTreeSet<&'static str>,
}

/// The controller as the app keeps it: the pad read, the files read, and
/// whether the legend shows.
#[derive(Default)]
pub(crate) struct Pad {
    #[cfg(feature = "gamepad")]
    reader: Option<reader::Reader>,
    /// Every character's file, and what is wrong in it.
    every: ControllerFile,
    /// What [`Self::read`] said of it.
    pub(crate) said: Vec<String>,
    /// Each character's own file, by path, once read.
    own: HashMap<PathBuf, ControllerFile>,
    /// The legend shows.
    pub(crate) legend: bool,
    /// What is held now.
    held: BTreeSet<&'static str>,
}

impl Pad {
    /// Ready to read a pad, with every character's file read from `data`.
    pub(crate) fn new(data: &Path) -> Self {
        let mut pad = Self::default();
        #[cfg(feature = "gamepad")]
        match reader::Reader::new() {
            Ok(reader) => pad.reader = Some(reader),
            Err(why) => pad.said.push(format!("No controller can be read: {why}.")),
        }
        pad.read(data);
        pad
    }

    /// Read every character's file from `data` again, or Hydra's own when
    /// there is none; each character's is read again when next needed.
    pub(crate) fn read(&mut self, data: &Path) {
        let path = data.join(FILE);
        let (every, problems) = ControllerFile::load(&path).unwrap_or_else(ControllerFile::hydras);
        self.every = every;
        self.said.retain(|said| said.starts_with("No controller"));
        self.said.extend(problems);
        self.own.clear();
    }

    /// The binds in force for the character whose own file is `own`.
    pub(crate) fn binds(&mut self, own: &Path) -> Binds {
        if !self.own.contains_key(own) {
            let read = ControllerFile::load(own)
                .map(|(file, _)| file)
                .unwrap_or_default();
            self.own.insert(own.to_owned(), read);
        }
        Binds::of(&self.every, self.own.get(own))
    }

    /// What is held now.
    pub(crate) fn held(&self) -> &BTreeSet<&'static str> {
        &self.held
    }

    /// The pad read since the last frame: the buttons pressed, and what
    /// was said of pads connected or gone. Whether one is connected, for
    /// the next frame to be asked for.
    pub(crate) fn poll(&mut self) -> (Vec<Press>, Vec<String>, bool) {
        #[cfg(feature = "gamepad")]
        if let Some(reader) = &mut self.reader {
            let polled = reader.poll();
            self.held.clone_from(&polled.held);
            return (polled.pressed, polled.said, polled.connected);
        }
        (Vec::new(), Vec::new(), false)
    }
}

#[cfg(test)]
mod tests;
