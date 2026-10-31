//! A character's hotbars: every character's `hotbars.toml` in the data
//! folder, with the character's own beside its layout over it
//! (`hydra_ui::hotbar`). Read off the window's thread (`crate::disk`),
//! again within a second of either changing.
//!
//! **A button moved** on its widget is written to the file its bar came
//! from, the character's own when it has that bar: each of the bar's
//! buttons given the slot it now has, the file's own text kept --
//! comments, order, what Hydra does not read.
//!
//! **A button's hotkey** presses it in its character's window, as a click
//! would: Vellum's way of writing one (`alt+h`, `f5`) or the keybinds
//! file's (`Alt+KeyH`). A key a keybind holds is the keybind's, and the
//! button says so; of two buttons on one key, the first in the bars' order
//! has it.
//!
//! **`.hotbar <bar> <button>`** presses a button by its id, macro or nickname,
//! whatever slot it is in: what it sends is what a click would, the
//! command its state now chooses.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(test)]
use hydra_ui::condition::World;
use hydra_ui::hotbar::{Bar, FILE, HotbarFile, SHEETS};
use toml_edit::{DocumentMut, Item, Value};

use crate::keys::{Chord, ChordOf, Macro};

pub(crate) use hydra_board::hotbars::{character_path, named, press};

/// The icons folder's name in the data folder.
pub(crate) const ICONS: &str = "icons";

/// What the disk keeps a hotbars file, or the icons folder's sheets, under.
fn key(path: &Path) -> String {
    format!("hotbars:{}", path.display())
}

/// One character's hotbars, as its files have them.
#[derive(Debug, Default)]
pub(crate) struct Hotbars {
    /// Every character's file, and the character's own; none, and nothing
    /// is read.
    paths: Option<(PathBuf, PathBuf)>,
    /// The bars, the character's over every character's.
    pub(crate) file: HotbarFile,
    /// The character's own bars alone: which file a bar is written to.
    own: HotbarFile,
    /// Why a file does not read, when one does not.
    problem: Option<String>,
    /// The icons folder's sheets (`hydra_ui::hotbar::Sheets`).
    pub(crate) sheets: hydra_ui::hotbar::Sheets,
    /// Each file's text as Hydra has it -- as last read, with the player's
    /// changes made -- by [`Text`]; none before the first read.
    texts: [Option<Arc<Result<String, String>>>; 5],
    /// The disk's reads last taken, by their generations.
    seen: [Option<u64>; 5],
    /// Everyone's macros file and the character's own.
    macro_paths: Option<(PathBuf, PathBuf)>,
    /// The macros, everyone's with the character's own over them.
    pub(crate) macros: hydra_ui::macros::MacroFile,
    /// The character's own macros alone, as its file has them.
    pub(crate) macros_own: hydra_ui::macros::MacroFile,
    /// When each macro last ran, and where.
    pub(crate) runs: hydra_ui::macros::Runs,
    /// Each button's hotkey, in the bars' order.
    hotkeys: Vec<Hotkey>,
    /// The buttons' keys a keybind holds, which are the keybind's.
    taken: BTreeSet<Chord>,
}

/// Which file's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Text {
    /// Every character's hotbars.
    Every = 0,
    /// The character's own.
    Own = 1,
    /// The icons folder's sheets.
    Sheets = 2,
    /// Every character's macros.
    MacrosEvery = 3,
    /// The character's own macros.
    MacrosOwn = 4,
}

/// The files read, in order.
const TEXTS: [Text; 5] = [
    Text::Every,
    Text::Own,
    Text::Sheets,
    Text::MacrosEvery,
    Text::MacrosOwn,
];

/// A button's hotkey: the button, the key as written, and the key or why it
/// is none.
#[derive(Clone, Debug)]
struct Hotkey {
    target: Pressed,
    written: String,
    chord: Result<Chord, String>,
}

