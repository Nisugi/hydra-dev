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
//! **The sticks and menus** (`drive.rs`): one stick walks, eight ways, the
//! other scrolls the window in use or steps through interact mode
//! (`interact.rs`); while a menu is open the d-pad, South and East move in
//! it, choose and close. Which stick walks is `[controller_tuning]`'s
//! (`tuning.rs`).
//!
//! **The wheel** (`wheel.rs`, `wheeling.rs`): a ring of commands held open
//! with a button, aimed with a stick and fired; the portals wheel is the
//! room's ways out.
//!
//! **Rumble** (`rumble.rs`): on roundtime ending, being stunned, dying,
//! and a highlight that names a pattern.
//!
//! **The legend**, `controller_overlay`, lists the binds the file names
//! beside the play window's right edge, a chord's drawn strong while its
//! modifiers are held (`legend.rs`).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub(crate) use file::{Bound, ControllerFile};
pub(crate) use names::BindKey;

mod designer;
mod drive;
mod file;
mod interact;
mod legend;
mod names;
mod page;
#[cfg(feature = "gamepad")]
mod reader;
mod rumble;
mod stick;
pub(crate) mod touch;
mod tuning;
mod wheel;
mod wheel_page;
mod wheeling;
mod write;

pub(crate) use drive::{Window, focus_of};
pub(crate) use file::Menu;
pub(crate) use legend::legend;
pub(crate) use page::{ControllerPage, ControllerView, PAGE, PageAsked};
pub(crate) use wheel::Slice;
pub(crate) use write::ControllerChange;

/// Every character's controller file, in the data folder.
pub(crate) const FILE: &str = "controller.toml";

/// The controller file of the character `name` on `instance`, beside its
/// layout.
pub(crate) fn character_path(layouts: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    crate::layout::character_file(layouts, instance, name).with_extension("controller.toml")
}

/// The binds in force for one character: every character's, its own taken
/// over them key by key, and the legend's entries.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Binds {
    by_key: std::collections::BTreeMap<String, Bound>,
    overlay: Vec<String>,
    tuning: tuning::Tuning,
    wheels: wheel::Wheels,
    rumble: rumble::Rumble,
}

