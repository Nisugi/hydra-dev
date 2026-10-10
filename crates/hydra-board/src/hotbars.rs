//! A character's hotbars as its files have them, and what a button sends:
//! for the web page, and for `.hotbar` in every frontend.

use std::path::{Path, PathBuf};

use hydra_ui::condition::World;
use hydra_ui::hotbar::{Bar, FILE, HotbarFile};

/// The file of the character `name` on `instance`, beside its layout.
#[must_use]
pub fn character_path(layouts: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    crate::kept::file(layouts, instance, name).with_extension("hotbars.toml")
}

/// What pressing the bar `bar`'s button `key` (an id or a nickname) sends
/// in `world`; or why nothing is.
///
/// # Errors
///
/// No such bar or button, or a button that sends nothing.
pub fn press(file: &HotbarFile, bar: &str, key: &str, world: &World<'_>) -> Result<String, String> {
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

/// A character's hotbars as its files have them now, for the web page:
/// every character's in `data`, the character `name`'s own (on `instance`)
/// over it; a file that does not read gives none, and says why.
#[must_use]
pub fn hotbars_for(data: &Path, instance: Option<&str>, name: &str) -> (HotbarFile, Vec<String>) {
    let mut problems = Vec::new();
    let mut read = |path: &Path| {
        HotbarFile::load(path).unwrap_or_else(|why| {
            problems.push(why);
            HotbarFile::default()
        })
    };
    let [every, own] = hotbars_paths(data, instance, name);
    let every = read(&every);
    let own = read(&own);
    (every.merged(own), problems)
}

/// The files [`hotbars_for`] reads: every character's, then the
/// character's own.
#[must_use]
pub fn hotbars_paths(data: &Path, instance: Option<&str>, name: &str) -> [PathBuf; 2] {
    [
        data.join(FILE),
        character_path(&data.join("layouts"), instance, name),
    ]
}

/// What pressing the bar `bar`'s button `key` sends in `world`, for the
/// web page as for `.hotbar`; never a press of another button, `symbol`
/// being the character's command symbol.
///
/// # Errors
///
/// No such bar or button, one that sends nothing, or one that would press
/// another.
pub fn hotbar_command(
    file: &HotbarFile,
    (bar, key): (&str, &str),
    world: &World<'_>,
    symbol: char,
) -> Result<String, String> {
    let command = press(file, bar, key, world)?;
    let presses_another = command
        .trim()
        .strip_prefix(symbol)
        .and_then(|rest| rest.split_whitespace().next())
        .is_some_and(|word| word.eq_ignore_ascii_case("hotbar"));
    if presses_another {
        return Err("Not sent: a hotbar button never presses another.".to_owned());
    }
    Ok(command)
}

/// The bar and the button a `.hotbar` line names, its command symbol and
/// word taken off already: the bar, then the button, which may be words.
pub fn named(rest: &str) -> Option<(&str, &str)> {
    let (bar, key) = rest.trim().split_once(char::is_whitespace)?;
    let key = key.trim();
    (!key.is_empty()).then_some((bar, key))
}