/// What a hotkey presses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    /// A bar's button, by the bar's name and the button's id.
    Button {
        /// The bar.
        bar: String,
        /// The button.
        id: String,
    },
    /// A macro, by its name.
    Macro(String),
}

impl Hotbars {
    /// The character `name` on `instance`'s hotbars, its layouts kept in
    /// `layouts`, inside the data folder: read off the window's thread, so
    /// there are none until they have been.
    pub(crate) fn load(layouts: &Path, instance: Option<&str>, name: &str) -> Self {
        let every = layouts.parent().unwrap_or(layouts).join(FILE);
        let own = character_path(layouts, instance, name);
        let macros_every = layouts
            .parent()
            .unwrap_or(layouts)
            .join(hydra_ui::macros::FILE);
        let macros_own = hydra_board::macros::character_path(layouts, instance, name);
        let mut hotbars = Self {
            paths: Some((every, own)),
            macro_paths: Some((macros_every, macros_own)),
            ..Self::default()
        };
        // A window opening reads them afresh, not as another left them.
        hotbars.reload();
        hotbars
    }

    /// Each file's path, by [`Text`].
    fn path(&self, text: Text) -> Option<PathBuf> {
        let (every, own) = self.paths.as_ref()?;
        Some(match text {
            Text::Every => every.clone(),
            Text::Own => own.clone(),
            Text::Sheets => self.icons_dir().join(SHEETS),
            Text::MacrosEvery => self.macro_paths.as_ref()?.0.clone(),
            Text::MacrosOwn => self.macro_paths.as_ref()?.1.clone(),
        })
    }

    /// The files as last read off the window's thread (`crate::disk`),
    /// taken when any of them changed since, unless a change of the
    /// player's own waits to be written to it; `repaint` drawn again when a
    /// read is made.
    pub(crate) fn fresh(&mut self, repaint: Option<&egui::Context>) {
        let disk = crate::disk::Disk::hydras();
        let repaint = repaint.map(crate::repaint);
        let mut changed = false;
        for text in TEXTS {
            let Some(path) = self.path(text) else {
                return;
            };
            // Shared, not copied: three files' texts would otherwise be
            // copied out for every open window every frame.
            let read = disk.kept(&key(&path), &path, repaint.as_ref(), |path| {
                Some(Arc::new(read_or_empty(path)))
            });
            let Some((generation, read)) = read else {
                continue;
            };
            let at = text as usize;
            if self.seen[at] != Some(generation) && !crate::store::pending(&path) {
                self.seen[at] = Some(generation);
                self.texts[at] = Some(read);
                changed = true;
            }
        }
        if changed && self.texts.iter().all(Option::is_some) {
            self.parse();
        }
    }

    /// The icons folder: `icons` in the data folder.
    pub(crate) fn icons_dir(&self) -> PathBuf {
        self.paths
            .as_ref()
            .and_then(|(every, _)| every.parent())
            .map_or_else(|| PathBuf::from(ICONS), |data| data.join(ICONS))
    }

