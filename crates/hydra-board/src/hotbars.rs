//! A character's hotbars as its files have them, and what a button sends:
//! for the web page, and for `.hotbar` in every frontend.

use std::path::{Path, PathBuf};

use hydra_ui::condition::World;
use hydra_ui::hotbar::{Bar, FILE, HotbarFile};
use hydra_ui::macros::{MacroFile, Runs};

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
pub fn press(
    file: &HotbarFile,
    (macros, runs): (&MacroFile, &mut Runs),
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
    // A button that names a macro runs the macro: its chain, its states.
    if let Some(name) = button
        .macro_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        return crate::macros::macro_chain(macros, name, world, (runs, std::time::Instant::now()));
    }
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
    macros: (&MacroFile, &mut Runs),
    (bar, key): (&str, &str),
    world: &World<'_>,
    symbol: char,
) -> Result<String, String> {
    let command = press(file, macros, bar, key, world)?;
    if presses_another(&command, symbol) {
        return Err("Not sent: a hotbar button never presses another.".to_owned());
    }
    Ok(command)
}

/// Whether `command` is `.hotbar …`, `symbol` being the character's command
/// symbol: a button that would press a hotbar.
fn presses_another(command: &str, symbol: char) -> bool {
    command
        .trim()
        .strip_prefix(symbol)
        .and_then(|rest| rest.split_whitespace().next())
        .is_some_and(|word| word.eq_ignore_ascii_case("hotbar"))
}

/// The longest command a button of the page's own may send.
const BUTTON_MOST: usize = 1024;

/// The lines a button of the web page's own sends, `command` being what
/// the page keeps for it: one line per `\r` or `\n`, each trimmed, empty
/// ones dropped. `symbol` is the character's command symbol.
///
/// # Errors
///
/// A command that is empty, too long, carries other control characters,
/// would press a hotbar, or names a thing in focus (`<target_id>`), which
/// the page has none of.
pub fn button_lines(command: &str, symbol: char) -> Result<Vec<String>, String> {
    if command.len() > BUTTON_MOST {
        return Err("Not sent: the button's command is too long.".to_owned());
    }
    if command
        .chars()
        .any(|c| c.is_control() && c != '\r' && c != '\n' && c != '\t')
    {
        return Err(
            "Not sent: the button's command has characters that cannot be typed.".to_owned(),
        );
    }
    let lines: Vec<String> = command
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        return Err("Not sent: the button sends nothing.".to_owned());
    }
    if lines.iter().any(|line| presses_another(line, symbol)) {
        return Err("Not sent: a button never presses a hotbar.".to_owned());
    }
    if lines
        .iter()
        .any(|line| crate::pad::interact::placed(line, None).is_none())
    {
        return Err(
            "Not sent: the button names a thing in focus, and the page has none.".to_owned(),
        );
    }
    Ok(lines)
}

/// The bar and the button a `.hotbar` line names, its command symbol and
/// word taken off already: the bar, then the button, which may be words.
pub fn named(rest: &str) -> Option<(&str, &str)> {
    let (bar, key) = rest.trim().split_once(char::is_whitespace)?;
    let key = key.trim();
    (!key.is_empty()).then_some((bar, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A button of the page's own sends its lines as typed, and never a
    /// hotbar press, a thing in focus, or what cannot be typed.
    #[test]
    fn a_pages_button_sends_its_lines_and_never_a_hotbar() {
        assert_eq!(button_lines("hide", '.'), Ok(vec!["hide".to_owned()]));
        assert_eq!(
            button_lines(" prep 1101\r\ncast \n", '.'),
            Ok(vec!["prep 1101".to_owned(), "cast".to_owned()])
        );
        assert!(button_lines("", '.').is_err(), "nothing");
        assert!(
            button_lines(".hotbar combat hide", '.').is_err(),
            "a hotbar"
        );
        assert!(
            button_lines("look\n.HOTBAR combat hide", '.').is_err(),
            "a hotbar on a later line"
        );
        assert!(
            button_lines(";hotbar combat hide", '.').is_ok(),
            "another symbol's word is just text"
        );
        assert!(
            button_lines("attack <target_id>", '.').is_err(),
            "a thing in focus"
        );
        assert!(button_lines("look\u{1b}[2J", '.').is_err(), "an escape");
        assert!(
            button_lines(&"x".repeat(BUTTON_MOST + 1), '.').is_err(),
            "too long"
        );
    }
}
