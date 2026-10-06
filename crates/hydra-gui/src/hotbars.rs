//! A character's hotbars: every character's `hotbars.toml` in the data
//! folder, with the character's own beside its layout over it
//! (`hydra_ui::hotbar`). Read again within a second of either changing.
//!
//! **A button moved** on its widget is written to the file its bar came
//! from, the character's own when it has that bar: each of the bar's
//! buttons given the slot it now has, the file's own text kept --
//! comments, order, what Hydra does not read.
//!
//! **`.hotbar <bar> <button>`** presses a button by its id or nickname,
//! whatever slot it is in: what it sends is what a click would, the
//! command its state now chooses.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use hydra_ui::condition::World;
use hydra_ui::hotbar::{Bar, FILE, HotbarFile};
use toml_edit::{DocumentMut, Item, Value};

/// How often the files are looked at for a change.
const LOOKED: Duration = Duration::from_secs(1);

/// The file of the character `name` on `instance`, beside its layout.
pub(crate) fn character_path(layouts: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    crate::layout::character_file(layouts, instance, name).with_extension("hotbars.toml")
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
    pub(crate) problem: Option<String>,
    /// When each file was last changed, as last read.
    stamps: [Option<SystemTime>; 2],
    /// When the files were last looked at.
    looked: Option<Instant>,
}

impl Hotbars {
    /// The character `name` on `instance`'s hotbars, its layouts kept in
    /// `layouts`, inside the data folder.
    pub(crate) fn load(layouts: &Path, instance: Option<&str>, name: &str) -> Self {
        let every = layouts.parent().unwrap_or(layouts).join(FILE);
        let own = character_path(layouts, instance, name);
        let mut hotbars = Self {
            paths: Some((every, own)),
            ..Self::default()
        };
        hotbars.read();
        hotbars
    }

    /// The files read again, when either changed since; looked at once a
    /// second at most.
    pub(crate) fn fresh(&mut self) {
        let now = Instant::now();
        if self.looked.is_some_and(|looked| now - looked < LOOKED) {
            return;
        }
        self.looked = Some(now);
        if self.stamps() != self.stamps {
            self.read();
        }
    }

    fn stamps(&self) -> [Option<SystemTime>; 2] {
        let stamp = |path: &Path| {
            std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok()
        };
        self.paths
            .as_ref()
            .map_or([None, None], |(every, own)| [stamp(every), stamp(own)])
    }

    fn read(&mut self) {
        let Some((every, own)) = &self.paths else {
            return;
        };
        self.stamps = self.stamps();
        let (every, own) = (HotbarFile::load(every), HotbarFile::load(own));
        self.problem = [&every, &own]
            .into_iter()
            .filter_map(|read| read.as_ref().err().cloned())
            .reduce(|one, other| format!("{one}; {other}"));
        self.own = own.unwrap_or_default();
        self.file = every.unwrap_or_default().merged(self.own.clone());
    }

    /// The bars' names, in order.
    pub(crate) fn names(&self) -> Vec<String> {
        self.file.bars.iter().map(|bar| bar.name.clone()).collect()
    }

    /// The bar `name`'s button in slot `from` moved to slot `to`, and
    /// written to the file the bar came from; why not, as the files'
    /// problem, until they are read again.
    pub(crate) fn move_button(&mut self, name: &str, from: u16, to: u16) {
        if let Err(why) = self.moved(name, from, to) {
            self.problem = Some(format!("The button was not moved: {why}"));
        }
    }

    fn moved(&mut self, name: &str, from: u16, to: u16) -> Result<(), String> {
        let Some((every, own)) = &self.paths else {
            return Err("Nothing is saved here.".to_owned());
        };
        let path = if self.own.bar(name).is_some() {
            own
        } else {
            every
        };
        let Some(bar) = self.file.bar(name) else {
            return Err(format!("There is no hotbar {name}."));
        };
        let mut moved = bar.clone();
        moved.move_button(from, to);
        let slots: Vec<Option<u16>> = moved.buttons.iter().map(|button| button.slot).collect();
        let old = std::fs::read_to_string(path).map_err(|why| why.to_string())?;
        let text = slotted(&old, &moved.name, &slots)?;
        let dir = path.parent().unwrap_or(Path::new("."));
        crate::store::save_bytes(dir, path, text.as_bytes()).map_err(|why| why.to_string())?;
        self.read();
        Ok(())
    }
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

/// What pressing the bar `bar`'s button `key` (an id or a nickname) sends
/// in `world`; or why nothing is.
///
/// # Errors
///
/// No such bar or button, or a button that sends nothing.
pub(crate) fn press(
    file: &HotbarFile,
    bar: &str,
    key: &str,
    world: &World<'_>,
) -> Result<String, String> {
    let found: &Bar = file
        .bar(bar)
        .ok_or_else(|| format!("There is no hotbar {bar}."))?;
    let button = found
        .button(key)
        .ok_or_else(|| format!("The hotbar {} has no button {key}.", found.name))?;
    let command = button.look(world).command;
    if command.trim().is_empty() {
        return Err(format!("The button {} sends nothing.", button.id));
    }
    Ok(command)
}

/// The bar and the button a `.hotbar` line names, its command symbol and
/// word taken off already: the bar, then the button, which may be words.
pub(crate) fn named(rest: &str) -> Option<(&str, &str)> {
    let (bar, key) = rest.trim().split_once(char::is_whitespace)?;
    let key = key.trim();
    (!key.is_empty()).then_some((bar, key))
}

#[cfg(test)]
mod tests;