    /// The bars and the sheets, as the texts have them.
    fn parse(&mut self) {
        let named = |text: Text| {
            self.path(text)
                .and_then(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .unwrap_or_default()
        };
        let text = |at: Text| match self.texts[at as usize].as_deref() {
            Some(Ok(text)) => Ok(text.as_str()),
            Some(Err(why)) => Err(why.clone()),
            None => Ok(""),
        };
        let bars = |at: Text| {
            text(at).and_then(|text| {
                HotbarFile::parse(text).map_err(|why| format!("{}: {why}", named(at)))
            })
        };
        let (every, own) = (bars(Text::Every), bars(Text::Own));
        let sheets = text(Text::Sheets).and_then(|text| {
            hydra_ui::hotbar::Sheets::parse(text).map_err(|why| format!("{SHEETS}: {why}"))
        });
        let macros = |at: Text| {
            text(at).and_then(|text| {
                hydra_ui::macros::MacroFile::parse(text)
                    .map_err(|why| format!("{}: {why}", named(at)))
            })
        };
        let (macros_every, macros_own) = (macros(Text::MacrosEvery), macros(Text::MacrosOwn));
        self.problem = [
            every.as_ref().err(),
            own.as_ref().err(),
            sheets.as_ref().err(),
            macros_every.as_ref().err(),
            macros_own.as_ref().err(),
        ]
        .into_iter()
        .flatten()
        .cloned()
        .reduce(|one, other| format!("{one}; {other}"));
        self.sheets = sheets.unwrap_or_default();
        self.own = own.unwrap_or_default();
        self.file = every.unwrap_or_default().merged(self.own.clone());
        self.macros_own = macros_own.unwrap_or_default();
        self.macros = macros_every
            .unwrap_or_default()
            .merged(self.macros_own.clone());
        let buttons = self.file.bars.iter().flat_map(|bar| {
            bar.buttons.iter().filter_map(|button| {
                let written = button.hotkey.as_deref()?.trim();
                (!written.is_empty()).then(|| Hotkey {
                    target: Pressed::Button {
                        bar: bar.name.clone(),
                        id: button.id.clone(),
                    },
                    written: written.to_owned(),
                    chord: hotkey(written),
                })
            })
        });
        // A macro's key is its own: in every set, or the set it names
        // (`set`), which the window keeps apart (`keys`).
        let macros = self.macros.macros.iter().filter_map(|made| {
            let written = made.key.as_deref()?.trim();
            (!written.is_empty()).then(|| Hotkey {
                target: Pressed::Macro(made.name.clone()),
                written: written.to_owned(),
                chord: hotkey(written),
            })
        });
        self.hotkeys = buttons.chain(macros).collect();
    }

    /// Why a file does not read, or a change to one was not written, when
    /// that is so.
    pub(crate) fn problem(&self) -> Option<String> {
        let unwritten = TEXTS
            .into_iter()
            .filter_map(|text| self.path(text))
            .filter_map(|path| crate::store::failed(&path))
            .map(|why| format!("not saved: {why}"));
        self.problem
            .clone()
            .into_iter()
            .chain(unwritten)
            .reduce(|one, other| format!("{one}; {other}"))
    }

    /// `edit` made to a file's text at once, and to the file with the next
    /// batch of saves (`crate::store`).
    ///
    /// # Errors
    ///
    /// Nothing is kept here, the file does not read, or the edit cannot be
    /// made to it.
    fn change(
        &mut self,
        text: Text,
        edit: impl Fn(&str) -> Result<String, String> + Clone + Send + 'static,
    ) -> Result<(), String> {
        let path = self.path(text).ok_or("Nothing is saved here.")?;
        let now = match self.texts[text as usize].as_deref() {
            Some(Ok(now)) => now.clone(),
            Some(Err(why)) => return Err(why.clone()),
            None => return Err("the hotbars are not read yet".to_owned()),
        };
        let changed = edit(&now)?;
        self.texts[text as usize] = Some(Arc::new(Ok(changed)));
        self.parse();
        let dir = path.parent().unwrap_or(Path::new(".")).to_owned();
        crate::store::edit(&dir, &path, Box::new(move |now: &str| edit(now)));
        Ok(())
    }

    /// Which of the buttons' keys a keybind holds: `held`.
    pub(crate) fn keybinds_hold(&mut self, held: impl Fn(&Chord) -> bool) {
        self.taken = self
            .hotkeys
            .iter()
            .filter_map(|hotkey| hotkey.chord.as_ref().ok())
            .filter(|chord| held(chord))
            .cloned()
            .collect();
    }

    /// The button `chord` presses, by its bar and id: the first with that
    /// key, when no keybind holds it.
    pub(crate) fn pressed_by(&self, chord: &Chord) -> Option<&Pressed> {
        if self.taken.contains(chord) {
            return None;
        }
        self.hotkeys
            .iter()
            .find(|hotkey| hotkey.chord.as_ref() == Ok(chord))
            .map(|hotkey| &hotkey.target)
    }

    /// The bar `bar`'s button `id`'s hotkey, as the keybinds file writes a
    /// key; or why it presses nothing. None when it has none.
    pub(crate) fn hotkey_of(&self, bar: &str, id: &str) -> Option<Result<String, String>> {
        let target = Pressed::Button {
            bar: bar.to_owned(),
            id: id.to_owned(),
        };
        let hotkey = self.hotkeys.iter().find(|hotkey| hotkey.target == target)?;
        let written = &hotkey.written;
        Some(match &hotkey.chord {
            Err(why) => Err(format!("its key {written} presses nothing: {why}")),
            Ok(chord) if self.taken.contains(chord) => Err(format!(
                "its key {} presses nothing: a keybind holds it, and wins",
                chord.written()
            )),
            Ok(chord) => match self.pressed_by(chord) {
                Some(Pressed::Button {
                    bar: first_bar,
                    id: first,
                }) if (first_bar.as_str(), first.as_str()) != (bar, id) => Err(format!(
                    "its key {} presses nothing: {first_bar}'s {first} has it first",
                    chord.written()
                )),
                Some(Pressed::Macro(first)) => Err(format!(
                    "its key {} presses nothing: the macro {first} has it first",
                    chord.written()
                )),
                _ => Ok(chord.written()),
            },
        })
    }

    /// Take from `input` every key press a button's hotkey has, when
    /// `bound` (a keybind) does not hold it: the buttons pressed, in order.
    pub(crate) fn take(
        &self,
        input: &mut egui::InputState,
        bound: impl Fn(&Chord) -> bool,
    ) -> Vec<Macro> {
        if self.hotkeys.is_empty() {
            return Vec::new();
        }
        let mut pressed = Vec::new();
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
            } = event
            else {
                return true;
            };
            let Some(name) = crate::keys::winit_name(physical_key.unwrap_or(*key)) else {
                return true;
            };
            let chord = Chord::of(&name, *modifiers);
            if bound(&chord) {
                return true;
            }
            let Some(target) = self.pressed_by(&chord) else {
                return true;
            };
            if !*repeat {
                pressed.push(match target {
                    Pressed::Button { bar, id } => Macro::Hotbar {
                        bar: bar.clone(),
                        button: id.clone(),
                    },
                    Pressed::Macro(name) => Macro::Run(name.clone()),
                });
            }
            false
        });
        pressed
    }

    /// The bars' names, in order.
    pub(crate) fn names(&self) -> Vec<String> {
        self.file.bars.iter().map(|bar| bar.name.clone()).collect()
    }

    /// The bar `name`'s button in slot `from` moved to slot `to`, at once
    /// and with the next batch of saves to the file the bar came from; why
    /// not, as the files' problem, until they are read again.
    pub(crate) fn move_button(&mut self, name: &str, from: u16, to: u16) {
        if let Err(why) = self.moved(name, from, to) {
            self.problem = Some(format!("The button was not moved: {why}"));
        }
    }

    fn moved(&mut self, name: &str, from: u16, to: u16) -> Result<(), String> {
        let text = if self.own.bar(name).is_some() {
            Text::Own
        } else {
            Text::Every
        };
        let Some(bar) = self.file.bar(name) else {
            return Err(format!("There is no hotbar {name}."));
        };
        let mut moved = bar.clone();
        moved.move_button(from, to);
        let slots: Vec<Option<u16>> = moved.buttons.iter().map(|button| button.slot).collect();
        let name = moved.name;
        self.change(text, move |now| slotted(now, &name, &slots))
    }

    /// The files read again now, off the window's thread.
    pub(crate) fn reload(&mut self) {
        let disk = crate::disk::Disk::hydras();
        for text in TEXTS {
            if let Some(path) = self.path(text) {
                disk.look_again(&key(&path));
            }
        }
        self.fresh(None);
    }

    /// Whether the character's own file has the bar `name`; else it is
    /// every character's.
    pub(crate) fn is_own(&self, name: &str) -> bool {
        self.own.bar(name).is_some()
    }

    /// `bar` kept in the character's own file (`own`) or every
    /// character's, in place of the bar `was` (its name, and whether it was
    /// the character's own), the rest of each file kept: at once, and with
    /// the next batch of saves.
    ///
    /// # Errors
    ///
    /// Nothing is saved here, a file does not read or would not, or another
    /// bar has the name.
    pub(crate) fn save_bar(
        &mut self,
        bar: &Bar,
        own: bool,
        was: Option<(&str, bool)>,
    ) -> Result<(), String> {
        if bar.name.trim().is_empty() {
            return Err("a bar needs a name.".to_owned());
        }
        let file = |own: bool| if own { Text::Own } else { Text::Every };
        let replacing = was
            .filter(|(_, was_own)| *was_own == own)
            .map(|(name, _)| name.to_owned());
        let kept = bar.clone();
        self.change(file(own), move |now| {
            with_bar(now, &kept, replacing.as_deref())
        })?;
        // Moved to the other file: taken out of the one it was in.
        if let Some((name, was_own)) = was.filter(|(_, was_own)| *was_own != own) {
            let name = name.to_owned();
            self.change(file(was_own), move |now| without_bar(now, &name))?;
        }
        Ok(())
    }

    /// The bar `name` taken out of the character's own file (`own`) or
    /// every character's: at once, and with the next batch of saves.
    ///
    /// # Errors
    ///
    /// Nothing is saved here, or the file does not read.
    pub(crate) fn remove_bar(&mut self, name: &str, own: bool) -> Result<(), String> {
        let file = if own { Text::Own } else { Text::Every };
        let name = name.to_owned();
        self.change(file, move |now| without_bar(now, &name))
    }

    /// The image at `file` copied into the icons folder, and named a sheet
    /// of cells `cell` pixels on edge in its `icons.toml` when `sheet`
    /// names one, with the next batch of saves: what was done.
    ///
    /// # Errors
    ///
    /// The file is not a PNG, or the manifest does not read or would not.
    pub(crate) fn copy_in(
        &mut self,
        file: &Path,
        sheet: Option<(&str, u32)>,
    ) -> Result<String, String> {
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| name.to_ascii_lowercase().ends_with(".png"))
            .ok_or("an icon is a PNG file")?;
        // The manifest's change made, or refused, before the image is
        // copied: a refusal copies nothing, so an icon of that name is
        // never replaced by an import said not to be done.
        let said = match sheet {
            Some((sheet, cell)) => {
                let (named, path) = (sheet.to_owned(), name.clone());
                self.change(Text::Sheets, move |now| {
                    with_sheet(now, &named, (&path, cell))
                })?;
                format!("{name} is the sheet {sheet}, in cells of {cell} px.")
            }
            None => format!("{name} is in the icons folder."),
        };
        let dir = self.icons_dir();
        let into = dir.join(&name);
        if file != into {
            crate::store::copy(&dir, &into, file.to_owned());
        }
        Ok(said)
    }
}