impl Binds {
    /// `every` character's binds, with `own`'s over them; `own`'s legend,
    /// when it names one, in place of `every`'s.
    #[must_use]
    pub(crate) fn of(every: &ControllerFile, own: Option<&ControllerFile>) -> Self {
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
    pub(crate) fn modifiers(&self) -> BTreeSet<&str> {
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
        self.by_key.get(&key.canonical())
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

/// A button pressed, and what was held as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Press {
    pub(crate) button: &'static str,
    pub(crate) held: BTreeSet<&'static str>,
}

/// The controller as the app keeps it: the pad read, the files read,
/// whether the legend shows, the sticks' directions held, and interact
/// mode.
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
    /// Each file's text as Hydra has it -- as read, with the player's
    /// changes made -- by path; `None` for no file.
    texts: HashMap<PathBuf, Option<String>>,
    /// The legend shows.
    pub(crate) legend: bool,
    /// What is held now.
    held: BTreeSet<&'static str>,
    /// A pad is connected.
    connected: bool,
    /// Every character's file was read from the data folder, not Hydra's
    /// own.
    every_from_file: bool,
    /// The presses read this frame, for the window with the keyboard.
    presses: Vec<Press>,
    /// The sticks this frame.
    sticks: Option<Sticks>,
    /// The walking stick's direction held.
    walking: stick::Stepper,
    /// The other stick's, in interact mode.
    aiming: stick::Stepper,
    /// The other stick, scrolling.
    aim: drive::Aim,
    /// Interact mode, on the window of this session.
    interact: Option<(u32, interact::Interact)>,
    /// The wheel (`wheeling.rs`).
    wheeling: wheeling::Wheeling,
    /// The time the frame is driven at; none, the clock's.
    now: Option<std::time::Instant>,
    /// The character last looked at for the moments the pad rumbles at.
    watch: rumble::Watch,
    /// When a highlight's rumble last played.
    highlighted: rumble::Highlighted,
}

/// Both sticks: left and right, each (x, y up).
pub(crate) type Sticks = ((f32, f32), (f32, f32));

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
        let text = std::fs::read_to_string(&path).ok();
        let loaded = ControllerFile::load(&path);
        self.every_from_file = loaded.is_some();
        self.texts.clear();
        self.texts.insert(path, text);
        let (every, problems) = loaded.unwrap_or_else(ControllerFile::hydras);
        self.every = every;
        self.said.retain(|said| said.starts_with("No controller"));
        self.said.extend(problems);
        self.own.clear();
    }

    /// The binds in force for the character whose own file is `own`.
    pub(crate) fn binds(&mut self, own: &Path) -> Binds {
        self.read_own(own);
        Binds::of(&self.every, self.own.get(own))
    }

    /// The character's own file at `own` read, off the window's thread
    /// (`crate::disk`), the first time it is asked for: until it has been,
    /// the character has none.
    fn read_own(&mut self, own: &Path) {
        if self.texts.contains_key(own) {
            return;
        }
        let key = format!("controller:{}", own.display());
        let read = crate::disk::Disk::hydras().kept(&key, own, None, |path| {
            Some(std::fs::read_to_string(path).ok())
        });
        if let Some((_, text)) = read {
            let file = text
                .as_deref()
                .map(|text| ControllerFile::read(text).0)
                .unwrap_or_default();
            self.own.insert(own.to_owned(), file);
            self.texts.insert(own.to_owned(), text);
        }
    }

    /// The pad rumbled for the moments since the character of `session`
    /// (in `state`) was last looked at, and for the first of `highlights`,
    /// by `binds`' patterns.
    pub(crate) fn rumble(
        &mut self,
        binds: &Binds,
        (session, state): (u32, Option<&hydra_model::GameState>),
        highlights: Vec<String>,
    ) {
        let now = self.now.unwrap_or_else(std::time::Instant::now);
        let moments = state.map_or_else(Vec::new, |state| self.watch.moments(session, state));
        let highlight = self.highlighted.take(highlights, now);
        if !binds.rumble.enabled {
            return;
        }
        let named = moments
            .into_iter()
            .map(|moment| match moment {
                rumble::Moment::Free => binds.rumble.roundtime_end.as_str(),
                rumble::Moment::Stunned => binds.rumble.stunned.as_str(),
                rumble::Moment::Died => binds.rumble.death.as_str(),
            })
            .chain(highlight.as_deref());
        for name in named {
            if let Some(pulses) = binds.rumble.pattern(name) {
                self.play(pulses, now);
            }
        }
    }

    /// `pulses` played on every pad that can rumble.
    #[cfg_attr(not(feature = "gamepad"), expect(clippy::unused_self))]
    pub(crate) fn play(&mut self, pulses: rumble::Buzz, now: std::time::Instant) {
        #[cfg(feature = "gamepad")]
        if let Some(reader) = &mut self.reader {
            reader.play(pulses, now);
        }
        #[cfg(not(feature = "gamepad"))]
        let _ = (pulses, now);
    }

    /// What is held now.
    pub(crate) fn held(&self) -> &BTreeSet<&'static str> {
        &self.held
    }

    /// The pad read since the last frame: the buttons pressed and the
    /// sticks kept for [`Self::drive`], and what was said of pads connected
    /// or gone. Whether one is connected, for the next frame to be asked
    /// for.
    #[cfg_attr(not(feature = "gamepad"), expect(clippy::unused_self))]
    pub(crate) fn poll(&mut self) -> (Vec<String>, bool) {
        #[cfg(feature = "gamepad")]
        if let Some(reader) = &mut self.reader {
            let polled = reader.poll();
            self.held.clone_from(&polled.held);
            self.presses = polled.pressed;
            self.sticks = polled.sticks;
            self.wheeling.triggers = polled.triggers;
            if !polled.said.is_empty() {
                // A pad come or gone: its sticks are not trusted to scroll
                // until seen in the middle.
                self.aim = drive::Aim::default();
            }
            self.connected = polled.connected;
            return (polled.said, polled.connected);
        }
        (Vec::new(), false)
    }

    /// Whether a pad is connected.
    pub(crate) fn connected(&self) -> bool {
        self.connected
    }

    /// The first pad's sticks, as last read.
    pub(crate) fn stick_values(&self) -> Option<Sticks> {
        self.sticks
    }

    /// The first button pressed this frame, taken from the play window:
    /// for the settings page waiting for one.
    pub(crate) fn take_press(&mut self) -> Option<&'static str> {
        let first = self.presses.first().map(|press| press.button);
        self.presses.clear();
        first
    }

    /// Every character's file as read, and whether it was read from a file
    /// rather than being Hydra's own.
    pub(crate) fn every_file(&self) -> (&ControllerFile, bool) {
        (&self.every, self.every_from_file)
    }

    /// The character's own file at `own`, as read.
    pub(crate) fn own_file(&mut self, own: &Path) -> &ControllerFile {
        self.read_own(own);
        self.own.entry(own.to_owned()).or_default()
    }

    /// Make `change` to the controller file of `own`'s character, or every
    /// character's for none, in `data`; the files read again. What was
    /// done, in words.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    pub(crate) fn change(
        &mut self,
        data: &Path,
        own: Option<&Path>,
        change: &ControllerChange,
    ) -> Result<String, String> {
        let every = data.join(FILE);
        let (path, seed) = match own {
            Some(own) => (own.to_owned(), ""),
            None => (every.clone(), file::HYDRAS),
        };
        let old = match self.texts.get(&path) {
            Some(Some(text)) => text.clone(),
            Some(None) => seed.to_owned(),
            None => return Err("Nothing was changed: the file is still being read.".to_owned()),
        };
        let (text, done) = write::changed(&old, change)?;
        let (read, _) = ControllerFile::read(&text);
        if path == every {
            self.every = read;
            self.every_from_file = true;
        } else {
            self.own.insert(path.clone(), read);
        }
        self.texts.insert(path.clone(), Some(text));
        // The same change made to the file with the next batch of saves.
        let change = change.clone();
        let dir = path.parent().unwrap_or(Path::new(".")).to_owned();
        crate::store::edit(
            &dir,
            &path,
            Box::new(move |now: &str| {
                let now = if now.is_empty() { seed } else { now };
                write::changed(now, &change).map(|(text, _)| text)
            }),
        );
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        Ok(format!("{done}, in {name}."))
    }
}

#[cfg(test)]
mod tests;