/// The icons manifest `old` with the sheet `name` its picture `path` in
/// cells of `cell` pixels, in place of one of that name; the rest as it
/// was.
///
/// # Errors
///
/// The manifest does not read, or would not.
pub(crate) fn with_sheet(
    old: &str,
    name: &str,
    (path, cell): (&str, u32),
) -> Result<String, String> {
    let mut document: DocumentMut = old.parse().map_err(|why| format!("{why}"))?;
    let sheets = document
        .entry("sheets")
        .or_insert_with(|| {
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            Item::Table(table)
        })
        .as_table_mut()
        .ok_or("the manifest's sheets are not a [sheets] table")?;
    let mut sheet = toml_edit::Table::new();
    sheet["path"] = toml_edit::value(path);
    sheet["cell"] = toml_edit::value(i64::from(cell));
    sheets[name] = Item::Table(sheet);
    let text = document.to_string();
    hydra_ui::hotbar::Sheets::parse(&text).map_err(|why| format!("it would not read: {why}"))?;
    Ok(text)
}

/// The file at `path`, or nothing when there is none yet.
fn read_or_empty(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(why) => Err(why.to_string()),
    }
}

/// The bars of `document`, as tables.
fn bars_of(document: &mut DocumentMut) -> Result<&mut toml_edit::ArrayOfTables, String> {
    document
        .entry("bars")
        .or_insert_with(|| Item::ArrayOfTables(toml_edit::ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or_else(|| "the file's bars are not [[bars]] tables".to_owned())
}

/// `old` with `bar` in place of the bar `replacing`, or of its own name,
/// or added after the rest; the rest of the file as it was.
///
/// # Errors
///
/// The file does not read or would not, or another bar has the name.
pub(crate) fn with_bar(old: &str, bar: &Bar, replacing: Option<&str>) -> Result<String, String> {
    let mut document: DocumentMut = old.parse().map_err(|why| format!("{why}"))?;
    let written = toml::to_string(&HotbarFile {
        bars: vec![bar.clone()],
    })
    .map_err(|why| why.to_string())?;
    let mut fresh: DocumentMut = written.parse().map_err(|why| format!("{why}"))?;
    let table = bars_of(&mut fresh)?
        .get(0)
        .cloned()
        .ok_or("the bar was not written")?;
    let bars = bars_of(&mut document)?;
    let named = |name: &str| {
        bars.iter()
            .position(|one| one.get("name").and_then(Item::as_str) == Some(name))
    };
    // Only the bar it was takes its place: a new one (`replacing` none)
    // never takes the place of a bar that has its name.
    let at = replacing.and_then(named);
    if let Some(other) = named(&bar.name)
        && Some(other) != at
    {
        return Err(format!("There is a hotbar {} already.", bar.name));
    }
    let mut table = table;
    // Where it was, with what was written above it: the file's own words
    // before its first bar among them.
    if let Some(place) = at.and_then(|at| bars.get_mut(at)) {
        table.decor_mut().clone_from(place.decor());
        table.set_position(place.position());
        *place = table;
    } else {
        table.set_position(None);
        bars.push(table);
    }
    let text = document.to_string();
    HotbarFile::parse(&text).map_err(|why| format!("it would not read: {why}"))?;
    Ok(text)
}

/// `old` without the bar `name`; the rest of the file as it was.
///
/// # Errors
///
/// The file does not read.
pub(crate) fn without_bar(old: &str, name: &str) -> Result<String, String> {
    let mut document: DocumentMut = old.parse().map_err(|why| format!("{why}"))?;
    if document.get("bars").is_none() {
        return Ok(old.to_owned());
    }
    let bars = bars_of(&mut document)?;
    let Some(at) = bars
        .iter()
        .position(|one| one.get("name").and_then(Item::as_str) == Some(name))
    else {
        return Ok(old.to_owned());
    };
    // What was written above it stays, above the bar after it.
    let above = bars
        .get(at)
        .and_then(|gone| gone.decor().prefix())
        .and_then(|prefix| prefix.as_str())
        .unwrap_or_default()
        .to_owned();
    bars.remove(at);
    let mut text = match bars.get_mut(at) {
        Some(next) => {
            let own = next
                .decor()
                .prefix()
                .and_then(|prefix| prefix.as_str())
                .unwrap_or_default()
                .to_owned();
            next.decor_mut().set_prefix(format!("{above}{own}"));
            document.to_string()
        }
        None => format!("{document}{above}"),
    };
    if !text.ends_with('\n') && !text.is_empty() {
        text.push('\n');
    }
    Ok(text)
}

/// `old` with the bar `name`'s buttons given `slots`, in their order; the
/// rest of the file as it was.
///
/// # Errors
///
/// The file does not read, has no such bar, or a different count of
/// buttons.
pub(crate) fn slotted(old: &str, name: &str, slots: &[Option<u16>]) -> Result<String, String> {
    let mut document: DocumentMut = old.parse().map_err(|why| format!("{why}"))?;
    let bars = document
        .get_mut("bars")
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(|| "the file has no [[bars]]".to_owned())?;
    let bar = bars
        .iter_mut()
        .find(|bar| bar.get("name").and_then(Item::as_str) == Some(name))
        .ok_or_else(|| format!("the file has no bar {name}"))?;
    let buttons = bar
        .get_mut("buttons")
        .ok_or_else(|| format!("the bar {name} has no buttons"))?;
    let put = |slot: Option<u16>| slot.map(|slot| Value::from(i64::from(slot)));
    match buttons {
        Item::ArrayOfTables(tables) if tables.len() == slots.len() => {
            for (table, slot) in tables.iter_mut().zip(slots) {
                match put(*slot) {
                    Some(slot) => table["slot"] = Item::Value(slot),
                    None => _ = table.remove("slot"),
                }
            }
        }
        Item::Value(Value::Array(array)) if array.len() == slots.len() => {
            for (button, slot) in array.iter_mut().zip(slots) {
                let Some(button) = button.as_inline_table_mut() else {
                    return Err(format!("the bar {name}'s buttons are not tables"));
                };
                match put(*slot) {
                    Some(slot) => _ = button.insert("slot", slot),
                    None => _ = button.remove("slot"),
                }
            }
        }
        _ => return Err(format!("the bar {name}'s buttons are not as read")),
    }
    let text = document.to_string();
    HotbarFile::parse(&text).map_err(|why| format!("it would not read: {why}"))?;
    Ok(text)
}

/// A hotkey as a hotbar file writes it -- `alt+h`, `f5`, `ctrl+up`, or as
/// the keybinds file does, `Alt+KeyH` -- as a key with its modifiers.
///
/// # Errors
///
/// A key Hydra does not know, or one that types rather than commands.
pub(crate) fn hotkey(written: &str) -> Result<Chord, String> {
    let mut parts: Vec<String> = written
        .split('+')
        .map(|part| part.trim().to_owned())
        .collect();
    if let Some(key) = parts.last_mut() {
        let lower = key.to_ascii_lowercase();
        let named = match lower.as_str() {
            one if one.len() == 1 && one.chars().all(|c| c.is_ascii_alphabetic()) => {
                Some(format!("Key{}", one.to_ascii_uppercase()))
            }
            one if one.len() == 1 && one.chars().all(|c| c.is_ascii_digit()) => {
                Some(format!("Digit{one}"))
            }
            "up" | "down" | "left" | "right" => Some(format!("Arrow{}", capital(&lower))),
            "pageup" | "page_up" | "pgup" => Some("PageUp".to_owned()),
            "pagedown" | "page_down" | "pgdn" => Some("PageDown".to_owned()),
            "esc" => Some("Escape".to_owned()),
            "return" => Some("Enter".to_owned()),
            "del" => Some("Delete".to_owned()),
            "ins" => Some("Insert".to_owned()),
            _ => None,
        };
        if let Some(named) = named {
            *key = named;
        }
    }
    let chord = Chord::parse(&parts.join("+"))?;
    match chord.refused() {
        Some(why) => Err(why),
        None => Ok(chord),
    }
}

/// `word` with its first letter a capital.
fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_ascii_uppercase().to_string() + chars.as_str()
    })
}

#[cfg(test)]
mod tests;
